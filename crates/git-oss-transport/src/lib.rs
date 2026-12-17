//! Git transport: pkt-line framing and local repository cloning.

use std::fs;
use std::io::Read;
use std::path::Path;
use std::str::FromStr;

use git_oss_core::{HashAlgorithm, ObjectId};
use git_oss_pack::unpack_pack_with_deltas;
use git_oss_refs::{RefError, RefStore, RefTarget};
use git_oss_repository::{InitOptions, Repository, RepositoryError};
use thiserror::Error;

pub const FLUSH_PKT: &[u8] = b"0000";
pub const DELIM_PKT: &[u8] = b"0001";

/// Encodes a payload into a Git pkt-line (`4-hex-len + payload`).
pub fn encode_pkt_line(payload: &[u8]) -> Vec<u8> {
    let total_len = payload.len() + 4;
    let mut out = format!("{total_len:04x}").into_bytes();
    out.extend_from_slice(payload);
    out
}

/// Decodes a single pkt-line from `input`, returning `(Option<payload>, rest)`.
/// `None` payload indicates a flush-pkt (`0000`).
pub fn decode_pkt_line(input: &[u8]) -> Result<(Option<&[u8]>, &[u8]), TransportError> {
    if input.len() < 4 {
        return Err(TransportError::TruncatedPktLine);
    }
    let len_str = std::str::from_utf8(&input[..4]).map_err(|_| TransportError::InvalidPktLine)?;
    let len = usize::from_str_radix(len_str, 16).map_err(|_| TransportError::InvalidPktLine)?;
    if len == 0 {
        return Ok((None, &input[4..]));
    }
    if len < 4 || input.len() < len {
        return Err(TransportError::TruncatedPktLine);
    }
    Ok((Some(&input[4..len]), &input[len..]))
}

/// Clones a local repository at `src` into `dst`.
pub fn clone_local(src: &Path, dst: &Path) -> Result<Repository, TransportError> {
    let src_repo = Repository::discover(src)?;
    let src_refs = RefStore::new(src_repo.git_dir());

    let initial_branch = match src_refs.read_head() {
        Ok(RefTarget::Symbolic(t)) => t.strip_prefix("refs/heads/").unwrap_or("main").to_owned(),
        _ => "main".to_owned(),
    };

    let dst_repo = Repository::init(
        dst,
        InitOptions {
            bare: false,
            initial_branch,
            hash_algorithm: src_repo.hash_algorithm(),
        },
    )?;

    // Copy/hardlink loose objects and refs in parallel
    let src_objects = src_repo.git_dir().join("objects");
    let dst_objects = dst_repo.git_dir().join("objects");
    let dst_refs = RefStore::new(dst_repo.git_dir());

    std::thread::scope(|s| -> Result<(), TransportError> {
        let obj_handle = s.spawn(|| copy_dir_recursive(&src_objects, &dst_objects));
        for (name, id) in src_refs.list_refs()? {
            dst_refs.update_ref(&name, &id)?;
        }
        obj_handle.join().map_err(|_| {
            TransportError::Io(std::io::Error::other("object copy thread panicked"))
        })??;
        Ok(())
    })?;

    Ok(dst_repo)
}

/// Discovers references from a Smart HTTP remote (`<url>/info/refs?service=git-upload-pack`).
pub fn discover_refs_http(url: &str) -> Result<Vec<(String, ObjectId)>, TransportError> {
    let base = url.trim_end_matches('/');
    let info_url = format!("{base}/info/refs?service=git-upload-pack");
    let resp = ureq::get(&info_url)
        .set("User-Agent", "git-oss/0.1")
        .call()
        .map_err(|e| TransportError::Http(e.to_string()))?;

    let mut body = Vec::new();
    resp.into_reader().read_to_end(&mut body)?;

    let mut refs = Vec::new();
    let mut rest = body.as_slice();
    while rest.len() >= 4 {
        let (pkt, next) = decode_pkt_line(rest)?;
        rest = next;
        let Some(line) = pkt else {
            continue;
        };
        if line.starts_with(b"# service=") {
            continue;
        }
        let line_str = String::from_utf8_lossy(line);
        let clean = line_str.split('\0').next().unwrap_or("").trim();
        if let Some((oid_str, ref_name)) = clean.split_once(' ') {
            if let Ok(id) = ObjectId::from_str(oid_str.trim()) {
                refs.push((ref_name.trim().to_owned(), id));
            }
        }
    }
    Ok(refs)
}

/// Fetches a packfile over Smart HTTP (`POST <url>/git-upload-pack`) for `wants`.
pub fn fetch_pack_http(url: &str, wants: &[ObjectId]) -> Result<Vec<u8>, TransportError> {
    let base = url.trim_end_matches('/');
    let upload_url = format!("{base}/git-upload-pack");

    let mut req_body = Vec::new();
    for (i, id) in wants.iter().enumerate() {
        let line = if i == 0 {
            format!("want {id} ofs-delta\n")
        } else {
            format!("want {id}\n")
        };
        req_body.extend_from_slice(&encode_pkt_line(line.as_bytes()));
    }
    req_body.extend_from_slice(FLUSH_PKT);
    req_body.extend_from_slice(&encode_pkt_line(b"done\n"));

    let resp = ureq::post(&upload_url)
        .set("Content-Type", "application/x-git-upload-pack-request")
        .set("User-Agent", "git-oss/0.1")
        .send_bytes(&req_body)
        .map_err(|e| TransportError::Http(e.to_string()))?;

    let mut raw = Vec::new();
    resp.into_reader().read_to_end(&mut raw)?;

    // Locate `PACK` header (skipping optional `NAK\n` pkt-line).
    let pack_pos = raw
        .windows(4)
        .position(|w| w == b"PACK")
        .ok_or(TransportError::InvalidPktLine)?;
    Ok(raw[pack_pos..].to_vec())
}

/// Clones a remote repository over Smart HTTP/HTTPS into `dst`.
pub fn clone_http(url: &str, dst: &Path) -> Result<Repository, TransportError> {
    let refs = discover_refs_http(url)?;
    let head_id = refs
        .iter()
        .find(|(name, _)| name == "HEAD")
        .or_else(|| refs.iter().find(|(name, _)| name == "refs/heads/main"))
        .or_else(|| refs.first())
        .map(|(_, id)| *id)
        .ok_or_else(|| TransportError::Http("remote repository has no refs".to_owned()))?;

    let repo = Repository::init(
        dst,
        InitOptions {
            bare: false,
            initial_branch: "main".to_owned(),
            hash_algorithm: HashAlgorithm::Sha1,
        },
    )?;

    let pack_bytes = fetch_pack_http(url, &[head_id])?;
    let objects = unpack_pack_with_deltas(&pack_bytes, HashAlgorithm::Sha1)
        .map_err(|e| TransportError::Http(e.to_string()))?;

    let store = repo.objects();
    for (_, obj) in &objects {
        let _ = store.write(obj);
    }

    let dst_refs = RefStore::new(repo.git_dir());
    for (name, id) in &refs {
        if name != "HEAD" && !name.ends_with("^{}") {
            let _ = dst_refs.update_ref(name, id);
        }
    }
    if !refs.iter().any(|(n, _)| n == "refs/heads/main") {
        dst_refs.update_ref("refs/heads/main", &head_id)?;
    }

    Ok(repo)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), std::io::Error> {
    if !src.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else if path.is_file() {
            // Hardlink for instant O(1) clone on same filesystem; fall back to copy.
            if fs::hard_link(&path, &target).is_err() {
                fs::copy(&path, &target)?;
            }
        }
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("truncated pkt-line")]
    TruncatedPktLine,
    #[error("invalid pkt-line header")]
    InvalidPktLine,
    #[error("HTTP transport error: {0}")]
    Http(String),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error(transparent)]
    Ref(#[from] RefError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
