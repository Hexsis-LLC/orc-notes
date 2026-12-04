use orcnotes_core::ErrorCode;
use orcnotes_core::reference::{self, Reference, Target, ViewFilter};
use orcnotes_core::types::StatusGroup;

mod given_a_reference_of_each_form {
    use super::*;

    fn setup() -> Vec<Reference> {
        vec![
            Reference::new("orc-notes", Target::Workspace),
            Reference::new("orc-notes", Target::Session("Ship it ✓ 50%".to_owned())),
            Reference::new("orc-notes", Target::Entry("e12".to_owned())),
            Reference::new(
                "orc-notes",
                Target::Version {
                    entry: "e12".to_owned(),
                    version: 3,
                },
            ),
            Reference::new(
                "orc-notes",
                Target::Compare {
                    entry: "e12".to_owned(),
                    from: 1,
                    to: 3,
                },
            ),
            Reference::new("orc-notes", Target::HumanNote("e12".to_owned())),
            Reference::new("orc-notes", Target::View(ViewFilter::default())),
            Reference::new("orc-notes", Target::View(every_filter())),
        ]
    }

    #[test]
    fn when_each_is_built_and_parsed_then_it_is_unchanged() {
        let references = setup();

        let parsed: Vec<Reference> = references
            .iter()
            .map(|built| reference::parse(&built.to_string()).unwrap())
            .collect();

        assert_eq!(parsed, references);
    }
}

// The reference forms are a public interface (ADR 0003), so each built form
// is pinned exactly.
mod given_the_adr_0003_forms {
    use super::*;

    #[test]
    fn when_a_workspace_reference_is_built_then_it_is_the_workspace_form() {
        let built = Reference::new("orc-notes", Target::Workspace).to_string();

        assert_eq!(built, "orcnotes://orc-notes");
    }

    #[test]
    fn when_a_human_note_reference_is_built_then_it_is_the_human_note_form() {
        let built = Reference::new("orc-notes", Target::HumanNote("e12".to_owned())).to_string();

        assert_eq!(built, "orcnotes://orc-notes/entry/e12/human-note");
    }

    #[test]
    fn when_a_version_reference_is_built_then_it_is_the_version_form() {
        let built = Reference::new(
            "orc-notes",
            Target::Version {
                entry: "e12".to_owned(),
                version: 3,
            },
        )
        .to_string();

        assert_eq!(built, "orcnotes://orc-notes/entry/e12/version/3");
    }

    #[test]
    fn when_a_comparison_reference_is_built_then_it_is_the_compare_form() {
        let built = Reference::new(
            "orc-notes",
            Target::Compare {
                entry: "e12".to_owned(),
                from: 1,
                to: 3,
            },
        )
        .to_string();

        assert_eq!(built, "orcnotes://orc-notes/entry/e12/compare/1..3");
    }

    #[test]
    fn when_a_view_with_every_filter_is_built_then_its_filters_are_in_the_fixed_order() {
        let built = Reference::new("orc-notes", Target::View(every_filter())).to_string();

        assert_eq!(
            built,
            "orcnotes://orc-notes/entries?session=s1&workflow=work&status=needs-human&group=waiting&needs-human=true&parent=e1&text=ship%20it&all=true&deleted=true"
        );
    }
}

mod given_a_session_name_with_spaces_and_unicode {
    use super::*;

    #[test]
    fn when_its_reference_is_built_then_the_name_is_percent_encoded() {
        let built =
            Reference::new("orc-notes", Target::Session("Ship it ✓".to_owned())).to_string();

        assert_eq!(built, "orcnotes://orc-notes/session/Ship%20it%20%E2%9C%93");
    }
}

mod given_a_view_with_false_flags {
    use super::*;

    #[test]
    fn when_its_reference_is_built_then_the_flags_are_left_out() {
        let filter = ViewFilter {
            status: Some("todo".to_owned()),
            ..ViewFilter::default()
        };

        let built = Reference::new("orc-notes", Target::View(filter)).to_string();

        assert!(!built.contains("all="));
    }
}

mod given_well_formed_reference_text {
    use super::*;

    #[test]
    fn when_one_with_a_trailing_slash_is_parsed_then_it_names_the_entry() {
        let parsed = reference::parse("orcnotes://orc-notes/entry/e12/").unwrap();

        assert_eq!(parsed.target, Target::Entry("e12".to_owned()));
    }

    #[test]
    fn when_a_view_with_filters_out_of_order_is_parsed_then_it_has_those_filters() {
        let parsed =
            reference::parse("orcnotes://orc-notes/entries?group=done&session=s1").unwrap();

        assert_eq!(
            parsed.target,
            Target::View(ViewFilter {
                session: Some("s1".to_owned()),
                group: Some(StatusGroup::Done),
                ..ViewFilter::default()
            })
        );
    }
}

mod given_malformed_reference_text {
    use super::*;

    #[test]
    fn when_one_with_the_wrong_scheme_is_parsed_then_it_is_refused() {
        assert_refused("https://orc-notes/entry/e12");
    }

    #[test]
    fn when_one_with_an_unknown_path_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/fog/f1");
    }

    #[test]
    fn when_one_naming_entry_e0_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/entry/e0");
    }

    #[test]
    fn when_one_comparing_a_single_version_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/entry/e12/compare/3");
    }

    #[test]
    fn when_one_naming_version_0_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/entry/e12/version/0");
    }

    #[test]
    fn when_one_with_an_invalid_workspace_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://Orc_Notes");
    }

    #[test]
    fn when_one_with_two_trailing_slashes_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/entry/e12//");
    }

    #[test]
    fn when_one_with_an_unknown_filter_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/entries?colour=red");
    }

    #[test]
    fn when_one_with_a_repeated_filter_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/entries?status=todo&status=done");
    }

    #[test]
    fn when_one_with_a_non_boolean_flag_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/entries?all=yes");
    }

    #[test]
    fn when_one_with_an_unknown_group_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/entries?group=blocked");
    }

    #[test]
    fn when_one_with_a_malformed_percent_escape_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/session/s%2");
    }

    #[test]
    fn when_one_with_filters_on_an_entry_is_parsed_then_it_is_refused() {
        assert_refused("orcnotes://orc-notes/entry/e12?all=true");
    }
}

fn every_filter() -> ViewFilter {
    ViewFilter {
        session: Some("s1".to_owned()),
        workflow: Some("work".to_owned()),
        status: Some("needs-human".to_owned()),
        group: Some(StatusGroup::Waiting),
        needs_human: true,
        parent: Some("e1".to_owned()),
        text: Some("ship it".to_owned()),
        all: true,
        deleted: true,
    }
}

fn assert_refused(text: &str) {
    let error = reference::parse(text).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidReference, "{text}");
}

// The app-update hand-off (release-homebrew FR-011) sits outside the
// workspace namespace, so no workspace's reference can be taken for it.
mod given_the_update_hand_off_link {
    use super::*;
    use orcnotes_core::names::UPDATE_LINK;

    #[test]
    fn then_it_is_no_reference() {
        assert_eq!(
            reference::parse(UPDATE_LINK).unwrap_err().code,
            ErrorCode::InvalidReference
        );
    }

    #[test]
    fn then_a_workspace_named_update_still_has_a_workspace_reference() {
        assert_eq!(
            reference::parse("orcnotes://update").unwrap(),
            Reference::new("update", Target::Workspace)
        );
    }

    #[test]
    fn then_it_differs_from_the_reference_of_a_workspace_named_app_or_update() {
        let references =
            ["app", "update"].map(|name| Reference::new(name, Target::Workspace).to_string());
        assert!(!references.contains(&UPDATE_LINK.to_owned()));
    }
}

// A reference may name the machine that owns its workspace or instruction
// (sync-service FR-027).
mod given_a_reference_naming_its_machine {
    use super::*;

    fn setup() -> Vec<Reference> {
        vec![
            Reference::new("ai-share", Target::Workspace).on(Some("Omarchy")),
            Reference::new("ai-share", Target::Entry("e12".to_owned())).on(Some("MacBook Pro")),
            Reference::new("ai-share", Target::Session("lead".to_owned())).on(Some("Omarchy")),
            Reference::new("ai-share", Target::View(every_filter())).on(Some("Omarchy")),
            Reference::new("", Target::Instruction("i50".to_owned())).on(Some("MacBook Pro")),
        ]
    }

    #[test]
    fn when_each_is_built_and_parsed_then_it_is_unchanged() {
        let references = setup();

        let parsed: Vec<Reference> = references
            .iter()
            .map(|built| reference::parse(&built.to_string()).unwrap())
            .collect();

        assert_eq!(parsed, references);
    }

    #[test]
    fn when_an_entry_reference_is_built_then_the_machine_comes_before_the_workspace() {
        let built = Reference::new("ai-share", Target::Entry("e12".to_owned()))
            .on(Some("Omarchy"))
            .to_string();

        assert_eq!(built, "orcnotes://Omarchy@ai-share/entry/e12");
    }

    #[test]
    fn when_a_name_with_a_space_is_built_then_it_is_percent_encoded() {
        let built = Reference::new("ai-share", Target::Workspace)
            .on(Some("MacBook Pro"))
            .to_string();

        assert_eq!(built, "orcnotes://MacBook%20Pro@ai-share");
    }

    #[test]
    fn when_a_global_instruction_reference_is_built_then_the_host_after_the_machine_is_empty() {
        let built = Reference::new("", Target::Instruction("i50".to_owned()))
            .on(Some("Omarchy"))
            .to_string();

        assert_eq!(built, "orcnotes://Omarchy@/instruction/i50");
    }

    #[test]
    fn when_one_with_an_empty_machine_is_parsed_then_it_is_refused() {
        let refused = reference::parse("orcnotes://@ai-share/entry/e12").unwrap_err();

        assert_eq!(refused.code, ErrorCode::InvalidReference);
    }

    #[test]
    fn when_one_with_an_unencoded_space_in_the_machine_is_parsed_then_it_is_refused() {
        let refused = reference::parse("orcnotes://MacBook Pro@ai-share").unwrap_err();

        assert_eq!(refused.code, ErrorCode::InvalidReference);
    }

    #[test]
    fn when_one_without_a_machine_is_parsed_then_it_names_none() {
        let parsed = reference::parse("orcnotes://ai-share/entry/e12").unwrap();

        assert_eq!(parsed.machine, None);
    }
}
