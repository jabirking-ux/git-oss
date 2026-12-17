use std::process::Command;

use tempfile::tempdir;

#[test]
fn git_oss_fsck_and_config_work_on_repo() {
    let dir = tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_git-oss");

    assert!(Command::new(bin)
        .current_dir(dir.path())
        .args(["init"])
        .output()
        .unwrap()
        .status
        .success());
    std::fs::write(dir.path().join("f.txt"), b"fsck test\n").unwrap();
    assert!(Command::new(bin)
        .current_dir(dir.path())
        .args(["add", "f.txt"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(Command::new(bin)
        .current_dir(dir.path())
        .args(["commit", "-m", "m6"])
        .output()
        .unwrap()
        .status
        .success());

    let fsck = Command::new(bin)
        .current_dir(dir.path())
        .args(["fsck"])
        .output()
        .unwrap();
    assert!(
        fsck.status.success(),
        "{}",
        String::from_utf8_lossy(&fsck.stderr)
    );
    assert!(String::from_utf8_lossy(&fsck.stdout).contains("Verified 3 loose object(s)."));

    let cfg = Command::new(bin)
        .current_dir(dir.path())
        .args(["config", "--get", "core.bare"])
        .output()
        .unwrap();
    assert!(cfg.status.success());
    assert_eq!(String::from_utf8_lossy(&cfg.stdout).trim(), "false");
}
