mod support;

use support::Env;

/// The Baseline's workspace instructions in the repository's workspace
/// `repo`, and one global instruction added after them.
fn setup() -> (Env, String) {
    let env = Env::new();
    env.ok(&["init"]);
    let added = env.json(&[
        "instructions",
        "add",
        "Read the plan.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    let id = added["data"]["instruction"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (env, id)
}

fn link(env: &Env, id: &str) -> String {
    env.json(&["link", "instruction", id])["data"]["reference"]
        .as_str()
        .unwrap()
        .to_owned()
}

mod given_a_global_and_a_workspace_instruction {
    use super::*;

    mod when_their_references_are_built {
        use super::*;

        #[test]
        fn then_the_global_one_has_no_workspace_and_the_workspace_one_has_its_own() {
            let (env, global) = setup();
            assert_eq!(
                [link(&env, &global), link(&env, "i1")],
                [
                    format!("orcnotes:///instruction/{global}"),
                    "orcnotes://repo/instruction/i1".to_owned()
                ]
            );
        }
    }

    mod when_the_global_ones_is_shown_outside_any_workspace {
        use super::*;

        #[test]
        fn then_it_shows_the_instruction() {
            let (env, global) = setup();
            let reference = link(&env, &global);

            let shown = env
                .run_with(&env.outside(), &["--json", "show", &reference], &[])
                .json();

            assert_eq!(
                (
                    &shown["data"]["instruction"]["id"],
                    &shown["data"]["instruction"]["text"]
                ),
                (
                    &serde_json::json!(global),
                    &serde_json::json!("Read the plan.")
                )
            );
        }
    }

    mod when_a_reference_names_the_wrong_form_for_its_layer {
        use super::*;

        #[test]
        fn then_show_refuses_it_as_not_found() {
            let (env, _) = setup();
            let shown = env.run(&["--json", "show", "orcnotes:///instruction/i1"]);
            assert_eq!(
                (shown.code, &shown.json()["error"]["code"]),
                (1, &serde_json::json!("INSTRUCTION_NOT_FOUND"))
            );
        }
    }

    mod when_it_is_shown_as_text {
        use super::*;

        #[test]
        fn then_it_names_its_id_layer_cadence_and_text() {
            let (env, global) = setup();
            let reference = link(&env, &global);
            assert_eq!(
                env.ok(&["show", &reference]).stdout.trim(),
                format!("{global} [global, start] Read the plan.")
            );
        }
    }
}
