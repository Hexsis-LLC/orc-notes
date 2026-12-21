//! Which share of a linked workspace a machine waiting on another service
//! takes (sync-service FR-041, issue #266): the share of this switch, whose
//! `prior` names the switch it held the workspace by, so the share was made
//! from the state it held.

use orcnotes_core::sync::awaiting::Awaiting;
use orcnotes_core::sync::operation::WorkspaceSnapshot;

/// The workspace's global ID: the switch it's held by before any switch of
/// service.
const WORKSPACE: &str = "0193a1b2-0000-7000-8000-00000000000a";
/// The mac's share on its stay on s2 alone, the switch every machine on
/// s1 took when it came back.
const ALONE_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000003a";
/// The mac's share back on s1, the switch this machine holds.
const BACK_ON_S1: &str = "0193a1b2-0000-7000-8000-00000000003b";
/// Another machine's share of the same switch, made from the switch this
/// machine held before the mac came back.
const SIBLING: &str = "0193a1b2-0000-7000-8000-00000000003c";

fn waiting(prior: Option<&str>) -> Awaiting {
    Awaiting {
        workspace: "w-1".to_owned(),
        machine: Some("mac".to_owned()),
        snapshot: None,
        prior: prior.map(str::to_owned),
        returning: false,
    }
}

fn share(linked: bool, prior: &[&str]) -> WorkspaceSnapshot {
    WorkspaceSnapshot {
        name: "repo".to_owned(),
        remote_url: None,
        tables: Vec::new(),
        linked,
        prior: prior.iter().map(|switch| (*switch).to_owned()).collect(),
        conflicts: Vec::new(),
        ops: Vec::new(),
    }
}

mod given_a_wait_holding_the_macs_share_back_on_s1 {
    use super::*;

    #[test]
    fn when_a_linked_share_made_from_it_arrives_then_it_is_taken() {
        let takes =
            waiting(Some(BACK_ON_S1)).takes(&share(true, &[WORKSPACE, ALONE_ON_S2, BACK_ON_S1]));

        assert!(takes);
    }

    /// Round 1 of #268's review, H3: the mac left s2 before anything linked
    /// the workspace there, so its share is unlinked.
    #[test]
    fn when_an_unlinked_share_made_from_it_arrives_then_it_is_taken() {
        let takes =
            waiting(Some(BACK_ON_S1)).takes(&share(false, &[WORKSPACE, ALONE_ON_S2, BACK_ON_S1]));

        assert!(takes);
    }

    /// The extra round of #268's review, F2: the mac's share on its stay on
    /// s2 alone, which s2 numbered before, was made before the switch this
    /// machine holds.
    #[test]
    fn when_the_share_of_an_earlier_switch_arrives_then_it_is_not_taken() {
        let takes = waiting(Some(BACK_ON_S1)).takes(&share(true, &[WORKSPACE]));

        assert!(!takes);
    }

    #[test]
    fn when_a_share_made_from_a_switch_it_took_since_arrives_then_it_is_not_taken() {
        let takes = waiting(Some(BACK_ON_S1)).takes(&share(true, &[WORKSPACE, SIBLING]));

        assert!(!takes);
    }

    #[test]
    fn when_a_first_share_naming_no_switch_arrives_then_it_is_not_taken() {
        let takes = waiting(Some(BACK_ON_S1)).takes(&share(false, &[]));

        assert!(!takes);
    }

    /// The extra round of #268's review, F8: no release sent a linked share
    /// naming no switch, so one from an earlier build of this track is
    /// still taken.
    #[test]
    fn when_a_linked_share_names_no_switch_then_it_is_taken() {
        let takes = waiting(Some(BACK_ON_S1)).takes(&share(true, &[]));

        assert!(takes);
    }
}

/// The extra round of #268's review, F1: the machine missed the mac's
/// share back on s1, and holds the workspace as first made.
mod given_a_wait_holding_the_workspace_as_first_made {
    use super::*;

    #[test]
    fn when_a_share_made_from_a_later_switch_arrives_then_it_is_taken() {
        let takes =
            waiting(Some(WORKSPACE)).takes(&share(true, &[WORKSPACE, ALONE_ON_S2, BACK_ON_S1]));

        assert!(takes);
    }
}

mod given_a_wait_recorded_before_it_held_a_switch {
    use super::*;

    #[test]
    fn when_a_first_share_arrives_then_it_is_taken() {
        let takes = waiting(None).takes(&share(false, &[]));

        assert!(takes);
    }
}
