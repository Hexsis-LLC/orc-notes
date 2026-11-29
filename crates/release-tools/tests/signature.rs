//! The fixtures were made with `tauri signer generate` and `tauri signer
//! sign` from a throwaway key whose private half was never kept.

use release_tools::signature::verify;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn text(name: &str) -> String {
    String::from_utf8(fixture(name)).unwrap()
}

mod given_an_archive_signed_with_the_update_key {
    use super::*;

    #[test]
    fn when_it_is_checked_with_that_public_key_then_it_verifies() {
        let result = verify(
            &text("update-key.pub"),
            &text("archive.app.tar.gz.sig"),
            &fixture("archive.app.tar.gz"),
        );
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn when_it_is_checked_with_another_public_key_then_it_is_refused() {
        let result = verify(
            &text("other-key.pub"),
            &text("archive.app.tar.gz.sig"),
            &fixture("archive.app.tar.gz"),
        );
        assert!(result.is_err());
    }

    #[test]
    fn when_the_archive_changed_after_signing_then_it_is_refused() {
        let mut archive = fixture("archive.app.tar.gz");
        archive.push(b'!');
        let result = verify(
            &text("update-key.pub"),
            &text("archive.app.tar.gz.sig"),
            &archive,
        );
        assert!(result.is_err());
    }
}

mod given_a_public_key_that_isnt_base64 {
    use super::*;

    #[test]
    fn when_it_is_used_then_the_refusal_names_the_public_key() {
        let error = verify(
            "not base64!",
            &text("archive.app.tar.gz.sig"),
            &fixture("archive.app.tar.gz"),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("public key"));
    }
}
