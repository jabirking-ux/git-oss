//! Core types, object IDs, and hash algorithms for git-oss.

use std::fmt;
use std::str::FromStr;

use sha1::{Digest as _, Sha1};
use sha2::Sha256;
use thiserror::Error;

/// Supported Git hash algorithms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HashAlgorithm {
    #[default]
    Sha1,
    Sha256,
}

impl HashAlgorithm {
    /// Returns the digest length in bytes.
    pub const fn digest_len(self) -> usize {
        match self {
            Self::Sha1 => 20,
            Self::Sha256 => 32,
        }
    }

    /// Returns the hex-encoded digest length in characters.
    pub const fn hex_len(self) -> usize {
        self.digest_len() * 2
    }

    /// Returns the Git config name for this hash algorithm.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
        }
    }

    /// Computes the hash of `data` using this algorithm.
    pub fn hash(self, data: &[u8]) -> ObjectId {
        match self {
            Self::Sha1 => {
                let mut hasher = Sha1::new();
                hasher.update(data);
                let result: [u8; 20] = hasher.finalize().into();
                ObjectId::Sha1(result)
            }
            Self::Sha256 => {
                let mut hasher = Sha256::new();
                hasher.update(data);
                let result: [u8; 32] = hasher.finalize().into();
                ObjectId::Sha256(result)
            }
        }
    }
}

/// A Git object identifier (SHA-1 or SHA-256).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectId {
    Sha1([u8; 20]),
    Sha256([u8; 32]),
}

impl ObjectId {
    /// Returns the raw bytes of the object ID.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Sha1(b) => b,
            Self::Sha256(b) => b,
        }
    }

    /// Returns the hash algorithm used by this object ID.
    pub fn algorithm(&self) -> HashAlgorithm {
        match self {
            Self::Sha1(_) => HashAlgorithm::Sha1,
            Self::Sha256(_) => HashAlgorithm::Sha256,
        }
    }

    /// Formats the object ID as lowercase hexadecimal.
    pub fn to_hex(&self) -> String {
        hex::encode(self.as_bytes())
    }

    /// Constructs an `ObjectId` from raw bytes, inferring the algorithm from length.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CoreError> {
        match bytes.len() {
            20 => {
                let mut arr = [0u8; 20];
                arr.copy_from_slice(bytes);
                Ok(Self::Sha1(arr))
            }
            32 => {
                let mut arr = [0u8; 32];
                arr.copy_from_slice(bytes);
                Ok(Self::Sha256(arr))
            }
            len => Err(CoreError::InvalidObjectIdLength(len)),
        }
    }
}

impl fmt::Debug for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ObjectId({})", self.to_hex())
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl FromStr for ObjectId {
    type Err = CoreError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bytes = hex::decode(s).map_err(|_| CoreError::InvalidObjectIdHex(s.to_owned()))?;
        Self::from_bytes(&bytes)
    }
}

/// Core errors shared across git-oss crates.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("invalid object ID hex: {0}")]
    InvalidObjectIdHex(String),
    #[error("invalid object ID byte length: {0}")]
    InvalidObjectIdLength(usize),
}
