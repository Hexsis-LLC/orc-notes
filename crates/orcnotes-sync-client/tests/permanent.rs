//! Which refusals waiting can't fix (sync-service FR-017): a send the
//! service refused that way is reported, not retried after a wait.

use orcnotes_sync_client::Failure;
use orcnotes_sync_client::send::permanent;

fn refused(code: &str) -> Failure {
    Failure::Refused {
        status: 409,
        code: code.to_owned(),
        message: "refused".to_owned(),
        retried: false,
        details: None,
    }
}

mod given_the_service_refuses_a_delete_of_another_machines_workspace {
    use super::*;

    #[test]
    fn then_waiting_cant_fix_it() {
        // workspace-delete FR-012: the person settles it.
        assert!(permanent(&refused("WORKSPACE_ON_OTHER_MACHINE")));
    }
}

mod given_the_service_refuses_a_delete_of_a_workspace_it_doesnt_know {
    use super::*;

    #[test]
    fn then_waiting_cant_fix_it() {
        assert!(permanent(&refused("WORKSPACE_UNKNOWN")));
    }
}

mod given_the_service_refuses_a_scrubbed_form_a_delete_carries {
    use super::*;

    #[test]
    fn then_waiting_cant_fix_it() {
        assert!(permanent(&refused("SCRUBBED_REFUSED")));
    }
}
