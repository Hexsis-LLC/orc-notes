//! A failure inside the service reaches callers, who may not be signed in,
//! only as a fixed message; the details go to the log (review #68 round 1,
//! L1).

mod support;

use support::{Reply, TestService};

mod given_a_database_missing_its_connect_tokens {
    use super::*;

    async fn setup() -> TestService {
        let service = TestService::start().await;
        service
            .running()
            .state
            .store
            .execute_for_tests("DROP TABLE connect_tokens")
            .expect("drops the table");
        service
    }

    mod when_a_machine_connects {
        use super::*;

        async fn act() -> (TestService, Reply) {
            let service = setup().await;
            let reply = service
                .connect(&orcnotes_sync_server::secrets::connect_token())
                .await;
            (service, reply)
        }

        #[tokio::test]
        async fn then_it_gets_the_fixed_service_error() {
            let (_service, reply) = act().await;

            assert_eq!(
                reply.json()["error"]["message"],
                orcnotes_sync_server::FAILED_MESSAGE
            );
        }

        #[tokio::test]
        async fn then_the_answer_doesnt_name_the_database_error() {
            let (_service, reply) = act().await;

            assert!(!reply.body.contains("no such table"));
        }

        #[tokio::test]
        async fn then_the_log_names_the_database_error() {
            let (service, _reply) = act().await;

            assert!(service.log_text().contains("no such table: connect_tokens"));
        }
    }
}

mod given_a_database_missing_its_wrong_sign_in_counts {
    use super::*;

    #[tokio::test]
    async fn when_someone_signs_in_then_the_page_doesnt_name_the_database_error() {
        let service = TestService::start().await;
        service
            .running()
            .state
            .store
            .execute_for_tests("DROP TABLE wrong_sign_ins")
            .expect("drops the table");

        let reply = service.try_sign_in(&support::wrong_secret(), None).await;

        assert!(reply.status == 500 && !reply.body.contains("no such table"));
    }
}
