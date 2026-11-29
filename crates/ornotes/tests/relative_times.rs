mod support;

use support::Env;

// Text output shows how long ago something happened, so agents can judge
// staleness at a glance; `--json` keeps the stored timestamps (issue #7).
mod given_a_session_with_a_changed_entry {
    use super::*;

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
        env.write(&["entry", "status", "e1", "doing"]);
        env
    }

    #[test]
    fn when_entries_are_listed_then_times_show_as_ages() {
        let text = setup().ok(&["entry", "list"]).stdout;

        assert!(shows_ages(&text), "{text}");
    }

    #[test]
    fn when_sessions_are_listed_then_times_show_as_ages() {
        let text = setup().ok(&["session", "list"]).stdout;

        assert!(shows_ages(&text), "{text}");
    }

    #[test]
    fn when_changes_are_listed_then_times_show_as_ages() {
        let text = setup().ok(&["changes", "--since", "1h"]).stdout;

        assert!(shows_ages(&text), "{text}");
    }

    #[test]
    fn when_an_entrys_history_is_listed_then_times_show_as_ages() {
        let text = setup().ok(&["entry", "history", "e1"]).stdout;

        assert!(shows_ages(&text), "{text}");
    }

    #[test]
    fn when_an_entry_is_shown_then_times_show_as_ages() {
        let text = setup().ok(&["entry", "show", "e1"]).stdout;

        assert!(shows_ages(&text), "{text}");
    }

    #[test]
    fn when_an_entry_reference_is_shown_then_times_show_as_ages() {
        let env = setup();
        let reference = env.json(&["link", "entry", "e1"])["data"]["reference"]
            .as_str()
            .unwrap()
            .to_owned();

        let text = env.ok(&["show", &reference]).stdout;

        assert!(shows_ages(&text), "{text}");
    }

    #[test]
    fn when_entries_are_listed_with_json_then_times_stay_timestamps() {
        let envelope = setup().json(&["entry", "list"]);

        let updated = envelope["data"]["entries"][0]["updated_at"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(has_clock_time(&updated), "{updated}");
    }
}

/// Whether text shows a relative age and no clock time.
fn shows_ages(text: &str) -> bool {
    text.contains(" ago") && !has_clock_time(text)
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
