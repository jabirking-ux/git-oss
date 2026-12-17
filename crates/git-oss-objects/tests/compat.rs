use std::process::Command;

use git_oss_core::HashAlgorithm;
use git_oss_objects::{ObjectType, RawObject};
use git_oss_repository::{InitOptions, Repository};
use tempfile::tempdir;

#[test]
fn git_oss_init_and_blob_readable_by_git() {
    let dir = tempdir().unwrap();
    let repo = Repository::init(dir.path(), InitOptions::default()).unwrap();

    let content = b"hello from git-oss\n".to_vec();
    let raw = RawObject::new(ObjectType::Blob, content.clone());
    let id = repo.objects().write(&raw).unwrap();

    // Verify with standard git
    let out = Command::new("git")
        .current_dir(dir.path())
        .args(["cat-file", "-p", &id.to_hex()])
        .output()
        .expect("git must be installed for compatibility tests");
    assert!(
        out.status.success(),
        "git cat-file failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, content);

    let fsck = Command::new("git")
        .current_dir(dir.path())
        .args(["fsck", "--full"])
        .output()
        .unwrap();
    assert!(
        fsck.status.success(),
        "git fsck failed: {}",
        String::from_utf8_lossy(&fsck.stderr)
    );
}

#[test]
fn git_blob_readable_by_git_oss() {
    let dir = tempdir().unwrap();
    let init = Command::new("git")
        .current_dir(dir.path())
        .args(["init", "-b", "main"])
        .output()
        .unwrap();
    assert!(init.status.success());

    let file_path = dir.path().join("sample.txt");
    let content = b"hello from standard git\n";
    std::fs::write(&file_path, content).unwrap();

    let hash_out = Command::new("git")
        .current_dir(dir.path())
        .args(["hash-object", "-w", "sample.txt"])
        .output()
        .unwrap();
    assert!(hash_out.status.success());
    let hex_id = String::from_utf8(hash_out.stdout)
        .unwrap()
        .trim()
        .to_owned();

    let repo = Repository::discover(dir.path()).unwrap();
    assert_eq!(repo.hash_algorithm(), HashAlgorithm::Sha1);
    let id = hex_id.parse().unwrap();
    let raw = repo.objects().read(&id).unwrap();
    assert_eq!(raw.kind, ObjectType::Blob);
    assert_eq!(raw.data, content);
}
