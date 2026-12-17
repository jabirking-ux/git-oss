//! Git object database: blob, tree, commit, tag, and loose object storage.

pub mod commit;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use git_oss_core::{CoreError, HashAlgorithm, ObjectId};
use thiserror::Error;

/// Git object types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectType {
    Blob,
    Tree,
    Commit,
    Tag,
}

impl ObjectType {
    /// Returns the canonical Git header name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blob => "blob",
            Self::Tree => "tree",
            Self::Commit => "commit",
            Self::Tag => "tag",
        }
    }

    /// Parses an object type from its header name.
    pub fn parse(s: &str) -> Result<Self, ObjectError> {
        match s {
            "blob" => Ok(Self::Blob),
            "tree" => Ok(Self::Tree),
            "commit" => Ok(Self::Commit),
            "tag" => Ok(Self::Tag),
            other => Err(ObjectError::UnknownType(other.to_owned())),
        }
    }
}

/// Raw Git object with type and uncompressed payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawObject {
    pub kind: ObjectType,
    pub data: Vec<u8>,
}

impl RawObject {
    /// Creates a new raw object.
    pub fn new(kind: ObjectType, data: Vec<u8>) -> Self {
        Self { kind, data }
    }

    /// Serializes the object with its `<type> <size>\0` header.
    pub fn serialize(&self) -> Vec<u8> {
        let header = format!("{} {}\0", self.kind.as_str(), self.data.len());
        let mut out = Vec::with_capacity(header.len() + self.data.len());
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(&self.data);
        out
    }

    /// Computes the object ID for this object using `algo`.
    pub fn id(&self, algo: HashAlgorithm) -> ObjectId {
        algo.hash(&self.serialize())
    }

    /// Parses a raw object from uncompressed `<type> <size>\0<payload>` bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, ObjectError> {
        let nul_pos = bytes
            .iter()
            .position(|&b| b == 0)
            .ok_or(ObjectError::MissingHeaderNul)?;
        let header =
            std::str::from_utf8(&bytes[..nul_pos]).map_err(|_| ObjectError::InvalidHeaderUtf8)?;
        let (kind_str, size_str) = header.split_once(' ').ok_or(ObjectError::MalformedHeader)?;
        let kind = ObjectType::parse(kind_str)?;
        let expected_size: usize = size_str.parse().map_err(|_| ObjectError::MalformedHeader)?;
        let payload = &bytes[nul_pos + 1..];
        if payload.len() != expected_size {
            return Err(ObjectError::SizeMismatch {
                expected: expected_size,
                actual: payload.len(),
            });
        }
        Ok(Self {
            kind,
            data: payload.to_vec(),
        })
    }
}

/// Loose object store rooted at `.git/objects`.
#[derive(Debug, Clone)]
pub struct LooseObjectStore {
    objects_dir: PathBuf,
    algorithm: HashAlgorithm,
}

impl LooseObjectStore {
    /// Creates a new loose object store.
    pub fn new(objects_dir: impl Into<PathBuf>, algorithm: HashAlgorithm) -> Self {
        Self {
            objects_dir: objects_dir.into(),
            algorithm,
        }
    }

    /// Returns the path to the loose object file for `id`.
    pub fn object_path(&self, id: &ObjectId) -> PathBuf {
        let hex = id.to_hex();
        let (prefix, rest) = hex.split_at(2);
        self.objects_dir.join(prefix).join(rest)
    }

    /// Returns `true` if the loose object exists on disk.
    pub fn exists(&self, id: &ObjectId) -> bool {
        self.object_path(id).is_file()
    }

    /// Writes a raw object to the loose object store and returns its `ObjectId`.
    pub fn write(&self, obj: &RawObject) -> Result<ObjectId, ObjectError> {
        let serialized = obj.serialize();
        let id = self.algorithm.hash(&serialized);
        let path = self.object_path(&id);
        if path.exists() {
            return Ok(id);
        }

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&serialized)?;
        let compressed = encoder.finish()?;

        // Write to a temporary file in the same directory and rename for atomicity.
        let tmp_name = format!(".tmp_obj_{}_{}", std::process::id(), id.to_hex());
        let tmp_path = path.with_file_name(tmp_name);
        {
            let mut file = File::create(&tmp_path)?;
            file.write_all(&compressed)?;
            file.sync_all()?;
        }
        if let Err(err) = fs::rename(&tmp_path, &path) {
            let _ = fs::remove_file(&tmp_path);
            if !path.exists() {
                return Err(err.into());
            }
        }
        Ok(id)
    }

    /// Reads and verifies a loose object by its `ObjectId`.
    pub fn read(&self, id: &ObjectId) -> Result<RawObject, ObjectError> {
        let path = self.object_path(id);
        if !path.is_file() {
            return Err(ObjectError::NotFound(*id));
        }

        let file = File::open(&path)?;
        let mut decoder = ZlibDecoder::new(file);
        let mut decompressed = Vec::new();
        decoder.read_to_end(&mut decompressed)?;

        let actual_id = self.algorithm.hash(&decompressed);
        if &actual_id != id {
            return Err(ObjectError::HashMismatch {
                expected: *id,
                actual: actual_id,
            });
        }

        RawObject::parse(&decompressed)
    }

    /// Returns the objects directory path.
    pub fn objects_dir(&self) -> &Path {
        &self.objects_dir
    }
}

/// Errors returned by object database operations.
#[derive(Debug, Error)]
pub enum ObjectError {
    #[error("object not found: {0}")]
    NotFound(ObjectId),
    #[error("unknown object type: {0}")]
    UnknownType(String),
    #[error("missing NUL byte in object header")]
    MissingHeaderNul,
    #[error("invalid UTF-8 in object header")]
    InvalidHeaderUtf8,
    #[error("malformed object header")]
    MalformedHeader,
    #[error("object size mismatch: expected {expected}, got {actual}")]
    SizeMismatch { expected: usize, actual: usize },
    #[error("object hash mismatch: expected {expected}, got {actual}")]
    HashMismatch {
        expected: ObjectId,
        actual: ObjectId,
    },
    #[error(transparent)]
    Core(#[from] CoreError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
