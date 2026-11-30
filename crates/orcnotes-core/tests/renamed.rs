use orcnotes_core::renamed::{renamed_variables, rewritten_reference};
use std::ffi::OsString;

fn vars(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    pairs
        .iter()
        .map(|(name, value)| (OsString::from(name), OsString::from(value)))
        .collect()
}

mod given_an_environment_with_old_and_new_variables {
    use super::*;

    fn act() -> Vec<orcnotes_core::renamed::RenamedVariable> {
        renamed_variables(vars(&[
            ("ORNOTES_SESSION", "s1"),
            ("ORCNOTES_DATA_DIR", "/tmp/new"),
            ("ORNOTES_DATA_DIR", "/tmp/old"),
            ("HOME", "/home"),
        ]))
    }

    #[test]
    fn then_only_the_old_ones_are_found() {
        let names: Vec<String> = act().into_iter().map(|variable| variable.name).collect();
        assert_eq!(names, ["ORNOTES_DATA_DIR", "ORNOTES_SESSION"]);
    }

    #[test]
    fn then_the_data_folder_variable_has_its_new_name() {
        assert_eq!(act()[0].replacement.as_deref(), Some("ORCNOTES_DATA_DIR"));
    }

    #[test]
    fn then_a_variable_orc_notes_no_longer_reads_has_no_replacement() {
        assert_eq!(act()[1].replacement, None);
    }
}

mod given_a_reference {
    use super::*;

    #[test]
    fn when_it_has_the_old_scheme_then_it_is_rewritten_to_the_new_one() {
        assert_eq!(
            rewritten_reference("ornotes://repo/entry/e1?v=2").as_deref(),
            Some("orcnotes://repo/entry/e1?v=2")
        );
    }

    #[test]
    fn when_it_has_the_new_scheme_then_nothing_is_rewritten() {
        assert_eq!(rewritten_reference("orcnotes://repo/entry/e1"), None);
    }
}
