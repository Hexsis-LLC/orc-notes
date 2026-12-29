//! `session check --have-all` needs proof: the last five words of two of the
//! instructions listed, which the list doesn't print (agent-paper-cuts
//! FR-051 to FR-058, AC-051, AC-052, AC-054). Which two it names, and which
//! answers count, are in the core's `context_proof.rs`.

mod support;

use serde_json::{Value, json};
use support::machines::held_in;
use support::sync_service::SyncService;
use support::{Env, Run, linked, strs};

/// Instructions long enough to be asked about, beside the workspace's own
/// two. No word of an answer below is in them.
const LONG: [&str; 3] = [
    "Report every delegated pull request with its full URL and head.",
    "Before a merge, read the review and settle each open thread.",
    "Never restart the staging server while a long import is running.",
];

/// The words the tests answer with. None is a word Orc Notes uses, so
/// finding one anywhere is a leak.
const SECRET: [&str; 5] = ["quokka", "vermilion", "zeppelin", "marzipan", "obelisk"];

/// s1, with `texts` as global instructions that never come due.
fn with_instructions(texts: &[&str]) -> Env {
    let env = Env::with_session();
    for text in texts {
        env.write(&[
            "instructions",
            "add",
            text,
            "--layer",
            "global",
            "--cadence",
            "every:1000",
        ]);
    }
    env
}

/// s1 with five instructions and its context check due.
fn due() -> Env {
    let env = with_instructions(&LONG);
    make_due(&env);
    env
}

fn make_due(env: &Env) {
    env.sql("UPDATE sessions SET write_count = write_count + 100 WHERE name = 's1';");
}

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn s1_json(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all).json()
}

/// The IDs a plain `session check` asks about, which prints the list.
fn asked(env: &Env) -> Vec<String> {
    ids(&s1_json(env, &["session", "check"])["data"]["prove"])
}

fn ids(prove: &Value) -> Vec<String> {
    let ids = prove
        .as_array()
        .unwrap_or_else(|| panic!("no IDs: {prove}"));
    ids.iter()
        .map(|id| id.as_str().unwrap().to_owned())
        .collect()
}

/// Answers `--have-all` with `words` for each ID.
fn answer(env: &Env, given: &[(&str, &str)]) -> Run {
    let values: Vec<String> = given
        .iter()
        .map(|(id, words)| format!("{id}={words}"))
        .collect();
    let mut args = vec!["session", "check", "--have-all"];
    for value in &values {
        args.extend(["--last-words", value]);
    }
    s1(env, &args)
}

/// Every kind of refusal `--last-words` can meet, given [`SECRET`] words.
fn refused_with_secrets(env: &Env) -> Vec<(&'static str, Vec<String>)> {
    let asked = asked(env);
    let secret = SECRET.join(" ");
    let first = format!("{}={secret}", asked[0]);
    let second = format!("{}={secret}", asked[1]);
    let words = |args: &[&str]| args.iter().map(|&arg| arg.to_owned()).collect();
    let check = ["session", "check", "--have-all"];
    let with = |more: &[&str]| words(&[&check[..], more].concat());
    vec![
        (
            "a wrong proof",
            with(&["--last-words", &first, "--last-words", &second]),
        ),
        (
            "one instruction twice",
            with(&["--last-words", &first, "--last-words", &first]),
        ),
        (
            "an instruction not asked about",
            with(&["--last-words", &format!("i99={secret}")]),
        ),
        ("no ID", with(&["--last-words", &secret])),
        (
            "words before the =",
            with(&["--last-words", &format!("{secret}=x")]),
        ),
        (
            "a value in no quotes",
            with(&[
                "--last-words",
                &format!("{}={}", asked[0], SECRET[0]),
                SECRET[1],
                SECRET[2],
            ]),
        ),
        (
            "a value whose second word starts with a dash",
            with(&["--last-words", &first, &format!("--{}", SECRET[3])]),
        ),
        (
            "a value whose second word is a short flag",
            with(&["--last-words", &first, &format!("-{}", SECRET[3])]),
        ),
        (
            "no answer",
            words(&["session", "check", "--last-words", &first]),
        ),
        (
            "another answer",
            words(&["session", "check", "--reload", "--last-words", &first]),
        ),
        (
            "a value in no quotes before the command",
            words(&["session", "--last-words", &first, SECRET[1], "check"]),
        ),
        (
            "another command",
            words(&["entry", "list", "--last-words", &first]),
        ),
        (
            "another command, joined to its flag",
            words(&["entry", "list", &format!("--last-words={first}")]),
        ),
        (
            "a workspace that was renamed",
            [
                words(&["--workspace", "repo"]),
                with(&["--last-words", &first]),
            ]
            .concat(),
        ),
    ]
}

fn secrets_in(text: &str) -> Vec<&'static str> {
    let text = text.to_lowercase();
    SECRET
        .into_iter()
        .filter(|word| text.contains(word))
        .collect()
}

mod given_a_session_with_five_instructions {
    use super::*;

    fn setup() -> Env {
        with_instructions(&LONG)
    }

    mod when_it_is_checked_with_no_answer {
        use super::*;

        #[test]
        fn then_json_names_two_of_those_listed() {
            let data = s1_json(&setup(), &["session", "check"])["data"].clone();
            let listed: Vec<Value> = data["instructions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|listed| listed["id"].clone())
                .collect();
            let prove = data["prove"].as_array().unwrap();
            assert!(
                prove.len() == 2
                    && prove[0] != prove[1]
                    && prove.iter().all(|id| listed.contains(id)),
                "{data}"
            );
        }

        #[test]
        fn then_json_says_how_many_words_prove_one() {
            let data = s1_json(&setup(), &["session", "check"])["data"].clone();
            assert_eq!(data["prove_words"], json!(5));
        }

        #[test]
        fn then_it_shows_have_all_with_the_value_for_each_in_single_quotes() {
            let env = setup();
            let [first, second] = asked(&env).try_into().unwrap();
            let run = s1(&env, &["session", "check"]);
            assert!(
                run.stdout.contains(&format!(
                    "`orcnotes session check --session s1 --have-all --last-words '{first}=<words>' --last-words '{second}=<words>'`"
                )),
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_it_says_why_the_quotes_are_single_and_to_leave_an_apostrophe_out() {
            let run = s1(&setup(), &["session", "check"]);
            assert!(
                run.stdout.contains(
                    "inside double quotes a shell runs what is in backticks and expands `$`"
                ) && run.stdout.contains("Leave an apostrophe out"),
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_it_offers_missing_too() {
            let run = s1(&setup(), &["session", "check"]);
            assert!(
                run.stdout
                    .contains("`orcnotes session check --session s1 --missing <ids>`"),
                "{}",
                run.stdout
            );
        }
    }

    #[test]
    fn when_it_is_checked_again_and_again_then_it_names_the_same_ones() {
        let env = setup();
        let first = asked(&env);
        assert!((0..4).all(|_| asked(&env) == first));
    }

    #[test]
    fn when_an_answer_clears_it_then_the_next_check_names_others_in_time() {
        let env = setup();
        let picks: std::collections::BTreeSet<Vec<String>> = (0..12)
            .map(|_| {
                let asked = asked(&env);
                s1(&env, &["session", "check", "--reload"]);
                asked
            })
            .collect();
        assert!(picks.len() > 1, "{picks:?}");
    }

    #[test]
    fn when_an_answer_clears_it_then_json_asks_about_none() {
        let checked = s1_json(&setup(), &["session", "check", "--reload"]);
        assert_eq!(checked["data"]["prove"], json!([]));
    }
}

mod given_a_write_held_by_the_context_check {
    use super::*;

    const WRITE: [&str; 3] = ["log", "add", "Line."];

    #[test]
    fn when_it_is_refused_then_its_details_name_those_the_plain_check_names() {
        let env = due();
        let details = s1_json(&env, &WRITE)["error"]["details"].clone();
        assert_eq!(
            (ids(&details["prove"]), &details["prove_words"]),
            (asked(&env), &json!(5))
        );
    }

    mod when_it_is_refused_a_proof_fails_and_it_is_run_again {
        use super::*;

        /// The commands the first refusal and the repeat give, in the form
        /// `read` takes them from.
        fn act(json: bool) -> [Vec<String>; 2] {
            let env = due();
            let write = || {
                let run = if json {
                    s1(&env, &[&["--json"][..], &WRITE].concat())
                } else {
                    s1(&env, &WRITE)
                };
                let text = if json {
                    run.json()["error"].to_string()
                } else {
                    run.stderr
                };
                ["--have-all", "--reload", "--missing", "--last-words"]
                    .into_iter()
                    .filter(|flag| text.contains(flag))
                    .map(str::to_owned)
                    .collect()
            };
            let first = write();
            let asked = asked(&env);
            let failed = answer(&env, &[(&asked[0], "not these words at all")]);
            assert_eq!(failed.code, 1, "{}", failed.stdout);
            [first, write()]
        }

        #[test]
        fn then_the_first_refusal_gives_all_three_answers() {
            for json in [false, true] {
                assert_eq!(
                    act(json)[0],
                    ["--have-all", "--reload", "--missing", "--last-words"]
                );
            }
        }

        #[test]
        fn then_the_repeat_gives_have_all_and_reload_and_not_missing() {
            for json in [false, true] {
                assert_eq!(act(json)[1], ["--have-all", "--reload", "--last-words"]);
            }
        }
    }

    // The refusal says to run the command again, whole, so it can't drop the
    // write's `--for` (#428).
    #[test]
    fn when_it_carries_out_an_instruction_then_it_does_so_once_run_again() {
        let env = with_instructions(&LONG);
        let id = env.write(&[
            "instructions",
            "add",
            "Say what you did in the log.",
            "--layer",
            "workspace",
            "--cadence",
            "every:1",
        ])["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        env.write(&["log", "add", "One."]);
        make_due(&env);
        let write = ["log", "add", "Two.", "--for", &id];
        let refused = s1(&env, &write);
        assert!(
            refused.stderr.contains("then run this command again"),
            "{}",
            refused.stderr
        );
        env.have_all("s1");
        s1(&env, &write);
        let pending = s1_json(&env, &["instructions", "pending"]);
        assert_eq!(pending["data"]["pending_instructions"], json!([]));
    }
}

mod given_a_due_session_whose_instructions_were_printed {
    use super::*;

    /// [`due`], and the two IDs it asks about.
    fn setup() -> (Env, String, String) {
        let env = due();
        let [first, second] = asked(&env).try_into().unwrap();
        (env, first, second)
    }

    /// Whether a write in s1 still has to answer the check.
    fn held(env: &Env) -> bool {
        s1_json(env, &["log", "add", "Line."])["error"]["code"] == json!("CONTEXT_CHECK")
    }

    #[test]
    fn when_both_proofs_are_right_then_the_check_is_cleared() {
        let (env, first, second) = setup();
        let words = [env.last_words(&first), env.last_words(&second)];
        answer(&env, &[(&first, &words[0]), (&second, &words[1])]);
        assert!(!held(&env));
    }

    #[test]
    fn when_the_proofs_come_in_another_order_then_the_check_is_cleared() {
        let (env, first, second) = setup();
        let words = [env.last_words(&first), env.last_words(&second)];
        answer(&env, &[(&second, &words[1]), (&first, &words[0])]);
        assert!(!held(&env));
    }

    mod when_no_proof_is_given {
        use super::*;

        fn act() -> (Env, String, String, Run) {
            let (env, first, second) = setup();
            let refused = s1(&env, &["--json", "session", "check", "--have-all"]);
            (env, first, second, refused)
        }

        #[test]
        fn then_it_is_refused_with_context_check() {
            assert_eq!(act().3.json()["error"]["code"], json!("CONTEXT_CHECK"));
        }

        #[test]
        fn then_the_check_isnt_cleared() {
            assert!(held(&act().0));
        }

        #[test]
        fn then_its_details_name_both_as_unproved() {
            let (_, first, second, refused) = act();
            let details = refused.json()["error"]["details"].clone();
            assert_eq!(details["unproved"], json!([first, second]));
        }

        #[test]
        fn then_its_message_shows_the_form_of_the_proof() {
            let (_, first, second, refused) = act();
            let message = refused.json()["error"]["message"].to_string();
            assert!(
                message.contains(&format!(
                    "`orcnotes session check --session s1 --have-all --last-words '{first}=<words>' --last-words '{second}=<words>'`"
                )),
                "{message}"
            );
        }

        #[test]
        fn then_its_message_says_how_many_words_and_how_they_are_compared() {
            let message = act().3.json()["error"]["message"].to_string();
            assert!(
                message.contains("last 5 words")
                    && message.contains("only letters and digits are compared, in any case"),
                "{message}"
            );
        }

        #[test]
        fn then_it_gives_reload_as_the_way_out_and_not_missing() {
            let (_, _, _, refused) = act();
            assert!(
                refused
                    .stdout
                    .contains("`orcnotes session check --session s1 --reload`")
                    && !refused.stdout.contains("--missing"),
                "{}",
                refused.stdout
            );
        }
    }

    #[test]
    fn when_one_proof_is_wrong_then_only_that_one_is_unproved() {
        let (env, first, second) = setup();
        let right = env.last_words(&first);
        let refused = s1_json(
            &env,
            &[
                "session",
                "check",
                "--have-all",
                "--last-words",
                &format!("{first}={right}"),
                "--last-words",
                &format!("{second}={}", SECRET.join(" ")),
            ],
        );
        assert_eq!(refused["error"]["details"]["unproved"], json!([second]));
    }

    #[test]
    fn when_one_proof_is_wrong_then_the_check_isnt_cleared() {
        let (env, first, second) = setup();
        let right = env.last_words(&first);
        answer(&env, &[(&first, &right), (&second, "and this one wrong")]);
        assert!(held(&env));
    }

    #[test]
    fn when_the_printed_words_are_given_then_the_check_isnt_cleared() {
        let (env, first, second) = setup();
        let listed = s1_json(&env, &["session", "check"])["data"]["instructions"].clone();
        let cue = |id: &str| {
            let listed = listed.as_array().unwrap();
            let listed = listed.iter().find(|listed| listed["id"] == json!(id));
            listed.unwrap()["cue"].as_str().unwrap().to_owned()
        };
        answer(&env, &[(&first, &cue(&first)), (&second, &cue(&second))]);
        assert!(held(&env));
    }

    #[test]
    fn when_a_proof_names_one_not_asked_about_then_it_is_refused_with_invalid_input() {
        let (env, first, second) = setup();
        let run = answer(
            &env,
            &[
                (&first, &env.last_words(&first)),
                (&second, &env.last_words(&second)),
                ("i99", "one more"),
            ],
        );
        assert!(
            run.stderr.contains("i99 isn't") && run.stderr.contains("REFUSED INVALID_INPUT"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_a_proof_names_no_instruction_then_it_is_refused_with_invalid_input() {
        let (env, _, _) = setup();
        let run = s1(
            &env,
            &[
                "session",
                "check",
                "--have-all",
                "--last-words",
                "full URL and head",
            ],
        );
        assert!(
            run.stderr.contains("--last-words '<id>=<words>'")
                && run.stderr.contains("REFUSED INVALID_INPUT"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_one_is_proved_twice_then_it_is_refused_with_invalid_input() {
        let (env, first, _) = setup();
        let words = env.last_words(&first);
        let run = answer(&env, &[(&first, "a guess"), (&first, &words)]);
        assert!(
            run.stderr.contains("REFUSED INVALID_INPUT"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_last_words_come_without_have_all_then_it_is_a_usage_error() {
        let (env, first, _) = setup();
        let words = format!("{first}=x");
        for answer in [&[][..], &["--reload"], &["--missing", "i1"]] {
            let args = [&["session", "check", "--last-words", &words][..], answer].concat();
            assert_eq!(s1(&env, &args).code, 2, "{answer:?}");
        }
    }
}

mod given_a_session_whose_instructions_the_list_prints_whole {
    use super::*;

    fn setup() -> Env {
        let env = with_instructions(&["Keep it short."]);
        env.sql("UPDATE instructions SET text = 'Write it down.' WHERE layer = 'workspace';");
        make_due(&env);
        env
    }

    #[test]
    fn when_it_is_checked_then_it_asks_about_none() {
        assert_eq!(asked(&setup()), [""; 0]);
    }

    #[test]
    fn when_it_answers_have_all_alone_then_the_check_is_cleared() {
        let env = setup();
        s1(&env, &["session", "check"]);
        let answered = s1_json(&env, &["session", "check", "--have-all"]);
        assert_eq!(answered["data"]["cleared"], json!(true), "{answered}");
    }

    #[test]
    fn when_it_is_checked_then_have_all_is_shown_alone() {
        let run = s1(&setup(), &["session", "check"]);
        assert!(
            run.stdout
                .contains("`orcnotes session check --session s1 --have-all`"),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_a_proof_is_given_then_the_refusal_explains_no_quotes() {
        let env = setup();
        s1(&env, &["session", "check"]);
        let run = answer(&env, &[("i1", "it down")]);
        assert!(!run.stderr.contains("single quotes"), "{}", run.stderr);
    }

    #[test]
    fn when_a_proof_is_given_then_it_is_refused_with_invalid_input() {
        let env = setup();
        s1(&env, &["session", "check"]);
        let run = answer(&env, &[("i1", "it down")]);
        assert!(
            run.stderr.contains("REFUSED INVALID_INPUT"),
            "{}",
            run.stderr
        );
    }
}

mod given_words_no_command_may_repeat {
    use super::*;

    /// A workspace `repo` renamed to `shop`, so a command that names it by
    /// its former name is refused with the command to run instead.
    fn setup() -> Env {
        let env = due();
        env.sql("UPDATE workspaces SET context_check_every = 100000");
        env.write(&["workspace", "rename", "shop", "--reason", "x"]);
        env
    }

    #[test]
    fn when_each_refusal_prints_then_none_holds_a_word_of_the_answer() {
        let env = setup();
        for json in [&[][..], &["--json"]] {
            for (name, args) in refused_with_secrets(&env) {
                let run = s1(&env, &[json, &strs(&args)].concat());
                assert_ne!(run.code, 0, "{name}");
                let printed = format!("{}{}", run.stdout, run.stderr);
                assert_eq!(secrets_in(&printed), [""; 0], "{name}: {printed}");
            }
        }
    }

    // The command to run instead is the one given, but for its answer, which
    // only the agent can fill in again.
    #[test]
    fn when_the_workspace_was_renamed_then_the_command_to_run_leaves_a_place_for_the_words() {
        let env = setup();
        let given = [
            "--last-words",
            "i1=quokka vermilion",
            "--last-words=i2=marzipan",
        ];
        let check = ["--workspace", "repo", "session", "check", "--have-all"];
        let refused = s1(&env, &[&check[..], &given].concat());
        assert!(
            refused
                .stderr
                .contains("--have-all --last-words 'i1=<words>' --last-words 'i2=<words>'`"),
            "{}",
            refused.stderr
        );
    }

    // The notice of a refused write (FR-012) is on the session's next
    // command, read or write.
    #[test]
    fn when_each_is_refused_then_the_next_commands_notice_names_only_the_command() {
        let env = setup();
        for (name, args) in refused_with_secrets(&env) {
            s1(&env, &strs(&args));
            let next = s1_json(&env, &["session", "show", "s1"]);
            let notices = next["notices"].to_string();
            assert_eq!(secrets_in(&notices), [""; 0], "{name}");
            if args.iter().any(|arg| arg == "--have-all") {
                assert!(
                    notices.contains("refused and changed nothing: session check ("),
                    "{name}: {notices}"
                );
            }
        }
    }

    #[test]
    fn when_each_is_refused_and_one_is_right_then_no_file_holds_what_was_given() {
        let env = setup();
        for (_, args) in refused_with_secrets(&env) {
            s1(&env, &strs(&args));
        }
        let asked = asked(&env);
        // Right, and unlike the instruction's own text, which is stored.
        let right: Vec<String> = asked
            .iter()
            .map(|id| env.last_words(id).to_uppercase().replace(' ', "~"))
            .collect();
        let given: Vec<(&str, &str)> = asked
            .iter()
            .zip(&right)
            .map(|(id, words)| (id.as_str(), words.as_str()))
            .collect();
        let answered = answer(&env, &given);
        assert_eq!(answered.code, 0, "{}", answered.stderr);
        let mut read = Vec::new();
        for file in files(env.root.path()) {
            let Some(bytes) = held_in(&file) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            assert_eq!(secrets_in(&text), [""; 0], "{}", file.display());
            for words in &right {
                assert!(!text.contains(words), "{} in {}", words, file.display());
            }
            read.push(file);
        }
        let database = env.data.join("orcnotes.db");
        assert!(read.contains(&database), "{read:?}");
    }

    #[test]
    fn when_a_connected_machine_answers_then_its_operation_has_the_fields_it_always_had() {
        let service = SyncService::start();
        let env = linked::working(&service, "mac", None);
        env.have_all("s1");
        let sent = operation(&service);
        assert_eq!(
            fields(&sent["body"]),
            [
                "answer",
                "carry_out",
                "effects",
                "expect",
                "missing",
                "new",
                "session",
                "v",
                "writer"
            ],
            "{sent}"
        );
    }

    #[test]
    fn when_a_connected_machine_answers_wrong_and_then_right_then_no_operation_holds_either() {
        let service = SyncService::start();
        let env = linked::working(&service, "mac", None);
        let asked = asked(&env);
        // Right, and unlike the instruction's own text, which is stored.
        let right: Vec<String> = asked
            .iter()
            .map(|id| env.last_words(id).to_uppercase().replace(' ', "~"))
            .collect();
        let secret = SECRET.join(" ");
        let wrong: Vec<(&str, &str)> = asked.iter().map(|id| (&**id, &*secret)).collect();
        let given: Vec<(&str, &str)> = asked
            .iter()
            .zip(&right)
            .map(|(id, words)| (&**id, &**words))
            .collect();

        let answers = [answer(&env, &wrong).code, answer(&env, &given).code];
        env.ok(&["sync", "now"]);

        assert_eq!(answers, [1, 0]);
        let held = operations(&service);
        assert!(held.iter().any(|(kind, _)| kind == "session.check"));
        for (kind, envelope) in held {
            assert_eq!(secrets_in(&envelope), [""; 0], "{kind}: {envelope}");
            for words in &right {
                assert!(!envelope.contains(words), "{words} in {kind}: {envelope}");
            }
        }
    }

    /// The kind and the envelope of every operation the service holds.
    fn operations(service: &SyncService) -> Vec<(String, String)> {
        let held = rusqlite::Connection::open(service.database()).unwrap();
        let mut read = held
            .prepare("SELECT kind, envelope FROM operations")
            .unwrap();
        read.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    fn fields(object: &Value) -> Vec<&str> {
        let mut fields: Vec<&str> = object
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        fields
    }

    /// The one `session.check` the service holds.
    fn operation(service: &SyncService) -> Value {
        let held = rusqlite::Connection::open(service.database()).unwrap();
        let sent: String = held
            .query_row(
                "SELECT envelope FROM operations WHERE kind = 'session.check'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str(&sent).unwrap()
    }

    /// Every file under `dir`, but the links in `bin` to the built CLI.
    fn files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                found.extend(files(&entry.path()));
            } else if kind.is_file() {
                found.push(entry.path());
            }
        }
        found
    }
}

/// A value in no quotes leaves its later words as arguments, and one of them
/// may be the command's own too, or start one of its.
mod given_a_word_that_stands_before_the_flag {
    use super::*;

    const QUOTES: &str = "Give each value in single quotes, --last-words '<id>=<words>'";

    /// What `args` print, a usage error.
    fn refused(env: &Env, args: &[&str]) -> String {
        let run = env.run(args);
        assert_eq!(run.code, 2, "{run:?}");
        format!("{}{}", run.stdout, run.stderr)
    }

    #[test]
    fn when_the_commands_own_name_comes_after_the_flag_too_then_only_the_quotes_are_explained() {
        let check = ["--session", "s1", "session", "check", "--have-all"];
        let given = ["--last-words", "i3=task", "check"];
        let printed = refused(&Env::with_session(), &[&check[..], &given].concat());
        assert!(
            printed.contains(QUOTES) && !printed.contains("unexpected argument"),
            "{printed}"
        );
    }

    #[test]
    fn when_the_sessions_name_comes_after_the_flag_too_then_only_the_quotes_are_explained() {
        let env = Env::with_session();
        env.ok(&["session", "start", "quokka", "--harness", "codex"]);
        let check = ["--session", "quokka", "session", "check", "--have-all"];
        let given = ["--last-words", "i1=x", "quokka"];
        let printed = refused(&env, &[&check[..], &given].concat());
        assert!(
            printed.contains(QUOTES) && !printed.contains("quokka"),
            "{printed}"
        );
    }

    #[test]
    fn when_a_wrong_argument_comes_only_before_the_flag_then_it_is_named() {
        let check = ["--session", "s1", "session", "check", "--bogus"];
        let given = ["--have-all", "--last-words", "i1=x"];
        let printed = refused(&Env::with_session(), &[&check[..], &given].concat());
        assert!(
            printed.contains("unexpected argument '--bogus'"),
            "{printed}"
        );
    }
}

/// AC-054: what a shell would run or expand, and what ends a quote.
#[cfg(unix)]
mod given_instructions_that_end_with_what_a_shell_reads {
    use super::*;
    use support::advice::{commands_in, shell_arguments};

    const ENDINGS: [&str; 3] = [
        "Before each push of the branch, check that you don't skip `touch ran-first` or $HOME",
        "When a build ends in failure, say why it's broken and run `touch ran-second`",
        "After every merge of the main branch, read $PATH, then the user's `touch ran-third` notes",
    ];

    /// The arguments a shell gives the command that `text` shows, its
    /// `<words>` filled with each instruction's last words but for the
    /// apostrophe, and how many files it made.
    fn run_as_shown(env: &Env, text: &str) -> (Vec<String>, usize) {
        let mut command = commands_in(text)
            .into_iter()
            .find(|command| command.contains("--last-words"))
            .unwrap_or_else(|| panic!("no proof shown: {text}"));
        for id in asked(env) {
            let words = env.last_words(&id).replace('\'', "");
            command = command.replace(&format!("{id}=<words>"), &format!("{id}={words}"));
        }
        let dir = tempfile::tempdir().unwrap();
        let args = shell_arguments(&command, dir.path());
        let made = std::fs::read_dir(dir.path()).unwrap().count();
        (args, made)
    }

    fn setup() -> Env {
        let env = with_instructions(&ENDINGS);
        env.sql("UPDATE instructions SET removed_at = '2026-01-01T00:00:00Z', removed_reason = 'x' WHERE layer = 'workspace'; DELETE FROM pending_instructions;");
        make_due(&env);
        env
    }

    #[test]
    fn when_the_form_the_refusal_shows_is_run_through_a_shell_then_it_clears_the_check() {
        let env = setup();
        let refused = s1(&env, &["log", "add", "Line."]);
        let (args, _) = run_as_shown(&env, &refused.stderr);
        env.ok(&strs(&args));
        assert_eq!(s1(&env, &["log", "add", "Line."]).code, 0);
    }

    #[test]
    fn when_the_form_the_refusal_shows_is_run_through_a_shell_then_nothing_in_it_runs() {
        let env = setup();
        let refused = s1(&env, &["log", "add", "Line."]);
        assert_eq!(run_as_shown(&env, &refused.stderr).1, 0);
    }
}

/// FR-058: wherever the flag is named with a value, it's in single quotes.
mod given_every_text_that_shows_the_flag {
    use super::*;

    #[test]
    fn then_its_value_is_in_single_quotes() {
        let env = due();
        let asked = asked(&env);
        let shown = [
            s1(&env, &["session", "check", "--help"]),
            s1(&env, &["session", "check", "-h"]),
            s1(&env, &["session", "check"]),
            s1(&env, &["log", "add", "Line."]),
            s1(&env, &["log", "add", "Line."]),
            s1(&env, &["session", "check", "--have-all"]),
            answer(&env, &[("i99", "x")]),
            answer(&env, &[(&asked[0], "x"), (&asked[0], "x")]),
            s1(&env, &["session", "check", "--have-all", "--last-words"]),
            s1(
                &env,
                &["session", "check", "--have-all", "--last-words", "x"],
            ),
            s1(
                &env,
                &[
                    "session",
                    "check",
                    "--have-all",
                    "--last-words",
                    "i1=x",
                    "y",
                ],
            ),
            s1(&env, &["session", "check", "--last-words", "i1=x"]),
            s1(&env, &["entry", "list", "--last-words", "i1=x"]),
            s1(&env, &["session", "show", "s1", "--last-words", "i1=x"]),
        ];
        for run in shown {
            let text = format!("{}{}", run.stdout, run.stderr);
            assert!(text.contains("--last-words"), "{text}");
            let bare: Vec<&str> = text
                .split("--last-words")
                .skip(1)
                .filter(|rest| rest.starts_with([' ', '=']))
                .filter_map(|rest| rest[1..].split_whitespace().next())
                .filter(|value| value.contains(['<', '=']) && !value.starts_with('\''))
                .collect();
            assert_eq!(bare, [""; 0], "{text}");
        }
    }

    #[test]
    fn when_help_is_asked_for_then_it_says_why() {
        let help = s1(&due(), &["session", "check", "--help"]).stdout;
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            help.contains("--last-words '<id>=<words>'")
                && help.contains(
                    "inside double quotes a shell runs what is in backticks and expands `$`"
                )
                && help.contains("Leave an apostrophe out"),
            "{help}"
        );
    }
}
