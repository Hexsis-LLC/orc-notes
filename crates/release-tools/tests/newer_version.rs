//! scripts/release/newer-version.sh compares versions as numbers, for the
//! release scripts that never let an older release replace a newer one.

mod support;

use std::process::Command;

fn is_newer(a: &str, b: &str) -> bool {
    let answer = Command::new("bash")
        .args([
            "-euc",
            ". \"$1\"; if newer_version \"$2\" \"$3\"; then echo newer; else echo not; fi",
            "compare",
        ])
        .arg(support::script("newer-version.sh"))
        .args([a, b])
        .output()
        .unwrap();
    match String::from_utf8(answer.stdout).unwrap().trim_end() {
        "newer" => true,
        "not" => false,
        other => panic!("{a} and {b}: {other}"),
    }
}

mod given_two_versions {
    use super::*;

    // As text, 0.9.0 comes after 0.12.0.
    #[test]
    fn when_a_number_has_more_digits_then_it_is_the_greater_one() {
        assert!(is_newer("0.12.0", "0.9.0"));
        assert!(!is_newer("0.9.0", "0.12.0"));
    }

    #[test]
    fn when_they_are_the_same_then_neither_is_newer() {
        assert!(!is_newer("0.12.0", "0.12.0"));
    }

    #[test]
    fn when_an_earlier_number_differs_then_the_later_ones_dont_count() {
        assert!(is_newer("1.0.0", "0.99.9"));
        assert!(!is_newer("0.99.9", "1.0.0"));
        assert!(is_newer("0.13.0", "0.12.7"));
    }

    #[test]
    fn when_only_the_patch_differs_then_the_greater_patch_is_newer() {
        assert!(is_newer("0.12.10", "0.12.9"));
        assert!(!is_newer("0.12.9", "0.12.10"));
    }
}
