use orcnotes_core::semver::{Version, is_newer};

mod given_two_release_versions {
    use super::*;

    #[test]
    fn when_a_higher_major_is_compared_then_it_is_newer() {
        assert!(is_newer("1.0.0", "0.9.9"));
    }

    #[test]
    fn when_a_higher_minor_is_compared_then_it_is_newer() {
        assert!(is_newer("0.10.0", "0.9.0"));
    }

    #[test]
    fn when_a_higher_patch_is_compared_then_it_is_newer() {
        assert!(is_newer("0.2.10", "0.2.9"));
    }

    #[test]
    fn when_a_lower_version_is_compared_then_it_is_not_newer() {
        assert!(!is_newer("0.1.9", "0.2.0"));
    }

    #[test]
    fn when_the_same_version_is_compared_then_it_is_not_newer() {
        assert!(!is_newer("0.2.0", "0.2.0"));
    }
}

mod given_pre_release_versions {
    use super::*;

    #[test]
    fn when_a_release_is_compared_with_its_pre_release_then_the_release_is_newer() {
        assert!(is_newer("1.0.0", "1.0.0-rc.1"));
    }

    #[test]
    fn when_a_pre_release_is_compared_with_its_release_then_it_is_not_newer() {
        assert!(!is_newer("1.0.0-rc.1", "1.0.0"));
    }

    #[test]
    fn when_numeric_identifiers_are_compared_then_they_are_compared_as_numbers() {
        assert!(is_newer("1.0.0-rc.10", "1.0.0-rc.9"));
    }

    #[test]
    fn when_a_text_identifier_is_compared_with_a_numeric_one_then_the_text_is_newer() {
        assert!(is_newer("1.0.0-alpha.beta", "1.0.0-alpha.1"));
    }

    #[test]
    fn when_a_longer_set_of_equal_identifiers_is_compared_then_it_is_newer() {
        assert!(is_newer("1.0.0-alpha.1", "1.0.0-alpha"));
    }
}

mod given_versions_with_build_metadata {
    use super::*;

    #[test]
    fn when_they_differ_only_in_build_metadata_then_neither_is_newer() {
        assert!(!is_newer("1.0.0+build.2", "1.0.0+build.1"));
    }
}

mod given_text_that_is_not_a_version {
    use super::*;

    #[test]
    fn when_it_is_compared_then_it_is_not_newer() {
        assert!(!is_newer("unknown", "0.2.0"));
    }

    #[test]
    fn when_a_version_is_compared_with_it_then_the_version_is_not_newer() {
        assert!(!is_newer("9.9.9", "unknown"));
    }

    #[test]
    fn when_it_has_two_parts_then_it_does_not_parse() {
        assert_eq!(Version::parse("1.2"), None);
    }

    #[test]
    fn when_a_part_has_a_leading_zero_then_it_does_not_parse() {
        assert_eq!(Version::parse("1.02.3"), None);
    }

    #[test]
    fn when_a_pre_release_identifier_is_empty_then_it_does_not_parse() {
        assert_eq!(Version::parse("1.2.3-rc..1"), None);
    }
}
