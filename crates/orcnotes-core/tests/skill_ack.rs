mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::skill_ack;
use support::TestStore;

const VERSION: &str = "0.2.0";
const HASH: &str = "0123456789abcdef";

mod given_no_acknowledgement {
    use super::*;

    #[test]
    fn then_the_skill_is_not_acknowledged() {
        let mut test = TestStore::new();

        let acknowledged = test
            .store
            .read(|tx| skill_ack::is_acknowledged(tx, VERSION, HASH))
            .unwrap();

        assert!(!acknowledged);
    }

    #[test]
    fn when_the_skill_is_acknowledged_then_it_is_acknowledged() {
        let mut test = TestStore::new();

        test.store
            .write(|tx| skill_ack::acknowledge(tx, VERSION, HASH))
            .unwrap();

        assert!(
            test.store
                .read(|tx| skill_ack::is_acknowledged(tx, VERSION, HASH))
                .unwrap()
        );
    }
}

mod given_an_acknowledged_version_and_hash {
    use super::*;

    fn setup() -> TestStore {
        let mut test = TestStore::new();
        test.store
            .write(|tx| skill_ack::acknowledge(tx, VERSION, HASH))
            .unwrap();
        test
    }

    #[test]
    fn when_it_is_acknowledged_again_then_it_is_refused_with_no_change() {
        let mut test = setup();

        let error = test
            .store
            .write(|tx| skill_ack::acknowledge(tx, VERSION, HASH))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    #[test]
    fn then_the_same_version_with_other_content_is_not_acknowledged() {
        let mut test = setup();

        let acknowledged = test
            .store
            .read(|tx| skill_ack::is_acknowledged(tx, VERSION, "fedcba9876543210"))
            .unwrap();

        assert!(!acknowledged);
    }

    #[test]
    fn then_a_newer_version_with_the_same_content_is_not_acknowledged() {
        let mut test = setup();

        let acknowledged = test
            .store
            .read(|tx| skill_ack::is_acknowledged(tx, "0.3.0", HASH))
            .unwrap();

        assert!(!acknowledged);
    }
}
