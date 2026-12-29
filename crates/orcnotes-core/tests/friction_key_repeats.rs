//! A new friction key that repeats one of the workspace's, but for an
//! `area:` prefix that only one of the two has, is refused, so one cause
//! counts under one key (agent-paper-cuts FR-045, #246). Two different
//! prefixes are two causes. A replay is never refused.

mod support;

use orcnotes_core::checkpoint::{self, GivenFriction, ItemId, Outcome, Settle};
use orcnotes_core::friction::{self, FrictionKey};
use orcnotes_core::session::Session;
use orcnotes_core::session_work::{self, WriteOptions};
use orcnotes_core::sync::scope::{self, Machine, Recorded, Writer};
use orcnotes_core::workspace::{self, InitSource, Workspace};
use orcnotes_core::{Error, ErrorCode, Result};
use rusqlite::Connection;
use support::{TestWorkspace, friction_tables, start_session};

/// Bare and prefixed keys: two causes, two prefixes, two prefixes at once,
/// and marks that make no prefix.
const KEYS: [&str; 9] = ["x", "y", "a:x", "b:x", "a:y", "a:b:x", "a/x", "a-x", "a.x"];

/// The pairs of [`KEYS`] that are one cause, in either order.
const ONE_CAUSE: [[&str; 2]; 3] = [["x", "a:x"], ["x", "b:x"], ["y", "a:y"]];

mod given_every_pair_of_bare_and_prefixed_keys {
    use super::*;

    /// The pairs `record` refuses as one cause, each recorded in the same
    /// workspace, as it was before any.
    fn refused(
        record: impl Fn(&Connection, &Workspace, &Session, [&str; 2]) -> Result<()>,
    ) -> Vec<[&'static str; 2]> {
        let (mut test, session) = setup();
        let mut refused = Vec::new();
        for pair in pairs() {
            let recorded = undone(&mut test, |tx, workspace| {
                record(tx, workspace, &session, pair)
            });
            if let Err(error) = recorded {
                assert_eq!(error.code, ErrorCode::FrictionKeyExists, "{error:?}");
                refused.push(pair);
            }
        }
        refused
    }

    /// [`ONE_CAUSE`] in both orders, in the order of [`pairs`].
    fn one_cause() -> Vec<[&'static str; 2]> {
        let mut pairs = pairs();
        pairs.retain(|[one, other]| {
            ONE_CAUSE.contains(&[*one, *other]) || ONE_CAUSE.contains(&[*other, *one])
        });
        pairs
    }

    fn pairs() -> Vec<[&'static str; 2]> {
        let with_each = |first| KEYS.map(|second| [first, second]);
        KEYS.into_iter().flat_map(with_each).collect()
    }

    #[test]
    fn when_friction_add_records_both_then_only_a_pair_of_one_cause_is_refused() {
        let refused = refused(|tx, workspace, session, [first, second]| {
            add_in(tx, workspace, session, first)?;
            add_in(tx, workspace, session, second)
        });

        assert_eq!(refused, one_cause());
    }

    #[test]
    fn when_a_settle_records_the_second_then_only_a_pair_of_one_cause_is_refused() {
        let refused = refused(|tx, workspace, session, [first, second]| {
            add_in(tx, workspace, session, first)?;
            settle_in(tx, workspace, session, &[second])
        });

        assert_eq!(refused, one_cause());
    }

    #[test]
    fn when_one_settle_records_both_then_only_a_pair_of_one_cause_is_refused() {
        let refused =
            refused(|tx, workspace, session, pair| settle_in(tx, workspace, session, &pair));

        assert_eq!(refused, one_cause());
    }

    #[test]
    fn when_a_replay_records_the_second_then_none_is_refused() {
        let refused = refused(|tx, workspace, session, [first, second]| {
            add_in(tx, workspace, session, first)?;
            replay(first != second, || add_in(tx, workspace, session, second))
        });

        assert_eq!(refused, Vec::<[&str; 2]>::new());
    }

    #[test]
    fn when_a_replayed_settle_records_the_second_then_none_is_refused() {
        let refused = refused(|tx, workspace, session, [first, second]| {
            add_in(tx, workspace, session, first)?;
            replay(first != second, || {
                settle_in(tx, workspace, session, &[second])
            })
        });

        assert_eq!(refused, Vec::<[&str; 2]>::new());
    }
}

mod given_a_bare_and_a_prefixed_key_of_one_cause_both_recorded {
    use super::*;

    /// As a release to 0.11.0 recorded them.
    fn setup_both() -> (TestWorkspace, Session) {
        let (mut test, session) = setup();
        add(&mut test, &session, "x").unwrap();
        write(&mut test, &session, |tx, workspace| {
            replay(true, || add_in(tx, workspace, &session, "a:x"))
        })
        .unwrap();
        (test, session)
    }

    #[test]
    fn when_the_bare_one_recurs_then_it_is_recorded() {
        let (mut test, session) = setup_both();
        assert!(add(&mut test, &session, "x").is_ok());
    }

    #[test]
    fn when_the_prefixed_one_recurs_then_it_is_recorded() {
        let (mut test, session) = setup_both();
        assert!(add(&mut test, &session, "a:x").is_ok());
    }

    #[test]
    fn when_another_prefix_is_given_then_it_is_refused_over_the_bare_one() {
        let (mut test, session) = setup_both();
        let refused = add(&mut test, &session, "b:x").unwrap_err();
        assert_eq!(existing(&refused), ["x"]);
    }
}

mod given_two_prefixed_keys_of_one_cause {
    use super::*;

    #[test]
    fn when_the_bare_one_is_given_then_the_refusal_names_both() {
        let (mut test, session) = setup();
        for key in ["b:x", "a:x"] {
            add(&mut test, &session, key).unwrap();
        }

        let refused = add(&mut test, &session, "x").unwrap_err();

        assert_eq!(existing(&refused), ["a:x", "b:x"]);
    }
}

mod given_another_workspace_with_the_prefixed_key {
    use super::*;

    #[test]
    fn when_the_bare_one_is_given_here_then_it_is_recorded() {
        let (mut test, session) = setup();
        add(&mut test, &session, "a:x").unwrap();
        test.write(|tx| {
            let folder = orcnotes_core::detect::Locator::Named("second".to_owned());
            let second = workspace::init(tx, &folder, None, &InitSource::Empty)?;
            tx.execute("UPDATE friction_keys SET workspace_id = ?1", [second.id])?;
            Ok(())
        });

        assert!(add(&mut test, &session, "x").is_ok());
    }
}

mod given_the_friction_question_and_a_recorded_key {
    use super::*;

    #[test]
    fn when_a_settle_repeats_it_after_a_new_key_then_nothing_is_recorded() {
        let (mut test, session) = setup();
        add(&mut test, &session, "a:x").unwrap();
        let before = friction_tables(&mut test);

        let refused = settle_recording(&mut test, &session, &["new", "x"]);

        assert_eq!(
            (refused.is_err(), friction_tables(&mut test)),
            (true, before)
        );
    }
}

/// A workspace with the session `s1`, whose checkpoint c2 asks only the
/// friction question.
fn setup() -> (TestWorkspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    support::ack_all(&mut test, "s1");
    test.write(|tx| {
        // Three of one key would hold the next write.
        tx.execute("UPDATE workspaces SET friction_after = 100", [])?;
        checkpoint::run(tx, &workspace, &session)
    });
    (test, session)
}

/// Records one occurrence of `key` as `friction add` does.
fn add(test: &mut TestWorkspace, session: &Session, key: &str) -> Result<()> {
    write(test, session, |tx, workspace| {
        add_in(tx, workspace, session, key)
    })
}

/// Settles c2's friction item recording each of `keys`, as `checkpoint
/// settle --friction-key` does.
fn settle_recording(test: &mut TestWorkspace, session: &Session, keys: &[&str]) -> Result<()> {
    write(test, session, |tx, workspace| {
        settle_in(tx, workspace, session, keys)
    })
}

fn write(
    test: &mut TestWorkspace,
    session: &Session,
    body: impl FnOnce(&Connection, &Workspace) -> Result<()>,
) -> Result<()> {
    let workspace = test.workspace.clone();
    let options = WriteOptions::skipping_checkpoint();
    test.test.store.write(|tx| {
        session_work::session_write(tx, &workspace, session, &options, || body(tx, &workspace))
            .map(|_| ())
    })
}

/// What `body` gives, with whatever it wrote undone.
fn undone(
    test: &mut TestWorkspace,
    body: impl FnOnce(&Connection, &Workspace) -> Result<()>,
) -> Result<()> {
    let workspace = test.workspace.clone();
    let mut given = Ok(());
    let _: Result<()> = test.test.store.write(|tx| {
        given = body(tx, &workspace);
        Err(Error::new(ErrorCode::InvalidInput, "undone"))
    });
    given
}

/// Runs `body` as the replay of another machine's operation, which recorded
/// one occurrence, of a key it made when `new_key`.
fn replay(new_key: bool, body: impl FnOnce() -> Result<()>) -> Result<()> {
    let this = Machine {
        gid: "0193a1b2-0000-7000-8000-000000000001".to_owned(),
        name: "mac".to_owned(),
        slot: 1,
    };
    let writer = Writer {
        known: vec![this.clone()],
        service: None,
        this,
    };
    let rows = if new_key { 2 } else { 1 };
    let recorded = Recorded {
        gids: std::iter::repeat_with(scope::new_gid).take(rows).collect(),
        numbers: Vec::new(),
    };
    let at = || "2026-01-01T00:00:00Z".to_owned();
    scope::replay("op".to_owned(), at(), at(), Some(writer), recorded, body)
}

fn add_in(tx: &Connection, workspace: &Workspace, session: &Session, key: &str) -> Result<()> {
    let key = FrictionKey::new(key)?;
    friction::add(tx, workspace, session, "shell".parse()?, &key, None).map(|_| ())
}

fn settle_in(
    tx: &Connection,
    workspace: &Workspace,
    session: &Session,
    keys: &[&str],
) -> Result<()> {
    let settle = Settle {
        outcome: Outcome::Recorded,
        note: None,
        follow_ups: None,
    };
    let given = keys
        .iter()
        .map(|key| {
            Ok(GivenFriction {
                kind: "shell".parse()?,
                key: FrictionKey::new(key)?,
                note: None,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let ids = [ItemId::parse("c2.1")?];
    checkpoint::settle_recording(tx, workspace, session, &ids, &settle, &given).map(|_| ())
}

/// The keys a refusal says the workspace has.
fn existing(refused: &Error) -> Vec<String> {
    let details = refused.details.as_ref().unwrap();
    details["existing"]
        .as_array()
        .unwrap()
        .iter()
        .map(|key| key["key"].as_str().unwrap().to_owned())
        .collect()
}
