//! Git repository initialization, discovery, and layout management.

use std::fs;
use std::path::{Path, PathBuf};

use git_oss_core::HashAlgorithm;
use git_oss_objects::LooseObjectStore;
use thiserror::Error;

/// Options for initializing a new Git repository.
#[derive(Debug, Clone)]
pub struct InitOptions {
    pub bare: bool,
    pub initial_branch: String,
    pub hash_algorithm: HashAlgorithm,
}

impl Default for InitOptions {
    fn default() -> Self {
        Self {
            bare: false,
            initial_branch: "main".to_owned(),
            hash_algorithm: HashAlgorithm::Sha1,
        }
    }
}

/// Represents an opened Git repository.
#[derive(Debug, Clone)]
pub struct Repository {
    work_tree: Option<PathBuf>,
    git_dir: PathBuf,
    algorithm: HashAlgorithm,
}

impl Repository {
    /// Initializes a new Git repository at `path`.
    pub fn init(path: impl AsRef<Path>, opts: InitOptions) -> Result<Self, RepositoryError> {
        let root = path.as_ref();
        fs::create_dir_all(root)?;

        let (work_tree, git_dir) = if opts.bare {
            (None, root.to_path_buf())
        } else {
            let gd = root.join(".git");
            fs::create_dir_all(&gd)?;
            (Some(root.to_path_buf()), gd)
        };

        fs::create_dir_all(git_dir.join("objects").join("info"))?;
        fs::create_dir_all(git_dir.join("objects").join("pack"))?;
        fs::create_dir_all(git_dir.join("refs").join("heads"))?;
        fs::create_dir_all(git_dir.join("refs").join("tags"))?;

        let head_content = format!("ref: refs/heads/{}\n", opts.initial_branch);
        fs::write(git_dir.join("HEAD"), head_content)?;

        fs::write(
            git_dir.join("description"),
            "Unnamed repository; edit this file 'description' to name the repository.\n",
        )?;

        let format_version = match opts.hash_algorithm {
            HashAlgorithm::Sha1 => 0,
            HashAlgorithm::Sha256 => 1,
        };
        let mut config = format!(
            "[core]\n\trepositoryformatversion = {format_version}\n\tfilemode = false\n\tbare = {}\n",
            opts.bare
        );
        if opts.hash_algorithm == HashAlgorithm::Sha256 {
            config.push_str("[extensions]\n\tobjectformat = sha256\n");
        }
        fs::write(git_dir.join("config"), config)?;

        Ok(Self {
            work_tree,
            git_dir,
            algorithm: opts.hash_algorithm,
        })
    }

    /// Discovers a Git repository starting from `start_dir` and walking up parent directories.
    pub fn discover(start_dir: impl AsRef<Path>) -> Result<Self, RepositoryError> {
        let mut current = start_dir.as_ref().canonicalize()?;
        loop {
            let dot_git = current.join(".git");
            if dot_git.is_dir() && dot_git.join("HEAD").is_file() {
                return Self::open_git_dir(Some(current), dot_git);
            }
            if current.join("HEAD").is_file() && current.join("objects").is_dir() {
                return Self::open_git_dir(None, current);
            }
            if !current.pop() {
                return Err(RepositoryError::NotARepository(
                    start_dir.as_ref().to_path_buf(),
                ));
            }
        }
    }

    fn open_git_dir(work_tree: Option<PathBuf>, git_dir: PathBuf) -> Result<Self, RepositoryError> {
        let config_path = git_dir.join("config");
        let algorithm = if config_path.is_file() {
            let content = fs::read_to_string(&config_path)?;
            if content.contains("objectformat = sha256") {
                HashAlgorithm::Sha256
            } else {
                HashAlgorithm::Sha1
            }
        } else {
            HashAlgorithm::Sha1
        };

        Ok(Self {
            work_tree,
            git_dir,
            algorithm,
        })
    }

    /// Returns the `.git` directory path.
    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    /// Returns the working tree path, if not bare.
    pub fn work_tree(&self) -> Option<&Path> {
        self.work_tree.as_deref()
    }

    /// Returns the repository's hash algorithm.
    pub fn hash_algorithm(&self) -> HashAlgorithm {
        self.algorithm
    }

    /// Returns a `LooseObjectStore` for this repository.
    pub fn objects(&self) -> LooseObjectStore {
        LooseObjectStore::new(self.git_dir.join("objects"), self.algorithm)
    }
}

/// Errors returned by repository operations.
#[derive(Debug, Error)]
pub enum RepositoryError {
    #[error("not a git repository (or any of the parent directories): {0}")]
    NotARepository(PathBuf),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
