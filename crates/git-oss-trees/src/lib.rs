//! Git tree object parsing, serialization, and mode handling.

use std::cmp::Ordering;

use git_oss_core::{CoreError, HashAlgorithm, ObjectId};
use git_oss_objects::{ObjectType, RawObject};
use thiserror::Error;

/// Standard Git file modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileMode {
    Tree,
    Blob,
    Executable,
    Symlink,
    Gitlink,
}

impl FileMode {
    pub const fn as_octal_str(self) -> &'static str {
        match self {
            Self::Tree => "40000",
            Self::Blob => "100644",
            Self::Executable => "100755",
            Self::Symlink => "120000",
            Self::Gitlink => "160000",
        }
    }

    pub fn parse(s: &str) -> Result<Self, TreeError> {
        match s {
            "40000" | "040000" => Ok(Self::Tree),
            "100644" => Ok(Self::Blob),
            "100755" => Ok(Self::Executable),
            "120000" => Ok(Self::Symlink),
            "160000" => Ok(Self::Gitlink),
            other => Err(TreeError::InvalidMode(other.to_owned())),
        }
    }

    pub const fn is_tree(self) -> bool {
        matches!(self, Self::Tree)
    }
}

/// A single entry in a Git tree object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    pub mode: FileMode,
    pub name: String,
    pub id: ObjectId,
}

impl TreeEntry {
    /// Key used by Git when sorting tree entries (directories sort as `name/`).
    fn sort_key(&self) -> Vec<u8> {
        let mut key = self.name.as_bytes().to_vec();
        if self.mode.is_tree() {
            key.push(b'/');
        }
        key
    }
}

impl Ord for TreeEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.sort_key().cmp(&other.sort_key())
    }
}

impl PartialOrd for TreeEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A parsed Git tree object.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tree {
    pub entries: Vec<TreeEntry>,
}

impl Tree {
    pub fn new(mut entries: Vec<TreeEntry>) -> Self {
        entries.sort();
        Self { entries }
    }

    /// Serializes the tree into raw Git tree payload bytes.
    pub fn serialize(&self) -> Vec<u8> {
        let mut sorted = self.entries.clone();
        sorted.sort();
        let mut out = Vec::new();
        for entry in &sorted {
            out.extend_from_slice(entry.mode.as_octal_str().as_bytes());
            out.push(b' ');
            out.extend_from_slice(entry.name.as_bytes());
            out.push(0);
            out.extend_from_slice(entry.id.as_bytes());
        }
        out
    }

    /// Converts this tree into a `RawObject`.
    pub fn to_raw_object(&self) -> RawObject {
        RawObject::new(ObjectType::Tree, self.serialize())
    }

    /// Parses a tree from raw Git tree payload bytes.
    pub fn parse(data: &[u8], algo: HashAlgorithm) -> Result<Self, TreeError> {
        let hash_len = algo.digest_len();
        let mut entries = Vec::new();
        let mut pos = 0;
        while pos < data.len() {
            let space_rel = data[pos..]
                .iter()
                .position(|&b| b == b' ')
                .ok_or(TreeError::MalformedEntry)?;
            let mode_str = std::str::from_utf8(&data[pos..pos + space_rel])
                .map_err(|_| TreeError::MalformedEntry)?;
            let mode = FileMode::parse(mode_str)?;
            pos += space_rel + 1;

            let nul_rel = data[pos..]
                .iter()
                .position(|&b| b == 0)
                .ok_or(TreeError::MalformedEntry)?;
            let name = std::str::from_utf8(&data[pos..pos + nul_rel])
                .map_err(|_| TreeError::MalformedEntry)?
                .to_owned();
            pos += nul_rel + 1;

            if pos + hash_len > data.len() {
                return Err(TreeError::TruncatedObjectId);
            }
            let id = ObjectId::from_bytes(&data[pos..pos + hash_len])?;
            pos += hash_len;

            entries.push(TreeEntry { mode, name, id });
        }
        Ok(Self { entries })
    }
}

#[derive(Debug, Error)]
pub enum TreeError {
    #[error("invalid tree entry mode: {0}")]
    InvalidMode(String),
    #[error("malformed tree entry")]
    MalformedEntry,
    #[error("truncated object ID in tree")]
    TruncatedObjectId,
    #[error(transparent)]
    Core(#[from] CoreError),
}
