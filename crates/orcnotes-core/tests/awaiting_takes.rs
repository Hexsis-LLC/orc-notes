//! Which share of a linked workspace a machine waiting on another service
//! takes (sync-service FR-041, issue #266): the share of this switch, which
//! names the owning machine it held as `prior`.

use orcnotes_core::sync::awaiting::Awaiting;
use orcnotes_core::sync::identity;
use orcnotes_core::sync::operation::WorkspaceSnapshot;
use rusqlite::Connection;

/// The mac's identity on s1, the owning machine of the first switch.
const MAC_ON_S1: &str = "0193a1b2-0000-7000-8000-00000000003a";
/// The mac's identity on s2, the owning machine this machine held.
const MAC_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000003b";
/// The mac's earlier identity on s2, which its identity there took over.
const MAC_EARLIER_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000003c";

fn database() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
        .unwrap();
    conn
}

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
        let conn = database();

        let takes = waiting(Some(MAC_ON_S2))
            .takes(&conn, &share(true, Some(MAC_ON_S2)))
            .unwrap();

        assert!(takes);
    }

    #[test]
    fn when_a_linked_share_names_the_owning_machine_of_an_earlier_switch_then_it_is_not_taken() {
        let conn = database();

        let takes = waiting(Some(MAC_ON_S2))
            .takes(&conn, &share(true, Some(MAC_ON_S1)))
            .unwrap();

        assert!(!takes);
    }

    #[test]
    fn when_a_first_share_arrives_then_it_is_not_taken() {
        let conn = database();

        let takes = waiting(Some(MAC_ON_S2))
            .takes(&conn, &share(false, None))
            .unwrap();

        assert!(!takes);
    }

    #[test]
    fn when_a_linked_share_names_no_switch_then_it_is_taken() {
        let conn = database();

        let takes = waiting(Some(MAC_ON_S2))
            .takes(&conn, &share(true, None))
            .unwrap();

        assert!(takes);
    }

    #[test]
    fn when_a_linked_share_names_an_identity_it_took_over_from_then_it_is_taken() {
        let conn = database();
        identity::record_successor(&conn, MAC_EARLIER_ON_S2, MAC_ON_S2).unwrap();

        let takes = waiting(Some(MAC_ON_S2))
            .takes(&conn, &share(true, Some(MAC_EARLIER_ON_S2)))
            .unwrap();

        assert!(takes);
    }
}

mod given_a_wait_recorded_before_it_held_the_owning_machine {
    use super::*;

    #[test]
    fn when_a_first_share_arrives_then_it_is_taken() {
        let conn = database();

        let takes = waiting(None).takes(&conn, &share(false, None)).unwrap();

        assert!(takes);
    }
}

/// Round 1 of #268's review, L4: on the sharing machine's own database,
/// where every earlier identity of this machine is this machine, a share
/// naming another of its identities as `prior` is of another switch.
mod given_the_sharing_machines_own_wait {
    use super::*;

    /// This machine's identity on s1 now.
    const ME_NOW: &str = "0193a1b2-0000-7000-8000-00000000004a";
    /// Its identity on s2, which it left.
    const ME_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000004b";
    /// Its identity on s2 on an earlier stay there.
    const ME_EARLIER_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000004c";

    #[test]
    fn when_a_share_names_its_identity_on_an_earlier_stay_then_it_is_not_taken() {
        let conn = database();
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
            [orcnotes_core::instruction::THIS_MACHINE, ME_NOW],
        )
        .unwrap();
        identity::record(&conn, ME_NOW, "s1").unwrap();
        identity::record(&conn, ME_ON_S2, "s2").unwrap();
        identity::record(&conn, ME_EARLIER_ON_S2, "s2").unwrap();

        let takes = waiting(Some(ME_ON_S2))
            .takes(&conn, &share(true, Some(ME_EARLIER_ON_S2)))
            .unwrap();

        assert!(!takes);
    }
}
