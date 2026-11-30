//! `release-tools`: the release scripts' checks and renderers
//! (docs/operations/release.md). Each subcommand prints its result on
//! standard output, or its refusal on standard error with exit code 1.

use clap::{Parser, Subcommand};
use release_tools::{WORKSPACE_VERSION, aur, cask, manifest, signature, version};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "release-tools", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the workspace version the release builds.
    Version,
    /// Refuse unless the tag is `v` followed by the workspace version.
    CheckTag {
        /// The release tag, such as v0.3.0.
        tag: String,
    },
    /// Print the updater manifest, latest.json.
    Manifest {
        /// The https URL of the universal .app.tar.gz archive.
        #[arg(long)]
        url: String,
        /// The archive's .sig file.
        #[arg(long)]
        signature_file: PathBuf,
        /// A file holding the release notes.
        #[arg(long)]
        notes_file: PathBuf,
        /// The publication time, RFC 3339 in UTC.
        #[arg(long)]
        pub_date: String,
    },
    /// Print the Homebrew cask rendered from its template.
    Cask {
        /// The cask template, packaging/homebrew/orc-notes.rb.in.
        #[arg(long)]
        template: PathBuf,
        /// The archive's SHA-256 digest.
        #[arg(long)]
        sha256: String,
    },
    /// Print the AUR package's PKGBUILD rendered from its template.
    Pkgbuild {
        /// The PKGBUILD template, packaging/aur/PKGBUILD.in.
        #[arg(long)]
        template: PathBuf,
        /// The Linux tarball's SHA-256 digest.
        #[arg(long)]
        sha256: String,
    },
    /// Print the AUR package's .SRCINFO rendered from its template.
    Srcinfo {
        /// The .SRCINFO template, packaging/aur/SRCINFO.in.
        #[arg(long)]
        template: PathBuf,
        /// The Linux tarball's SHA-256 digest.
        #[arg(long)]
        sha256: String,
    },
    /// Refuse unless the .sig file signs the archive with the given public key.
    VerifySignature {
        /// A file holding the public key as the app embeds it (base64).
        #[arg(long)]
        public_key_file: PathBuf,
        /// The archive's .sig file.
        #[arg(long)]
        signature_file: PathBuf,
        /// The signed archive.
        #[arg(long)]
        file: PathBuf,
    },
}

fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("can't read {}: {error}", path.display()))
}

fn run(command: Command) -> Result<String, String> {
    match command {
        Command::Version => Ok(format!("{WORKSPACE_VERSION}\n")),
        Command::CheckTag { tag } => version::check_tag(&tag, WORKSPACE_VERSION)
            .map(|()| format!("{tag} matches the workspace version {WORKSPACE_VERSION}\n"))
            .map_err(|error| error.to_string()),
        Command::Manifest {
            url,
            signature_file,
            notes_file,
            pub_date,
        } => {
            let signature = read_text(&signature_file)?;
            let notes = read_text(&notes_file)?;
            manifest::render(&manifest::Release {
                version: WORKSPACE_VERSION,
                notes: notes.trim_end(),
                pub_date: &pub_date,
                url: &url,
                signature: &signature,
            })
            .map_err(|error| error.to_string())
        }
        Command::Cask { template, sha256 } => {
            let template = read_text(&template)?;
            cask::render(&template, WORKSPACE_VERSION, &sha256).map_err(|error| error.to_string())
        }
        Command::Pkgbuild { template, sha256 } => {
            let template = read_text(&template)?;
            aur::render_pkgbuild(&template, WORKSPACE_VERSION, &sha256)
                .map_err(|error| error.to_string())
        }
        Command::Srcinfo { template, sha256 } => {
            let template = read_text(&template)?;
            aur::render_srcinfo(&template, WORKSPACE_VERSION, &sha256)
                .map_err(|error| error.to_string())
        }
        Command::VerifySignature {
            public_key_file,
            signature_file,
            file,
        } => {
            let public_key = read_text(&public_key_file)?;
            let signature = read_text(&signature_file)?;
            let data = std::fs::read(&file)
                .map_err(|error| format!("can't read {}: {error}", file.display()))?;
            signature::verify(&public_key, &signature, &data)
                .map(|()| format!("{} is signed by the app's update key\n", file.display()))
                .map_err(|error| error.to_string())
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("release-tools: {message}");
            ExitCode::FAILURE
        }
    }
}
