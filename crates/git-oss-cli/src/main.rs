use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;

use clap::{Parser, Subcommand};
use git_oss_core::{HashAlgorithm, ObjectId};
use git_oss_objects::{ObjectType, RawObject};
use git_oss_repository::{InitOptions, Repository};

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
        /// Directory to initialize (defaults to current directory)
        path: Option<PathBuf>,
        /// Create a bare repository
        #[arg(long)]
        bare: bool,
        /// Initial branch name
        #[arg(short = 'b', long = "initial-branch", default_value = "main")]
        initial_branch: String,
        /// Object format (sha1 or sha256)
        #[arg(long = "object-format", default_value = "sha1")]
        object_format: String,
    },
    /// Compute object ID and optionally create a blob from a file
    HashObject {
        /// Object type (blob, tree, commit, tag)
        #[arg(short = 't', default_value = "blob")]
        kind: String,
        /// Actually write the object into the object database
        #[arg(short = 'w')]
        write: bool,
        /// Read object from stdin
        #[arg(long)]
        stdin: bool,
        /// File to hash
        file: Option<PathBuf>,
    },
    /// Provide content or type/size information for repository objects
    CatFile {
        /// Show object type
        #[arg(short = 't')]
        show_type: bool,
        /// Show object size
        #[arg(short = 's')]
        show_size: bool,
        /// Pretty-print object content
        #[arg(short = 'p')]
        pretty: bool,
        /// Object ID
        object: String,
    },
    /// Display version information
    Version,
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
                let id = repo.objects().write(&raw)?;
                println!("{id}");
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
