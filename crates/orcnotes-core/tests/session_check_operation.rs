//! `session.check`'s body is typed: its answer is one of `have-all`,
//! `missing`, or `reload`, and only `missing` names instructions, at least
//! one (retro-findings FR-131).

use orcnotes_core::sync::operation::{CheckAnswer, SessionCheck};
use serde_json::json;

fn parse(body: serde_json::Value) -> Result<SessionCheck, serde_json::Error> {
    serde_json::from_value(body)
}

mod given_a_session_check_body {
    use super::*;

    #[test]
    fn when_it_answers_have_all_with_no_instructions_then_it_parses() {
        let parsed = parse(json!({"answer": "have-all", "missing": []})).unwrap();
        assert_eq!(parsed.answer, CheckAnswer::HaveAll);
    }

    #[test]
    fn when_it_answers_missing_with_one_instruction_then_it_parses() {
        let parsed = parse(json!({
            "answer": "missing",
            "missing": [{"gid": "g1", "was": "i3"}]
        }))
        .unwrap();
        assert_eq!(parsed.missing.len(), 1);
    }

    #[test]
    fn when_its_answer_is_unknown_then_it_fails_to_parse() {
        assert!(parse(json!({"answer": "some", "missing": []})).is_err());
    }

    #[test]
    fn when_it_answers_missing_with_no_instructions_then_it_fails_to_parse() {
        assert!(parse(json!({"answer": "missing", "missing": []})).is_err());
    }

    #[test]
    fn when_it_answers_reload_naming_an_instruction_then_it_fails_to_parse() {
        assert!(
            parse(json!({
                "answer": "reload",
                "missing": [{"gid": "g1", "was": "i3"}]
            }))
            .is_err()
        );
    }
}
