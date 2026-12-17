use std::process::Command;

use git_oss_core::HashAlgorithm;
use git_oss_objects::{ObjectType, RawObject};
use git_oss_pack::{build_pack, build_pack_index, verify_pack};
use tempfile::tempdir;

#[test]
fn git_oss_pack_and_idx_verified_by_git() {
    let dir = tempdir().unwrap();
    let algo = HashAlgorithm::Sha1;

    let objects = vec![
        RawObject::new(ObjectType::Blob, b"hello packfile\n".to_vec()),
        RawObject::new(ObjectType::Blob, b"second blob\n".to_vec()),
    ];

    let (pack_bytes, entries, pack_checksum) = build_pack(&objects, algo).unwrap();
    let idx_bytes = build_pack_index(&entries, &pack_checksum, algo);

    // Self-verify
    let parsed = verify_pack(&pack_bytes, algo).unwrap();
    assert_eq!(parsed.len(), 2);

    // Write .pack and .idx and verify with standard git
    let pack_path = dir
        .path()
        .join(format!("pack-{}.pack", pack_checksum.to_hex()));
    let idx_path = dir
        .path()
        .join(format!("pack-{}.idx", pack_checksum.to_hex()));
    std::fs::write(&pack_path, &pack_bytes).unwrap();
    std::fs::write(&idx_path, &idx_bytes).unwrap();

    let out = Command::new("git")
        .args(["verify-pack", "-v", idx_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git verify-pack failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(&entries[0].id.to_hex()));
    assert!(stdout.contains(&entries[1].id.to_hex()));
}
