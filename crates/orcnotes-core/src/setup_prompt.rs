//! The setup prompt (desktop-app spec FR-046): text a person copies to any
//! agent so it sets Orc Notes up in a repository on this machine, step by
//! step, each with its exact command and what success looks like. The app
//! shows it, and the CLI can print it, so it never drifts between them.
//! Nothing here writes or runs anything.

use crate::Result;
use crate::names::{CLI, PRODUCT, SCHEME, VERSION};
use crate::types::{validate_harness, validate_name};

/// How to install the CLI: the Homebrew cask, as `README.md` and
/// `docs/operations/install.md` say, with what to do while macOS blocks the
/// unsigned app the first time. A build from a checkout comes last, for
/// contributors.
pub const INSTALL_CLI: &str = "With Homebrew, on macOS 13 Ventura or later, run `brew install --cask hexsis-llc/tap/orc-notes`. It puts the Orc Notes app in `/Applications` and the `orcnotes` CLI on your PATH. Releases aren't signed by Apple yet, so macOS blocks the app, and the CLI inside it, until the user allows it once; until then `orcnotes` stops with `Killed: 9` or waits with no output. Ask the user to allow it in either of two ways, as https://github.com/Hexsis-LLC/orc-notes#open-it-the-first-time says: open Orc Notes and click Done, then straight away open System Settings > Privacy & Security, click Open Anyway, enter their password, and click Open; or run `xattr -dr com.apple.quarantine \"/Applications/Orc Notes.app\"` in Terminal, which also unblocks the CLI. To build the CLI from a checkout of the repository instead, run `task install` there";

/// The session name used when none is given.
pub const DEFAULT_SESSION: &str = "orchestrator";

/// What tailors the prompt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SetupOptions {
    /// The harness the agent runs in: `claude-code`, `codex`, or `t3-code`.
    pub harness: String,
    /// The repository's path; `None` means the one the agent is working in.
    pub repository: Option<String>,
    /// The session's name; `None` means [`DEFAULT_SESSION`].
    pub session: Option<String>,
    /// Whether to add a step that writes a short rule into the repository's
    /// agent instructions.
    pub repository_rule: bool,
}

/// The setup prompt for `options`, refusing an unknown harness with
/// `HARNESS_UNKNOWN` and an invalid session name with `INVALID_NAME`.
pub fn setup_prompt(options: &SetupOptions) -> Result<String> {
    validate_harness(&options.harness)?;
    let session = options
        .session
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(DEFAULT_SESSION);
    validate_name(session, "session name")?;
    let repository = options
        .repository
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty());
    let harness = options.harness.as_str();

    let mut steps: Vec<String> = Vec::new();
    steps.push(format!(
        "## 1. Check the CLI\n\n\
         Run `{CLI} --version`. Success: it prints `{CLI} {VERSION}`, the version of the {PRODUCT} app this prompt came from.\n\n\
         If the command isn't found, {PRODUCT} isn't installed. {INSTALL_CLI}. Then run `{CLI} --version` again.\n\n\
         If it's found but prints another version, list every copy on your PATH with `which -a {CLI}`, and ask the user before you remove any."
    ));
    steps.push(format!(
        "## 2. Install and read the skill\n\n\
         Run `{CLI} skills status`. Success: it says the skill is installed and up to date. If it says the skill isn't installed or is out of date, run `{CLI} skills install`.\n\n\
         {}\n\n\
         Read the whole skill, then run `{CLI} skills ack`. Success: it prints `Acknowledged the {PRODUCT} skill {VERSION}`.\n\n\
         If the repository has its own copy at `.claude/skills/orcnotes/SKILL.md`, delete it unless the user keeps it on purpose: an outdated project copy makes every write fail with `SKILL_PROJECT_COPY_OUTDATED`.",
        skill_location(harness)
    ));
    steps.push(format!(
        "## 3. Create the workspace\n\n\
         {}\n\n\
         Run `{CLI} init`. Success: it prints `Created the workspace <name> from the baseline`. If it says the workspace already exists, that's fine: go on.\n\n\
         If the folder isn't a Git repository, run `{CLI} init --workspace <name>` instead, with a short name such as the folder's, and add `--workspace <name>` to every command below.\n\n\
         Run `{CLI} workspace show`. Success: it prints the workspace's name and path.",
        match repository {
            Some(path) => format!("Work in the repository at `{path}`: run every command below from its root."),
            None => "Use the repository you're working in: run every command below from its root (`git rev-parse --show-toplevel` prints it).".to_owned(),
        }
    ));
    steps.push(format!(
        "## 4. Start your session\n\n\
         Run `{CLI} session start {session} --harness {harness}`. Success: it prints `Started the session {session} in {harness}` and lists the instructions due. If a session with that name already exists, resume it with `{CLI} session resume {session}` instead.\n\n\
         Acknowledge each start instruction: do what it says, then run `{CLI} instructions ack <id> --session {session}`. `{CLI} instructions pending --session {session}` lists what's left; success is that it lists none.\n\n\
         Record your commitments as entries, each with its next step and who takes it, which every unfinished entry needs: `{CLI} entry add <title> --workflow work --status todo --next-step <text> --next-by agent --session {session}`. Your first write opens checkpoint c1: settle each item it lists with the command it gives.\n\n\
         Run `{CLI} instructions --session {session}` and follow what it prints. Pass `--session {session}` on every write from now on."
    ));
    if options.repository_rule {
        steps.push(format!(
            "## 5. Add the repository rule\n\n\
             Add this section to the repository's agent instructions: `AGENTS.md`, or `CLAUDE.md` if the repository uses that instead (when `CLAUDE.md` is a link to `AGENTS.md`, edit `AGENTS.md`). {PRODUCT} itself never writes into repositories; you add it because the user asked.\n\n\
             ```markdown\n\
             ## {PRODUCT}\n\n\
             When you orchestrate work here, use the {PRODUCT} skill and keep {PRODUCT} in sync: record every commitment with `{CLI}` before you act on it, keep each entry's next step current, and log each decision.\n\
             ```\n\n\
             Success: the section is in the file. Commit it as the repository's conventions say."
        ));
    }
    steps.push(format!(
        "## {}. Verify\n\n\
         Run `{CLI} workspace list`. Success: it lists the workspace. Run `{CLI} link workspace` and give the user the `{SCHEME}://` reference it prints: the workspace now shows in the {PRODUCT} app, live, and the reference opens it there.",
        steps.len() + 1
    ));

    Ok(format!(
        "# Set up {PRODUCT} in this repository\n\n\
         {PRODUCT} keeps track of everything you, the orchestrating agent, commit to (work, questions you owe the user, and checks), so nothing slips. You write to it only through the `{CLI}` CLI, and the user reads it in the {PRODUCT} app on this machine.\n\n\
         Follow these steps in order. Each gives the command to run and what success looks like; if a command is refused, its message says what to do next.\n\n\
         {}\n",
        steps.join("\n\n")
    ))
}

/// Where the agent finds the skill once it's installed, for its harness.
fn skill_location(harness: &str) -> String {
    match harness {
        "claude-code" => format!(
            "Claude Code loads the installed skill by itself from its skills folder (`{CLI} skills status` prints the path)."
        ),
        "codex" => format!(
            "Codex doesn't load Claude Code's skills: read the installed file at the path `{CLI} skills status` prints, now and at the start of every conversation and after every compaction."
        ),
        _ => format!(
            "Read the installed file at the path `{CLI} skills status` prints, now and at the start of every conversation and after every compaction. If T3 Code runs you as Claude Code, Claude Code also loads it by itself."
        ),
    }
}
