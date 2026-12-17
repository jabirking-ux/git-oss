# Contributing to git-oss

Thank you for your interest in contributing to `git-oss`!

## Principles

1. **No Git subprocesses or libgit2**: All core functionality must be implemented independently in Rust. Standard `git` may only be used as an external oracle in compatibility tests.
2. **Clean-room**: Do not copy GPL-licensed code from Git. Implement from official Git format specifications and documented behavior.
3. **Tests & Formatting**: Run `cargo fmt --check`, `cargo clippy --workspace --all-targets`, and `cargo test --workspace` before submitting a PR.
