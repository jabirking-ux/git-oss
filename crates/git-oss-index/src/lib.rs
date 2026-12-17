//! Git index (staging area) v2 parser and writer.

use std::fs;
use std::path::Path;

use git_oss_core::{CoreError, HashAlgorithm, ObjectId};
use thiserror::Error;

const INDEX_MAGIC: &[u8; 4] = b"DIRC";

/// A single entry in the Git index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    pub ctime_sec: u32,
    pub ctime_nsec: u32,
    pub mtime_sec: u32,
    pub mtime_nsec: u32,
    pub dev: u32,
    pub ino: u32,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub size: u32,
    pub id: ObjectId,
    pub flags: u16,
    pub path: String,
}

/// In-memory representation of `.git/index`.
#[derive(Debug, Clone, Default)]
pub struct Index {
    pub entries: Vec<IndexEntry>,
}

impl Index {
    /// Reads `.git/index` if it exists, or returns an empty `Index`.
    pub fn read_from(path: &Path, algo: HashAlgorithm) -> Result<Self, IndexError> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let data = fs::read(path)?;
        Self::parse(&data, algo)
    }

    /// Parses a Git index v2/v3 byte buffer.
    pub fn parse(data: &[u8], algo: HashAlgorithm) -> Result<Self, IndexError> {
        let hash_len = algo.digest_len();
        if data.len() < 12 + hash_len {
            return Err(IndexError::Truncated);
        }
        if &data[0..4] != INDEX_MAGIC {
            return Err(IndexError::InvalidMagic);
        }
        let version = u32::from_be_bytes(data[4..8].try_into().unwrap());
        if version != 2 && version != 3 {
            return Err(IndexError::UnsupportedVersion(version));
        }
        let count = u32::from_be_bytes(data[8..12].try_into().unwrap()) as usize;

        // Verify trailing checksum
        let content_end = data.len() - hash_len;
        let expected_hash = algo.hash(&data[..content_end]);
        let actual_hash = ObjectId::from_bytes(&data[content_end..])?;
        if expected_hash != actual_hash {
            return Err(IndexError::ChecksumMismatch);
        }

        let mut pos = 12;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let entry_start = pos;
            let fixed_len = 40 + hash_len + 2;
            if pos + fixed_len > content_end {
                return Err(IndexError::Truncated);
            }
            let ctime_sec = read_u32(data, &mut pos);
            let ctime_nsec = read_u32(data, &mut pos);
            let mtime_sec = read_u32(data, &mut pos);
            let mtime_nsec = read_u32(data, &mut pos);
            let dev = read_u32(data, &mut pos);
            let ino = read_u32(data, &mut pos);
            let mode = read_u32(data, &mut pos);
            let uid = read_u32(data, &mut pos);
            let gid = read_u32(data, &mut pos);
            let size = read_u32(data, &mut pos);
            let id = ObjectId::from_bytes(&data[pos..pos + hash_len])?;
            pos += hash_len;
            let flags = u16::from_be_bytes(data[pos..pos + 2].try_into().unwrap());
            pos += 2;

            let nul_rel = data[pos..content_end]
                .iter()
                .position(|&b| b == 0)
                .ok_or(IndexError::Truncated)?;
            let path = std::str::from_utf8(&data[pos..pos + nul_rel])
                .map_err(|_| IndexError::InvalidPathUtf8)?
                .to_owned();
            pos += nul_rel + 1;

            // Pad to 8-byte boundary relative to entry_start
            let entry_len = pos - entry_start;
            let pad = (8 - (entry_len % 8)) % 8;
            pos += pad;

            entries.push(IndexEntry {
                ctime_sec,
                ctime_nsec,
                mtime_sec,
                mtime_nsec,
                dev,
                ino,
                mode,
                uid,
                gid,
                size,
                id,
                flags,
                path,
            });
        }

        Ok(Self { entries })
    }

    /// Inserts or updates an entry, keeping entries sorted by path.
    pub fn add_or_update(&mut self, entry: IndexEntry) {
        if let Some(existing) = self.entries.iter_mut().find(|e| e.path == entry.path) {
            *existing = entry;
        } else {
            self.entries.push(entry);
            self.entries.sort_by(|a, b| a.path.cmp(&b.path));
        }
    }

    /// Serializes the index in v2 format with trailing checksum.
    pub fn serialize(&self, algo: HashAlgorithm) -> Vec<u8> {
        let mut sorted = self.entries.clone();
        sorted.sort_by(|a, b| a.path.cmp(&b.path));

        let mut out = Vec::new();
        out.extend_from_slice(INDEX_MAGIC);
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&(sorted.len() as u32).to_be_bytes());

        for e in &sorted {
            let entry_start = out.len();
            out.extend_from_slice(&e.ctime_sec.to_be_bytes());
            out.extend_from_slice(&e.ctime_nsec.to_be_bytes());
            out.extend_from_slice(&e.mtime_sec.to_be_bytes());
            out.extend_from_slice(&e.mtime_nsec.to_be_bytes());
            out.extend_from_slice(&e.dev.to_be_bytes());
            out.extend_from_slice(&e.ino.to_be_bytes());
            out.extend_from_slice(&e.mode.to_be_bytes());
            out.extend_from_slice(&e.uid.to_be_bytes());
            out.extend_from_slice(&e.gid.to_be_bytes());
            out.extend_from_slice(&e.size.to_be_bytes());
            out.extend_from_slice(e.id.as_bytes());
            let name_len = (e.path.len().min(0x0FFF)) as u16;
            let flags = (e.flags & 0xF000) | name_len;
            out.extend_from_slice(&flags.to_be_bytes());
            out.extend_from_slice(e.path.as_bytes());
            out.push(0);

            let entry_len = out.len() - entry_start;
            let pad = (8 - (entry_len % 8)) % 8;
            out.resize(out.len() + pad, 0);
        }

        let checksum = algo.hash(&out);
        out.extend_from_slice(checksum.as_bytes());
        out
    }

    /// Writes the index atomically to `path`.
    pub fn write_to(&self, path: &Path, algo: HashAlgorithm) -> Result<(), IndexError> {
        let bytes = self.serialize(algo);
        let lock_path = path.with_extension("lock");
        fs::write(&lock_path, &bytes)?;
        fs::rename(&lock_path, path)?;
        Ok(())
    }
}

fn read_u32(data: &[u8], pos: &mut usize) -> u32 {
    let val = u32::from_be_bytes(data[*pos..*pos + 4].try_into().unwrap());
    *pos += 4;
    val
}

#[derive(Debug, Error)]
pub enum IndexError {
    #[error("index file is truncated")]
    Truncated,
    #[error("invalid index magic header")]
    InvalidMagic,
    #[error("unsupported index version: {0}")]
    UnsupportedVersion(u32),
    #[error("index checksum mismatch")]
    ChecksumMismatch,
    #[error("invalid UTF-8 in index path")]
    InvalidPathUtf8,
    #[error(transparent)]
    Core(#[from] CoreError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
