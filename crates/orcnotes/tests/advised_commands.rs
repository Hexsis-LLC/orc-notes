//! Every command Orc Notes prints or returns runs as printed, whatever the
//! names in it hold (agent-paper-cuts FR-020, FR-023, AC-020). It walks the
//! refusals, notices, checkpoint items, and JSON of a session named
//! `-Release 0.9`, whose workflow, statuses, and machines have names a shell
//! would read as something else, and runs each command they give through a
//! shell. `advice_is_built` holds the rest: that nothing builds one by hand.
#![cfg(unix)]

mod support;

use orcnotes_core::renamed::shell_word;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use support::advice::{
    Seen, commands_in, filled, mentions, parse_error, placeholder, shell_arguments, without_place,
};
use support::linked::{ORIGIN, checkout, connect, linked, working};
use support::machines::held_in;
use support::sync_service::SyncService;
use support::{Env, recorded_operations, strs};

const SESSION: &str = "-Release 0.9";
const OTHER: &str = "-it's \"$(: > ran)\" `: > ran`";
const DELETED: &str = "-gone; : > ran";
const WORKFLOW: &str = "-Q & A's $(: > ran)";
const TODO: &str = "-to do `: > ran`";
const DOING: &str = "-doing $HOME";
const REVIEW: &str = "-in review; : > ran";
const DONE: &str = "-done | : > ran";
/// No friction key can need quoting: it holds only lowercase letters,
/// digits, `-`, `.`, `:`, and `/`, and starts with a letter or digit.
const KEY: &str = "build/quote-in.log:text";
const MACHINE: &str = "-Ana's $(: > ran) Mac";
const BUILD_BOX: &str = "-box; : > ran";
const UNKNOWN: &str = "-no such $(: > ran)";

const ACTING: &str = "--session=-Release 0.9";

mod given_a_session_workflow_and_machines_whose_names_need_quoting {
    use super::*;

    mod when_the_refusals_notices_and_reads_are_walked {
        use super::*;

        fn act() -> &'static Walked {
            static WALKED: OnceLock<Walked> = OnceLock::new();
            WALKED.get_or_init(walk)
        }

        #[test]
        fn then_every_command_parses_as_a_shell_splits_it() {
            assert_eq!(act().unparsed().join("\n"), "");
        }

        #[test]
        fn then_nothing_in_a_name_runs_as_code() {
            assert_eq!(act().run_as_code().join("\n"), "");
        }

        #[test]
        fn then_no_json_field_that_is_a_command_wraps_it_in_backticks() {
            assert_eq!(act().wrapped, BTreeSet::new());
        }

        #[test]
        fn then_each_command_that_names_something_finds_it() {
            assert_eq!(act().lost().join("\n"), "");
        }

        #[test]
        fn then_no_command_names_a_workspace_but_one_that_makes_it() {
            let named: Vec<&String> = act()
                .commands
                .iter()
                .filter(|command| **command != without_place(command))
                .filter(|command| !command.starts_with("orcnotes init "))
                .collect();
            assert_eq!(named, Vec::<&String>::new());
        }

        #[test]
        fn then_each_awkward_name_is_in_some_command() {
            let missing: Vec<&str> = [SESSION, OTHER, DELETED, WORKFLOW, TODO, DOING, DONE, KEY]
                .into_iter()
                .filter(|name| {
                    !act()
                        .commands
                        .iter()
                        .any(|command| command.contains(&shell_word(name)))
                })
                .collect();
            assert!(missing.is_empty(), "in no command: {missing:?}");
        }
    }
}

/// The same work, from a folder outside any repository, with `--workspace`
/// (AC-060).
mod given_that_work_and_a_folder_outside_any_repository {
    use super::*;

    mod when_the_refusals_notices_and_reads_are_walked_with_the_workspace {
        use super::*;

        fn act() -> &'static Walked {
            static WALKED: OnceLock<Walked> = OnceLock::new();
            WALKED.get_or_init(walk_from_outside)
        }

        #[test]
        fn then_every_command_parses_as_a_shell_splits_it() {
            assert_eq!(act().unparsed().join("\n"), "");
        }

        #[test]
        fn then_no_command_run_there_lacks_the_workspace() {
            assert_eq!(act().refused_with("NOT_IN_WORKSPACE").join("\n"), "");
        }

        #[test]
        fn then_each_command_that_names_something_finds_it() {
            assert_eq!(act().lost().join("\n"), "");
        }

        #[test]
        fn then_no_file_and_no_operation_holds_the_flag() {
            assert_eq!(act().holding(" --workspace repo"), Vec::<String>::new());
        }
    }
}

mod given_a_checkpoint_item_of_each_kind {
    use super::*;
    use orcnotes_core::checkpoint::{ItemKind, Ways, ways_text};

    #[test]
    fn then_every_way_to_settle_it_parses_in_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let mut wrong = Vec::new();
        for kind in ItemKind::ALL {
            for needs_next_step in [false, true] {
                let ways = Ways::of(kind, "c1.1", Some("e1"), SESSION, needs_next_step);
                let text = ways_text(kind, &ways.settle, &ways.alternatives, SESSION);
                let returned = [vec![ways.settle], ways.alternatives, commands_in(&text)].concat();
                wrong.extend(
                    returned
                        .iter()
                        .filter_map(|way| parse_error(way, dir.path())),
                );
            }
        }
        assert_eq!(wrong.join("\n"), "");
    }
}

/// The prompt the app gives to copy.
mod given_the_setup_prompt_for_a_harness_and_a_session_whose_names_need_quoting {
    use super::*;
    use orcnotes_core::setup_prompt::{SetupOptions, setup_prompt};

    fn act() -> Vec<String> {
        let prompt = setup_prompt(&SetupOptions {
            harness: "pi-agent".to_owned(),
            harness_name: Some("-Pi's & Agent".to_owned()),
            repository: None,
            session: Some(SESSION.to_owned()),
            repository_rule: true,
        });
        commands_in(&prompt.unwrap())
    }

    #[test]
    fn then_every_command_in_it_parses_as_a_shell_splits_it() {
        let dir = tempfile::tempdir().unwrap();
        let wrong: Vec<String> = act()
            .iter()
            .filter(|command| !command.starts_with(&format!("orcnotes {}", orcnotes_core::VERSION)))
            .filter(|command| *command != "orcnotes --version")
            .filter_map(|command| parse_error(command, dir.path()))
            .collect();
        assert_eq!(wrong.join("\n"), "");
    }

    #[test]
    fn then_the_command_that_starts_the_session_names_it() {
        let start = "orcnotes session start --harness pi-agent -- '-Release 0.9'";
        assert!(act().iter().any(|command| command == start), "{:?}", act());
    }
}

mod given_another_machine_whose_name_needs_quoting {
    use super::*;

    mod when_the_refusals_and_notices_about_its_work_are_walked {
        use super::*;

        fn act() -> &'static Walked {
            static WALKED: OnceLock<Walked> = OnceLock::new();
            WALKED.get_or_init(walk_another_machines_work)
        }

        #[test]
        fn then_every_command_parses_as_a_shell_splits_it() {
            assert_eq!(act().unparsed().join("\n"), "");
        }

        #[test]
        fn then_no_json_field_that_is_a_command_wraps_it_in_backticks() {
            assert_eq!(act().wrapped, BTreeSet::new());
        }

        #[test]
        fn then_each_command_that_names_something_finds_it() {
            assert_eq!(act().lost().join("\n"), "");
        }

        #[test]
        fn then_nothing_in_a_name_runs_as_code() {
            assert_eq!(act().run_as_code().join("\n"), "");
        }

        #[test]
        fn then_the_commands_that_read_join_or_change_it_name_the_machine() {
            for head in [
                "orcnotes entry list ",
                "orcnotes session show ",
                "orcnotes workspace link ",
                "orcnotes instructions edit ",
            ] {
                let mut commands = act().commands.iter();
                assert!(
                    commands.any(|command| command.starts_with(head)
                        && command.contains(r"-Ana'\''s $(: > ran) Mac'")),
                    "{head}: {:#?}",
                    act().commands
                );
            }
        }
    }
}

/// A workspace here, and one of the same name and another on another
/// machine, which has a session, a workflow, and an entry (AC-061).
mod given_another_machines_copy_with_work_in_it {
    use super::*;

    mod when_reads_of_it_are_refused {
        use super::*;

        fn act() -> &'static [Walked; 2] {
            static WALKED: OnceLock<[Walked; 2]> = OnceLock::new();
            WALKED.get_or_init(|| [false, true].map(walk_reads_of_a_copy))
        }

        fn all(wrong: impl Fn(&Walked) -> Vec<String>) -> String {
            act().iter().flat_map(wrong).collect::<Vec<_>>().join("\n")
        }

        #[test]
        fn then_every_command_parses_as_a_shell_splits_it() {
            assert_eq!(all(Walked::unparsed), "");
        }

        #[test]
        fn then_each_command_that_names_something_finds_it() {
            assert_eq!(all(Walked::lost), "");
        }

        #[test]
        fn then_each_read_that_can_reads_that_machines_copy() {
            let wrong = |walked: &Walked| {
                let runs = walked.runs.iter();
                let here = runs.filter(|run| {
                    takes_machine(&run.command)
                        && !run.command.contains(" --all-machines")
                        && !run.of_a_copy
                });
                here.map(|run| run.command.clone()).collect()
            };
            assert_eq!(all(wrong), "");
        }

        #[test]
        fn then_no_other_command_names_the_machine() {
            let wrong = |walked: &Walked| {
                let commands = walked.commands.iter();
                let named = commands
                    .filter(|command| command.contains(" --machine") && !takes_machine(command));
                named.cloned().collect()
            };
            assert_eq!(all(wrong), "");
        }

        #[test]
        fn then_none_makes_a_workspace_here() {
            let wrong = |walked: &Walked| {
                let commands = walked.commands.iter();
                let init = commands.filter(|command| command.starts_with("orcnotes init"));
                init.cloned().collect()
            };
            assert_eq!(all(wrong), "");
        }

        #[test]
        fn then_no_file_and_no_operation_holds_the_flags() {
            let wrong = |walked: &Walked| {
                [" --workspace repo", " --machine="]
                    .iter()
                    .flat_map(|flag| walked.holding(flag))
                    .collect()
            };
            assert_eq!(all(wrong), "");
        }
    }
}

/// Refusals of the flag itself, whose advice mustn't give it back.
mod given_a_workspace_or_machine_flag_that_is_wrong {
    use super::*;

    #[test]
    fn when_it_names_another_workspace_than_the_repositorys_then_no_command_has_it() {
        let env = Env::new();
        env.ok(&["init"]);
        let args = ["entry", "show", "e9", "--workspace", "other"];
        let given = giving_back(&env, &args, "WORKSPACE_MISMATCH", "--workspace");
        assert_eq!(given, Vec::<String>::new());
    }

    #[test]
    fn when_no_workspace_has_the_name_then_only_the_command_that_makes_it_has_it() {
        let env = Env::new();
        let args = ["entry", "show", "e9", "--workspace", "nowhere"];
        let given = giving_back(&env, &args, "WORKSPACE_NOT_FOUND", "--workspace");
        assert_eq!(given, ["orcnotes init --workspace nowhere"]);
    }

    #[test]
    fn when_the_workspace_was_renamed_then_no_command_has_the_former_name() {
        let env = Env::with_session();
        env.write(&["workspace", "rename", "new", "--reason", "x"]);
        let args = ["entry", "show", "e9", "--workspace", "repo"];
        let given = giving_back(&env, &args, "WORKSPACE_RENAMED", "--workspace repo");
        assert_eq!(given, Vec::<String>::new());
    }

    #[test]
    fn when_the_workspace_was_deleted_then_only_the_command_that_makes_it_anew_has_it() {
        let env = Env::new();
        env.ok(&["init"]);
        let mut store = orcnotes_core::Store::open(&env.data).unwrap();
        orcnotes_core::deletion::delete(&mut store, "repo").unwrap();
        let args = ["entry", "show", "e9", "--workspace", "repo"];
        let given = giving_back(&env, &args, "WORKSPACE_DELETED", "--workspace");
        assert_eq!(given, ["orcnotes init --workspace repo"]);
    }

    #[test]
    fn when_another_machine_has_the_workspace_then_a_read_gains_the_machine() {
        let service = SyncService::start();
        let _theirs = working(&service, MACHINE, None);
        let pc = checkout(&service, "pc", None);
        pc.ok(&["sync", "now"]);
        let args = ["entry", "show", "e1", "--workspace", "repo"];
        let given = giving_back(&pc, &args, "WORKSPACE_ON_OTHER_MACHINE", "--workspace");
        let machine = shell_word(&flagged("machine", MACHINE));
        let read = format!("entry show e1 --workspace repo {machine}");
        assert_eq!(
            given,
            [
                format!("orcnotes --json {read}"),
                format!("orcnotes {read}")
            ]
        );
    }

    #[test]
    fn when_no_machine_has_the_name_then_no_command_has_it() {
        let env = Env::new();
        env.ok(&["init"]);
        let args = [
            "entry",
            "list",
            "--workspace",
            "repo",
            "--machine",
            "nobody",
        ];
        let given = giving_back(&env, &args, "MACHINE_UNKNOWN", "nobody");
        assert_eq!(given, Vec::<String>::new());
    }

    /// `workspace link` takes `--machine` as the machine to link to.
    #[test]
    fn when_two_machines_have_the_workspace_to_link_then_no_command_has_the_place() {
        let service = SyncService::start();
        let _mac = working(&service, "mac", None);
        let _vps = working(&service, "vps", None);
        let pc = checkout(&service, "pc", None);
        pc.ok(&["sync", "now"]);
        let args = ["workspace", "link", "repo", "--reason", "x"];
        let given = giving_back(&pc, &args, "WORKSPACE_AMBIGUOUS", "--workspace");
        assert_eq!(given, Vec::<String>::new());
    }

    #[test]
    fn when_the_checkout_isnt_linked_then_no_command_has_the_place() {
        let service = SyncService::start();
        let _theirs = working(&service, "mac", Some(ORIGIN));
        let pc = checkout(&service, "pc", Some(ORIGIN));
        pc.ok(&["sync", "now"]);
        let args = ["entry", "list"];
        let given = giving_back(&pc, &args, "WORKSPACE_NOT_LINKED", "--workspace");
        assert_eq!(given, Vec::<String>::new());
    }
}

/// Refusals that print a command to run somewhere else than where the
/// refused one ran, which mustn't have its place.
mod given_a_command_to_run_somewhere_else {
    use super::*;

    const RULE: &str = "Say why.";
    const GLOBAL: [&str; 4] = ["--layer", "global", "--cadence", "start"];

    #[test]
    fn when_another_machine_has_the_instruction_then_its_edit_there_has_no_place() {
        let service = SyncService::start();
        let mac = working(&service, "mac", None);
        mac.ok(&[&["instructions", "add", RULE], &GLOBAL[..]].concat());
        mac.ok(&["sync", "now"]);
        let pc = working(&service, "pc", None);
        pc.ok(&["sync", "now"]);
        let add = ["instructions", "add", RULE, "--workspace", "repo"];
        let args = [&add[..], &GLOBAL[..]].concat();
        let given = giving_back(&pc, &args, "INSTRUCTION_EXISTS", "--workspace");
        assert_eq!(given, Vec::<String>::new());
    }

    #[test]
    fn when_this_machine_has_the_instruction_then_its_edit_has_the_workspace() {
        let env = Env::with_session();
        env.ok(&[&["instructions", "add", RULE], &GLOBAL[..]].concat());
        env.ack_pending("s1");
        let add = ["instructions", "add", RULE, "--workspace", "repo"];
        let args = [&add[..], &GLOBAL[..]].concat();
        let given = giving_back(&env, &args, "INSTRUCTION_EXISTS", "instructions edit");
        assert!(
            !given.is_empty() && given.iter().all(|it| it.ends_with(" --workspace repo")),
            "{given:#?}"
        );
    }

    #[test]
    fn when_sessions_of_two_workspaces_have_it_pending_then_the_ack_for_each_has_no_place() {
        let env = Env::with_session();
        let other = env.outside().join("other");
        std::fs::create_dir_all(&other).unwrap();
        let there = |args: &[&str]| {
            let args = &[args, &["--workspace", "other"]].concat();
            let run = env.run_with(&other, args, &[]);
            assert_eq!(run.code, 0, "{args:?}: {}{}", run.stdout, run.stderr);
        };
        there(&["init"]);
        let added = env.json(&[&["instructions", "add", RULE], &GLOBAL[..]].concat());
        let id = added["data"]["instruction"]["id"].as_str().unwrap();
        env.ok(&["session", "start", "s2", "--harness", "codex"]);
        there(&["session", "start", "s3", "--harness", "codex"]);
        let edit = ["instructions", "edit", id, "--text", "x"];
        let args = [&edit[..], &["--workspace", "repo"]].concat();
        let given = giving_back(&env, &args, "INSTRUCTIONS_PENDING", "--workspace");
        assert_eq!(given, Vec::<String>::new());
    }

    /// The merge's own machine takes it back, from the place it merged in.
    #[test]
    fn when_this_machine_merged_the_entry_already_then_its_unmerge_has_the_workspace() {
        let (_service, _mac, pc) = merged_on_the_pc();
        let given = giving_back(&pc, &again(), "NO_CHANGE", "entry unmerge");
        assert!(
            !given.is_empty() && given.iter().all(|it| it.ends_with(" --workspace repo")),
            "{given:#?}"
        );
    }

    #[test]
    fn when_another_machine_merged_the_entry_already_then_its_unmerge_there_has_no_place() {
        let (_service, mac, _pc) = merged_on_the_pc();
        let given = giving_back(&mac, &again(), "NO_CHANGE", "--workspace");
        assert_eq!(given, Vec::<String>::new());
    }

    fn again() -> [&'static str; 9] {
        let [mac, pc] = [
            "orcnotes://mac@repo/entry/e1",
            "orcnotes://pc@repo/entry/e1",
        ];
        [
            "entry",
            "merge",
            mac,
            "--into",
            pc,
            "--reason",
            "Same.",
            "--workspace",
            "repo",
        ]
    }

    /// The mac and the pc, linked, once the pc merged the mac's entry.
    fn merged_on_the_pc() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = working(&service, "mac", Some(ORIGIN));
        let pc = working(&service, "pc", Some(ORIGIN));
        linked(&pc);
        mac.ok(&["sync", "now"]);
        pc.ok(&again());
        mac.ok(&["sync", "now"]);
        (service, mac, pc)
    }
}

/// Runs `args` in the repository and outside it, which must be refused
/// with `code` in one of them at least, and gives the commands printed
/// that hold `flag`.
fn giving_back(env: &Env, args: &[&str], code: &str, flag: &str) -> Vec<String> {
    let mut refused = false;
    let mut given = Vec::new();
    for dir in [env.repo.clone(), env.outside()] {
        let run = env.run_with(&dir, args, &[]);
        if !run.stderr.contains(&format!("REFUSED {code}")) {
            continue;
        }
        refused = true;
        let mut seen = Seen::default();
        seen.see_in(env, &dir, args);
        given.extend(seen.commands.into_iter().filter(|it| it.contains(flag)));
    }
    assert!(refused, "{args:?} was never refused with {code}");
    given
}

/// Whether `command` reads, and takes `--machine` for another's copy.
fn takes_machine(command: &str) -> bool {
    use clap::Parser;
    let dir = tempfile::tempdir().unwrap();
    let words = shell_arguments(&filled(command, placeholder), dir.path());
    orcnotes::cli::Cli::try_parse_from([&["orcnotes".to_owned()][..], &words].concat())
        .is_ok_and(|cli| cli.command.takes_machine())
}

/// A command run where a walk met it.
struct Ran {
    command: String,
    /// The code it was refused with, or nothing.
    code: String,
    /// Whether it printed another machine's copy.
    of_a_copy: bool,
}

/// What a walk found.
struct Walked {
    env: Env,
    commands: BTreeSet<String>,
    wrapped: BTreeSet<String>,
    runs: Vec<Ran>,
    empty: tempfile::TempDir,
}

impl Walked {
    /// The commands a shell doesn't split into arguments the CLI takes.
    fn unparsed(&self) -> Vec<String> {
        self.commands
            .iter()
            .filter_map(|command| parse_error(command, self.empty.path()))
            .collect()
    }

    /// The commands a shell runs something else for too: each awkward name
    /// makes the file `ran` with only what the shell itself has.
    fn run_as_code(&self) -> Vec<String> {
        let ran = |command: &&String| {
            let dir = tempfile::tempdir().unwrap();
            shell_arguments(&filled(command, placeholder), dir.path());
            std::fs::read_dir(dir.path()).unwrap().count() > 0
        };
        self.commands.iter().filter(ran).cloned().collect()
    }

    /// The commands that, run as printed, were refused as misread or as
    /// naming something that isn't there.
    fn lost(&self) -> Vec<String> {
        self.runs
            .iter()
            .filter(|run| run.code == "USAGE" || run.code.ends_with("_NOT_FOUND"))
            .map(|run| format!("{}: {}", run.code, run.command))
            .collect()
    }

    /// The commands that, run as printed, were refused with `code`.
    fn refused_with(&self, code: &str) -> Vec<String> {
        let refused = self.runs.iter().filter(|run| run.code == code);
        refused.map(|run| run.command.clone()).collect()
    }

    /// The files of the data folder, its copies left out, and the operations
    /// that hold `text`.
    fn holding(&self, text: &str) -> Vec<String> {
        let files = std::fs::read_dir(&self.env.data).unwrap();
        let files = files.map(|file| file.unwrap().path());
        let files = files
            .filter(|path| path.is_file())
            .filter(|path| {
                held_in(path)
                    .is_some_and(|bytes| bytes.windows(text.len()).any(|at| at == text.as_bytes()))
            })
            .map(|path| path.display().to_string());
        let operations = recorded_operations(&self.env)
            .into_iter()
            .map(|operation| format!("{:?}", operation.envelope))
            .filter(|operation| operation.contains(text));
        files.chain(operations).collect()
    }
}

/// Meets each refusal, notice, and read in turn, and runs every command it
/// gives on a copy of the data at that moment.
struct Walk {
    env: Env,
    dir: PathBuf,
    /// The flags each command is given besides its own.
    place: Vec<String>,
    commands: BTreeSet<String>,
    wrapped: BTreeSet<String>,
    runs: Vec<Ran>,
}

impl Walk {
    fn see(&mut self, args: &[&str]) {
        let mut seen = Seen::default();
        let own = args.iter().any(|arg| arg.starts_with("--workspace"));
        let place = if own { &[] } else { &self.place[..] };
        seen.see_in(&self.env, &self.dir, &[&strs(place), args].concat());
        self.wrapped.extend(seen.wrapped);
        for command in seen.commands {
            if self.commands.insert(command.clone()) {
                let run = run_on_a_copy(&self.env, &self.dir, &command);
                // A name alone may need arguments.
                if !(mentions(&command) && run.code == "USAGE") {
                    self.runs.push(run);
                }
            }
        }
    }

    fn of(env: Env, dir: PathBuf) -> Walk {
        Walk {
            env,
            dir,
            place: Vec::new(),
            commands: BTreeSet::new(),
            wrapped: BTreeSet::new(),
            runs: Vec::new(),
        }
    }

    fn done(self) -> Walked {
        Walked {
            commands: self.commands,
            wrapped: self.wrapped,
            runs: self.runs,
            env: self.env,
            empty: tempfile::tempdir().unwrap(),
        }
    }

    /// [`Walk::see`] in the session `-Release 0.9`.
    fn act(&mut self, args: &[&str]) {
        self.see(&[&[ACTING], args].concat());
    }

    /// Runs `args`, which must succeed, without keeping what they print.
    fn ok(&self, args: &[&str]) {
        self.env.ok(args);
    }
}

fn walk() -> Walked {
    let env = named_awkwardly();
    let dir = env.repo.clone();
    walk_all(Walk::of(env, dir))
}

/// [`walk`] from outside any repository, on a connected machine, so what it
/// writes is recorded to send.
fn walk_from_outside() -> Walked {
    let env = named_awkwardly();
    // Gone at the end, so no command run on a copy of the data reaches it.
    let service = SyncService::start();
    connect(&env, &service, "pc");
    let outside = env.outside();
    let mut walk = Walk::of(env, outside);
    walk.place = ["--workspace", "repo"].map(str::to_owned).to_vec();
    drop(service);
    walk_all(walk)
}

fn walk_all(mut walk: Walk) -> Walked {
    for args in [
        // Sessions.
        vec!["session", "start", "--harness", "codex", "--", SESSION],
        vec!["session", "show", "--", SESSION],
        vec!["session", "resume", "--", SESSION],
        vec!["session", "show", "--", UNKNOWN],
        vec!["session", "start", "--harness", "codex", "--", DELETED],
        vec!["session", "show", "--", DELETED],
        vec!["session", "delete", "--reason", "Old.", "--", OTHER],
        vec!["session", "resume", "--", OTHER],
        vec!["session", "close", "--", SESSION],
        vec!["session", "resume", "--harness", "pi", "--", SESSION],
        vec!["session", "list", "--all"],
        // Reads of names nothing has.
        vec!["workflow", "show", "--", UNKNOWN],
        vec!["entry", "list", "--workspace", "nowhere"],
        vec!["entry", "list", &format!("--workspace={UNKNOWN}")],
        vec!["entry", "show", "e99"],
        vec!["entry", "show", "orcnotes://repo/entry/e1?x=$(: > ran)"],
        vec!["instructions", "pending"],
        vec!["friction", "list"],
        vec!["waiting"],
        vec!["retro"],
    ] {
        walk.see(&args);
    }
    for args in [
        vec![
            "log",
            "add",
            "A line.",
            "--entry",
            "e1",
            "--entry",
            "e2",
            "--next-step",
            "x",
            "--next-by",
            "agent",
        ],
        vec![
            "log",
            "add",
            "A line.",
            "--next-step",
            "x",
            "--next-by",
            "agent",
        ],
        // Entries: next steps, reasons, transitions, notes, links.
        vec!["entry", "status", "e1", "--", DOING],
        vec!["entry", "status", "e1", "--", DONE],
        vec!["entry", "status", "e1", "--", UNKNOWN],
        vec![
            "entry",
            "status",
            "e1",
            "--next-step",
            "x",
            "--next-by",
            "agent",
            "--",
            REVIEW,
        ],
        vec![
            "entry",
            "add",
            "T",
            &flagged("workflow", WORKFLOW),
            &flagged("status", DONE),
        ],
        vec![
            "entry",
            "add",
            "T",
            &flagged("workflow", WORKFLOW),
            &flagged("status", TODO),
        ],
        vec![
            "entry",
            "workflow",
            "e1",
            &flagged("status", TODO),
            "--",
            WORKFLOW,
        ],
        vec![
            "entry",
            "workflow",
            "e2",
            &flagged("status", DOING),
            "--",
            WORKFLOW,
        ],
        vec!["entry", "edit", "e3", "--append", "More."],
        vec!["entry", "edit", "e4", "--append", "More."],
        vec!["entry", "edit", "e5", "--append", "More."],
        vec![
            "entry",
            "next",
            "e5",
            "--next-step",
            "x",
            "--next-by",
            "agent",
        ],
        vec!["entry", "reopen", "e5", "--reason", "Back."],
        vec!["entry", "checklist", "tick", "e1", "9", "--evidence", "x"],
        vec!["entry", "touch", "e5", "--note", "x"],
        vec![
            "entry",
            "next",
            "e1",
            "--next-step",
            "x",
            "--next-by",
            "agent",
            &flagged("runs-on", UNKNOWN),
        ],
        vec![
            "entry",
            "next",
            "e1",
            "--next-step",
            "Ask the user to pick.",
            "--next-by",
            "human",
        ],
        vec!["entry", "delete", "e1", "--reason", "x"],
        vec![
            "entry",
            "move",
            "e3",
            &flagged("to-session", SESSION),
            "--reason",
            "x",
        ],
        vec![
            "entry",
            "move",
            "e3",
            &flagged("to-session", OTHER),
            "--reason",
            "x",
        ],
        vec!["entry", "deadline", "set", "e1", "30d"],
        vec!["entry", "restore", "e6", "--reason", "x"],
        vec!["entry", "edit", "e6", "--append", "x"],
        vec!["entry", "keep-finished", "--reason", "x"],
        // Workflows.
        vec!["workflow", "status", "remove", "--", WORKFLOW, DONE],
        vec!["workflow", "status", "remove", "--", WORKFLOW, DOING],
        vec!["workflow", "status", "remove", "--", WORKFLOW, TODO],
        vec![
            "workflow", "status", "set", "--group", "done", "--", WORKFLOW, TODO,
        ],
        vec![
            "workflow", "status", "add", "--group", "todo", "--", WORKFLOW, "lost",
        ],
        vec!["workflow", "delete", "--", WORKFLOW],
        vec![
            "workflow",
            "transition",
            "remove",
            &flagged("from", TODO),
            &flagged("to", TODO),
            "--",
            WORKFLOW,
        ],
        vec![
            "workflow",
            "move-entries",
            &format!("--from={WORKFLOW}:{DOING}"),
            "--to",
            "work:todo",
            "--reason",
            "x",
        ],
        // Checkpoints, friction, instructions, the context check.
        vec!["checkpoint", "show", "c99"],
        vec!["checkpoint", "show"],
        vec!["instructions", "ack", "i1"],
        vec!["instructions", "ack", "i99"],
        vec!["session", "check"],
        vec![
            "friction",
            "settle",
            KEY,
            "--outcome",
            "dismissed",
            "--reason",
            "x",
        ],
        vec!["friction", "add", "error", "--key", KEY],
        vec!["friction", "add", "tool-gap", "--key", KEY],
        vec!["friction", "add", "error", "--key", "text"],
        vec!["retro"],
        vec!["fog", "dismiss", "f1", "--reason", "x"],
        vec![
            "log",
            "add",
            "I'll come back to it.",
            "--follow-up",
            "Later",
            "--follow-up-next",
            "x",
            "--follow-up-by",
            "agent",
            &flagged("follow-up-workflow", WORKFLOW),
            &flagged("follow-up-status", REVIEW),
        ],
    ] {
        walk.act(&args);
    }
    let kind = &["--", OTHER];
    walk.see(&[&["session", "reopen", "--reason", "x"], &kind[..]].concat());
    let other = &flagged("session", OTHER);
    walk.see(&[other, "entry", "edit", "e1", "--append", "x"]);
    walk.see(&[
        other,
        "friction",
        "settle",
        KEY,
        "--outcome",
        "filed",
        "--link",
        "x",
    ]);
    walk.see(&[other, "fog", "dismiss", "f2", "--reason", "x"]);
    // An open checkpoint.
    walk.act(&["checkpoint", "run"]);
    walk.act(&["checkpoint", "show"]);
    walk.act(&["log", "add", "Held."]);
    walk.act(&["log", "add", "Held again."]);
    walk.act(&["checkpoint", "settle", "c1.1", "c2.1", "--outcome", "none"]);
    walk.act(&[
        "checkpoint",
        "settle",
        "c2.1",
        "c2.2",
        "--outcome",
        "recorded",
    ]);
    let shown = walk.env.json(&[ACTING, "checkpoint", "show"]);
    let items = shown["data"]["checkpoint"]["items"].as_array().unwrap();
    let friction = items.iter().find(|item| item["kind"] == "friction");
    walk.act(&[
        "checkpoint",
        "settle",
        friction.unwrap()["id"].as_str().unwrap(),
        "--outcome",
        "recorded",
        "--friction-kind",
        "error",
        "--friction-key",
        "text",
    ]);
    walk.see(&["session", "resume", "--", SESSION]);
    walk.see(&["session", "close", "--", SESSION]);
    settle_everything(&walk.env);
    // Friction that holds the session.
    for _ in 0..3 {
        walk.act(&["friction", "add", "error", "--key", KEY]);
    }
    walk.act(&[
        "friction",
        "settle",
        KEY,
        "--outcome",
        "filed",
        "--link",
        "x",
    ]);
    walk.act(&["log", "add", "Held."]);
    walk.see(&["friction", "list", "--pending"]);
    walk.see(&["session", "show", "--", SESSION]);
    walk.env
        .sql("UPDATE friction_keys SET pending_session_id = NULL");
    // Instructions that hold it.
    walk.ok(&[
        "instructions",
        "add",
        "Say it.",
        "--layer",
        "global",
        "--cadence",
        "every:1",
    ]);
    walk.act(&["log", "add", "One."]);
    walk.act(&["log", "add", "Held."]);
    walk.act(&["log", "add", "Held again."]);
    walk.act(&["checkpoint", "run"]);
    walk.act(&["friction", "add", "tool-gap", "--key", "x"]);
    walk.see(&["session", "close", "--", SESSION]);
    walk.env.sql("UPDATE instructions SET removed_at = '2026-01-01T00:00:00Z', removed_reason = 'x' WHERE cadence = 'every:1'; DELETE FROM pending_instructions;");
    // The other holds.
    walk.env.sql("UPDATE sessions SET write_count = write_count + 100000; UPDATE workspaces SET context_check_every = 1");
    walk.act(&["log", "add", "Held."]);
    walk.act(&["log", "add", "Held again."]);
    walk.act(&["session", "check", "--have-all"]);
    walk.env.relax_context_check();
    support::finished_entries(&walk.env, SESSION, 200);
    walk.act(&["checkpoint", "run"]);
    walk.act(&["log", "add", "Held."]);
    walk.act(&["log", "add", "Held again."]);
    settle_everything(&walk.env);
    walk.env
        .sql("UPDATE entries SET deleted_at = '2026-01-01T00:00:00Z' WHERE number > 10");
    walk.env.sql("UPDATE entries SET updated_at = '2026-01-01T00:00:00Z', checked_at = '2026-01-01T00:00:00Z' WHERE number = 1");
    walk.act(&["log", "add", "Held."]);
    walk.act(&["log", "add", "Held again."]);
    walk.see(&["entry", "list", "--overdue"]);
    // Every session is stale.
    walk.env.sql("UPDATE sessions SET last_activity_at = '2026-01-01T00:00:00Z', created_at = '2026-01-01T00:00:00Z'");
    walk.see(&["session", "start", "new", "--harness", "codex"]);
    walk.done()
}

/// Meets what this machine says of the work of [`MACHINE`], which made the
/// workspace `repo` of the same repository, first from the checkout, which
/// has no workspace here, then from outside any repository.
fn walk_another_machines_work() -> Walked {
    let service = SyncService::start();
    let theirs = working(&service, MACHINE, Some(ORIGIN));
    theirs.ok(&[
        "instructions",
        "add",
        "Say it.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    theirs.ok(&["machine", "add", "--reason", "x", "--", BUILD_BOX]);
    theirs.ok(&["sync", "now"]);
    let env = checkout(&service, "pc", Some(ORIGIN));
    env.ok(&["sync", "now"]);
    let instruction = env.json(&["instructions", "list", "--all-machines"]);
    let global = &instruction["data"]["other_machines"][0]["instructions"]["global"];
    let id = global[0]["id"].as_str().unwrap().to_owned();
    // What a command run on a copy of the data sends must not reach it.
    drop(service);
    let checkout = env.repo.clone();
    let outside = env.outside();
    let mut walk = Walk::of(env, checkout.clone());
    walk.see(&["entry", "list"]);
    walk.dir = outside;
    walk.see(&["entry", "list", "--workspace", "repo"]);
    walk.see(&["session", "show", "--workspace", "repo", "s1"]);
    let machine = &flagged("machine", MACHINE);
    walk.see(&["waiting", "--workspace", "repo", machine]);
    walk.see(&["entry", "show", "e1", "--workspace", "repo", machine]);
    walk.see(&[
        "instructions",
        "edit",
        &id,
        &flagged("text", "- Say $(: > ran) `x`."),
    ]);
    walk.see(&["instructions", "edit", &id, machine]);
    walk.see(&[
        "instructions",
        "remove",
        &id,
        &flagged("reason", "-x; : > ran"),
    ]);
    walk.see(&["machine", "add", "--reason", "x", "--", BUILD_BOX]);
    walk.see(&["sync", "status"]);
    walk.dir = checkout;
    walk.see(&["init"]);
    walk.see(&["workspace", "link", "repo", "--reason", "x"]);
    walk.see(&["workspace", "link", "repo", machine, "--reason", "x"]);
    walk.done()
}

/// Meets refused reads of the copy of [`MACHINE`]'s workspace `repo`, from
/// inside this machine's own `repo` or, `outside`, from no repository.
fn walk_reads_of_a_copy(outside: bool) -> Walked {
    let service = SyncService::start();
    let theirs = named_awkwardly();
    connect(&theirs, &service, MACHINE);
    theirs.ok(&["sync", "now"]);
    let env = working(&service, "pc", None);
    env.ok(&["sync", "now"]);
    drop(service);
    let dir = if outside {
        env.outside()
    } else {
        env.repo.clone()
    };
    let mut walk = Walk::of(env, dir);
    walk.place = vec![
        "--workspace".to_owned(),
        "repo".to_owned(),
        flagged("machine", MACHINE),
    ];
    let unknown = &flagged("session", UNKNOWN);
    let acting = &ACTING;
    for args in [
        vec!["session", "show", "--", UNKNOWN],
        vec!["session", "show", "--", SESSION],
        vec!["session", "list", "--all"],
        vec![unknown, "entry", "list"],
        vec![unknown, "checkpoint", "list"],
        vec![acting, "checkpoint", "show", "c99"],
        vec![acting, "checkpoint", "show"],
        vec![acting, "checkpoint", "list"],
        vec!["workflow", "show", "--", UNKNOWN],
        vec!["workflow", "show", "--", WORKFLOW],
        vec!["workflow", "list"],
        vec!["entry", "show", "e99"],
        vec!["entry", "show", "e1"],
        vec!["entry", "list", &flagged("status", UNKNOWN)],
        vec!["entry", "list", "--overdue"],
        vec!["entry", "human-note", "e1"],
        vec!["fog", "history", "f99"],
        vec!["friction", "show", "x:unknown"],
        vec!["friction", "list"],
        vec!["friction", "list", "--pending"],
        vec!["instructions", "list"],
        vec!["waiting"],
        vec!["log"],
        vec!["map"],
        vec![acting, "retro"],
        vec!["changes", "--since", "1h"],
        vec![
            "entry",
            "list",
            "--workspace=nowhere",
            &flagged("machine", MACHINE),
        ],
    ] {
        walk.see(&args);
    }
    walk.done()
}

/// `--<name>=<value>`, one argument whatever `value` starts with.
fn flagged(name: &str, value: &str) -> String {
    format!("--{name}={value}")
}

/// A workspace `repo` with the workflow [`WORKFLOW`], the session
/// `-Release 0.9` with e1 in [`TODO`], e2 of `work` blocked by e1, e4 with
/// no next step, e5 finished, and e6 of a deleted session, and the closed
/// session [`OTHER`], which finished e3.
fn named_awkwardly() -> Env {
    let mut env = Env::new();
    env.settle_first_checkpoints = false;
    env.ok(&["init"]);
    env.fill_next_steps = false;
    for name in [SESSION, OTHER, DELETED] {
        env.ok(&["session", "start", "--harness", "claude-code", "--", name]);
        env.settle_first_checkpoint(name);
        acknowledge(&env, name);
    }
    env.relax_context_check();
    let acting = |args: &[&str]| env.ok(&[&[ACTING], args].concat());
    acting(&["workflow", "create", "--", WORKFLOW]);
    for (status, group, mark) in [
        (DONE, "done", None),
        ("done", "done", None),
        (TODO, "todo", None),
        ("doing", "in_progress", None),
        (DOING, "in_progress", Some("--requires-reason")),
        (REVIEW, "waiting", Some("--needs-human")),
    ] {
        let mut args = vec!["workflow", "status", "add", "--group", group];
        args.extend(mark);
        if group != "done" {
            args.extend(["--check-within", "30d"]);
        }
        args.extend(["--", WORKFLOW, status]);
        if group != "done" && status == TODO {
            acting(&[
                "workflow",
                "transition",
                "add",
                "--from",
                "any",
                &flagged("to", DONE),
                "--",
                WORKFLOW,
            ]);
        }
        acting(&args);
    }
    for (from, to) in [
        (TODO, DOING),
        (DOING, REVIEW),
        (TODO, "doing"),
        ("doing", "done"),
    ] {
        acting(&[
            "workflow",
            "transition",
            "add",
            &flagged("from", from),
            &flagged("to", to),
            "--",
            WORKFLOW,
        ]);
    }
    let next = ["--next-step", "Carry on.", "--next-by", "agent"];
    let in_todo = [&flagged("workflow", WORKFLOW)[..], &flagged("status", TODO)];
    acting(&[&["entry", "add", "Ship it"][..], &in_todo, &next].concat());
    acting(
        &[
            &[
                "entry",
                "add",
                "After it",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--blocked-by",
                "e1",
            ][..],
            &next,
        ]
        .concat(),
    );
    let other = &flagged("session", OTHER);
    env.ok(&[&[other, "entry", "add", "Theirs"][..], &in_todo, &next].concat());
    acting(&[&["entry", "add", "No next step"][..], &in_todo, &next].concat());
    acting(&[&["entry", "add", "Finished"][..], &in_todo, &next].concat());
    acting(&["entry", "status", "e5", "--", DONE]);
    let gone = &flagged("session", DELETED);
    env.ok(&[
        &[gone, "entry", "add", "Deleted with its session"][..],
        &in_todo,
        &next,
    ]
    .concat());
    env.ok(&[gone, "entry", "status", "e6", "--", DONE]);
    acting(&["fog", "add", "Does it scale?"]);
    env.ok(&[other, "fog", "add", "Theirs?"]);
    env.ok(&[other, "fog", "dismiss", "f2", "--reason", "x"]);
    env.ok(&[other, "entry", "status", "e3", "--", DONE]);
    for name in [OTHER, DELETED] {
        env.run(&["session", "close", "--", name]);
        acknowledge(&env, name);
        env.ok(&["session", "close", "--", name]);
    }
    env.ok(&[
        "session",
        "delete",
        "--reason",
        "x",
        "--user-said",
        "Yes.",
        "--",
        DELETED,
    ]);
    env.sql("UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 4");
    env
}

/// [`Env::ack_pending`] for a session whose name may start with `-`.
fn acknowledge(env: &Env, session: &str) {
    let session = &flagged("session", session);
    let listed = env.json(&[session, "instructions", "pending"]);
    for pending in listed["data"]["pending_instructions"].as_array().unwrap() {
        let id = pending["id"].as_str().unwrap();
        env.ok(&[session, "instructions", "ack", id]);
    }
}

/// Marks every item of every checkpoint settled, whatever it asks.
fn settle_everything(env: &Env) {
    env.sql(
        "UPDATE checkpoint_items SET outcome = 'none', settled_at = '2026-01-01T00:00:00Z' WHERE settled_at IS NULL;
         UPDATE checkpoints SET settled_at = '2026-01-01T00:00:00Z' WHERE settled_at IS NULL;",
    );
}

/// `command` run by a shell where `orcnotes` is the built CLI, on a copy of
/// `env`'s data.
fn run_on_a_copy(env: &Env, dir: &Path, printed: &str) -> Ran {
    let copy = tempfile::tempdir().unwrap();
    copy_folder(&env.data, copy.path());
    // After `--`, a session's placeholder stands for one that starts with `-`.
    let command = printed
        .replace("<name>...", "<name>")
        .replace("-- <name>", &format!("-- {}", shell_word(SESSION)));
    let output = std::process::Command::new("/bin/sh")
        .args(["-c", &filled(&command, placeholder)])
        .current_dir(dir)
        .env_clear()
        .env("HOME", env.home())
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env("PATH", &env.bin)
        .env("ORCNOTES_DATA_DIR", copy.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!dir.join("ran").exists(), "ran: {command}");
    let code = stderr
        .lines()
        .find_map(|line| line.strip_prefix("REFUSED "))
        .and_then(|line| line.split([':', '.']).next())
        .unwrap_or_default()
        .to_owned();
    Ran {
        command: printed.to_owned(),
        code,
        of_a_copy: String::from_utf8_lossy(&output.stdout).contains("read-only copy"),
    }
}

/// Copies what the folder `from` holds into `to`, but the locks.
fn copy_folder(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let into = to.join(entry.file_name());
        if entry.path().is_dir() {
            std::fs::create_dir(&into).unwrap();
            copy_folder(&entry.path(), &into);
        } else if entry.path().extension().is_none_or(|kind| kind != "lock") {
            std::fs::copy(entry.path(), into).unwrap();
        }
    }
}
