//! Every read takes `--session`: one that has no use for it checks that the
//! session exists and prints what it prints without it, one that filters by
//! it or reads that session goes on doing so, and a command that neither
//! reads nor acts in a session still refuses it (agent-paper-cuts FR-050,
//! AC-050). The commands are sorted here by the spec's text, and each must be
//! in one list.

mod support;

use clap::CommandFactory;
use orcnotes::cli::Cli;
use std::collections::BTreeSet;
use std::path::Path;
use support::sync_service::SyncService;
use support::{Env, Run};

/// The reads that have no use for a session: their path, and what else they
/// need.
const CHECKED: [(&str, &str); 23] = [
    ("workspace list", ""),
    ("workspace show", ""),
    ("session list", ""),
    ("session show", "beta"),
    ("instructions list", ""),
    ("workflow list", ""),
    ("workflow show", "work"),
    ("entry show", "e1"),
    ("entry transitions", "e1"),
    ("entry history", "e1"),
    ("entry diff", "e1 1 2"),
    ("entry human-note", "e1"),
    ("fog history", "f1"),
    ("map", "--entry e1"),
    ("friction list", ""),
    ("friction show", "x:slow"),
    ("friction policy", ""),
    ("friction policy history", ""),
    ("link workspace", ""),
    ("link session", "beta"),
    ("link entry", "e1"),
    ("link compare", "e1 1 2"),
    ("harness list", ""),
];

/// Two more, which don't read a copy with `--machine` as the others do: a
/// reference names its own machine, and `i1` is each machine's own.
const CHECKED_HERE: [(&str, &str); 2] = [
    ("link instruction", "i1"),
    ("show", "orcnotes://repo/entry/e1"),
];

/// The reads that print only the session's work.
const FILTERS: [(&str, &str); 7] = [
    ("entry list", ""),
    ("fog list", ""),
    ("map", ""),
    ("changes", "--since 1h"),
    ("waiting", ""),
    ("log", ""),
    ("link view", ""),
];

/// The reads of one session, which need its name.
const OF_A_SESSION: [&str; 7] = [
    "instructions",
    "instructions pending",
    "retro",
    "retro list",
    "checkpoint show",
    "checkpoint list",
    "session check",
];

/// The commands that neither read nor act in the session the flag names.
const REFUSED: [(&str, &str); 26] = [
    ("init", ""),
    ("workspace link", "other --reason x"),
    ("workspace unlink", "--reason x"),
    ("workspace delete", "repo"),
    ("session start", "new --harness claude-code"),
    ("session resume", "beta --harness claude-code"),
    ("session close", "beta"),
    ("session reopen", "beta --reason x"),
    ("session delete", "beta --reason x"),
    ("session restore", "gone --reason x"),
    ("session keep", "beta --reason x"),
    ("entry merge", "e1 --into e2 --reason x"),
    ("entry unmerge", "e1 --reason x"),
    // It reads nothing, and goes with no other argument (FR-044).
    ("entry human-note", "--template"),
    ("skills install", "--all"),
    ("skills status", ""),
    ("skills ack", ""),
    ("skills remove", "--all"),
    ("update", ""),
    ("update checks", "off"),
    ("sync connect", "http://127.0.0.1:1 --token x"),
    ("sync status", ""),
    ("sync disconnect", "--reason x"),
    ("sync now", ""),
    ("machine add", "vps --reason x"),
    ("harness add", "pi --name Pi"),
];

/// The session writes, which act in the session the flag names.
const WRITES: [&str; 51] = [
    "workspace rename",
    "workspace set",
    "instructions add",
    "instructions edit",
    "instructions remove",
    "instructions ack",
    "workflow create",
    "workflow rename",
    "workflow delete",
    "workflow status add",
    "workflow status rename",
    "workflow status set",
    "workflow status merge",
    "workflow status remove",
    "workflow transition add",
    "workflow transition set",
    "workflow transition remove",
    "workflow move-entries",
    "entry add",
    "entry edit",
    "entry adopt",
    "entry status",
    "entry workflow",
    "entry move",
    "entry next",
    "entry touch",
    "entry delete",
    "entry keep-finished",
    "entry restore",
    "entry reopen",
    "entry human-note set",
    "entry checklist add",
    "entry checklist tick",
    "entry checklist waive",
    "entry deadline set",
    "entry deadline clear",
    "entry link",
    "entry unlink",
    "fog add",
    "fog edit",
    "fog promote",
    "fog move",
    "fog dismiss",
    "log add",
    "friction add",
    "friction settle",
    "friction policy set",
    "friction policy clear",
    "retro record",
    "checkpoint run",
    "checkpoint settle",
];

mod given_every_command {
    use super::*;

    // A command added to the tree has to be put in a list here.
    #[test]
    fn then_each_is_in_a_list() {
        let listed: BTreeSet<&str> = CHECKED
            .iter()
            .chain(&CHECKED_HERE)
            .chain(&FILTERS)
            .chain(&REFUSED)
            .map(|(path, _)| *path)
            .chain(OF_A_SESSION)
            .chain(WRITES)
            .collect();
        let missing: Vec<String> = paths()
            .into_iter()
            .filter(|path| !listed.contains(path.as_str()))
            .collect();
        assert_eq!(missing, Vec::<String>::new());
    }

    #[test]
    fn then_the_help_of_each_read_says_what_the_flag_does_there() {
        let env = Env::without_skill();
        let checked = CHECKED.iter().chain(&CHECKED_HERE);
        let checked = checked.filter(|(path, _)| *path != "map");
        let filters = FILTERS.iter().filter(|(path, _)| *path != "map");
        let expected = checked
            .map(|(path, _)| (*path, "Only checked to exist"))
            .chain(filters.map(|(path, _)| (*path, "Only this session's")))
            .chain(OF_A_SESSION.map(|path| (path, "The session to read")))
            .chain([("map", "Only this session's"), ("map", "with --entry")]);
        let wrong: Vec<&str> = expected
            .filter(|(path, says)| {
                let help = env.ok(&[&words(path)[..], &["--help"]].concat()).stdout;
                let (_, flag) = help.split_once("--session <NAME>").unwrap();
                let (flag, _) = flag.split_once("--for <").unwrap();
                !flag.contains(says)
            })
            .map(|(path, _)| path)
            .collect();
        assert_eq!(wrong, Vec::<&str>::new());
    }
}

mod given_two_sessions_and_a_deleted_one {
    use super::*;

    #[test]
    fn when_a_read_with_no_use_for_it_names_a_session_then_it_prints_what_it_prints_without() {
        let env = setup();
        let wrong = wrong(CHECKED.iter().chain(&CHECKED_HERE), |args| {
            same_with_session(&env, &env.repo, args, "alpha")
        });
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn when_a_read_names_a_session_that_isnt_there_then_it_is_refused_with_session_not_found() {
        let env = setup();
        let reads = CHECKED.iter().chain(&CHECKED_HERE).chain(&FILTERS);
        let one = OF_A_SESSION.map(|path| (path, ""));
        let wrong = wrong(reads.chain(&one), |args| {
            // Another spelling isn't that session either.
            ["nobody", "gone", "Alpha"].iter().all(|name| {
                let run = env.run(&[args, &["--session", name]].concat());
                refused_with(&run, "SESSION_NOT_FOUND")
            })
        });
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn when_a_read_filters_by_a_session_then_it_prints_only_that_sessions_work() {
        let env = setup();
        let lists = FILTERS.iter().filter(|(path, _)| *path != "link view");
        let wrong = wrong(lists, |args| {
            let all = env.ok(args).stdout;
            let alphas = env.ok(&[args, &["--session", "alpha"]].concat()).stdout;
            let named = |text: &str| ["Alpha", "Beta"].map(|name| text.contains(name));
            named(&all) == [true, true] && named(&alphas) == [true, false]
        });
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn when_a_view_is_linked_with_a_session_then_the_reference_holds_it() {
        let run = setup().ok(&["link", "view", "--session", "alpha"]);
        assert!(run.stdout.contains("session=alpha"), "{}", run.stdout);
    }

    #[test]
    fn when_a_read_of_a_session_names_one_then_it_reads_that_one() {
        let env = setup();
        let reads = OF_A_SESSION.map(|path| (path, ""));
        let wrong = wrong(&reads, |args| {
            let read = env.ok(&[args, &["--session", "beta"]].concat()).stdout;
            let read = read.to_lowercase();
            read.contains("beta") && !read.contains("alpha")
        });
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn when_a_command_that_neither_reads_nor_acts_in_it_names_one_then_it_is_refused() {
        let env = setup();
        let wrong = wrong(&REFUSED, |args| {
            let run = env.run(&[args, &["--session", "alpha"]].concat());
            refused_with(&run, "INVALID_INPUT")
        });
        assert_eq!(wrong, Vec::<String>::new());
    }
}

mod given_a_folder_with_no_workspace {
    use super::*;

    #[test]
    fn when_a_read_that_needs_none_names_a_session_then_it_is_refused_with_not_in_workspace() {
        let env = setup();
        let args = ["harness", "list", "--session", "alpha"];
        let run = env.run_with(&env.outside(), &args, &[]);
        assert!(refused_with(&run, "NOT_IN_WORKSPACE"), "{run:?}");
    }

    #[test]
    fn when_a_reference_is_shown_with_a_session_of_its_workspace_then_it_is_shown() {
        let env = setup();
        let args = ["show", "orcnotes://repo/entry/e1"];
        assert!(same_with_session(&env, &env.outside(), &args, "alpha"));
    }

    #[test]
    fn when_a_reference_is_shown_with_a_made_up_session_then_it_is_refused() {
        let env = setup();
        let args = ["show", "orcnotes://repo/entry/e1", "--session", "nobody"];
        let run = env.run_with(&env.outside(), &args, &[]);
        assert!(refused_with(&run, "SESSION_NOT_FOUND"), "{run:?}");
    }
}

mod given_a_checkout_whose_workspace_was_deleted {
    use super::*;

    /// [`super::setup`], and the checkout of its other workspace `old`, which
    /// the user deleted.
    fn setup() -> (Env, std::path::PathBuf) {
        let env = super::setup();
        let old = env.root.path().join("old");
        std::fs::create_dir_all(old.join(".git")).unwrap();
        let made = env.run_with(&old, &["init"], &[]);
        assert_eq!(made.code, 0, "{made:?}");
        let mut store = orcnotes_core::Store::open(&env.data).unwrap();
        orcnotes_core::deletion::delete(&mut store, "old").unwrap();
        (env, old)
    }

    #[test]
    fn when_a_reference_is_shown_with_a_session_of_its_workspace_then_it_is_shown() {
        let (env, old) = setup();
        let args = ["show", "orcnotes://repo/entry/e1"];
        assert!(same_with_session(&env, &old, &args, "alpha"));
    }

    #[test]
    fn when_a_reference_is_shown_with_a_made_up_session_then_it_is_refused() {
        let (env, old) = setup();
        let args = ["show", "orcnotes://repo/entry/e1", "--session", "nobody"];
        let run = env.run_with(&old, &args, &[]);
        assert!(refused_with(&run, "SESSION_NOT_FOUND"), "{run:?}");
    }

    #[test]
    fn when_a_read_of_that_workspace_names_a_session_then_it_is_refused_as_deleted() {
        let (env, old) = setup();
        let args = ["entry", "show", "e1", "--session", "alpha"];
        let run = env.run_with(&old, &args, &[]);
        assert!(refused_with(&run, "WORKSPACE_DELETED"), "{run:?}");
    }
}

mod given_another_machines_copy {
    use super::*;

    const COPY: [&str; 4] = ["--workspace", "repo", "--machine", "mac"];

    /// The pc, which holds the mac's `repo` as a copy and its own `notes`,
    /// where its session `gamma` is.
    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let mac = super::setup();
        connect(&service, &mac, "mac");
        let pc = Env::new();
        let notes = ["--workspace", "notes"];
        for args in [
            &["init"] as &[&str],
            &["session", "start", "gamma", "--harness", "claude-code"],
        ] {
            let run = pc.run_with(&pc.outside(), &[args, &notes].concat(), &[]);
            assert_eq!(run.code, 0, "{run:?}");
        }
        connect(&service, &pc, "pc");
        (service, pc)
    }

    #[test]
    fn when_a_read_names_a_session_of_the_copy_then_it_prints_what_it_prints_without() {
        let (_service, pc) = setup();
        let wrong = wrong(&CHECKED, |args| {
            let args = [args, &COPY].concat();
            same_with_session(&pc, &pc.outside(), &args, "alpha")
        });
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn when_a_read_names_this_machines_own_session_then_it_is_refused_with_session_not_found() {
        let (_service, pc) = setup();
        let wrong = wrong(&CHECKED, |args| {
            let args = [args, &COPY, &["--session", "gamma"]].concat();
            let run = pc.run_with(&pc.outside(), &args, &[]);
            refused_with(&run, "SESSION_NOT_FOUND")
        });
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn when_a_reference_to_the_copy_is_shown_with_a_session_of_either_then_it_is_shown() {
        let (_service, pc) = setup();
        let args = [
            "show",
            "orcnotes://mac@repo/entry/e1",
            "--workspace",
            "notes",
        ];
        let shown =
            ["alpha", "gamma"].map(|name| same_with_session(&pc, &pc.outside(), &args, name));
        assert_eq!(shown, [true, true]);
    }
}

/// `alpha` and `beta`, each with an entry, a fog item, a log line, an
/// instruction, and a friction key of its name or its own, and `gone`, which
/// was deleted.
fn setup() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    for (session, harness) in [("alpha", "claude-code"), ("beta", "codex")] {
        let text = format!("Read {session}'s notes.");
        let layer = ["--layer", "harness", "--harness", harness];
        let add = ["instructions", "add", &text, "--cadence", "start"];
        env.ok(&[&add[..], &layer].concat());
    }
    for (session, harness, name) in [
        ("alpha", "claude-code", "Alpha"),
        ("beta", "codex", "Beta"),
        ("gone", "codex", "Gone"),
    ] {
        env.ok(&["session", "start", session, "--harness", harness]);
        env.ack_pending(session);
        let write = |args: &[&str]| env.ok(&[&["--session", session], args].concat());
        let title = format!("{name}'s entry");
        if session == "gone" {
            continue;
        }
        write(&[
            "entry",
            "add",
            &title,
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        write(&["fog", "add", &format!("{name}'s fog")]);
        write(&["log", "add", &format!("{name}'s line"), "--no-promise"]);
    }
    for (session, id, name) in [("alpha", "e1", "Alpha"), ("beta", "e2", "Beta")] {
        let write = |args: &[&str]| env.ok(&[&["--session", session], args].concat());
        write(&["entry", "status", id, "doing"]);
        let note = support::noted(&format!("{name}'s ask."));
        let step = ["--next-step", "Answer.", "--next-by", "human"];
        let asks = ["entry", "status", id, "needs-human", "--human-note", &note];
        write(&[&asks[..], &step].concat());
    }
    for (session, key) in [("alpha", "x:slow"), ("beta", "beta:slow")] {
        env.ok(&[
            "friction",
            "add",
            "shell",
            "--key",
            key,
            "--session",
            session,
        ]);
        env.ok(&["checkpoint", "run", "--session", session]);
    }
    env.sql("UPDATE sessions SET deleted_at = '2026-01-01T00:00:00.000Z' WHERE name = 'gone'");
    env
}

fn connect(service: &SyncService, env: &Env, name: &str) {
    let (_, token) = service.add_machine(name);
    let connect = ["sync", "connect", &service.url(), "--token", &token];
    env.ok(&[&connect[..], &["--share-workspaces"]].concat());
    env.ok(&["sync", "now"]);
}

/// Whether `args` print the same with `--session name` as without, their ages
/// aside, and succeed.
fn same_with_session(env: &Env, dir: &Path, args: &[&str], name: &str) -> bool {
    let run = |args: &[&str]| {
        let run = env.run_with(dir, args, &[]);
        (
            run.code,
            without_ages(&run.stdout),
            without_ages(&run.stderr),
        )
    };
    let without = run(args);
    let with = run(&[args, &["--session", name]].concat());
    with.0 == 0 && with == without
}

/// `text` with each age in it, such as `3m ago`, written `<age> ago`: each
/// moves on by itself between two runs.
fn without_ages(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(" ago") {
        let number = before.strip_suffix(['s', 'm', 'h', 'd']).unwrap_or(before);
        let start = number.trim_end_matches(|c: char| c.is_ascii_digit());
        if number.len() < before.len() && start.len() < number.len() {
            out.push_str(start);
            out.push_str("<age>");
        } else {
            out.push_str(before);
        }
        out.push_str(" ago");
        rest = after;
    }
    out + rest
}

fn refused_with(run: &Run, code: &str) -> bool {
    run.code == 1 && run.stderr.contains(&format!("REFUSED {code}"))
}

/// The commands of `lines` that aren't `right`.
fn wrong<'a>(
    lines: impl IntoIterator<Item = &'a (&'a str, &'a str)>,
    right: impl Fn(&[&str]) -> bool,
) -> Vec<String> {
    lines
        .into_iter()
        .map(|(path, rest)| [words(path), words(rest)].concat())
        .filter(|args| !right(args))
        .map(|args| args.join(" "))
        .collect()
}

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

/// The path of every command that runs, one that needs a subcommand left
/// out.
fn paths() -> Vec<String> {
    fn walk(command: &clap::Command, path: &str, found: &mut Vec<String>) {
        if !command.is_subcommand_required_set() && !path.is_empty() {
            found.push(path.to_owned());
        }
        for sub in command.get_subcommands() {
            walk(sub, format!("{path} {}", sub.get_name()).trim(), found);
        }
    }

    let mut found = Vec::new();
    walk(&Cli::command(), "", &mut found);
    found
}
