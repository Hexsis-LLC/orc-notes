//! Deep links (ADR 0009, FR-017, AC-022): the references macOS opens reach
//! the front end as they were written, and other URLs are ignored. The route
//! each form maps to is tested through `resolve_reference` in commands.rs.

use orcnotes_desktop::deep_link::references;
use tauri::Url;

fn urls(texts: &[&str]) -> Vec<Url> {
    texts.iter().map(|text| text.parse().unwrap()).collect()
}

mod given_urls_macos_opened {
    use super::*;

    #[test]
    fn when_every_reference_form_comes_then_each_passes_through_unchanged() {
        let forms = [
            "orcnotes://ws",
            "orcnotes://ws/session/s%201",
            "orcnotes://ws/entry/e12",
            "orcnotes://ws/entry/e12/human-note",
            "orcnotes://ws/entry/e12/version/3",
            "orcnotes://ws/entry/e12/compare/1..3",
            "orcnotes://ws/entries?session=s1&needs-human=true",
            "orcnotes:///instruction/i3",
            "orcnotes://ws/instruction/i6",
        ];
        assert_eq!(references(&urls(&forms)), forms);
    }

    #[test]
    fn when_other_schemes_come_then_they_are_ignored() {
        assert_eq!(
            references(&urls(&[
                "https://example.com",
                "mailto:someone@example.com"
            ])),
            Vec::<String>::new()
        );
    }
}
