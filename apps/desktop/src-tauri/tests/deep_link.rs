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

    // A person may click a link from before the rename; the front end
    // rewrites it and says links now start orcnotes:// (rename track FR-007).
    #[test]
    fn when_an_old_ornotes_reference_comes_then_it_passes_through_for_the_front_end_to_rewrite() {
        assert_eq!(
            references(&urls(&["ornotes://ws/entry/e12"])),
            ["ornotes://ws/entry/e12"]
        );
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

// The front end recognises the app-update hand-off `orcnotes update` opens
// by the core's own link (release-homebrew FR-011).
#[test]
fn given_the_front_ends_deep_link_router_then_it_names_the_cores_update_link() {
    let router = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../src/lib/nav/deep-links.ts"
    ))
    .unwrap();
    assert!(
        router.contains(&format!("'{}'", orcnotes_core::names::UPDATE_LINK)),
        "deep-links.ts doesn't name {}",
        orcnotes_core::names::UPDATE_LINK
    );
}
