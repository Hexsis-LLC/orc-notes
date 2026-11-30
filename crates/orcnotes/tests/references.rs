mod support;

use support::Env;

/// Entry e1 with three versions, in session s1.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Plan",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--body",
        "one\n",
    ]);
    env.write(&["entry", "edit", "e1", "--body", "two\n"]);
    env.write(&["entry", "status", "e1", "doing"]);
    env
}

fn link(env: &Env, args: &[&str]) -> String {
    let mut all = vec!["--json", "link"];
    all.extend_from_slice(args);
    env.run(&all).json()["data"]["reference"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn show_outside(env: &Env, reference: &str) -> support::Run {
    env.run_with(&env.outside(), &["--json", "show", reference], &[])
}

mod given_an_entry_with_three_versions {
    use super::*;

    #[test]
    fn when_a_workspace_reference_is_built_then_it_names_the_workspace() {
        assert_eq!(link(&setup(), &["workspace"]), "orcnotes://repo");
    }

    #[test]
    fn when_an_entry_reference_is_opened_outside_the_repository_then_it_shows_the_entry() {
        let env = setup();
        let reference = link(&env, &["entry", "e1"]);

        assert_eq!(
            show_outside(&env, &reference).json()["data"]["entry"]["title"],
            "Plan"
        );
    }

    #[test]
    fn when_a_version_reference_is_opened_then_it_shows_that_version() {
        let env = setup();
        let reference = link(&env, &["entry", "e1", "--version", "1"]);

        assert_eq!(
            show_outside(&env, &reference).json()["data"]["version"]["snapshot"]["body"],
            "one\n"
        );
    }

    #[test]
    fn when_a_comparison_reference_is_opened_then_it_shows_the_comparison() {
        let env = setup();
        let reference = link(&env, &["compare", "e1", "1", "3"]);

        assert_eq!(reference, "orcnotes://repo/entry/e1/compare/1..3");
        assert_eq!(
            show_outside(&env, &reference).json()["data"]["diff"]["to"],
            3
        );
    }

    #[test]
    fn when_a_session_reference_is_opened_then_it_shows_the_session() {
        let env = setup();
        let reference = link(&env, &["session", "s1"]);

        assert_eq!(
            show_outside(&env, &reference).json()["data"]["session"]["name"],
            "s1"
        );
    }

    #[test]
    fn when_a_view_reference_is_opened_then_it_shows_the_matching_entries() {
        let env = setup();
        let reference = link(&env, &["view", "--group", "in_progress"]);

        assert_eq!(
            show_outside(&env, &reference).json()["data"]["entries"][0]["id"],
            "e1"
        );
    }

    #[test]
    fn when_a_workspace_reference_is_opened_then_it_shows_the_workspace() {
        let env = setup();

        assert_eq!(
            show_outside(&env, "orcnotes://repo").json()["data"]["workspace"]["name"],
            "repo"
        );
    }

    #[test]
    fn when_a_reference_to_a_missing_version_is_built_then_it_exits_1() {
        let env = setup();

        assert_eq!(env.run(&["link", "entry", "e1", "--version", "9"]).code, 1);
    }
}

mod given_a_malformed_or_missing_reference {
    use super::*;

    #[test]
    fn when_a_malformed_reference_is_shown_then_it_exits_1_as_invalid() {
        let env = setup();

        let run = show_outside(&env, "orcnotes://repo/nonsense");

        assert_eq!(
            (run.code, run.json()["error"]["code"].clone()),
            (1, "INVALID_REFERENCE".into())
        );
    }

    #[test]
    fn when_a_reference_to_a_missing_entry_is_shown_then_it_exits_1_as_not_found() {
        let env = setup();

        let run = show_outside(&env, "orcnotes://repo/entry/e99");

        assert_eq!(
            (run.code, run.json()["error"]["code"].clone()),
            (1, "ENTRY_NOT_FOUND".into())
        );
    }
}
