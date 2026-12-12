//! The setup prompt command (FR-046): the core's text for the options the
//! page sends, which only builds text. The dev fixtures' sample prompts are
//! the core's own, so the browser preview can't drift from the app. The
//! fixtures stand for macOS, the platform they report unless asked, so they
//! hold the prompt macOS's delivery gives, whichever system runs the tests.

use orcnotes_core::harness::BUILT_IN;
use orcnotes_core::setup_prompt::{SetupOptions, setup_prompt_for};
use orcnotes_core::updates::Delivery;
use orcnotes_desktop::commands::{self, SetupArgs};
use serde_json::{Map, Value};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../src/lib/api/fixtures/setup-prompts.json"
);

/// The core's prompt on macOS for every harness, with and without the
/// repository rule, keyed `<harness>` and `<harness>+rule`.
fn core_prompts() -> Value {
    let mut prompts = Map::new();
    for (harness, _) in BUILT_IN {
        for rule in [false, true] {
            let key = if rule {
                format!("{harness}+rule")
            } else {
                harness.to_owned()
            };
            let options = SetupOptions {
                harness: harness.to_owned(),
                repository_rule: rule,
                ..Default::default()
            };
            prompts.insert(
                key,
                setup_prompt_for(&options, Delivery::AppUpdater)
                    .unwrap()
                    .into(),
            );
        }
    }
    Value::Object(prompts)
}

mod given_the_page_s_options {
    use super::*;

    #[test]
    fn when_codex_and_a_session_are_chosen_then_the_prompt_starts_that_session_in_codex() {
        let result = commands::setup_prompt(&SetupArgs {
            harness: "codex".to_owned(),
            session: Some("lead".to_owned()),
            ..Default::default()
        })
        .unwrap();
        assert!(
            result["prompt"]
                .as_str()
                .unwrap()
                .contains("session start lead --harness codex")
        );
    }

    #[test]
    fn when_the_harness_is_unknown_then_it_is_refused() {
        let error = commands::setup_prompt(&SetupArgs {
            harness: "cursor".to_owned(),
            ..Default::default()
        })
        .unwrap_err();
        assert_eq!(error.code, "HARNESS_UNKNOWN");
    }
}

mod given_the_dev_fixtures_sample_prompts {
    use super::*;

    /// Run with `ORCNOTES_WRITE_FIXTURES=1` to rewrite the file after the
    /// core's text changes, then `task fmt` to format it.
    #[test]
    fn then_they_are_the_core_s_text() {
        let expected = core_prompts();
        if std::env::var_os("ORCNOTES_WRITE_FIXTURES").is_some() {
            let text = serde_json::to_string_pretty(&expected).unwrap() + "\n";
            std::fs::write(FIXTURE, text).unwrap();
        }
        let actual: Value =
            serde_json::from_str(&std::fs::read_to_string(FIXTURE).unwrap()).unwrap();
        assert_eq!(actual, expected);
    }
}
