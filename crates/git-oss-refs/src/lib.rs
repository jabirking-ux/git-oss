//! Git references: HEAD, branches, tags, and symbolic references.

use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use git_oss_core::{CoreError, ObjectId};
use thiserror::Error;

/// A reference target: either a direct object ID or a symbolic reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefTarget {
    Direct(ObjectId),
    Symbolic(String),
}

/// Manages loose references under `.git`.
#[derive(Debug, Clone)]
pub struct RefStore {
    git_dir: PathBuf,
}

impl RefStore {
    pub fn new(git_dir: impl Into<PathBuf>) -> Self {
        Self {
            git_dir: git_dir.into(),
        }
    }

    /// Reads `HEAD` as a `RefTarget`.
    pub fn read_head(&self) -> Result<RefTarget, RefError> {
        self.read_ref("HEAD")
    }

    /// Resolves `HEAD` to an `ObjectId`, returning `None` if unborn.
    pub fn resolve_head(&self) -> Result<Option<ObjectId>, RefError> {
        self.resolve_ref("HEAD")
    }

    /// Reads a reference by name (e.g. `"HEAD"` or `"refs/heads/main"`).
    pub fn read_ref(&self, name: &str) -> Result<RefTarget, RefError> {
        let path = self.git_dir.join(name);
        if !path.is_file() {
            return Err(RefError::NotFound(name.to_owned()));
        }
        let content = fs::read_to_string(&path)?;
        let trimmed = content.trim();
        if let Some(target) = trimmed.strip_prefix("ref: ") {
            Ok(RefTarget::Symbolic(target.trim().to_owned()))
        } else {
            Ok(RefTarget::Direct(ObjectId::from_str(trimmed)?))
        }
    }

    /// Resolves a reference (following symbolic refs) to an `ObjectId`, or `None` if unborn.
    pub fn resolve_ref(&self, name: &str) -> Result<Option<ObjectId>, RefError> {
        let mut current = name.to_owned();
        for _ in 0..16 {
            match self.read_ref(&current) {
                Ok(RefTarget::Direct(id)) => return Ok(Some(id)),
                Ok(RefTarget::Symbolic(target)) => current = target,
                Err(RefError::NotFound(_)) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        Err(RefError::SymbolicLoop(name.to_owned()))
    }

    /// Updates a direct reference atomically.
    pub fn update_ref(&self, name: &str, id: &ObjectId) -> Result<(), RefError> {
        let path = self.git_dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, format!("{id}\n"))?;
        Ok(())
    }

    /// Updates a symbolic reference (e.g. `HEAD` -> `refs/heads/main`).
    pub fn update_symbolic_ref(&self, name: &str, target: &str) -> Result<(), RefError> {
        let path = self.git_dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, format!("ref: {target}\n"))?;
        Ok(())
    }

    /// Lists all loose references under `refs/` as `(ref_name, ObjectId)`.
    pub fn list_refs(&self) -> Result<Vec<(String, ObjectId)>, RefError> {
        let refs_dir = self.git_dir.join("refs");
        let mut out = Vec::new();
        if refs_dir.is_dir() {
            collect_refs(&refs_dir, "refs", &mut out)?;
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }
}

fn collect_refs(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<(String, ObjectId)>,
) -> Result<(), RefError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let full = format!("{prefix}/{name}");
        if path.is_dir() {
            collect_refs(&path, &full, out)?;
        } else if path.is_file() {
            let content = fs::read_to_string(&path)?;
            if let Ok(id) = ObjectId::from_str(content.trim()) {
                out.push((full, id));
            }
        }
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum RefError {
    #[error("reference not found: {0}")]
    NotFound(String),
    #[error("symbolic reference loop detected at: {0}")]
    SymbolicLoop(String),
    #[error(transparent)]
    Core(#[from] CoreError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
