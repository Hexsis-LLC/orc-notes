//! `orcnotes entry human-note --template` prints the note to fill in: the six
//! headings, each with its guidance (`agent-paper-cuts` FR-044).

mod support;

use orcnotes_core::note_shape::{self, HEADINGS};
use serde_json::json;
use support::{Env, Run};

const TEMPLATE: [&str; 3] = ["entry", "human-note", "--template"];

mod given_a_folder_with_no_workspace {
    use super::*;

    fn run(args: &[&str]) -> Run {
        let env = Env::without_skill();
        env.run_with(&env.outside(), args, &[])
    }

    #[test]
    fn when_the_template_is_asked_for_then_it_prints_each_heading_in_order() {
        let run = run(&TEMPLATE);
        let headings: Vec<&str> = run
            .stdout
            .lines()
            .filter_map(|line| line.strip_prefix("## "))
            .collect();
        assert_eq!((run.code, headings.as_slice()), (0, HEADINGS.as_slice()));
    }

    #[test]
    fn when_it_is_asked_for_as_json_then_data_holds_the_same_text() {
        let text = run(&TEMPLATE).stdout;
        let json = run(&["--json", "entry", "human-note", "--template"]).json();
        assert_eq!(json["data"], json!({ "template": text.trim_end() }));
    }
}

mod given_a_session_with_an_entry {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env
    }

    /// Gives `note` to e1 from a file, as an agent does.
    fn set(env: &Env, note: &str) -> Run {
        let path = env.root.path().join("note.md");
        std::fs::write(&path, note).unwrap();
        let path = path.to_string_lossy();
        env.run(&[
            "--json",
            "--session",
            "s1",
            "entry",
            "status",
            "e1",
            "needs-human",
            "--human-note-file",
            &path,
        ])
    }

    #[test]
    fn when_the_printed_template_is_given_as_it_is_then_it_is_refused() {
        let env = setup();
        let run = set(&env, &env.ok(&TEMPLATE).stdout);
        assert_eq!(run.json()["error"]["code"], "HUMAN_NOTE_INVALID");
    }

    /// Its first comment says how to fill it in; each other line of
    /// guidance is where a section's text goes.
    #[test]
    fn when_the_printed_template_is_filled_in_then_it_is_accepted() {
        let env = setup();
        let template = env.ok(&TEMPLATE).stdout;
        let filled: Vec<&str> = template
            .lines()
            .skip(1)
            .map(|line| match line.starts_with("<!--") {
                true => "What the person reads.",
                false => line,
            })
            .collect();
        assert_eq!(set(&env, &filled.join("\n")).code, 0);
    }

    #[test]
    fn when_the_text_goes_under_each_comment_then_it_is_refused() {
        let env = setup();
        let template = env.ok(&TEMPLATE).stdout;
        let under = template.replace("-->\n", "-->\n\nWhat the person reads.\n");
        assert_eq!(
            set(&env, &under).json()["error"]["code"],
            "HUMAN_NOTE_INVALID"
        );
    }

    /// The refusal, as text, of the template with text under each comment and
    /// `without` left out.
    fn text_under_each_comment(without: &str) -> String {
        let env = setup();
        let note = env
            .ok(&TEMPLATE)
            .stdout
            .replace("-->\n", "-->\n\nWhat the person reads.\n")
            .replace(without, "");
        let set = ["entry", "human-note", "set", "e1", "--text", &note];
        env.run(&[&["--session", "s1"], &set[..]].concat()).stderr
    }

    mod when_only_its_comments_are_left {
        use super::*;

        #[test]
        fn then_the_refusal_names_each_once() {
            let stderr = text_under_each_comment("\u{0}");
            let counts: Vec<usize> = note_shape::TEMPLATE
                .lines()
                .filter(|line| line.starts_with("<!--"))
                .map(|comment| stderr.matches(comment).count())
                .collect();
            assert_eq!(counts, [1; 7], "{stderr}");
        }

        #[test]
        fn then_the_refusal_doesnt_print_the_template() {
            let stderr = text_under_each_comment("\u{0}");
            assert!(!stderr.contains("## Options"), "{stderr}");
        }
    }

    #[test]
    fn when_a_heading_is_missing_too_then_the_refusal_prints_the_template() {
        let stderr = text_under_each_comment("## Options\n");
        assert!(stderr.contains(note_shape::TEMPLATE), "{stderr}");
    }

    /// Each argument the command takes elsewhere, and each global one that
    /// names what to read.
    #[test]
    fn when_another_argument_goes_with_it_then_it_is_refused() {
        let env = setup();
        for other in [
            &["e1"] as &[&str],
            &["--version", "1"],
            &["--session", "s1"],
            &["--workspace", "repo"],
            &["--machine", "pc"],
            &["--for", "i1"],
            &["set", "e1", "--text", "x"],
        ] {
            let run = env.run(&[&TEMPLATE, other].concat());
            assert_ne!(run.code, 0, "{other:?}: {}", run.stdout);
        }
    }

    #[test]
    fn when_neither_it_nor_an_entry_is_given_then_it_is_a_usage_error() {
        assert_eq!(setup().run(&["entry", "human-note"]).code, 2);
    }

    /// The refusals of a change to an entry, of an edit that keeps it there,
    /// and of a workflow change. (`entry adopt` takes no note.)
    #[test]
    fn when_a_note_is_required_then_the_refusal_names_the_template() {
        let env = setup();
        env.ack_pending("s1");
        let named = |args: &[&str]| {
            let run = env.run(&[&["--json", "--session", "s1"], args].concat());
            let error = run.json()["error"].clone();
            assert_eq!(error["code"], "HUMAN_NOTE_REQUIRED", "{error}");
            let message = error["message"].as_str().unwrap();
            message.contains("`orcnotes entry human-note --template`")
        };
        let status = named(&["entry", "status", "e1", "needs-human"]);
        let workflow = named(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--needs-human",
        ]);
        env.write(&[
            "entry",
            "status",
            "e1",
            "needs-human",
            "--human-note",
            &support::noted("Pick one."),
        ]);
        let edit = named(&["entry", "edit", "e1", "--append", "More."]);
        assert_eq!((status, workflow, edit), (true, true, true));
    }
}

mod given_the_help_of_a_command_that_takes_a_note {
    use super::*;

    fn help(args: &[&str]) -> String {
        Env::without_skill()
            .ok(&[args, &["--help"]].concat())
            .stdout
    }

    #[test]
    fn then_human_note_and_human_note_file_name_the_template() {
        let help = help(&["entry", "status"]);
        assert_eq!(
            help.matches("entry human-note --template").count(),
            2,
            "{help}"
        );
    }

    #[test]
    fn then_human_notes_names_the_template() {
        let help = help(&["workflow", "status", "set"]);
        assert!(help.contains("entry human-note --template"), "{help}");
    }

    #[test]
    fn then_human_note_set_names_the_template() {
        let help = help(&["entry", "human-note", "set"]);
        assert!(help.contains("entry human-note --template"), "{help}");
    }
}
