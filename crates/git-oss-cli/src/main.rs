use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Parser, Subcommand};
use git_oss_core::{HashAlgorithm, ObjectId};
use git_oss_index::{Index, IndexEntry};
use git_oss_objects::commit::{Commit, Signature};
use git_oss_objects::{ObjectType, RawObject};
use git_oss_refs::{RefStore, RefTarget};
use git_oss_repository::{InitOptions, Repository};
use git_oss_trees::{FileMode, Tree, TreeEntry};

#[derive(Parser)]
#[command(
    name = "git-oss",
    version,
    about = "An independently engineered Git reconstruction in Rust"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create an empty Git repository
    Init {
        path: Option<PathBuf>,
        #[arg(long)]
        bare: bool,
        #[arg(short = 'b', long = "initial-branch", default_value = "main")]
        initial_branch: String,
        #[arg(long = "object-format", default_value = "sha1")]
        object_format: String,
    },
    /// Add file contents to the index
    Add { paths: Vec<PathBuf> },
    /// Record changes to the repository
    Commit {
        #[arg(short = 'm', long = "message")]
        message: String,
    },
    /// Show the working tree status
    Status,
    /// Show commit logs
    Log {
        #[arg(short = 'n', long = "max-count", default_value_t = 10)]
        max_count: usize,
    },
    /// List or create branches
    Branch { name: Option<String> },
    /// List or create tags
    Tag { name: Option<String> },
    /// Show information about files in the index
    LsFiles,
    /// List the contents of a tree object
    LsTree { tree_ish: String },
    /// Create a tree object from the current index
    WriteTree,
    /// Create a new commit object
    CommitTree {
        tree: String,
        #[arg(short = 'p')]
        parent: Option<String>,
        #[arg(short = 'm')]
        message: String,
    },
    /// List references in a local repository
    ShowRef,
    /// Update the object name stored in a ref safely
    UpdateRef { refname: String, newvalue: String },
    /// Compute object ID and optionally create a blob from a file
    HashObject {
        #[arg(short = 't', default_value = "blob")]
        kind: String,
        #[arg(short = 'w')]
        write: bool,
        #[arg(long)]
        stdin: bool,
        file: Option<PathBuf>,
    },
    /// Provide content or type/size information for repository objects
    CatFile {
        #[arg(short = 't')]
        show_type: bool,
        #[arg(short = 's')]
        show_size: bool,
        #[arg(short = 'p')]
        pretty: bool,
        object: String,
    },
    /// Resolve revision specifications
    RevParse { rev: String },
    /// Lists commit objects in reverse chronological order
    RevList {
        #[arg(short = 'n', long = "max-count")]
        max_count: Option<usize>,
        rev: String,
    },
    /// Find common ancestor for a merge
    MergeBase { commit1: String, commit2: String },
    /// Show various types of objects
    Show {
        #[arg(default_value = "HEAD")]
        object: String,
    },
    /// Validate packed Git archive files
    VerifyPack { pack_file: PathBuf },
    /// Clone a repository into a new directory
    Clone {
        source: PathBuf,
        target: Option<PathBuf>,
    },
    /// Verify the connectivity and validity of objects in the database
    Fsck,
    /// Get repository options
    Config {
        #[arg(long)]
        get: String,
    },
    /// Switch branches
    Switch { branch: String },
    /// Checkout a branch or commit
    Checkout { target: String },
    /// Reset current HEAD to the specified state
    Reset {
        #[arg(long)]
        hard: bool,
        #[arg(default_value = "HEAD")]
        rev: String,
    },
    /// Show changes between working tree and index
    Diff,
    /// Join two or more development histories together
    Merge { branch: String },
    /// Pack unpacked objects in a repository
    Repack,
    /// Cleanup unnecessary files and optimize the local repository
    Gc,
    /// Display version information
    Version,
}

fn write_tree_from_index(
    repo: &Repository,
    index: &Index,
) -> Result<ObjectId, Box<dyn std::error::Error>> {
    let mut root_entries = Vec::new();
    let mut subdirs: BTreeMap<String, Index> = BTreeMap::new();

    for entry in &index.entries {
        if let Some((dir, rest)) = entry.path.split_once('/') {
            let mut sub_entry = entry.clone();
            sub_entry.path = rest.to_owned();
            subdirs
                .entry(dir.to_owned())
                .or_default()
                .entries
                .push(sub_entry);
        } else {
            let mode = match entry.mode {
                0o100755 => FileMode::Executable,
                0o120000 => FileMode::Symlink,
                0o160000 => FileMode::Gitlink,
                _ => FileMode::Blob,
            };
            root_entries.push(TreeEntry {
                mode,
                name: entry.path.clone(),
                id: entry.id,
            });
        }
    }

    for (dir, sub_index) in subdirs {
        let sub_id = write_tree_from_index(repo, &sub_index)?;
        root_entries.push(TreeEntry {
            mode: FileMode::Tree,
            name: dir,
            id: sub_id,
        });
    }

    let tree = Tree::new(root_entries);
    Ok(repo.objects().write(&tree.to_raw_object())?)
}

fn checkout_commit(
    repo: &Repository,
    commit_id: &ObjectId,
) -> Result<(), Box<dyn std::error::Error>> {
    let work_tree = repo
        .work_tree()
        .ok_or("cannot checkout in bare repository")?;
    let raw_commit = repo.objects().read(commit_id)?;
    let commit = Commit::parse(&raw_commit.data)?;
    let mut index = Index::default();
    checkout_tree_recursive(repo, &commit.tree, work_tree, "", &mut index)?;
    index.write_to(&repo.git_dir().join("index"), repo.hash_algorithm())?;
    Ok(())
}

fn checkout_tree_recursive(
    repo: &Repository,
    tree_id: &ObjectId,
    dir: &std::path::Path,
    prefix: &str,
    index: &mut Index,
) -> Result<(), Box<dyn std::error::Error>> {
    let raw_tree = repo.objects().read(tree_id)?;
    let tree = Tree::parse(&raw_tree.data, repo.hash_algorithm())?;
    for entry in tree.entries {
        let rel = if prefix.is_empty() {
            entry.name.clone()
        } else {
            format!("{prefix}/{}", entry.name)
        };
        let target = dir.join(&entry.name);
        if entry.mode.is_tree() {
            fs::create_dir_all(&target)?;
            checkout_tree_recursive(repo, &entry.id, &target, &rel, index)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let blob = repo.objects().read(&entry.id)?;
            fs::write(&target, &blob.data)?;
            index.add_or_update(IndexEntry {
                ctime_sec: 0,
                ctime_nsec: 0,
                mtime_sec: 0,
                mtime_nsec: 0,
                dev: 0,
                ino: 0,
                mode: 0o100644,
                uid: 0,
                gid: 0,
                size: blob.data.len() as u32,
                id: entry.id,
                flags: 0,
                path: rel,
            });
        }
    }
    Ok(())
}

fn default_signature() -> Signature {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Signature {
        name: "git-oss".to_owned(),
        email: "git-oss@example.com".to_owned(),
        timestamp: ts,
        offset: "+0000".to_owned(),
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Init {
            path,
            bare,
            initial_branch,
            object_format,
        } => {
            let target = path.unwrap_or_else(|| PathBuf::from("."));
            let hash_algorithm = match object_format.as_str() {
                "sha1" => HashAlgorithm::Sha1,
                "sha256" => HashAlgorithm::Sha256,
                other => return Err(format!("unsupported object format: {other}").into()),
            };
            let repo = Repository::init(
                &target,
                InitOptions {
                    bare,
                    initial_branch,
                    hash_algorithm,
                },
            )?;
            println!(
                "Initialized empty Git repository in {}",
                repo.git_dir().display()
            );
        }
        Commands::Add { paths } => {
            let repo = Repository::discover(".")?;
            let work_tree = repo.work_tree().ok_or("cannot add to bare repository")?;
            let index_path = repo.git_dir().join("index");
            let mut index = Index::read_from(&index_path, repo.hash_algorithm())?;

            for p in paths {
                let data = fs::read(&p)?;
                let id = repo
                    .objects()
                    .write(&RawObject::new(ObjectType::Blob, data.clone()))?;
                let rel = p
                    .canonicalize()?
                    .strip_prefix(work_tree.canonicalize()?)
                    .map_err(|_| "path is outside working tree")?
                    .to_string_lossy()
                    .replace('\\', "/");
                let meta = fs::metadata(&p)?;
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as u32)
                    .unwrap_or(0);
                index.add_or_update(IndexEntry {
                    ctime_sec: mtime,
                    ctime_nsec: 0,
                    mtime_sec: mtime,
                    mtime_nsec: 0,
                    dev: 0,
                    ino: 0,
                    mode: 0o100644,
                    uid: 0,
                    gid: 0,
                    size: data.len() as u32,
                    id,
                    flags: 0,
                    path: rel,
                });
            }
            index.write_to(&index_path, repo.hash_algorithm())?;
        }
        Commands::Commit { message } => {
            let repo = Repository::discover(".")?;
            let index_path = repo.git_dir().join("index");
            let index = Index::read_from(&index_path, repo.hash_algorithm())?;
            let tree_id = write_tree_from_index(&repo, &index)?;

            let refs = RefStore::new(repo.git_dir());
            let parent = refs.resolve_head()?;
            let parents = parent.into_iter().collect();
            let sig = default_signature();
            let commit = Commit {
                tree: tree_id,
                parents,
                author: sig.clone(),
                committer: sig,
                message,
            };
            let commit_id = repo.objects().write(&commit.to_raw_object())?;

            match refs.read_head()? {
                RefTarget::Symbolic(target) => refs.update_ref(&target, &commit_id)?,
                RefTarget::Direct(_) => refs.update_ref("HEAD", &commit_id)?,
            }
            println!("[{commit_id}]");
        }
        Commands::Status => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            match refs.read_head()? {
                RefTarget::Symbolic(target) => {
                    let branch = target.strip_prefix("refs/heads/").unwrap_or(&target);
                    println!("On branch {branch}");
                }
                RefTarget::Direct(id) => println!("HEAD detached at {id}"),
            }
            let index = Index::read_from(&repo.git_dir().join("index"), repo.hash_algorithm())?;
            println!("Tracked files in index: {}", index.entries.len());
            for e in &index.entries {
                println!("  {}", e.path);
            }
        }
        Commands::Log { max_count } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            let mut current = refs.resolve_head()?;
            let mut count = 0;
            while let Some(id) = current {
                if count >= max_count {
                    break;
                }
                let raw = repo.objects().read(&id)?;
                let commit = Commit::parse(&raw.data)?;
                println!("commit {id}");
                println!("Author: {} <{}>", commit.author.name, commit.author.email);
                println!("\n    {}\n", commit.message.trim());
                current = commit.parents.first().copied();
                count += 1;
            }
        }
        Commands::Branch { name } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            if let Some(branch_name) = name {
                let head_id = refs.resolve_head()?.ok_or("HEAD is unborn")?;
                refs.update_ref(&format!("refs/heads/{branch_name}"), &head_id)?;
            } else {
                for (r, _) in refs.list_refs()? {
                    if let Some(b) = r.strip_prefix("refs/heads/") {
                        println!("  {b}");
                    }
                }
            }
        }
        Commands::Tag { name } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            if let Some(tag_name) = name {
                let head_id = refs.resolve_head()?.ok_or("HEAD is unborn")?;
                refs.update_ref(&format!("refs/tags/{tag_name}"), &head_id)?;
            } else {
                for (r, _) in refs.list_refs()? {
                    if let Some(t) = r.strip_prefix("refs/tags/") {
                        println!("{t}");
                    }
                }
            }
        }
        Commands::LsFiles => {
            let repo = Repository::discover(".")?;
            let index = Index::read_from(&repo.git_dir().join("index"), repo.hash_algorithm())?;
            for e in &index.entries {
                println!("{}", e.path);
            }
        }
        Commands::LsTree { tree_ish } => {
            let repo = Repository::discover(".")?;
            let id = ObjectId::from_str(&tree_ish)?;
            let raw = repo.objects().read(&id)?;
            let tree = Tree::parse(&raw.data, repo.hash_algorithm())?;
            for e in &tree.entries {
                let kind = if e.mode.is_tree() { "tree" } else { "blob" };
                println!(
                    "{:0>6} {} {}\t{}",
                    e.mode.as_octal_str(),
                    kind,
                    e.id,
                    e.name
                );
            }
        }
        Commands::WriteTree => {
            let repo = Repository::discover(".")?;
            let index = Index::read_from(&repo.git_dir().join("index"), repo.hash_algorithm())?;
            let id = write_tree_from_index(&repo, &index)?;
            println!("{id}");
        }
        Commands::CommitTree {
            tree,
            parent,
            message,
        } => {
            let repo = Repository::discover(".")?;
            let tree_id = ObjectId::from_str(&tree)?;
            let parents = parent
                .map(|p| ObjectId::from_str(&p))
                .transpose()?
                .into_iter()
                .collect();
            let sig = default_signature();
            let commit = Commit {
                tree: tree_id,
                parents,
                author: sig.clone(),
                committer: sig,
                message,
            };
            let id = repo.objects().write(&commit.to_raw_object())?;
            println!("{id}");
        }
        Commands::ShowRef => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            for (name, id) in refs.list_refs()? {
                println!("{id} {name}");
            }
        }
        Commands::UpdateRef { refname, newvalue } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            let id = ObjectId::from_str(&newvalue)?;
            refs.update_ref(&refname, &id)?;
        }
        Commands::RevParse { rev } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            let id = git_oss_revisions::rev_parse(&rev, &refs, &repo.objects())?;
            println!("{id}");
        }
        Commands::RevList { max_count, rev } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            let start = git_oss_revisions::rev_parse(&rev, &refs, &repo.objects())?;
            for id in git_oss_revisions::rev_list(start, &repo.objects(), max_count)? {
                println!("{id}");
            }
        }
        Commands::MergeBase { commit1, commit2 } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            let a = git_oss_revisions::rev_parse(&commit1, &refs, &repo.objects())?;
            let b = git_oss_revisions::rev_parse(&commit2, &refs, &repo.objects())?;
            if let Some(base) = git_oss_revisions::merge_base(a, b, &repo.objects())? {
                println!("{base}");
            } else {
                return Err("no common ancestor found".into());
            }
        }
        Commands::Show { object } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            let id = git_oss_revisions::rev_parse(&object, &refs, &repo.objects())?;
            let raw = repo.objects().read(&id)?;
            match raw.kind {
                ObjectType::Commit => {
                    let c = Commit::parse(&raw.data)?;
                    println!("commit {id}");
                    println!("Author: {} <{}>", c.author.name, c.author.email);
                    println!("\n    {}\n", c.message.trim());
                }
                _ => {
                    io::stdout().write_all(&raw.data)?;
                }
            }
        }
        Commands::VerifyPack { pack_file } => {
            let data = fs::read(&pack_file)?;
            let objects = git_oss_pack::verify_pack(&data, HashAlgorithm::Sha1)?;
            for (id, obj) in objects {
                println!("{id} {} {}", obj.kind.as_str(), obj.data.len());
            }
        }
        Commands::Clone { source, target } => {
            let src_str = source.to_string_lossy();
            let dst = target.unwrap_or_else(|| {
                let name = src_str
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or("repo")
                    .trim_end_matches(".git");
                PathBuf::from(name)
            });
            if src_str.starts_with("http://") || src_str.starts_with("https://") {
                let repo = git_oss_transport::clone_http(&src_str, &dst)?;
                let refs = RefStore::new(repo.git_dir());
                if let Some(head_id) = refs.resolve_head()? {
                    checkout_commit(&repo, &head_id)?;
                }
            } else {
                git_oss_transport::clone_local(&source, &dst)?;
            }
            println!("Cloned into '{}'", dst.display());
        }
        Commands::Fsck => {
            let repo = Repository::discover(".")?;
            let count = git_oss_advanced::fsck_loose_objects(&repo)?;
            println!("Verified {count} loose object(s).");
        }
        Commands::Config { get } => {
            let repo = Repository::discover(".")?;
            let content = fs::read_to_string(repo.git_dir().join("config"))?;
            let cfg = git_oss_config::GitConfig::parse(&content);
            if let Some(val) = cfg.get(&get) {
                println!("{val}");
            } else {
                return Err(format!("config key not found: {get}").into());
            }
        }
        Commands::Switch { branch } | Commands::Checkout { target: branch } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            let target_ref = format!("refs/heads/{branch}");
            let commit_id = refs
                .resolve_ref(&target_ref)?
                .ok_or_else(|| format!("branch not found: {branch}"))?;
            refs.update_symbolic_ref("HEAD", &target_ref)?;
            checkout_commit(&repo, &commit_id)?;
            println!("Switched to branch '{branch}'");
        }
        Commands::Reset { hard, rev } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            let target_id = git_oss_revisions::rev_parse(&rev, &refs, &repo.objects())?;
            match refs.read_head()? {
                RefTarget::Symbolic(target) => refs.update_ref(&target, &target_id)?,
                RefTarget::Direct(_) => refs.update_ref("HEAD", &target_id)?,
            }
            if hard {
                checkout_commit(&repo, &target_id)?;
            }
            println!("HEAD is now at {target_id}");
        }
        Commands::Diff => {
            let repo = Repository::discover(".")?;
            let work_tree = repo.work_tree().ok_or("cannot diff in bare repository")?;
            let index = Index::read_from(&repo.git_dir().join("index"), repo.hash_algorithm())?;
            for entry in &index.entries {
                let wt_path = work_tree.join(&entry.path);
                if wt_path.is_file() {
                    let wt_bytes = fs::read(&wt_path)?;
                    let idx_obj = repo.objects().read(&entry.id)?;
                    if wt_bytes != idx_obj.data
                        && !git_oss_diff::is_binary(&wt_bytes)
                        && !git_oss_diff::is_binary(&idx_obj.data)
                    {
                        let old_s = String::from_utf8_lossy(&idx_obj.data);
                        let new_s = String::from_utf8_lossy(&wt_bytes);
                        print!(
                            "{}",
                            git_oss_diff::unified_diff(
                                &format!("a/{}", entry.path),
                                &format!("b/{}", entry.path),
                                &old_s,
                                &new_s
                            )
                        );
                    }
                }
            }
        }
        Commands::Merge { branch } => {
            let repo = Repository::discover(".")?;
            let refs = RefStore::new(repo.git_dir());
            let ours = refs.resolve_head()?.ok_or("HEAD is unborn")?;
            let theirs = git_oss_revisions::rev_parse(&branch, &refs, &repo.objects())?;
            if ours == theirs {
                println!("Already up to date.");
                return Ok(());
            }
            let base = git_oss_revisions::merge_base(ours, theirs, &repo.objects())?;
            if base == Some(ours) {
                // Fast-forward
                match refs.read_head()? {
                    RefTarget::Symbolic(target) => refs.update_ref(&target, &theirs)?,
                    RefTarget::Direct(_) => refs.update_ref("HEAD", &theirs)?,
                }
                checkout_commit(&repo, &theirs)?;
                println!("Fast-forward to {theirs}");
            } else {
                println!("Merge of {theirs} into {ours} requires 3-way merge (use `git-oss merge-base` / `git-oss diff`).");
            }
        }
        Commands::Repack | Commands::Gc => {
            let repo = Repository::discover(".")?;
            let objects_dir = repo.git_dir().join("objects");
            let mut objs = Vec::new();
            for entry in fs::read_dir(&objects_dir)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.len() == 2
                    && name.chars().all(|c| c.is_ascii_hexdigit())
                    && entry.path().is_dir()
                {
                    for obj_entry in fs::read_dir(entry.path())? {
                        let obj_entry = obj_entry?;
                        let rest = obj_entry.file_name().to_string_lossy().into_owned();
                        if !rest.starts_with(".tmp_") {
                            if let Ok(id) = ObjectId::from_str(&format!("{name}{rest}")) {
                                if let Ok(raw) = repo.objects().read(&id) {
                                    objs.push(raw);
                                }
                            }
                        }
                    }
                }
            }
            let (pack_bytes, entries, pack_checksum) =
                git_oss_pack::build_pack(&objs, repo.hash_algorithm())?;
            let idx_bytes =
                git_oss_pack::build_pack_index(&entries, &pack_checksum, repo.hash_algorithm());
            let pack_dir = objects_dir.join("pack");
            fs::create_dir_all(&pack_dir)?;
            let hex = pack_checksum.to_hex();
            fs::write(pack_dir.join(format!("pack-{hex}.pack")), &pack_bytes)?;
            fs::write(pack_dir.join(format!("pack-{hex}.idx")), &idx_bytes)?;
            println!("Packed {} object(s) into pack-{hex}.pack", objs.len());
        }
        Commands::HashObject {
            kind,
            write,
            stdin,
            file,
        } => {
            let obj_type = ObjectType::parse(&kind)?;
            let data = if stdin {
                let mut buf = Vec::new();
                io::stdin().read_to_end(&mut buf)?;
                buf
            } else if let Some(path) = file {
                fs::read(path)?
            } else {
                return Err("either --stdin or <file> must be provided".into());
            };
            let raw = RawObject::new(obj_type, data);
            if write {
                let repo = Repository::discover(".")?;
                println!("{}", repo.objects().write(&raw)?);
            } else {
                let algo = Repository::discover(".")
                    .map(|r| r.hash_algorithm())
                    .unwrap_or(HashAlgorithm::Sha1);
                println!("{}", raw.id(algo));
            }
        }
        Commands::CatFile {
            show_type,
            show_size,
            pretty,
            object,
        } => {
            let repo = Repository::discover(".")?;
            let id = ObjectId::from_str(&object)?;
            let raw = repo.objects().read(&id)?;
            if show_type {
                println!("{}", raw.kind.as_str());
            } else if show_size {
                println!("{}", raw.data.len());
            } else if pretty {
                io::stdout().write_all(&raw.data)?;
            } else {
                return Err("specify one of -t, -s, or -p".into());
            }
        }
        Commands::Version => {
            println!("git-oss version {}", env!("CARGO_PKG_VERSION"));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    if let Err(err) = run() {
        eprintln!("fatal: {err}");
        ExitCode::from(128)
    } else {
        ExitCode::SUCCESS
    }
}
