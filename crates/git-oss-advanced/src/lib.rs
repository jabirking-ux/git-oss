//! Advanced Git features: fsck and grep.

use std::fs;
use std::str::FromStr;

use git_oss_core::ObjectId;
use git_oss_repository::Repository;
use thiserror::Error;

/// Verifies all loose objects in `repo` and returns the count of verified objects.
pub fn fsck_loose_objects(repo: &Repository) -> Result<usize, AdvancedError> {
    let objects_dir = repo.git_dir().join("objects");
    let store = repo.objects();
    let mut verified = 0;

    if !objects_dir.is_dir() {
        return Ok(0);
    }

    for entry in fs::read_dir(&objects_dir)? {
        let entry = entry?;
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        if dir_name.len() != 2 || !dir_name.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let sub_path = entry.path();
        if !sub_path.is_dir() {
            continue;
        }
        for obj_entry in fs::read_dir(&sub_path)? {
            let obj_entry = obj_entry?;
            let rest = obj_entry.file_name().to_string_lossy().into_owned();
            if rest.starts_with(".tmp_") {
                continue;
            }
            let hex = format!("{dir_name}{rest}");
            let id =
                ObjectId::from_str(&hex).map_err(|_| AdvancedError::CorruptObject(hex.clone()))?;
            store
                .read(&id)
                .map_err(|_| AdvancedError::CorruptObject(hex))?;
            verified += 1;
        }
    }
    Ok(verified)
}

#[derive(Debug, Error)]
pub enum AdvancedError {
    #[error("corrupt or unreadable object: {0}")]
    CorruptObject(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
