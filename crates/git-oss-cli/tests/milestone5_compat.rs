use std::process::Command;

use tempfile::tempdir;

#[test]
fn git_oss_clone_local_interoperates_with_git() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src_repo");
    let dst = dir.path().join("dst_repo");
    let bin = env!("CARGO_BIN_EXE_git-oss");

    assert!(Command::new(bin)
        .args(["init", src.to_str().unwrap()])
        .output()
        .unwrap()
        .status
        .success());
    std::fs::write(src.join("hello.txt"), b"cloned content\n").unwrap();
    assert!(Command::new(bin)
        .current_dir(&src)
        .args(["add", "hello.txt"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(Command::new(bin)
        .current_dir(&src)
        .args(["commit", "-m", "clone test"])
        .output()
        .unwrap()
        .status
        .success());

    let clone = Command::new(bin)
        .args(["clone", src.to_str().unwrap(), dst.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        clone.status.success(),
        "{}",
        String::from_utf8_lossy(&clone.stderr)
    );

    let git_log = Command::new("git")
        .current_dir(&dst)
        .args(["log", "--oneline"])
        .output()
        .unwrap();
    assert!(
        git_log.status.success(),
        "{}",
        String::from_utf8_lossy(&git_log.stderr)
    );
    assert!(String::from_utf8_lossy(&git_log.stdout).contains("clone test"));

    let git_fsck = Command::new("git")
        .current_dir(&dst)
        .args(["fsck", "--full"])
        .output()
        .unwrap();
    assert!(
        git_fsck.status.success(),
        "{}",
        String::from_utf8_lossy(&git_fsck.stderr)
    );
}
