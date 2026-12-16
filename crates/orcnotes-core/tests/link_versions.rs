//! Which versions a machine that owns or links a linked workspace may last
//! have reported (sync-service FR-050): 0.7.0 or later, or, for a build
//! before 0.7.0, its own version or later, so builds made before the
//! release still link each other.

use orcnotes_core::sync::links::update_required;

mod given_a_build_on_0_7_0 {
    use super::*;

    #[test]
    fn when_a_machine_reported_0_6_0_then_it_must_update() {
        assert!(update_required("0.6.0", "0.7.0"));
    }

    #[test]
    fn when_a_machine_reported_a_0_7_0_pre_release_then_it_must_update() {
        assert!(update_required("0.7.0-rc.1", "0.7.0"));
    }

    #[test]
    fn when_a_machine_reported_0_7_0_then_it_need_not_update() {
        assert!(!update_required("0.7.0", "0.7.0"));
    }

    #[test]
    fn when_a_machine_reported_a_later_version_then_it_need_not_update() {
        assert!(!update_required("0.8.1", "0.7.0"));
    }

    #[test]
    fn when_a_machine_reported_0_10_0_then_it_need_not_update() {
        assert!(!update_required("0.10.0", "0.7.0"));
    }

    #[test]
    fn when_a_machine_reported_text_that_isnt_a_version_then_it_must_update() {
        assert!(update_required("unknown", "0.7.0"));
    }
}

mod given_a_build_on_a_later_version {
    use super::*;

    #[test]
    fn when_a_machine_reported_0_7_0_then_it_need_not_update() {
        assert!(!update_required("0.7.0", "0.9.0"));
    }
}

mod given_a_build_before_0_7_0 {
    use super::*;

    #[test]
    fn when_a_machine_reported_the_same_version_then_it_need_not_update() {
        assert!(!update_required("0.6.0", "0.6.0"));
    }

    #[test]
    fn when_a_machine_reported_an_older_version_then_it_must_update() {
        assert!(update_required("0.5.0", "0.6.0"));
    }
}
