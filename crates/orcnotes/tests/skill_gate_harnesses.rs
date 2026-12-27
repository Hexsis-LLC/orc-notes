//! The skill gate for each harness: what a session's harness needs, the
//! copies Orc Notes only reads, and what an agent meets after an upgrade
//! (harness-agent-skills FR-020 to FR-024, AC-006 to AC-008).

mod support;

use orcnotes_core::skill::folders::{PROJECT_FOLDERS, Variables, joined, other_folders};
use serde_json::Value;
use std::path::{Path, PathBuf};
use support::{Env, Run};

// Orc Notes 0.10.0 installed the skill for Claude Code alone. The first
// command of the new CLI refreshes that copy.
mod given_claude_codes_copy_from_an_older_release_alone {
    use super::*;

    /// A session per harness, and the older release's copy, acknowledged
    /// under that release only.
    fn setup() -> Env {
        let env = with_sessions();
        env.ok(&["skills", "remove", "--harness", "claude-code"]);
        remove_shared(&env);
        place(&claude(&env), &copy_at("0.10.0"));
        env.sql("DELETE FROM skill_acks");
        env
    }

    /// The codes of the refusals an agent meets before its first write in
    /// the session named after `harness` goes through, doing all each says.
    fn refusals(harness: &str) -> Vec<String> {
        settled(&setup(), &log_in(harness))
    }

    #[test]
    fn when_a_claude_code_agent_writes_then_only_the_acknowledgement_is_asked() {
        assert_eq!(refusals("claude-code"), ["SKILL_ACK_REQUIRED"]);
    }

    #[test]
    fn when_a_t3_code_agent_writes_then_only_the_acknowledgement_is_asked() {
        assert_eq!(refusals("t3-code"), ["SKILL_ACK_REQUIRED"]);
    }

    #[test]
    fn when_a_registered_harnesss_agent_writes_then_only_the_acknowledgement_is_asked() {
        assert_eq!(refusals("pi"), ["SKILL_ACK_REQUIRED"]);
    }

    #[test]
    fn when_a_codex_agent_writes_then_one_refusal_gives_all_it_has_to_do() {
        assert_eq!(refusals("codex"), ["SKILL_MISSING_FOR_HARNESS"]);
    }

    #[test]
    fn when_an_antigravity_agent_writes_then_one_refusal_gives_all_it_has_to_do() {
        assert_eq!(refusals("antigravity"), ["SKILL_MISSING_FOR_HARNESS"]);
    }

    #[test]
    fn when_a_grok_build_agent_writes_then_one_refusal_gives_all_it_has_to_do() {
        assert_eq!(refusals("grok-build"), ["SKILL_MISSING_FOR_HARNESS"]);
    }

    #[test]
    fn when_a_codex_agent_starts_a_session_then_one_refusal_gives_all_it_has_to_do() {
        let start = ["session", "start", "new", "--harness", "codex"].map(str::to_owned);
        assert_eq!(settled(&setup(), &start), ["SKILL_MISSING_FOR_HARNESS"]);
    }

    #[test]
    fn when_a_codex_agent_writes_then_the_exact_install_command_is_given() {
        let refused = write(&setup(), "codex");
        assert_eq!(
            refused.json()["error"]["details"]["command"],
            "orcnotes skills install --harness codex"
        );
    }
}

mod given_claude_codes_current_copy_alone {
    use super::*;

    fn setup() -> Env {
        let env = with_sessions();
        remove_shared(&env);
        env
    }

    #[test]
    fn when_the_other_harnesses_write_then_only_those_of_the_shared_folder_are_refused() {
        let env = setup();
        let refused: Vec<&str> = HARNESSES
            .into_iter()
            .filter(|harness| code(&write(&env, harness)) == "SKILL_MISSING_FOR_HARNESS")
            .collect();
        assert_eq!(refused, ["codex", "antigravity", "grok-build"]);
    }

    // The skill is acknowledged already, and the shared copy will be the same.
    #[test]
    fn when_a_codex_agent_writes_then_the_advice_asks_for_no_acknowledgement() {
        let message = message(&write(&setup(), "codex"));
        assert!(!message.contains("skills ack"), "{message}");
    }

    #[test]
    fn when_the_codex_session_is_resumed_in_claude_code_then_its_writes_go_through() {
        let env = setup();
        env.ok(&["session", "resume", "codex", "--harness", "claude-code"]);
        env.ack_pending("codex");
        let run = write(&env, "codex");
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_the_codex_session_is_resumed_without_a_harness_then_it_is_refused() {
        let run = setup().run(&["--json", "session", "resume", "codex"]);
        assert_eq!(code(&run), "SKILL_MISSING_FOR_HARNESS");
    }

    #[test]
    fn when_the_repository_holds_a_current_copy_codex_reads_then_its_write_goes_through() {
        let env = setup();
        copy(&claude(&env), &in_project(&env, ".agents/skills"));
        let run = write(&env, "codex");
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_the_skill_is_acknowledged_then_the_shared_folder_isnt_asked_for() {
        let env = setup();
        env.sql("DELETE FROM skill_acks");
        let run = env.run(&["skills", "ack"]);
        assert_eq!(run.code, 0, "{}", run.stderr);
    }
}

mod given_the_shared_copy_alone {
    use super::*;

    fn setup() -> Env {
        let env = with_sessions();
        env.ok(&["skills", "remove", "--harness", "claude-code"]);
        env
    }

    #[test]
    fn when_a_codex_agent_writes_then_it_goes_through() {
        let run = write(&setup(), "codex");
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_a_t3_code_agent_writes_then_it_goes_through() {
        let run = write(&setup(), "t3-code");
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_a_registered_harnesss_agent_writes_then_it_goes_through() {
        let run = write(&setup(), "pi");
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_a_claude_code_agent_writes_then_one_refusal_gives_all_it_has_to_do() {
        assert_eq!(
            settled(&setup(), &log_in("claude-code")),
            ["SKILL_MISSING_FOR_HARNESS"]
        );
    }
}

mod given_no_copy {
    use super::*;

    fn setup() -> Env {
        let env = with_sessions();
        env.ok(&["skills", "remove", "--all"]);
        env.sql("DELETE FROM skill_acks");
        env
    }

    #[test]
    fn when_a_codex_agent_writes_then_the_advice_installs_for_codex_alone() {
        let env = setup();
        let refusals = settled(&env, &log_in("codex"));
        assert_eq!(
            (refusals, claude(&env).exists()),
            (vec!["SKILL_MISSING".to_owned()], false)
        );
    }

    #[test]
    fn when_a_t3_code_agent_writes_then_one_refusal_gives_all_it_has_to_do() {
        assert_eq!(settled(&setup(), &log_in("t3-code")), ["SKILL_MISSING"]);
    }

    #[test]
    fn when_the_skill_is_acknowledged_then_the_advice_installs_it_and_retries() {
        let env = setup();
        let ack = ["skills", "ack"].map(str::to_owned);
        assert_eq!(settled(&env, &ack), ["SKILL_MISSING"]);
    }
}

mod given_an_older_copy_in_each_skill_folder {
    use super::*;

    fn setup() -> Env {
        let env = with_sessions();
        place(&claude(&env), &copy_at("0.0.1"));
        place(&shared(&env), &copy_at("0.0.1"));
        env.sql("DELETE FROM skill_acks");
        env
    }

    #[test]
    fn when_a_read_runs_then_a_notice_names_each_copy_it_refreshed() {
        let env = setup();
        let envelope = env.json(&["entry", "list"]);
        let notices = envelope["notices"].as_array().unwrap();
        let named: Vec<bool> = [claude(&env), shared(&env)]
            .iter()
            .zip(notices)
            .map(|(path, notice)| {
                let refreshed = format!("Refreshed the Orc Notes skill at {} ", path.display());
                notice.as_str().unwrap().starts_with(&refreshed)
            })
            .collect();
        assert_eq!((notices.len(), named), (2, vec![true, true]), "{envelope}");
    }

    #[test]
    fn when_a_read_runs_then_both_hold_the_same_bytes() {
        let env = setup();
        env.ok(&["entry", "list"]);
        assert_eq!(read(&claude(&env)), read(&shared(&env)));
    }

    #[test]
    fn when_agents_of_both_folders_write_then_one_acknowledgement_is_enough() {
        let env = setup();
        let refusals = [log_in("claude-code"), log_in("codex")].map(|args| settled(&env, &args));
        assert_eq!(refusals, [vec!["SKILL_ACK_REQUIRED".to_owned()], vec![]]);
    }
}

// A copy in a folder Orc Notes only reads, which would mislead its readers.
mod given_a_stale_copy_in_a_folder_orc_notes_only_reads {
    use super::*;

    /// Each folder's copy in turn, with the code that refuses a write over
    /// it and the harnesses that read it.
    fn cases(env: &Env) -> Vec<(PathBuf, &'static str, &'static [&'static str])> {
        let variables = Variables {
            home: Some(env.home().into_os_string()),
            claude_config_dir: Some(env.claude.clone().into_os_string()),
            ..Variables::default()
        };
        let others = other_folders(&variables)
            .into_iter()
            .map(|folder| (skill_in(&folder.path), OTHER, folder.readers));
        let projects = PROJECT_FOLDERS
            .into_iter()
            .map(|(folder, readers)| (in_project(env, folder), PROJECT, readers));
        others.chain(projects).collect()
    }

    #[test]
    fn when_a_write_runs_then_each_is_refused_with_its_path_and_readers() {
        let env = with_sessions();
        let missed: Vec<String> = cases(&env)
            .into_iter()
            .filter_map(|(path, expected, readers)| {
                place(&path, &copy_at("0.0.1"));
                let run = write(&env, "claude-code");
                std::fs::remove_file(&path).unwrap();
                let read = if readers.len() == 1 { "reads" } else { "read" };
                let named = format!(
                    "{}, which {} {read}",
                    path.display(),
                    orcnotes_core::harness::names_of(readers)
                );
                let right = code(&run) == expected && message(&run).contains(&named);
                (!right).then(|| format!("{named}: {}", run.stdout))
            })
            .collect();
        assert_eq!(missed, Vec::<String>::new());
    }

    #[test]
    fn when_each_refusals_advice_is_followed_then_the_write_goes_through() {
        let env = with_sessions();
        let refusals: Vec<Vec<String>> = cases(&env)
            .into_iter()
            .map(|(path, ..)| {
                place(&path, &copy_at("0.0.1"));
                settled(&env, &log_in("claude-code"))
            })
            .collect();
        assert!(
            refusals.iter().all(|codes| codes.len() == 1),
            "{refusals:?}"
        );
    }

    #[test]
    fn when_a_codex_agent_with_no_copy_of_its_own_writes_then_one_refusal_covers_both() {
        let env = with_sessions();
        remove_shared(&env);
        place(&codexs(&env), &copy_at("0.0.1"));
        assert_eq!(settled(&env, &log_in("codex")), [OTHER]);
    }

    #[test]
    fn when_the_repository_holds_one_too_then_the_home_folders_is_refused_first() {
        let env = with_sessions();
        place(&codexs(&env), &copy_at("0.0.1"));
        place(&in_project(&env, ".agents/skills"), &copy_at("0.0.1"));
        assert_eq!(settled(&env, &log_in("codex")), [OTHER, PROJECT]);
    }

    #[test]
    fn when_the_skill_is_acknowledged_then_it_is_refused_with_skill_other_copy_outdated() {
        let env = with_sessions();
        place(&codexs(&env), &copy_at("0.0.1"));
        env.sql("DELETE FROM skill_acks");
        let ack = ["skills", "ack"].map(str::to_owned);
        assert_eq!(settled(&env, &ack), [OTHER]);
    }

    const OTHER: &str = "SKILL_OTHER_COPY_OUTDATED";
    const PROJECT: &str = "SKILL_PROJECT_COPY_OUTDATED";
}

// Someone else's skill in both folders, as a global `npx skills add` leaves
// it: a file in the shared folder, and a link to it in Claude Code's.
mod given_a_foreign_file_in_the_shared_folder_and_a_link_to_it_in_claude_codes {
    use super::*;

    fn setup() -> Env {
        let env = with_sessions();
        env.ok(&["skills", "remove", "--all"]);
        env.sql("DELETE FROM skill_acks");
        place(&shared(&env), FOREIGN);
        link_to(&shared(&env), &claude(&env));
        env
    }

    #[test]
    fn when_a_claude_code_agent_writes_then_one_refusal_gives_all_it_has_to_do() {
        assert_eq!(settled(&setup(), &log_in("claude-code")), [CODE]);
    }

    #[test]
    fn when_a_codex_agent_writes_then_one_refusal_gives_all_it_has_to_do() {
        assert_eq!(settled(&setup(), &log_in("codex")), [CODE]);
    }

    const CODE: &str = "SKILL_FOREIGN_COPY";
}

// A link in a folder Orc Notes only reads, such as one into a dotfiles
// checkout: deleting the file through it would delete the checkout's.
mod given_a_link_to_a_file_elsewhere_in_codexs_own_folder {
    use super::*;

    fn setup() -> (Env, PathBuf) {
        let env = with_sessions();
        let kept = env.root.path().join("dotfiles").join("SKILL.md");
        place(&kept, FOREIGN);
        link_to(&kept, &codexs(&env));
        (env, kept)
    }

    #[test]
    fn when_a_write_runs_then_the_refusal_says_to_remove_the_link() {
        let (env, _) = setup();
        let run = write(&env, "codex");
        let link = codexs(&env).parent().unwrap().display().to_string();
        assert!(
            message(&run).contains(&format!("remove the link {link}, and not what it leads to")),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_another_folder_holds_a_stale_file_then_the_refusal_names_the_one_to_delete() {
        let (env, _) = setup();
        let cursors = skill_in(&env.home().join(".cursor").join("skills"));
        place(&cursors, FOREIGN);
        let run = write(&env, "codex");
        assert!(
            message(&run).contains(&format!("delete {}, remove the link", cursors.display())),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_the_refusals_advice_is_followed_then_the_file_elsewhere_is_kept() {
        let (env, kept) = setup();
        settled(&env, &log_in("codex"));
        assert_eq!(read(&kept), FOREIGN);
    }
}

// A repository can keep its skills in one folder and link the others to it.
// Removing the link would take every other skill from Claude Code, and
// putting the one file right is enough.
mod given_a_project_folder_linked_to_another_that_holds_a_stale_copy {
    use super::*;

    fn setup() -> Env {
        let env = with_sessions();
        place(&in_project(&env, ".agents/skills"), &copy_at("0.0.1"));
        let linked = in_project(&env, ".claude/skills");
        let skills = linked.ancestors().nth(2).unwrap();
        std::fs::create_dir_all(skills.parent().unwrap()).unwrap();
        let kept = in_project(&env, ".agents/skills");
        support::link_folder(kept.ancestors().nth(2).unwrap(), skills);
        env
    }

    #[test]
    fn when_a_write_runs_then_the_refusal_names_no_link_to_remove() {
        let run = write(&setup(), "claude-code");
        assert_eq!(
            (
                code(&run).as_str(),
                message(&run).contains("remove the link")
            ),
            ("SKILL_PROJECT_COPY_OUTDATED", false),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_the_linked_file_is_replaced_as_the_refusal_says_then_the_write_goes_through() {
        let env = setup();
        copy(&claude(&env), &in_project(&env, ".agents/skills"));
        assert_eq!(write(&env, "claude-code").code, 0);
    }
}

const FOREIGN: &str = "---\nname: orcnotes\n---\nSomeone else's.\n";

/// A session per harness is named after it; `pi` is a registered one.
const HARNESSES: [&str; 6] = [
    "claude-code",
    "codex",
    "antigravity",
    "grok-build",
    "t3-code",
    "pi",
];

/// An initialised repository with both copies current and acknowledged, and
/// an open session per harness that can write.
fn with_sessions() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&["harness", "add", "pi", "--name", "Pi"]);
    for harness in HARNESSES {
        env.ok(&["session", "start", harness, "--harness", harness]);
        env.ack_pending(harness);
    }
    env
}

/// The arguments of a log line in the session `session`.
fn log_in(session: &str) -> [String; 5] {
    ["--session", session, "log", "add", "A line."].map(str::to_owned)
}

fn write(env: &Env, session: &str) -> Run {
    env.run(&["--json", "--session", session, "log", "add", "A line."])
}

/// Runs `args` as an agent does: after each refusal it deletes the files the
/// refusal names, or removes the links it names instead, runs every command it
/// gives, and tries again. Returns the refusals' codes.
fn settled(env: &Env, args: &[String]) -> Vec<String> {
    let mut words = vec!["--json"];
    words.extend(args.iter().map(String::as_str));
    let mut codes = Vec::new();
    loop {
        let run = env.run(&words);
        if run.code == 0 {
            return codes;
        }
        assert!(codes.len() < 4, "{codes:?}: {}", run.stdout);
        codes.push(code(&run));
        let error = run.json()["error"].clone();
        clear(&error);
        let message = message(&run);
        for command in message.split('`').skip(1).step_by(2) {
            let given = support::shell_words(command);
            let given: Vec<&str> = given[1..].iter().map(String::as_str).collect();
            env.ok(&given);
        }
    }
}

/// Clears what a refusal over files Orc Notes won't change names: the links,
/// and each file no link leads to.
fn clear(error: &Value) {
    let details = &error["details"];
    let texts = |list: &Value| -> Vec<PathBuf> {
        let items = list.as_array().into_iter().flatten();
        items.map(|item| item.as_str().unwrap().into()).collect()
    };
    let mut links = texts(&details["links"]);
    let mut paths = texts(&details["paths"]);
    if error["code"] == "SKILL_FOREIGN_COPY" {
        let others = details["others"].as_array().into_iter().flatten();
        for file in std::iter::once(details).chain(others) {
            links.extend(file["link"].as_str().map(PathBuf::from));
            paths.extend(file["path"].as_str().map(PathBuf::from));
        }
    }
    paths.retain(|path| !links.iter().any(|link| path.starts_with(link)));
    for link in links {
        support::remove_link(&link);
    }
    for path in paths {
        std::fs::remove_file(path).unwrap();
    }
}

/// Makes the skill's folder that holds `copy` a link to the one that holds
/// `file`.
fn link_to(file: &Path, copy: &Path) {
    let link = copy.parent().unwrap();
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    support::link_folder(file.parent().unwrap(), link);
}

fn remove_shared(env: &Env) {
    std::fs::remove_file(shared(env)).unwrap();
}

fn claude(env: &Env) -> PathBuf {
    skill_in(&env.claude.join("skills"))
}

fn shared(env: &Env) -> PathBuf {
    skill_in(&env.home().join(".agents").join("skills"))
}

/// Codex's own folder, which Orc Notes only reads.
fn codexs(env: &Env) -> PathBuf {
    skill_in(&env.home().join(".codex").join("skills"))
}

/// The repository's copy in `folder`.
fn in_project(env: &Env, folder: &str) -> PathBuf {
    let root = orcnotes_core::detect::canonical(&env.repo).unwrap();
    skill_in(&joined(&root, folder))
}

fn skill_in(folder: &Path) -> PathBuf {
    folder.join("orcnotes").join("SKILL.md")
}

/// Orc Notes' copy as version `version` would have written it.
fn copy_at(version: &str) -> String {
    format!("---\nname: orcnotes\n---\nA body.\n<!-- orcnotes-skill-version: {version} -->\n")
}

fn place(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn copy(from: &Path, to: &Path) {
    place(to, &read(from));
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn code(run: &Run) -> String {
    run.json()["error"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn message(run: &Run) -> String {
    run.json()["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}
