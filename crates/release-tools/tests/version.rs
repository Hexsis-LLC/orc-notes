use release_tools::version::{check_tag, parse};

mod given_a_plain_release_version {
    use super::*;

    #[test]
    fn when_it_is_parsed_then_its_three_parts_are_returned() {
        assert_eq!(parse("0.3.0").unwrap(), (0, 3, 0));
    }

    #[test]
    fn when_the_tag_is_v_and_the_version_then_it_is_accepted() {
        assert!(check_tag("v0.3.0", "0.3.0").is_ok());
    }

    #[test]
    fn when_the_tag_names_another_version_then_it_is_refused_naming_both() {
        let error = check_tag("v0.3.1", "0.3.0").unwrap_err().to_string();
        assert!(error.contains("v0.3.1") && error.contains("0.3.0"));
    }

    #[test]
    fn when_the_tag_has_no_v_then_it_is_refused() {
        let error = check_tag("0.3.0", "0.3.0").unwrap_err().to_string();
        assert!(error.contains("doesn't start with `v`"));
    }
}

mod given_a_version_that_isnt_a_plain_release {
    use super::*;

    #[test]
    fn when_it_has_a_pre_release_suffix_then_it_is_refused() {
        assert!(parse("0.3.0-beta.1").is_err());
    }

    #[test]
    fn when_it_has_two_parts_then_it_is_refused() {
        assert!(parse("0.3").is_err());
    }

    #[test]
    fn when_a_part_has_a_leading_zero_then_it_is_refused() {
        assert!(parse("0.03.0").is_err());
    }

    #[test]
    fn when_a_part_is_empty_then_it_is_refused() {
        assert!(parse("0..0").is_err());
    }
}
