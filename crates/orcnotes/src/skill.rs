//! The Orc Notes skill: embedded in the binary and installed into the folders
//! the managed harnesses load skills from, with a marker naming the CLI
//! version that wrote it and a hash of the skill's content. Here are the
//! checks a write makes of its copies.

use orcnotes_core::harness::{T3_CODE, names_of};
use orcnotes_core::names::legacy;
use orcnotes_core::renamed;
use orcnotes_core::skill::folders::{SkillFolder, Variables};
pub use orcnotes_core::skill::{
    CLI_VERSION, CONTENT_HASH, Copy, Refresh, foreign, notices, outer_link, refresh,
};
use orcnotes_core::skill::{OtherCopy, Place, isolation, newer as newer_than_cli, other_copies};
use orcnotes_core::updates::{self, Delivery};
use orcnotes_core::{Error, ErrorCode, Result, detect};
use std::path::{Path, PathBuf};

/// Whether the agent has acknowledged this CLI's skill, which says what a
/// refusal's advice still has to include.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ack {
    Given,
    Due,
    /// The refused command is `skills ack` itself, so retrying it is the
    /// acknowledgement.
    Running,
}

/// Every copy of the skill a managed harness may load, as a write finds them.
pub struct Copies {
    /// Orc Notes' own places, one per skill folder.
    own: Vec<(Place, Copy)>,
    /// The copies in folders Orc Notes only reads.
    others: Vec<OtherCopy>,
}

impl Copies {
    /// Reads them for a command run in `cwd`.
    pub fn read(cwd: &Path) -> Result<Copies> {
        let (found, missing): (Vec<_>, Vec<_>) = SkillFolder::ALL
            .into_iter()
            .map(Place::here)
            .partition(Result::is_ok);
        let own: Vec<(Place, Copy)> = found
            .into_iter()
            .flatten()
            .map(|place| {
                let copy = Copy::read(&place.path);
                (place, copy)
            })
            .collect();
        if own.is_empty()
            && let Some(Err(error)) = missing.into_iter().next()
        {
            return Err(error);
        }
        let others = other_copies(&Variables::current(), &project_roots(cwd));
        Ok(Copies { own, others })
    }

    /// Orc Notes' current copy in a folder that `serves`.
    fn own_current(&self, serves: impl Fn(SkillFolder) -> bool) -> Option<&Path> {
        self.own
            .iter()
            .find(|(place, copy)| *copy == Copy::Current && serves(place.folder))
            .map(|(place, _)| place.path.as_path())
    }

    /// The current per-project copy that a harness `reads`.
    fn project_current(&self, reads: impl Fn(&OtherCopy) -> bool) -> Option<&Path> {
        self.others
            .iter()
            .find(|other| other.project && other.copy == Copy::Current && reads(other))
            .map(|other| other.path.as_path())
    }

    /// The current copy a session in `harness` loads (harness-agent-skills
    /// FR-022): a managed harness's own or a per-project one it reads, for T3
    /// Code either of Orc Notes' own, since it runs agents as Claude Code or
    /// Codex, and for a registered harness, or none, any.
    fn loaded_by(&self, harness: Option<&str>) -> Option<&Path> {
        match harness {
            Some(id) if SkillFolder::serving(id).is_some() => self
                .own_current(|folder| folder.serves().contains(&id))
                .or_else(|| self.project_current(|other| other.readers.contains(&id))),
            Some(T3_CODE) => self.own_current(|_| true),
            _ => self
                .own_current(|_| true)
                .or_else(|| self.project_current(|_| true)),
        }
    }

    /// What an agent in `harness` still does once the folders are in order:
    /// install the skill where its harness has no current copy, read it, and
    /// acknowledge it, each only when it's due, so one refusal is enough.
    fn steps(&self, harness: Option<&str>, ack: Ack) -> Vec<String> {
        let mut steps = Vec::new();
        let read = match self.loaded_by(harness) {
            Some(path) => path.to_owned(),
            None => {
                let (command, path) = self.install_for(harness);
                steps.push(format!("run `{command}`"));
                path
            }
        };
        if ack != Ack::Given {
            steps.push(format!("read the skill at {}", read.display()));
        }
        if ack == Ack::Due {
            steps.push("run `orcnotes skills ack`".to_owned());
        }
        steps
    }

    /// The command that installs the skill for a session in `harness`, or for
    /// every managed harness when that isn't one, and where it puts a copy.
    fn install_for(&self, harness: Option<&str>) -> (String, PathBuf) {
        let place = harness
            .and_then(|id| Some((id, SkillFolder::serving(id)?)))
            .and_then(|(id, folder)| Some(Place::here(folder).ok()?.for_harness(id)));
        match place {
            Some(place) => (place.install_command(), place.path),
            None => (
                format!("{} skills install --all", orcnotes_core::names::CLI),
                self.own[0].0.path.clone(),
            ),
        }
    }
}

/// Refuses a write, or `skills ack`, while a copy isn't in order (FR-006,
/// harness-agent-skills FR-023, FR-024), after [`refresh`] ran:
/// `SKILL_FOREIGN_COPY` when the file in one of Orc Notes' places isn't its
/// own, `SKILL_MISSING` when no skill folder and no per-project folder holds
/// a copy, `SKILL_REFRESH_FAILED` when a refresh failed,
/// `SKILL_NEWER_THAN_CLI` when a copy is newer than the CLI, and
/// `SKILL_OTHER_COPY_OUTDATED` or `SKILL_PROJECT_COPY_OUTDATED` when a copy
/// in a folder Orc Notes only reads isn't current. `harness` is the
/// session's, when the write has one. It reads only files, never the network.
pub fn check(
    refreshes: &[Refresh],
    copies: &Copies,
    harness: Option<&str>,
    ack: Ack,
) -> Result<()> {
    // First, since installing over someone else's file is refused too.
    let not_ours: Vec<&Place> = copies
        .own
        .iter()
        .filter(|(_, copy)| *copy == Copy::Foreign)
        .map(|(place, _)| place)
        .collect();
    if !not_ours.is_empty() {
        let steps: String = copies
            .steps(harness, ack)
            .iter()
            .map(|step| format!(", {step}"))
            .collect();
        return Err(foreign(&not_ours, &format!("{steps}, then retry")));
    }
    if copies.own.iter().all(|(_, copy)| *copy == Copy::Missing)
        && !copies.others.iter().any(|other| other.project)
    {
        let paths: Vec<String> = copies
            .own
            .iter()
            .map(|(place, _)| place.path.display().to_string())
            .collect();
        return Err(Error::new(
            ErrorCode::SkillMissing,
            format!(
                "the Orc Notes skill isn't installed at {}, and this repository has no copy: {}",
                paths.join(" or "),
                then_retry(copies.steps(harness, ack))
            ),
        ));
    }
    for refresh in refreshes {
        if let Refresh::Failed { path, cause } = refresh {
            return Err(Error::new(
                ErrorCode::SkillRefreshFailed,
                format!(
                    "couldn't refresh the Orc Notes skill at {} to {CLI_VERSION}: {cause}; fix that, then retry",
                    path.display()
                ),
            ));
        }
    }
    let own = copies.own.iter().map(|(place, copy)| (&place.path, copy));
    let others = copies.others.iter().map(|other| (&other.path, &other.copy));
    let newer = own.chain(others).find_map(|(path, copy)| match copy {
        Copy::Newer(version) => Some((path, version)),
        _ => None,
    });
    if let Some((path, version)) = newer {
        return Err(newer_than_cli(path, version));
    }
    for project in [false, true] {
        let outdated: Vec<&OtherCopy> = copies
            .others
            .iter()
            .filter(|other| other.project == project && other.copy != Copy::Current)
            .collect();
        if !outdated.is_empty() {
            return Err(other_outdated(copies, &outdated, project, harness, ack));
        }
    }
    Ok(())
}

/// The refusal over copies in folders Orc Notes only reads that aren't
/// current: `project` ones in the repository, or the others.
fn other_outdated(
    copies: &Copies,
    outdated: &[&OtherCopy],
    project: bool,
    harness: Option<&str>,
    ack: Ack,
) -> Error {
    let named: Vec<String> = outdated
        .iter()
        .map(|other| {
            format!(
                "{}, which {} {}",
                other.path.display(),
                names_of(other.readers),
                if other.readers.len() == 1 {
                    "reads"
                } else {
                    "read"
                }
            )
        })
        .collect();
    let (code, what) = if project {
        (
            ErrorCode::SkillProjectCopyOutdated,
            "the per-project copy of the Orc Notes skill",
        )
    } else {
        (
            ErrorCode::SkillOtherCopyOutdated,
            "the copy of the Orc Notes skill",
        )
    };
    let paths: Vec<&Path> = outdated.iter().map(|other| other.path.as_path()).collect();
    let (links, files) = links_and_files(&paths);
    // Named again when they aren't every copy the refusal names.
    let them = if files.len() < paths.len() {
        let named: Vec<String> = files
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        named.join(" and ")
    } else if files.len() == 1 {
        "it".to_owned()
    } else {
        "each".to_owned()
    };
    let clear = match copies.own_current(|_| true) {
        Some(current) if project => format!(
            "replace {them} with a copy of {}, or remove {them}",
            current.display()
        ),
        _ if project => format!("remove {them}"),
        _ => format!("with the user's say, delete {them}"),
    };
    let mut steps: Vec<String> = (!files.is_empty()).then_some(clear).into_iter().collect();
    if !links.is_empty() {
        let named: Vec<String> = links
            .iter()
            .map(|link| link.display().to_string())
            .collect();
        // The step before already asks for the user's say, but for the
        // repository's own files.
        let say = if project || files.is_empty() {
            "with the user's say, "
        } else {
            ""
        };
        let (the, they) = if links.len() == 1 {
            ("the link", "it leads")
        } else {
            ("the links", "they lead")
        };
        steps.push(format!(
            "{say}remove {the} {}, and not what {they} to",
            named.join(" and ")
        ));
    }
    steps.extend(copies.steps(harness, ack));
    let mut details = serde_json::json!({ "paths": paths });
    if !links.is_empty() {
        details["links"] = serde_json::json!(links);
    }
    Error::new(
        code,
        format!(
            "{what} at {}, isn't this CLI's {CLI_VERSION} (content {CONTENT_HASH}), and Orc Notes never changes a file there: {}",
            named.join(", and at "),
            then_retry(steps)
        ),
    )
    .with_details(details)
}

/// The links to remove so that the copies at `paths` are gone, and the files
/// to change instead: a copy reached through a link is what the link leads to,
/// which may be in a repository. A link to another of the files needs nothing
/// of its own, since changing that file is enough.
fn links_and_files<'a>(paths: &[&'a Path]) -> (Vec<&'a Path>, Vec<&'a Path>) {
    let (linked, files): (Vec<&Path>, Vec<&Path>) =
        paths.iter().partition(|path| outer_link(path).is_some());
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    let changed: Vec<Option<PathBuf>> = files.iter().map(|path| real(path)).collect();
    let links = linked
        .into_iter()
        .filter(|path| !changed.contains(&real(path)))
        .filter_map(outer_link)
        .collect();
    (links, files)
}

/// Refuses a write in a session whose harness loads no current copy with
/// `SKILL_MISSING_FOR_HARNESS` (harness-agent-skills FR-022), once [`check`]
/// passed, and otherwise returns the copy the agent reads. `recorded` is
/// whether the harness is the one the session was last started or resumed in,
/// which the agent may have left since.
pub fn ensure_for_harness(
    copies: &Copies,
    harness: Option<&str>,
    recorded: bool,
    ack: Ack,
) -> Result<PathBuf> {
    if let Some(path) = copies.loaded_by(harness) {
        return Ok(path.to_owned());
    }
    let harness = harness.unwrap_or_default();
    let name = names_of(&[harness]);
    let moved = if recorded {
        "; or, if the session no longer runs there, resume it with --harness naming the harness you run in"
    } else {
        ""
    };
    let (command, path) = copies.install_for(Some(harness));
    Err(Error::new(
        ErrorCode::SkillMissingForHarness,
        format!(
            "the session runs in {name}, which loads no current copy of the Orc Notes skill: {}{moved}",
            then_retry(copies.steps(Some(harness), ack))
        ),
    )
    .with_details(serde_json::json!({ "harness": harness, "path": path, "command": command })))
}

/// `steps` as one sentence that ends with retrying the command.
fn then_retry(steps: Vec<String>) -> String {
    format!("{}, then retry", steps.join(", "))
}

/// The roots of the repository around `cwd`: its worktree's and the main
/// worktree's.
pub fn project_roots(cwd: &Path) -> Vec<PathBuf> {
    let worktree = cwd.canonicalize().ok().and_then(|start| {
        start
            .ancestors()
            .find(|dir| dir.join(".git").exists())
            .map(|root| detect::plain(root.to_path_buf()))
    });
    let main = detect::main_worktree_root(cwd).ok().flatten();
    let mut roots: Vec<PathBuf> = Vec::new();
    for root in worktree.into_iter().chain(main) {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// Where Claude Code's per-project copies of the skill named `skill` may be,
/// in the repository around `cwd`.
fn project_paths_named(cwd: &Path, skill: &str) -> Vec<PathBuf> {
    project_roots(cwd)
        .into_iter()
        .map(|root| {
            root.join(".claude")
                .join("skills")
                .join(skill)
                .join("SKILL.md")
        })
        .collect()
}

/// Refuses to run a build that isn't the installed CLI with
/// `NOT_INSTALLED_CLI`, unless its data folder, its home folder, and every
/// harness's folder are kept away from the person's own ([`isolation`]), so
/// such a build only ever touches temporary ones (harness-agent-skills
/// FR-025).
pub fn ensure_installed_cli() -> Result<()> {
    let on_path = orcnotes_on_path();
    if is_running(on_path.as_deref()) {
        return Ok(());
    }
    let Some(missing) = isolation::missing() else {
        return Ok(());
    };
    // The package's CLI is the installed one, so another `orcnotes` ahead of
    // it on PATH, such as a `task install` copy, is what to remove
    // (release-arch-linux FR-005).
    let running = std::env::current_exe().and_then(std::fs::canonicalize);
    if let (Ok(running), Some(shadowing)) = (&running, &on_path)
        && is_packaged(running)
    {
        // An empty or relative PATH entry names it relative to the current
        // folder; the message and the advice name it in full.
        let shadowing = &std::path::absolute(shadowing).unwrap_or_else(|_| shadowing.clone());
        let commands = removal_of_cli(shadowing);
        let listed: Vec<String> = commands
            .iter()
            .map(|command| format!("`{command}`"))
            .collect();
        return Err(Error::new(
            ErrorCode::NotInstalledCli,
            format!(
                "{} is the {} package's CLI, but the `orcnotes` on PATH is {}, which comes first, so agents would run that one: remove it with {}, then retry",
                running.display(),
                orcnotes_core::names::PRODUCT,
                shadowing.display(),
                listed.join(", then "),
            ),
        )
        .with_details(serde_json::json!({ "shadowing": shadowing, "commands": commands })));
    }
    if updates::DELIVERY == Delivery::Installer {
        let running = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("this orcnotes"));
        let installed = app_beside(&running).is_some();
        return Err(not_installed_on_windows(
            &running,
            installed,
            on_path.as_deref(),
            &missing,
        ));
    }
    let running = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("this orcnotes"));
    let found = match &on_path {
        Some(found) => format!("the `orcnotes` on PATH is {}", found.display()),
        None => "no `orcnotes` is on PATH".to_owned(),
    };
    Err(Error::new(
        ErrorCode::NotInstalledCli,
        format!(
            "{} isn't the installed CLI ({found}): run the installed `orcnotes`, or, where {} isn't installed, {}; to run this build, install it from its checkout with `task install`, or {}",
            running.display(),
            orcnotes_core::names::PRODUCT,
            orcnotes_core::updates::install_advice(orcnotes_core::updates::DELIVERY),
            isolation_advice(
                &missing,
                "a shell",
                isolation::SETUP_SH,
                &shell_quote(&running)
            )
        ),
    ))
}

/// How to run a build against temporary folders, while `missing` keeps this
/// run from being one: `setup` in `shell`, then the build as `binary` names it
/// there, since `cargo run` may not work once `HOME` has moved.
fn isolation_advice(missing: &str, shell: &str, setup: &str, binary: &str) -> String {
    format!(
        "run it against temporary folders, which this run doesn't ({missing}): in {shell} of its own, run `{setup}`, then run the build there by its path, `{binary}`"
    )
}

/// The files the Windows installer puts beside the CLI: the app, and the
/// uninstaller, which a build folder has no copy of.
const INSTALLED_BESIDE: [&str; 2] = ["orcnotes-desktop.exe", "uninstall.exe"];

/// The app the Windows installer put beside the CLI at `exe`, when it did.
pub(crate) fn app_beside(exe: &Path) -> Option<PathBuf> {
    let folder = exe.parent()?;
    INSTALLED_BESIDE
        .iter()
        .all(|name| folder.join(name).is_file())
        .then(|| folder.join(INSTALLED_BESIDE[0]))
}

/// `NOT_INSTALLED_CLI` on Windows, for the CLI at `running` while PATH finds
/// `on_path` (windows-release FR-006). The installer adds its folder to PATH
/// (ADR 0032), so the usual case is the `installed` CLI run by an agent that
/// was open before that. Where the folder is missing, only the user can add
/// it, in Windows' own dialog. `missing` is what keeps another build from
/// being isolated.
fn not_installed_on_windows(
    running: &Path,
    installed: bool,
    on_path: Option<&Path>,
    missing: &str,
) -> Error {
    let product = orcnotes_core::names::PRODUCT;
    let folder = running.parent().unwrap_or(running).display().to_string();
    let (message, details) = match (installed, on_path) {
        (true, None) => (
            format!(
                "{product} is installed in {folder}, but that folder isn't on the PATH this terminal or agent started with, so `orcnotes` isn't found here. The installer adds the folder to the user's PATH, which only a program started afterwards sees: ask the user to {}. If `orcnotes` still isn't found there, the folder is missing from their PATH: ask them to {}; then retry",
                updates::START_AGAIN,
                updates::add_to_path_advice(&folder)
            ),
            Some(serde_json::json!({ "add_to_path": folder })),
        ),
        (true, Some(shadowing)) => (
            format!(
                "{} is the installed CLI, but the `orcnotes` on PATH is {}, which comes first, so agents would run that one: with the user's say, delete that file, then retry",
                running.display(),
                shadowing.display()
            ),
            Some(serde_json::json!({ "shadowing": shadowing })),
        ),
        (false, _) => {
            let found = match on_path {
                Some(found) => format!("the `orcnotes` on PATH is {}", found.display()),
                None => "no `orcnotes` is on PATH".to_owned(),
            };
            (
                format!(
                    "{} isn't the installed CLI ({found}): run the installed `orcnotes`, or, where {product} isn't installed, {}; to run this build, {}",
                    running.display(),
                    updates::install_advice(Delivery::Installer),
                    isolation_advice(
                        missing,
                        "a PowerShell window",
                        isolation::SETUP_POWERSHELL,
                        // PowerShell runs a quoted path only after `&`.
                        &format!("& '{}'", running.display().to_string().replace('\'', "''"))
                    )
                ),
                None,
            )
        }
    };
    let error = Error::new(ErrorCode::NotInstalledCli, message);
    match details {
        Some(details) => error.with_details(details),
        None => error,
    }
}

/// Where the Linux package installs the CLI.
pub const PACKAGED_CLI: &str = "/usr/bin/orcnotes";

/// Whether `exe`, a canonical path, is the package's CLI. A debug build,
/// as the tests run, takes another path from `ORCNOTES_TEST_PACKAGED_CLI`, so
/// a test needs no file in `/usr/bin`; a release build ignores it.
fn is_packaged(exe: &Path) -> bool {
    #[cfg(debug_assertions)]
    if let Some(path) =
        std::env::var_os("ORCNOTES_TEST_PACKAGED_CLI").filter(|path| !path.is_empty())
    {
        return std::fs::canonicalize(path).is_ok_and(|path| path == exe);
    }
    exe == Path::new(PACKAGED_CLI)
}

/// The commands that remove the `orcnotes` at `binary`, in order, as
/// `binary` came: with `cargo uninstall` for a `task install` copy cargo's
/// records list, through asdf for one behind an asdf shim, and with `rm`
/// otherwise, or `sudo rm` where its folder isn't the user's to change.
fn removal_of_cli(binary: &Path) -> Vec<String> {
    let name = orcnotes_core::names::CLI;
    if let Some(roots) = asdf_rust_roots_named(binary, name, is_executable) {
        if !roots.is_empty() {
            let mut steps: Vec<String> = roots
                .iter()
                .map(|root| {
                    format!(
                        "asdf exec cargo uninstall --root {} {name}",
                        shell_quote(root)
                    )
                })
                .collect();
            steps.push("asdf reshim rust".to_owned());
            return steps;
        }
    } else if let Some(root) = cargo_install_root_named(binary, name) {
        return vec![format!(
            "cargo uninstall --root {} {name}",
            shell_quote(&root)
        )];
    }
    if binary.parent().is_some_and(renamed::can_write) {
        vec![format!("rm {}", shell_quote(binary))]
    } else {
        vec![format!("sudo rm {}", shell_quote(binary))]
    }
}

/// Whether the running binary is the installed CLI, `on_path`, compared by
/// canonical path so a symbolic link to it counts. A shim on PATH, such as
/// asdf's, is a script and not the binary, so the installed binary run by its
/// own path doesn't count; run through the shim, asdf puts it first on PATH.
fn is_running(on_path: Option<&Path>) -> bool {
    let running = std::env::current_exe().and_then(std::fs::canonicalize);
    match (running, on_path.map(std::fs::canonicalize)) {
        (Ok(running), Some(Ok(installed))) => running == installed,
        _ => false,
    }
}

/// The first executable `orcnotes` on PATH, as PATH names it, if any.
fn orcnotes_on_path() -> Option<PathBuf> {
    let name = format!("orcnotes{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|folder| folder.join(&name))
        .find(|candidate| is_executable(candidate))
}

/// Whether a path is a file a shell would run, following symbolic links.
fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// One thing left on the machine from before the rename to Orc Notes.
struct Leftover {
    kind: &'static str,
    path: PathBuf,
    remove: String,
}

/// Refuses a write with `LEGACY_INSTALL_FOUND` while an `ornotes` executable
/// is on PATH, or an `ornotes` skill copy that OR Notes wrote (one carrying
/// its marker) is in Claude Code's skill folder or the repository around
/// `cwd`, naming the command that removes each (rename track FR-008). Reads
/// and the `skills` commands never call it.
pub fn ensure_no_leftovers(cwd: &Path) -> Result<()> {
    let leftovers = leftovers(cwd)?;
    if leftovers.is_empty() {
        return Ok(());
    }
    // Each command in its own backticks, in order, as an agent runs them.
    let commands: Vec<String> = leftovers
        .iter()
        .flat_map(|leftover| leftover.remove.split(" && "))
        .map(|command| format!("`{command}`"))
        .collect();
    let items: Vec<serde_json::Value> = leftovers
        .iter()
        .map(|leftover| {
            serde_json::json!({
                "kind": leftover.kind,
                "path": leftover.path,
                "remove": leftover.remove,
            })
        })
        .collect();
    Err(Error::new(
        ErrorCode::LegacyInstallFound,
        format!(
            "{} from before the rename to {} {} still installed, so an agent could still run the old {} CLI or follow its skill: run {}, then retry",
            if leftovers.len() == 1 {
                "an old install"
            } else {
                "old installs"
            },
            orcnotes_core::names::PRODUCT,
            if leftovers.len() == 1 { "is" } else { "are" },
            legacy::CLI,
            commands.join(", "),
        ),
    )
    .with_details(serde_json::json!({ "items": items })))
}

fn leftovers(cwd: &Path) -> Result<Vec<Leftover>> {
    let mut found = Vec::new();
    for binary in old_binaries_on_path() {
        let remove = if let Some(roots) = asdf_rust_roots(&binary) {
            // The shim is asdf's script; the binaries behind it say whether
            // it is the old CLI.
            if roots.is_empty() {
                continue;
            }
            // A shim `asdf reshim rust` recreates from the binary under an
            // asdf Rust: remove each such binary, then the shim.
            let mut steps: Vec<String> = roots
                .iter()
                .map(|root| {
                    format!(
                        "asdf exec cargo uninstall --root {} {}",
                        shell_quote(root),
                        legacy::CLI
                    )
                })
                .collect();
            steps.push("asdf reshim rust".to_owned());
            steps.join(" && ")
        } else if !renamed::built_before_rename(&binary) {
            // Someone else's program that happens to share the name.
            continue;
        } else if let Some(root) = cargo_install_root(&binary) {
            format!(
                "cargo uninstall --root {} {}",
                shell_quote(&root),
                legacy::CLI
            )
        } else if binary.parent().is_some_and(renamed::can_write) {
            format!("rm {}", shell_quote(&binary))
        } else {
            format!("sudo rm {}", shell_quote(&binary))
        };
        found.push(Leftover {
            kind: "binary",
            path: binary,
            remove,
        });
    }
    let global = orcnotes_core::skill::path()?
        .parent()
        .and_then(Path::parent)
        .map(|skills| skills.join(legacy::SKILL));
    if let Some(folder) = global
        && carries_old_marker(&folder.join("SKILL.md"))
    {
        found.push(Leftover {
            kind: "global_skill",
            remove: format!("rm -r {}", shell_quote(&folder)),
            path: folder,
        });
    }
    for file in project_paths_named(cwd, legacy::SKILL) {
        if carries_old_marker(&file)
            && let Some(folder) = file.parent()
        {
            found.push(Leftover {
                kind: "project_skill",
                remove: format!("rm -r {}", shell_quote(folder)),
                path: folder.to_path_buf(),
            });
        }
    }
    Ok(found)
}

/// Every old `ornotes` executable in a PATH folder, once each.
fn old_binaries_on_path() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let Some(path) = std::env::var_os("PATH") else {
        return found;
    };
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(legacy::CLI);
        if is_executable(&candidate) && !found.contains(&candidate) {
            found.push(candidate);
        }
    }
    found
}

/// When `binary` is asdf's shim for the old `ornotes`, the install folders of
/// the asdf Rusts whose `bin` holds one, which may be none for a stale shim.
fn asdf_rust_roots(binary: &Path) -> Option<Vec<PathBuf>> {
    asdf_rust_roots_named(binary, legacy::CLI, |binary| {
        is_executable(binary) && renamed::built_before_rename(binary)
    })
}

/// When `binary` is asdf's shim for `name`, the install folders of the asdf
/// Rusts whose `bin` holds a `name` that `accept` takes, which may be none
/// for a stale shim.
fn asdf_rust_roots_named(
    binary: &Path,
    name: &str,
    accept: impl Fn(&Path) -> bool,
) -> Option<Vec<PathBuf>> {
    let data = std::env::var_os("ASDF_DATA_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|home| !home.is_empty())
                .map(|home| PathBuf::from(home).join(".asdf"))
        })?;
    if binary.parent() != Some(data.join("shims").as_path()) {
        return None;
    }
    let mut roots: Vec<PathBuf> = std::fs::read_dir(data.join("installs").join("rust"))
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter(|root| accept(&root.join("bin").join(name)))
                .collect()
        })
        .unwrap_or_default();
    roots.sort();
    Some(roots)
}

/// `~/.local` when `binary` is the old CLI at `~/.local/bin/ornotes`, which
/// `task install` put there with `cargo install`.
fn cargo_install_root(binary: &Path) -> Option<PathBuf> {
    cargo_install_root_named(binary, legacy::CLI)
}

/// `~/.local` when `binary` is `~/.local/bin/<name>`, put there with `cargo
/// install` (as `task install` does) and listed in cargo's records.
fn cargo_install_root_named(binary: &Path, name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty())?;
    let root = PathBuf::from(home).join(".local");
    let is_link = std::fs::symlink_metadata(binary).is_ok_and(|meta| meta.file_type().is_symlink());
    (binary == root.join("bin").join(name) && !is_link && cargo_lists(&root, name)).then_some(root)
}

/// Whether cargo's records under `root` list the package `name`, so `cargo
/// uninstall` can remove it: `.crates2.json` keys start with the package name.
fn cargo_lists(root: &Path, name: &str) -> bool {
    let prefix = format!("{name} ");
    std::fs::read_to_string(root.join(".crates2.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|records| {
            records["installs"]
                .as_object()
                .map(|installs| installs.keys().any(|key| key.starts_with(&prefix)))
        })
        .unwrap_or(false)
}

fn carries_old_marker(file: &Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|text| text.contains(legacy::SKILL_MARKER_PREFIX))
}

fn shell_quote(path: &Path) -> String {
    orcnotes_core::renamed::shell_quote(&path.display().to_string())
}

// Readable on any platform; `tests/not_installed_windows.rs` runs the CLI
// there. Only the user can follow the advice, in Windows' own dialog, so it's
// pinned, not run (the `actionable-refusals` pattern's limit).
#[cfg(test)]
mod not_installed_on_windows {
    use super::*;

    const FOLDER: &str = "C:/Users/Sam/AppData/Local/Orc Notes";

    fn refusal(installed: bool, on_path: Option<&str>) -> Error {
        super::not_installed_on_windows(
            &Path::new(FOLDER).join("orcnotes.exe"),
            installed,
            on_path.map(Path::new),
            "HOME isn't set",
        )
    }

    mod given_the_installed_cli_whose_folder_is_not_on_path {
        use super::*;

        fn act() -> Error {
            refusal(true, None)
        }

        #[test]
        fn then_the_details_give_the_folder_to_add() {
            assert_eq!(
                act().details,
                Some(serde_json::json!({ "add_to_path": FOLDER }))
            );
        }

        #[test]
        fn then_the_message_says_to_reopen_the_editor_before_it_calls_the_folder_missing() {
            let message = act().message;
            assert!(
                message.contains(
                    "sees: ask the user to close the program the terminal runs in, such as the editor, open it again, and start the agent again from a new terminal. If `orcnotes` still isn't found there, the folder is missing"
                ),
                "{message}"
            );
        }

        #[test]
        fn then_the_message_gives_windows_own_steps_for_that_folder() {
            let message = act().message;
            assert!(
                message.contains(&format!(
                    "open \"Edit environment variables for your account\" from the Start menu, select Path in the upper list, click Edit, click New, enter `{FOLDER}`, and click OK in both windows; then close the program the terminal runs in, such as the editor, open it again, and start the agent again from a new terminal"
                )),
                "{message}"
            );
        }
    }

    mod given_the_installed_cli_and_another_orcnotes_first_on_path {
        use super::*;

        const OTHER: &str = "C:/tools/orcnotes.exe";

        #[test]
        fn then_the_message_names_that_file() {
            let message = refusal(true, Some(OTHER)).message;
            assert!(
                message.contains(&format!("the `orcnotes` on PATH is {OTHER}")),
                "{message}"
            );
        }

        #[test]
        fn then_the_details_name_that_file() {
            assert_eq!(
                refusal(true, Some(OTHER)).details,
                Some(serde_json::json!({ "shadowing": OTHER }))
            );
        }
    }

    mod given_a_cli_the_installer_did_not_put_there {
        use super::*;

        fn act() -> String {
            refusal(false, None).message
        }

        #[test]
        fn then_the_message_says_how_to_install_orc_notes_on_windows() {
            let advice = updates::install_advice(Delivery::Installer);
            assert!(act().contains(&advice), "{}", act());
        }

        #[test]
        fn then_the_message_says_what_keeps_the_build_from_being_isolated() {
            assert!(act().contains("HOME isn't set"), "{}", act());
        }

        #[test]
        fn then_the_message_says_its_commands_are_for_powershell() {
            assert!(act().contains("PowerShell"), "{}", act());
        }

        #[test]
        fn then_the_message_gives_the_commands_that_isolate_a_build() {
            assert!(act().contains(isolation::SETUP_POWERSHELL), "{}", act());
        }
    }
}

#[cfg(test)]
mod app_beside {
    /// Whether the CLI counts as installed in a folder that holds `files`.
    fn act(files: &[&str]) -> bool {
        let folder = tempfile::tempdir().unwrap();
        for name in files {
            std::fs::write(folder.path().join(name), "").unwrap();
        }
        super::app_beside(&folder.path().join("orcnotes.exe")).is_some()
    }

    #[test]
    fn given_the_app_and_its_uninstaller_beside_the_cli_then_it_is_installed() {
        assert!(act(&["orcnotes-desktop.exe", "uninstall.exe"]));
    }

    #[test]
    fn given_a_build_folder_with_the_app_alone_then_it_is_not_installed() {
        assert!(!act(&["orcnotes-desktop.exe"]));
    }
}

#[cfg(test)]
mod tests {
    use crate::cli::Cli;
    use clap::CommandFactory;
    use orcnotes_core::baseline;
    use orcnotes_core::skill::SKILL;

    // The skill describes the baseline (spec FR-033), so a baseline change
    // must change the skill too.
    mod given_the_embedded_skill {
        use super::*;

        #[test]
        fn then_it_names_every_baseline_workflow() {
            let missing: Vec<&str> = baseline::WORKFLOWS
                .iter()
                .map(|workflow| workflow.name)
                .filter(|name| !SKILL.contains(&format!("`{name}`")))
                .collect();
            assert!(missing.is_empty(), "missing workflows: {missing:?}");
        }

        #[test]
        fn then_it_names_every_baseline_status() {
            let missing: Vec<String> = baseline::WORKFLOWS
                .iter()
                .flat_map(|workflow| workflow.statuses.iter().map(|status| status.name))
                .filter(|name| !SKILL.contains(&format!("`{name}`")))
                .map(str::to_owned)
                .collect();
            assert!(missing.is_empty(), "missing statuses: {missing:?}");
        }

        #[test]
        fn then_it_names_every_top_level_command() {
            let missing: Vec<String> = Cli::command()
                .get_subcommands()
                .map(|command| command.get_name().to_owned())
                .filter(|name| !SKILL.contains(&format!("orcnotes {name}")))
                .collect();
            assert!(missing.is_empty(), "missing commands: {missing:?}");
        }

        #[test]
        fn then_its_start_steps_run_init_before_session_list() {
            let steps = section(SKILL, "## Start of every agent conversation");
            let init = steps
                .find("orcnotes init")
                .expect("the steps name `orcnotes init`");
            let list = steps
                .find("orcnotes session list")
                .expect("the steps name `orcnotes session list`");
            assert!(
                init < list,
                "`orcnotes init` comes after `orcnotes session list`"
            );
        }

        #[test]
        fn then_its_install_steps_name_task_install_into_local_bin() {
            let steps = section(SKILL, "## The skill itself");
            assert!(steps.contains("`task install`") && steps.contains("`~/.local/bin`"));
        }
    }

    mod given_a_marker_with_a_content_hash {
        use orcnotes_core::skill::{Marker, marker};

        #[test]
        fn when_it_is_read_then_it_gives_the_version_and_the_hash() {
            let text = "body\n<!-- orcnotes-skill-version: 1.2.3 content: abc123 -->\n";

            assert_eq!(
                marker(text),
                Some(Marker {
                    version: "1.2.3",
                    content: Some("abc123"),
                })
            );
        }
    }

    mod given_a_marker_without_a_content_hash {
        use orcnotes_core::skill::{CLI_VERSION, marker};

        fn text() -> String {
            format!("body\n<!-- orcnotes-skill-version: {CLI_VERSION} -->\n")
        }

        #[test]
        fn when_it_is_read_then_it_gives_no_hash() {
            assert_eq!(marker(&text()).and_then(|found| found.content), None);
        }

        #[test]
        fn when_it_is_checked_then_it_is_not_current_even_at_the_cli_version() {
            assert!(!marker(&text()).unwrap().is_current());
        }
    }

    /// The text of a `## ` section of the skill, up to the next one.
    fn section<'a>(skill: &'a str, heading: &str) -> &'a str {
        let start = skill.find(heading).expect("the skill has the section");
        let rest = &skill[start + heading.len()..];
        &rest[..rest.find("\n## ").unwrap_or(rest.len())]
    }
}
