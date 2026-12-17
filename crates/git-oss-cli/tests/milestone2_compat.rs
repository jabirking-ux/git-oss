use std::process::Command;

use tempfile::tempdir;

#[test]
fn git_oss_add_commit_branch_interoperates_with_git() {
    let dir = tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_git-oss");

    let init = Command::new(bin)
        .current_dir(dir.path())
        .args(["init"])
        .output()
        .unwrap();
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );

    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("README.md"), b"# Hello\n").unwrap();
    std::fs::write(dir.path().join("src/main.rs"), b"fn main() {}\n").unwrap();

    let add = Command::new(bin)
        .current_dir(dir.path())
        .args(["add", "README.md", "src/main.rs"])
        .output()
        .unwrap();
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );

    let commit = Command::new(bin)
        .current_dir(dir.path())
        .args(["commit", "-m", "Initial commit from git-oss"])
        .output()
        .unwrap();
    assert!(
        commit.status.success(),
        "{}",
        String::from_utf8_lossy(&commit.stderr)
    );

    let branch = Command::new(bin)
        .current_dir(dir.path())
        .args(["branch", "feature-x"])
        .output()
        .unwrap();
    assert!(
        branch.status.success(),
        "{}",
        String::from_utf8_lossy(&branch.stderr)
    );

    // Verify with standard git
    let git_log = Command::new("git")
        .current_dir(dir.path())
        .args(["log", "--oneline"])
        .output()
        .unwrap();
    assert!(
        git_log.status.success(),
        "{}",
        String::from_utf8_lossy(&git_log.stderr)
    );
    let log_str = String::from_utf8_lossy(&git_log.stdout);
    assert!(log_str.contains("Initial commit from git-oss"));

    let git_fsck = Command::new("git")
        .current_dir(dir.path())
        .args(["fsck", "--full"])
        .output()
        .unwrap();
    assert!(
        git_fsck.status.success(),
        "{}",
        String::from_utf8_lossy(&git_fsck.stderr)
    );

    let git_refs = Command::new("git")
        .current_dir(dir.path())
        .args(["show-ref"])
        .output()
        .unwrap();
    assert!(git_refs.status.success());
    let refs_str = String::from_utf8_lossy(&git_refs.stdout);
    assert!(refs_str.contains("refs/heads/main"));
    assert!(refs_str.contains("refs/heads/feature-x"));
}
