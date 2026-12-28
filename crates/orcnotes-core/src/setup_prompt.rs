//! The setup prompt (desktop-app spec FR-046): text a person copies to any
//! agent so it sets Orc Notes up in a repository on this machine, step by
//! step, each with its exact command and what success looks like. The app
//! shows it, and the CLI can print it, so it never drifts between them.
//! Nothing here writes or runs anything.

use crate::Result;
use crate::error::{Error, ErrorCode};
use crate::harness::{self, T3_CODE};
use crate::names::{CLI, PRODUCT, SCHEME, SKILL, VERSION};
use crate::renamed::{advised_span, code_span, flag};
use crate::skill::folders::MANAGED;
use crate::types::validate_name;
use crate::updates::{self, Delivery, LinuxFamily};
use serde_json::json;

/// How to install the CLI where `delivery` brings each release, as
/// `docs/operations/install.md` says (desktop-layout-linux FR-025), on this
/// system's Linux family. On macOS, the Homebrew cask, with what to do while
/// macOS blocks the unsigned app the first time; on Linux, the family's
/// package and commands from [`updates::linux_install_advice`], which the
/// CLI's refusals give too (release-deb-rpm FR-007). Each ends with the build
/// from a checkout, for contributors. On Windows, the installer, with what to
/// do while Windows warns about the unsigned file, that the agent must start
/// again to see the Path it changes, and how to add its folder there when it's
/// missing (windows-release FR-007, ADR 0032).
pub fn install_cli(delivery: Delivery) -> String {
    install_cli_on(delivery, updates::linux_family())
}

/// [`install_cli`] on a Linux system of `family`.
pub fn install_cli_on(delivery: Delivery, family: LinuxFamily) -> String {
    let from_checkout =
        "To build the CLI from a checkout of the repository instead, run `task install` there";
    let advice = updates::linux_install_advice(family);
    let run_it = "so ask the user to run these commands in a terminal themselves, in order, and tell you when they're done";
    match (delivery, family) {
        (Delivery::AppUpdater, _) => format!(
            "With Homebrew, on macOS 13 Ventura or later, run `{}`. It puts the {PRODUCT} app in `/Applications` and the `{CLI}` CLI on your PATH. Releases aren't signed by Apple yet, so macOS blocks the app, and the CLI inside it, until the user allows it once; until then `{CLI}` stops with `Killed: 9` or waits with no output. Ask the user to allow it in either of two ways, as https://github.com/Hexsis-LLC/orc-notes#open-it-the-first-time says: open {PRODUCT} and click Done, then straight away open System Settings > Privacy & Security, click Open Anyway, enter their password, and click Open; or run `xattr -dr com.apple.quarantine \"/Applications/{PRODUCT}.app\"` in Terminal, which also unblocks the CLI. {from_checkout}",
            updates::BREW_INSTALL
        ),
        (Delivery::PackageManager, LinuxFamily::Arch) => format!(
            "On Arch Linux, {advice}. The package puts the {PRODUCT} app and the `{CLI}` CLI on your PATH. `makepkg -si` asks for the user's password to install the package, {run_it}. {from_checkout}"
        ),
        (Delivery::PackageManager, LinuxFamily::Debian) => format!(
            "On Debian or Ubuntu, {advice}. The package puts the {PRODUCT} app and the `{CLI}` CLI on your PATH. `sudo apt install` asks for the user's password to install the package, {run_it}. {from_checkout}"
        ),
        (Delivery::PackageManager, LinuxFamily::Rhel) => format!(
            "On RHEL or a system built on it, such as AlmaLinux or Rocky Linux, EPEL and CRB must be enabled first, as https://github.com/Hexsis-LLC/orc-notes/blob/main/docs/operations/install.md#fedora-and-rhel says; then {advice}. The package puts the {PRODUCT} app and the `{CLI}` CLI on your PATH. `sudo dnf install` asks for the user's password to install the package, {run_it}. {from_checkout}"
        ),
        (Delivery::PackageManager, LinuxFamily::Fedora) => format!(
            "On Fedora, {advice}. The package puts the {PRODUCT} app and the `{CLI}` CLI on your PATH. `sudo dnf install` asks for the user's password to install the package, {run_it}. {from_checkout}"
        ),
        (Delivery::PackageManager, LinuxFamily::Other) => format!(
            "On this Linux system, {advice}. Installing a package needs the user's password, so ask the user to install it themselves and tell you when they're done. {from_checkout}"
        ),
        (Delivery::Installer, _) => format!(
            "On Windows 10 or 11, ask the user to download {} and run it. Releases aren't signed yet, so Windows may say \"Windows protected your PC\": they click More info, then Run anyway. It puts the {PRODUCT} app and the `{CLI}` CLI in `{}`, and adds that folder to Path. A terminal or an agent that was open before keeps the Path it started with, so ask the user, once it's installed, to {}, and give it this prompt again. If the command still isn't found then, the folder is missing from Path: ask the user to {}",
            updates::INSTALLER_URL,
            updates::WINDOWS_FOLDER,
            updates::START_AGAIN,
            updates::add_to_path_advice(updates::WINDOWS_FOLDER)
        ),
    }
}

/// What it means that the CLI isn't found, and the command that lists every
/// copy on PATH, where `delivery` brings each release: on Windows an agent
/// that was open before the install doesn't see it, and there is no `which`.
fn missing_and_listing(delivery: Delivery) -> (String, String) {
    match delivery {
        Delivery::Installer => (
            format!("{PRODUCT} isn't installed, or its folder isn't on the Path you started with"),
            format!("where.exe {CLI}"),
        ),
        Delivery::AppUpdater | Delivery::PackageManager => (
            format!("{PRODUCT} isn't installed"),
            format!("which -a {CLI}"),
        ),
    }
}

/// The session name used when none is given.
pub const DEFAULT_SESSION: &str = "orchestrator";

/// What tailors the prompt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SetupOptions {
    /// The harness the agent runs in: a built-in one ([`harness::BUILT_IN`]),
    /// or the ID of one to register first.
    pub harness: String,
    /// The display name of a harness that isn't built in, which the prompt
    /// registers it under (ADR 0026); ignored for a built-in one.
    pub harness_name: Option<String>,
    /// The repository's path; `None` means the one the agent is working in.
    pub repository: Option<String>,
    /// The session's name; `None` means [`DEFAULT_SESSION`].
    pub session: Option<String>,
    /// Whether to add a step that writes a short rule into the repository's
    /// agent instructions.
    pub repository_rule: bool,
}

/// The setup prompt for `options` on this platform. A harness that isn't
/// built in needs a well-formed ID (`INVALID_NAME`) and a display name
/// (`HARNESS_UNKNOWN` without one, `INVALID_INPUT` for one that isn't a
/// line of 1 to 64 characters, `HARNESS_EXISTS` for a built-in harness's
/// name); an invalid session name is refused with `INVALID_NAME`. Each
/// refusal names the option it refuses in `details: {field}`: `harness`,
/// `harness_name`, or `session`.
pub fn setup_prompt(options: &SetupOptions) -> Result<String> {
    setup_prompt_for(options, updates::DELIVERY)
}

/// The setup prompt for `options` where `delivery` brings each release,
/// which picks how it says to install the CLI, on this system's Linux family.
pub fn setup_prompt_for(options: &SetupOptions, delivery: Delivery) -> Result<String> {
    setup_prompt_on(options, delivery, updates::linux_family())
}

/// [`setup_prompt_for`] on a Linux system of `family`.
pub fn setup_prompt_on(
    options: &SetupOptions,
    delivery: Delivery,
    family: LinuxFamily,
) -> Result<String> {
    let register = register_step(options)?;
    let session = options
        .session
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(DEFAULT_SESSION);
    validate_name(session, "session name").map_err(field("session"))?;
    let repository = options
        .repository
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty());
    let harness = options.harness.as_str();

    let (missing, list_copies) = missing_and_listing(delivery);
    let mut steps: Vec<String> = Vec::new();
    steps.push(format!(
        "## Check the CLI\n\n\
         Run `{CLI} --version`. Success: it prints `{CLI} {VERSION}`, the version of the {PRODUCT} app this prompt came from.\n\n\
         If the command isn't found, {missing}. {}. Then run `{CLI} --version` again.\n\n\
         If it's found but prints another version, list every copy on your PATH with `{list_copies}`, and ask the user before you remove any.",
        install_cli_on(delivery, family)
    ));
    steps.push(format!(
        "## Install and read the skill\n\n\
         {}\n\n\
         {}\n\n\
         Read the whole skill, then run `{CLI} skills ack`. Success: it prints `Acknowledged the {PRODUCT} skill {VERSION}`.\n\n\
         If `{CLI} skills status` lists a copy in another folder, or in the repository, that isn't up to date, delete it with the user's say: it makes every write fail with `SKILL_OTHER_COPY_OUTDATED` or `SKILL_PROJECT_COPY_OUTDATED`.",
        install_skill(harness),
        skill_location(harness)
    ));
    if let Some(register) = register {
        steps.push(register);
    }
    steps.push(format!(
        "## Create the workspace\n\n\
         {}\n\n\
         Run `{CLI} init`. Success: it prints `Created the workspace <name> from the baseline`. If it says the workspace already exists, that's fine: go on.\n\n\
         If the folder isn't a Git repository, run `{CLI} init --workspace <name>` instead, with a short name such as the folder's, and add `--workspace <name>` to every command below.\n\n\
         Run `{CLI} workspace show`. Success: it prints the workspace's name and path.",
        match repository {
            Some(path) => format!(
                "Work in the repository at `{path}`: run every command below from its root.",
            ),
            None => "Use the repository you're working in: run every command below from its root (`git rev-parse --show-toplevel` prints it).".to_owned(),
        }
    ));
    steps.push(format!(
        "## Start your session\n\n\
         Run {}. Success: it prints {} and lists the instructions due. If a session with that name already exists, resume it with {} instead.\n\n\
         Acknowledge each start instruction: do what it says, then run {}. {} lists what's left; success is that it lists none.\n\n\
         Record your commitments as entries, each with its next step and who takes it, which every unfinished entry needs: {}. Your first write opens checkpoint c1: settle each item it lists with the command it gives.\n\n\
         Run {} and follow what it prints. Pass {} on every write from now on.",
        advised_span("orcnotes session start {} --harness {}", &[&session, &harness]),
        code_span(&format!("Started the session {session} in {harness}")),
        advised_span("orcnotes session resume {} --harness {}", &[&session, &harness]),
        advised_span("orcnotes instructions ack <id> --session {}", &[&session]),
        advised_span("orcnotes instructions pending --session {}", &[&session]),
        advised_span(
            "orcnotes entry add <title> --workflow work --status todo --next-step <text> --next-by agent --session {}",
            &[&session],
        ),
        advised_span("orcnotes instructions --session {}", &[&session]),
        code_span(&flag("session", session))
    ));
    if options.repository_rule {
        steps.push(format!(
            "## Add the repository rule\n\n\
             Add this section to the repository's agent instructions: `AGENTS.md`, or `CLAUDE.md` if the repository uses that instead (when `CLAUDE.md` is a link to `AGENTS.md`, edit `AGENTS.md`). {PRODUCT} itself never writes into repositories; you add it because the user asked.\n\n\
             ```markdown\n\
             ## {PRODUCT}\n\n\
             When you orchestrate work here, use the {PRODUCT} skill and keep {PRODUCT} in sync: record every commitment with `{CLI}` before you act on it, keep each entry's next step current, and log each decision. Load the skill at the start of each conversation and after each compaction: `${SKILL}` in Codex, `/{SKILL}` in Claude Code and Grok Build, or the file `{CLI} skills status` names.\n\
             ```\n\n\
             Success: the section is in the file. Commit it as the repository's conventions say."
        ));
    }
    steps.push(format!(
        "## Verify\n\n\
         Run `{CLI} workspace list`. Success: it lists the workspace. Run `{CLI} link workspace` and give the user the `{SCHEME}://` reference it prints: the workspace now shows in the {PRODUCT} app, live, and the reference opens it there."
    ));
    // Each step's heading takes its number in order.
    let steps: Vec<String> = steps
        .iter()
        .enumerate()
        .map(|(index, step)| format!("## {}. {}", index + 1, &step[3..]))
        .collect();

    Ok(format!(
        "# Set up {PRODUCT} in this repository\n\n\
         {PRODUCT} keeps track of everything you, the orchestrating agent, commit to (work, questions you owe the user, and checks), so nothing slips. You write to it only through the `{CLI}` CLI, and the user reads it in the {PRODUCT} app on this machine.\n\n\
         Follow these steps in order. Each gives the command to run and what success looks like; if a command is refused, its message says what to do next.\n\n\
         {}\n",
        steps.join("\n\n")
    ))
}

/// The step that registers a harness that isn't built in, before the agent
/// starts its session in it; none for a built-in one.
fn register_step(options: &SetupOptions) -> Result<Option<String>> {
    let id = options.harness.as_str();
    if harness::is_built_in(id) {
        return Ok(None);
    }
    harness::validate_id(id).map_err(field("harness"))?;
    let Some(name) = options.harness_name.as_deref() else {
        return Err(field("harness_name")(Error::new(
            ErrorCode::HarnessUnknown,
            format!(
                "'{id}' isn't a harness {PRODUCT} builds in; give its display name so the prompt registers it"
            ),
        )));
    };
    harness::validate_name(name).map_err(field("harness_name"))?;
    // `harness add` refuses a name a built-in harness has (ADR 0026), so
    // the prompt does too, before the agent runs it.
    if let Some((built_in, held)) = harness::BUILT_IN
        .iter()
        .find(|(_, held)| held.to_lowercase() == name.to_lowercase())
    {
        return Err(field("harness_name")(Error::new(
            ErrorCode::HarnessExists,
            format!(
                "{held} is the built-in harness {built_in}'s name; choose it above, or give {id} another name"
            ),
        )));
    }
    // Double quotes hold any name: `validate_name` refuses what a shell
    // reads inside them.
    let given = format!(
        "--name{}\"{name}\"",
        if name.starts_with('-') { '=' } else { ' ' }
    );
    Ok(Some(format!(
        "## Register your harness\n\n\
         {PRODUCT} builds in {}. You run in {name}, so register it once on this machine: run {}. Success: it prints `Registered the harness {id} as {name}`, or says it's already registered with that name, which is fine. It syncs to the user's other connected machines.\n\n\
         Run `{CLI} harness list`. Success: it lists `{id}`.",
        built_in_names(),
        advised_span("orcnotes harness add {} {+}", &[&id, &given])
    )))
}

/// The built-in harnesses' names as a sentence lists them.
fn built_in_names() -> String {
    let [rest @ .., last] = harness::BUILT_IN.map(|(_, name)| name);
    format!("{}, and {last}", rest.join(", "))
}

/// Marks a refusal with the option it refuses, `details: {field}`, so the
/// app can mark that field (review round 1 of #205).
fn field(name: &'static str) -> impl FnOnce(Error) -> Error {
    move |error| error.with_details(json!({ "field": name }))
}

/// How the agent checks that its harness has the skill, and installs it where
/// that harness loads it (harness-agent-skills FR-042).
fn install_skill(harness: &str) -> String {
    let status = format!("Run `{CLI} skills status`. Success:");
    if harness == T3_CODE {
        return format!(
            "{status} its line for the harness T3 Code runs you as, Claude Code or Codex, says `up to date`. If it doesn't, run `{CLI} skills install --harness claude-code` or `{CLI} skills install --harness codex`, for that one."
        );
    }
    if MANAGED.contains(&harness) {
        return format!(
            "{status} its line for {} says `up to date`. If it doesn't, run {}.",
            harness::names_of(&[harness]),
            advised_span("orcnotes skills install --harness {}", &[&harness])
        );
    }
    format!(
        "{status} one of its lines says `up to date`. If none does, run `{CLI} skills install --all`."
    )
}

/// Where the agent finds the skill once it's installed, for its harness.
fn skill_location(harness: &str) -> String {
    let when = "now, at the start of every conversation, and after every compaction";
    let read = format!("the installed file at the path `{CLI} skills status` prints");
    match harness {
        "claude-code" => format!(
            "Claude Code loads the installed skill by itself. After a compaction, load it again with `/{SKILL}`, or read {read}."
        ),
        "codex" => format!(
            "Codex tells you only the skill's name and path until it's named, so load it with `${SKILL}`, or read {read}, {when}."
        ),
        "grok-build" => format!("Load it with `/{SKILL}`, or read {read}, {when}."),
        T3_CODE => format!(
            "Read {read}, {when}. If T3 Code runs you as Claude Code, Claude Code also loads it by itself; as Codex, `${SKILL}` loads it."
        ),
        _ => format!("Read {read}, {when}."),
    }
}
