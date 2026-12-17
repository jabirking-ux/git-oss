//! Git commit object parsing and serialization.

use std::fmt;
use std::str::FromStr;

use git_oss_core::ObjectId;

use crate::{ObjectError, ObjectType, RawObject};

/// Author or committer identity with timestamp and timezone offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub name: String,
    pub email: String,
    pub timestamp: i64,
    pub offset: String,
}

impl fmt::Display for Signature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} <{}> {} {}",
            self.name, self.email, self.timestamp, self.offset
        )
    }
}

/// A parsed Git commit object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub tree: ObjectId,
    pub parents: Vec<ObjectId>,
    pub author: Signature,
    pub committer: Signature,
    pub message: String,
}

impl Commit {
    /// Serializes the commit into raw Git commit payload bytes.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = String::new();
        out.push_str(&format!("tree {}\n", self.tree));
        for parent in &self.parents {
            out.push_str(&format!("parent {parent}\n"));
        }
        out.push_str(&format!("author {}\n", self.author));
        out.push_str(&format!("committer {}\n", self.committer));
        out.push('\n');
        out.push_str(&self.message);
        if !self.message.ends_with('\n') {
            out.push('\n');
        }
        out.into_bytes()
    }

    /// Converts this commit into a `RawObject`.
    pub fn to_raw_object(&self) -> RawObject {
        RawObject::new(ObjectType::Commit, self.serialize())
    }

    /// Parses a commit from raw Git commit payload bytes.
    pub fn parse(data: &[u8]) -> Result<Self, ObjectError> {
        let text = std::str::from_utf8(data).map_err(|_| ObjectError::InvalidHeaderUtf8)?;
        let (headers, message) = text
            .split_once("\n\n")
            .ok_or(ObjectError::MalformedHeader)?;

        let mut tree = None;
        let mut parents = Vec::new();
        let mut author = None;
        let mut committer = None;

        for line in headers.lines() {
            if let Some(rest) = line.strip_prefix("tree ") {
                tree = Some(ObjectId::from_str(rest.trim())?);
            } else if let Some(rest) = line.strip_prefix("parent ") {
                parents.push(ObjectId::from_str(rest.trim())?);
            } else if let Some(rest) = line.strip_prefix("author ") {
                author = Some(parse_signature(rest)?);
            } else if let Some(rest) = line.strip_prefix("committer ") {
                committer = Some(parse_signature(rest)?);
            }
        }

        Ok(Self {
            tree: tree.ok_or(ObjectError::MalformedHeader)?,
            parents,
            author: author.ok_or(ObjectError::MalformedHeader)?,
            committer: committer.ok_or(ObjectError::MalformedHeader)?,
            message: message.to_owned(),
        })
    }
}

fn parse_signature(s: &str) -> Result<Signature, ObjectError> {
    let lt = s.find('<').ok_or(ObjectError::MalformedHeader)?;
    let gt = s[lt..].find('>').ok_or(ObjectError::MalformedHeader)? + lt;
    let name = s[..lt].trim().to_owned();
    let email = s[lt + 1..gt].trim().to_owned();
    let rest = s[gt + 1..].trim();
    let (ts_str, offset) = rest.split_once(' ').ok_or(ObjectError::MalformedHeader)?;
    let timestamp: i64 = ts_str.parse().map_err(|_| ObjectError::MalformedHeader)?;
    Ok(Signature {
        name,
        email,
        timestamp,
        offset: offset.trim().to_owned(),
    })
}
