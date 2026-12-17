# git-oss

An independently engineered, open-source Git reconstruction written in Rust.

`git-oss` implements Git's repository formats, object database, tree/index structures, references, revision graph, diff/merge, packfiles, transport protocols, and CLI from scratch without wrapping an external `git` executable or `libgit2`.

## Goals

- **Independent implementation**: Pure Rust implementation of Git's documented formats and behaviors.
- **Full interoperability**: Repositories created or modified by `git-oss` are readable and writable by standard Git, and vice versa.
- **Modular workspace**: Cleanly separated crates for each subsystem (`git-oss-core`, `git-oss-objects`, `git-oss-repository`, etc.).
- **Cross-platform**: Windows, Linux, and macOS.

## Installer & Credits

See [installer/README.md](installer/README.md) for installation instructions.

- Installer powered by [Simple-Installer](https://github.com/igorir3/Simple-Installer) by [@igorir3](https://github.com/igorir3).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
