mod support;

use support::{Env, instruction_texts, noted};

/// Session s1 with the entry e1.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env
}

mod given_a_session_with_an_entry {
    use super::*;

    #[test]
    fn when_a_line_is_logged_then_the_text_names_the_session_the_line_and_its_entry() {
        let env = setup();

        let text = env
            .ok(&[
                "--session",
                "s1",
                "log",
                "add",
                "Approved e1",
                "--entry",
                "e1",
            ])
            .stdout;

        assert!(text.contains("Logged in s1: Approved e1  (e1)"), "{text}");
    }

    mod when_a_line_is_logged_without_a_session {
        use super::*;

        fn act() -> support::Run {
            setup().run(&["--json", "log", "add", "Approved e1"])
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().code, 1);
        }

        #[test]
        fn then_it_is_refused_as_session_required() {
            assert_eq!(act().json()["error"]["code"], "SESSION_REQUIRED");
        }
    }

    #[test]
    fn when_the_log_is_listed_with_a_limit_of_0_then_it_exits_2() {
        assert_eq!(setup().run(&["log", "--limit", "0"]).code, 2);
    }
}

/// Session s1 has logged `first` and then `second`.
fn two_lines() -> Env {
    let env = setup();
    env.write(&["log", "add", "first"]);
    env.write(&["log", "add", "second"]);
    env
}

mod given_a_session_log_with_two_lines {
    use super::*;

    mod when_the_log_is_listed {
        use super::*;

        fn act() -> String {
            two_lines().ok(&["log"]).stdout
        }

        #[test]
        fn then_the_newest_line_comes_last() {
            let text = act();
            let first = text.find("first").expect("the log shows `first`");
            let second = text.find("second").expect("the log shows `second`");
            assert!(first < second, "{text}");
        }

        #[test]
        fn then_times_show_as_ages() {
            let text = act();
            assert!(text.contains(" ago") && !has_clock_time(&text), "{text}");
        }
    }

    #[test]
    fn when_the_log_is_listed_with_json_then_times_stay_timestamps() {
        let envelope = two_lines().json(&["log"]);

        let written = envelope["data"]["log_lines"][0]["written_at"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(has_clock_time(&written), "{written}");
    }

    #[test]
    fn when_the_log_is_listed_with_a_limit_of_1_then_it_says_one_earlier_line_was_left_out() {
        let text = two_lines().ok(&["log", "--limit", "1"]).stdout;

        assert!(text.contains("1 earlier line left out"), "{text}");
    }
}

/// Session s1, its start instructions acknowledged, with a global
/// instruction due every second write.
fn every_second_write() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&[
        "instructions",
        "add",
        "Every second write.",
        "--layer",
        "global",
        "--cadence",
        "every:2",
    ]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env.ack_pending("s1");
    env
}

mod given_an_instruction_due_every_second_write {
    use super::*;

    #[test]
    fn when_a_second_line_is_logged_then_the_instruction_is_due() {
        let env = every_second_write();
        env.write(&["log", "add", "first"]);

        let envelope = env.write(&["log", "add", "second"]);

        assert!(instruction_texts(&envelope).contains(&"Every second write.".to_owned()));
    }
}

/// Session s1 with the question e2 asked of the user, so it waits on the
/// human, and the log line `Merged #12`.
fn session_to_resume() -> Env {
    let env = setup();
    env.write(&[
        "entry",
        "add",
        "Which colour?",
        "--workflow",
        "question",
        "--status",
        "open",
    ]);
    env.write(&[
        "entry",
        "status",
        "e2",
        "asked",
        "--human-note",
        &noted("Pick a colour."),
    ]);
    env.write(&["log", "add", "Merged #12"]);
    env
}

mod given_a_session_with_a_log_line_and_an_entry_waiting_on_the_human {
    use super::*;

    mod when_it_is_resumed {
        use super::*;

        fn act() -> String {
            session_to_resume()
                .ok(&["session", "resume", "s1", "--harness", "claude-code"])
                .stdout
        }

        #[test]
        fn then_its_recent_log_shows_the_line() {
            let text = act();
            assert!(
                section(&text, "Recent log:").contains("Merged #12"),
                "{text}"
            );
        }

        #[test]
        fn then_its_waiting_on_the_human_section_lists_the_entry() {
            let text = act();
            assert!(
                section(&text, "Waiting on the human:").contains("e2"),
                "{text}"
            );
        }
    }
}

const SKILL: &str = include_str!("../../../skills/orcnotes/SKILL.md");

// The skill must teach the session log in the same change as the CLI.
mod given_the_repository_skill {
    use super::*;

    #[test]
    fn then_its_session_log_section_names_log_add_and_log() {
        let text = skill_section("## Session log");
        assert!(text.contains("`orcnotes log add") && text.contains("`orcnotes log`"));
    }

    #[test]
    fn then_its_start_steps_say_to_log_with_log_add() {
        assert!(skill_section("## Start of every agent conversation").contains("orcnotes log add"));
    }
}

/// The indented lines under a heading in text output, up to the next
/// unindented line.
fn section(text: &str, heading: &str) -> String {
    text.lines()
        .skip_while(|line| *line != heading)
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text of a `## ` section of the skill, up to the next one.
fn skill_section(heading: &str) -> &'static str {
    let start = SKILL.find(heading).expect("the skill has the section");
    let rest = &SKILL[start + heading.len()..];
    &rest[..rest.find("\n## ").unwrap_or(rest.len())]
}

/// Whether text holds a clock time such as `20:46:23`, as a stored timestamp
/// does.
fn has_clock_time(text: &str) -> bool {
    text.as_bytes().windows(8).any(|w| {
        let digit = |i: usize| w[i].is_ascii_digit();
        digit(0)
            && digit(1)
            && w[2] == b':'
            && digit(3)
            && digit(4)
            && w[5] == b':'
            && digit(6)
            && digit(7)
    })
}
