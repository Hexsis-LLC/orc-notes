//! Which share of a linked workspace a machine waiting on another service
//! takes (sync-service FR-041, issue #266): the share of this switch, which
//! names the owning machine it held as `prior`, by the very identity it
//! held it by.

use orcnotes_core::sync::awaiting::Awaiting;
use orcnotes_core::sync::operation::WorkspaceSnapshot;

/// The mac's identity on s1, the owning machine of the first switch.
const MAC_ON_S1: &str = "0193a1b2-0000-7000-8000-00000000003a";
/// The mac's identity on s2, the owning machine this machine held.
const MAC_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000003b";
/// The mac's identity on an earlier stay on s2.
const MAC_EARLIER_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000003c";

fn waiting(prior: Option<&str>) -> Awaiting {
    Awaiting {
        workspace: "w-1".to_owned(),
        machine: Some("mac".to_owned()),
        snapshot: None,
        prior: prior.map(str::to_owned),
    }
}

fn share(linked: bool, prior: Option<&str>) -> WorkspaceSnapshot {
    WorkspaceSnapshot {
        name: "repo".to_owned(),
        remote_url: None,
        tables: Vec::new(),
        linked,
        prior: prior.map(str::to_owned),
    }
}

mod given_a_wait_holding_the_macs_s2_identity {
    use super::*;

    #[test]
    fn when_a_linked_share_names_it_then_it_is_taken() {
        let takes = waiting(Some(MAC_ON_S2)).takes(&share(true, Some(MAC_ON_S2)));

        assert!(takes);
    }

    /// Round 1 of #268's review, H3: the mac left s2 before anything linked
    /// the workspace there, so its share back on s1 is unlinked.
    #[test]
    fn when_an_unlinked_share_names_it_then_it_is_taken() {
        let takes = waiting(Some(MAC_ON_S2)).takes(&share(false, Some(MAC_ON_S2)));

        assert!(takes);
    }

    #[test]
    fn when_a_linked_share_names_the_owning_machine_of_an_earlier_switch_then_it_is_not_taken() {
        let takes = waiting(Some(MAC_ON_S2)).takes(&share(true, Some(MAC_ON_S1)));

        assert!(!takes);
    }

    /// Round 1 of #268's review, L4: the mac's identity on an earlier stay
    /// on s2 is another switch, though the mac's own database takes both as
    /// itself.
    #[test]
    fn when_a_share_names_the_macs_identity_on_an_earlier_stay_then_it_is_not_taken() {
        let takes = waiting(Some(MAC_ON_S2)).takes(&share(true, Some(MAC_EARLIER_ON_S2)));

        assert!(!takes);
    }

    #[test]
    fn when_a_first_share_naming_no_switch_arrives_then_it_is_not_taken() {
        let takes = waiting(Some(MAC_ON_S2)).takes(&share(false, None));

        assert!(!takes);
    }

    #[test]
    fn when_a_linked_share_names_no_switch_then_it_is_taken() {
        let takes = waiting(Some(MAC_ON_S2)).takes(&share(true, None));

        assert!(takes);
    }
}

mod given_a_wait_recorded_before_it_held_the_owning_machine {
    use super::*;

    #[test]
    fn when_a_first_share_arrives_then_it_is_taken() {
        let takes = waiting(None).takes(&share(false, None));

        assert!(takes);
    }
}
