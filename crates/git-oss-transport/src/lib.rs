//! Git transport: pkt-line framing and local repository cloning.

use std::fs;
use std::path::Path;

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
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error(transparent)]
    Ref(#[from] RefError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
