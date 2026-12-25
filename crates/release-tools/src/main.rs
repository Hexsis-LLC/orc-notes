//! `release-tools`: the release scripts' checks and renderers
//! (docs/operations/release.md). Each subcommand prints its result on
//! standard output, or its refusal on standard error with exit code 1.

use clap::{Parser, Subcommand};
use release_tools::dependencies::{self, Binary};
use release_tools::{
    WORKSPACE_VERSION, aur, cask, deb, linux_package, manifest, rpm_package, signature, version,
};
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
        /// The https URL of the Windows installer. Only a dry run leaves it
        /// out.
        #[arg(long, requires = "windows_signature_file")]
        windows_url: Option<String>,
        /// The Windows installer's .sig file.
        #[arg(long, requires = "windows_url")]
        windows_signature_file: Option<PathBuf>,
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
    /// Write the .deb of the files the Linux build stages for its tarball,
    /// refusing binaries whose dependencies or glibc it can't prove.
    Deb {
        /// The staged folder, the tarball's `orc-notes-<version>/`.
        #[arg(long)]
        stage: PathBuf,
        /// The control template, packaging/deb/control.in.
        #[arg(long)]
        control: PathBuf,
        /// The soname table, packaging/deb/shlibs.
        #[arg(long)]
        shlibs: PathBuf,
        /// Every entry's time, in seconds since 1970: the commit's.
        #[arg(long)]
        mtime: u64,
        /// The package's release, the `1` in `<version>-1`.
        #[arg(long, default_value_t = 1)]
        release: u32,
        /// Where to write the .deb.
        #[arg(long)]
        out: PathBuf,
    },
    /// Write the .rpm of the files the Linux build stages for its tarball,
    /// refusing binaries whose glibc it can't support.
    Rpm {
        /// The staged folder, the tarball's `orc-notes-<version>/`.
        #[arg(long)]
        stage: PathBuf,
        /// Every file's time, in seconds since 1970: the commit's.
        #[arg(long)]
        mtime: u64,
        /// The package's release.
        #[arg(long, default_value_t = 1)]
        release: u32,
        /// Where to write the .rpm.
        #[arg(long)]
        out: PathBuf,
    },
    /// Print each file a .deb or .rpm installs: its mode, path, and SHA-256.
    PackageFiles {
        /// The .deb or .rpm.
        file: PathBuf,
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

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|error| format!("can't write {}: {error}", path.display()))
}

/// Each regular file the package at `path` installs, one line each:
/// `<mode> <path> <sha256>`, sorted by path.
fn package_files(path: &Path) -> Result<String, String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("can't read {}: {error}", path.display()))?;
    let mut lines: Vec<String> = match path.extension().and_then(|e| e.to_str()) {
        Some("deb") => deb::archive(&bytes, "data.tar.gz")
            .map_err(|error| error.to_string())?
            .into_iter()
            .filter(|file| !file.is_dir)
            .map(|file| {
                format!(
                    "{:o} /{} {}",
                    file.mode,
                    file.path.trim_start_matches("./"),
                    sha256_hex(&file.bytes)
                )
            })
            .collect(),
        Some("rpm") => rpm_package::files(&bytes)
            .map_err(|error| error.to_string())?
            .into_iter()
            .filter(|file| !file.is_dir)
            .map(|file| {
                format!(
                    "{:o} {} {}",
                    file.permissions,
                    file.path,
                    sha256_hex(&file.bytes)
                )
            })
            .collect(),
        _ => {
            return Err(format!(
                "{} isn't a .deb or an .rpm, by its name",
                path.display()
            ));
        }
    };
    lines.sort_by(|a, b| a.split(' ').nth(1).cmp(&b.split(' ').nth(1)));
    Ok(lines.iter().map(|line| format!("{line}\n")).collect())
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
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
            windows_url,
            windows_signature_file,
            notes_file,
            pub_date,
        } => {
            let signature = read_text(&signature_file)?;
            let windows_signature = windows_signature_file
                .map(|file| read_text(&file))
                .transpose()?;
            let notes = read_text(&notes_file)?;
            manifest::render(&manifest::Release {
                version: WORKSPACE_VERSION,
                notes: notes.trim_end(),
                pub_date: &pub_date,
                macos: manifest::Update {
                    url: &url,
                    signature: &signature,
                },
                windows: windows_url
                    .as_deref()
                    .zip(windows_signature.as_deref())
                    .map(|(url, signature)| manifest::Update { url, signature }),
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
        Command::Deb {
            stage,
            control,
            shlibs,
            mtime,
            release,
            out,
        } => {
            let template = read_text(&control)?;
            let shlibs = read_text(&shlibs)?;
            let needs = linux_package::staged_needs(&stage).map_err(|error| error.to_string())?;
            let binaries: Vec<Binary> = needs
                .iter()
                .map(|(name, needs)| Binary { name, needs })
                .collect();
            dependencies::check_glibc_floor(&binaries).map_err(|error| error.to_string())?;
            let depends =
                dependencies::deb_depends(&binaries, &shlibs).map_err(|error| error.to_string())?;
            let bytes = deb::build(
                &stage,
                WORKSPACE_VERSION,
                release,
                &template,
                &depends,
                mtime,
            )
            .map_err(|error| error.to_string())?;
            write_file(&out, &bytes)?;
            Ok(format!("Wrote {}\n", out.display()))
        }
        Command::Rpm {
            stage,
            mtime,
            release,
            out,
        } => {
            let needs = linux_package::staged_needs(&stage).map_err(|error| error.to_string())?;
            let binaries: Vec<Binary> = needs
                .iter()
                .map(|(name, needs)| Binary { name, needs })
                .collect();
            dependencies::check_glibc_floor(&binaries).map_err(|error| error.to_string())?;
            let requires = dependencies::rpm_requires(&binaries);
            let bytes = rpm_package::build(&stage, WORKSPACE_VERSION, release, &requires, mtime)
                .map_err(|error| error.to_string())?;
            write_file(&out, &bytes)?;
            Ok(format!("Wrote {}\n", out.display()))
        }
        Command::PackageFiles { file } => package_files(&file),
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
