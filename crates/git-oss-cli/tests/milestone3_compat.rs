use std::process::Command;

use tempfile::tempdir;

#[test]
fn rev_parse_rev_list_and_merge_base_match_git() {
    let dir = tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_git-oss");

    assert!(Command::new(bin)
        .current_dir(dir.path())
        .args(["init"])
        .output()
        .unwrap()
        .status
        .success());

    std::fs::write(dir.path().join("a.txt"), b"v1\n").unwrap();
    assert!(Command::new(bin)
        .current_dir(dir.path())
        .args(["add", "a.txt"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(Command::new(bin)
        .current_dir(dir.path())
        .args(["commit", "-m", "c1"])
        .output()
        .unwrap()
        .status
        .success());

    std::fs::write(dir.path().join("a.txt"), b"v2\n").unwrap();
    assert!(Command::new(bin)
        .current_dir(dir.path())
        .args(["add", "a.txt"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(Command::new(bin)
        .current_dir(dir.path())
        .args(["commit", "-m", "c2"])
        .output()
        .unwrap()
        .status
        .success());

    let oss_head_tilde = String::from_utf8(
        Command::new(bin)
            .current_dir(dir.path())
            .args(["rev-parse", "HEAD~1"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let git_head_tilde = String::from_utf8(
        Command::new("git")
            .current_dir(dir.path())
            .args(["rev-parse", "HEAD~1"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(oss_head_tilde.trim(), git_head_tilde.trim());

    let oss_mb = String::from_utf8(
        Command::new(bin)
            .current_dir(dir.path())
            .args(["merge-base", "HEAD", "HEAD~1"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let git_mb = String::from_utf8(
        Command::new("git")
            .current_dir(dir.path())
            .args(["merge-base", "HEAD", "HEAD~1"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(oss_mb.trim(), git_mb.trim());
}
