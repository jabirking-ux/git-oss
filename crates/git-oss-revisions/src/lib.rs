//! Revision parsing, commit graph traversal, and merge-base calculation.

use std::collections::{HashSet, VecDeque};
use std::str::FromStr;

use git_oss_core::{CoreError, ObjectId};
use git_oss_objects::commit::Commit;
use git_oss_objects::{LooseObjectStore, ObjectError};
use git_oss_refs::{RefError, RefStore};
use thiserror::Error;

/// Resolves a revision expression (e.g. `HEAD`, `HEAD~2`, `main`, or hex OID).
pub fn rev_parse(
    spec: &str,
    refs: &RefStore,
    objects: &LooseObjectStore,
) -> Result<ObjectId, RevisionError> {
    let (base, tilde_count) = if let Some((b, n)) = spec.split_once('~') {
        let count: usize = if n.is_empty() {
            1
        } else {
            n.parse()
                .map_err(|_| RevisionError::InvalidSpec(spec.to_owned()))?
        };
        (b, count)
    } else if let Some(b) = spec.strip_suffix('^') {
        (b, 1)
    } else {
        (spec, 0)
    };

    let mut current = resolve_base(base, refs)?;
    for _ in 0..tilde_count {
        let raw = objects.read(&current)?;
        let commit = Commit::parse(&raw.data)?;
        current = *commit
            .parents
            .first()
            .ok_or(RevisionError::NoParent(current))?;
    }
    Ok(current)
}

fn resolve_base(base: &str, refs: &RefStore) -> Result<ObjectId, RevisionError> {
    if base == "HEAD" {
        return refs.resolve_head()?.ok_or(RevisionError::UnbornHead);
    }
    for candidate in [
        base.to_owned(),
        format!("refs/heads/{base}"),
        format!("refs/tags/{base}"),
    ] {
        if let Some(id) = refs.resolve_ref(&candidate)? {
            return Ok(id);
        }
    }
    ObjectId::from_str(base).map_err(|_| RevisionError::InvalidSpec(base.to_owned()))
}

/// Walks commit history starting from `start` in breadth-first order.
pub fn rev_list(
    start: ObjectId,
    objects: &LooseObjectStore,
    max_count: Option<usize>,
) -> Result<Vec<ObjectId>, RevisionError> {
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    let mut out = Vec::new();
    queue.push_back(start);
    visited.insert(start);

    while let Some(id) = queue.pop_front() {
        out.push(id);
        if let Some(max) = max_count {
            if out.len() >= max {
                break;
            }
        }
        let raw = objects.read(&id)?;
        let commit = Commit::parse(&raw.data)?;
        for parent in commit.parents {
            if visited.insert(parent) {
                queue.push_back(parent);
            }
        }
    }
    Ok(out)
}

/// Finds the lowest common ancestor (merge-base) of two commits using bidirectional BFS.
pub fn merge_base(
    a: ObjectId,
    b: ObjectId,
    objects: &LooseObjectStore,
) -> Result<Option<ObjectId>, RevisionError> {
    if a == b {
        return Ok(Some(a));
    }

    let mut seen_a = HashSet::from([a]);
    let mut seen_b = HashSet::from([b]);
    let mut queue_a = VecDeque::from([a]);
    let mut queue_b = VecDeque::from([b]);

    while !queue_a.is_empty() || !queue_b.is_empty() {
        if let Some(id) = queue_a.pop_front() {
            if seen_b.contains(&id) {
                return Ok(Some(id));
            }
            let raw = objects.read(&id)?;
            let commit = Commit::parse(&raw.data)?;
            for parent in commit.parents {
                if seen_b.contains(&parent) {
                    return Ok(Some(parent));
                }
                if seen_a.insert(parent) {
                    queue_a.push_back(parent);
                }
            }
        }
        if let Some(id) = queue_b.pop_front() {
            if seen_a.contains(&id) {
                return Ok(Some(id));
            }
            let raw = objects.read(&id)?;
            let commit = Commit::parse(&raw.data)?;
            for parent in commit.parents {
                if seen_a.contains(&parent) {
                    return Ok(Some(parent));
                }
                if seen_b.insert(parent) {
                    queue_b.push_back(parent);
                }
            }
        }
    }
    Ok(None)
}

#[derive(Debug, Error)]
pub enum RevisionError {
    #[error("invalid revision specification: {0}")]
    InvalidSpec(String),
    #[error("HEAD is unborn")]
    UnbornHead,
    #[error("commit {0} has no parent")]
    NoParent(ObjectId),
    #[error(transparent)]
    Core(#[from] CoreError),
    #[error(transparent)]
    Object(#[from] ObjectError),
    #[error(transparent)]
    Ref(#[from] RefError),
}
