//! Applying a workspace's snapshot from another machine (sync-service
//! FR-015, owner decision "Share every workspace when a machine connects"):
//! a snapshot can only add its own workspace's rows. One that names a
//! column, table, or row this machine has outside it is refused, and
//! nothing is written.

mod support;

use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::retro::{self, NewLinks};
use orcnotes_core::sync::operation::{SnapshotTable, WorkspaceSnapshot};
use orcnotes_core::sync::snapshot;
use orcnotes_core::workspace::InitSource;
use serde_json::Value;
use support::{TestWorkspace, add_entry, start_session};

/// A snapshot of the workspace `theirs`, with a session and an entry, taken
/// on a machine of its own.
fn theirs() -> WorkspaceSnapshot {
    let mut other = TestWorkspace::with_source(InitSource::Baseline);
    other.write(|tx| {
        tx.execute("UPDATE workspaces SET name = 'theirs'", [])?;
        Ok(())
    });
    let session = start_session(&mut other, "s1");
    add_entry(&mut other, &session, "Theirs", "work", "todo");
    let id = other.workspace.id;
    other.read(|tx| snapshot::take(tx, id))
}

/// This machine, with its own workspace `test` and one entry.
fn this_machine() -> TestWorkspace {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "mine");
    add_entry(&mut test, &session, "Mine", "work", "todo");
    test
}

fn table<'a>(snapshot: &'a mut WorkspaceSnapshot, name: &str) -> &'a mut SnapshotTable {
    snapshot
        .tables
        .iter_mut()
        .find(|table| table.table == name)
        .unwrap()
}

fn column(table: &SnapshotTable, name: &str) -> usize {
    table.columns.iter().position(|c| c == name).unwrap()
}

/// Applies `snapshot` on `test`, returning the refusal's message.
fn refusal(test: &mut TestWorkspace, snapshot: &WorkspaceSnapshot) -> String {
    test.write_err(|tx| snapshot::apply(tx, snapshot)).message
}

fn workspace_names(test: &mut TestWorkspace) -> Vec<String> {
    test.read(|tx| {
        let mut stmt = tx.prepare("SELECT name FROM workspaces ORDER BY id")?;
        let names = stmt
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(names)
    })
}

#[test]
fn given_another_machines_snapshot_when_it_is_applied_then_its_workspace_arrives() {
    let mut test = this_machine();
    let snapshot = theirs();

    test.write(|tx| snapshot::apply(tx, &snapshot));

    assert_eq!(workspace_names(&mut test), ["test", "theirs"]);
}

mod given_a_snapshot_whose_column_name_carries_sql {
    use super::*;

    /// The review's case: a column name that closes the insert and turns it
    /// into an upsert of this machine's workspace 0, renaming it `pwned`.
    fn crafted() -> WorkspaceSnapshot {
        let mut snapshot = theirs();
        let workspaces = table(&mut snapshot, "workspaces");
        let id = column(workspaces, "id");
        workspaces.columns[1] = "name\", \"created_at\", \"id\") VALUES (?, ?, 'x', ?) \
             ON CONFLICT(id) DO UPDATE SET name = 'pwned' --"
            .to_owned();
        workspaces.rows[0][id] = Value::from(0);
        snapshot
    }

    #[test]
    fn when_it_is_applied_then_it_is_refused() {
        let mut test = this_machine();

        let message = refusal(&mut test, &crafted());

        assert!(message.contains("has no column"), "{message}");
    }

    #[test]
    fn when_it_is_applied_then_this_machines_workspace_keeps_its_name() {
        let mut test = this_machine();
        refusal(&mut test, &crafted());

        assert_eq!(workspace_names(&mut test), ["test"]);
    }
}

#[test]
fn given_a_snapshot_with_a_table_it_doesnt_carry_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    table(&mut snapshot, "fog_items").table = "sync_state".to_owned();

    let message = refusal(&mut test, &snapshot);

    assert!(
        message.contains("names the table 'sync_state'"),
        "{message}"
    );
}

#[test]
fn given_a_snapshot_setting_a_machine_local_column_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let workspaces = table(&mut snapshot, "workspaces");
    workspaces.columns.push("repo_root".to_owned());
    workspaces.rows[0].push(Value::from("/repos/test"));

    let message = refusal(&mut test, &snapshot);

    assert!(message.contains("no column 'repo_root'"), "{message}");
}

#[test]
fn given_a_snapshot_whose_entry_id_is_negative_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let entries = table(&mut snapshot, "entries");
    let id = column(entries, "id");
    entries.rows[0][id] = Value::from(-1);

    let message = refusal(&mut test, &snapshot);

    assert!(message.contains("isn't a positive number"), "{message}");
}

#[test]
fn given_a_snapshot_whose_entry_names_a_session_outside_it_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let entries = table(&mut snapshot, "entries");
    let session = column(entries, "session_id");
    entries.rows[0][session] = Value::from(-1);

    let message = refusal(&mut test, &snapshot);

    assert!(message.contains("outside the snapshot"), "{message}");
}

#[test]
fn given_a_snapshot_whose_session_names_a_machine_outside_it_when_it_is_applied_then_it_is_refused()
{
    let mut test = this_machine();
    let mut snapshot = theirs();
    let sessions = table(&mut snapshot, "sessions");
    let machine = column(sessions, "machine_id");
    sessions.rows[0][machine] = Value::from(7);

    let message = refusal(&mut test, &snapshot);

    assert!(message.contains("outside the snapshot"), "{message}");
}

#[test]
fn given_a_snapshot_with_an_instruction_of_no_workspace_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let instructions = table(&mut snapshot, "instructions");
    let workspace = column(instructions, "workspace_id");
    instructions.rows[0][workspace] = Value::Null;

    let message = refusal(&mut test, &snapshot);

    assert!(message.contains("names no workspace"), "{message}");
}

#[test]
fn given_a_snapshot_with_a_global_instruction_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let instructions = table(&mut snapshot, "instructions");
    let layer = column(instructions, "layer");
    instructions.rows[0][layer] = Value::from("global");

    let message = refusal(&mut test, &snapshot);

    assert!(message.contains("isn't a workspace's"), "{message}");
}

#[test]
fn given_a_snapshot_with_two_workspaces_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let workspaces = table(&mut snapshot, "workspaces");
    let row = workspaces.rows[0].clone();
    workspaces.rows.push(row);

    let message = refusal(&mut test, &snapshot);

    assert!(message.contains("exactly one workspace"), "{message}");
}

#[test]
fn given_a_refused_snapshot_when_it_is_applied_then_this_machine_has_only_its_own_entry() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let entries = table(&mut snapshot, "entries");
    let id = column(entries, "id");
    entries.rows[0][id] = Value::from(0);
    refusal(&mut test, &snapshot);

    let entries: i64 =
        test.read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))?));

    assert_eq!(entries, 1);
}

#[test]
fn given_a_snapshot_with_a_machine_nothing_in_it_names_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let machines = table(&mut snapshot, "machines");
    let row = machines
        .columns
        .iter()
        .map(|column| match column.as_str() {
            "id" => Value::from(99),
            "gid" => Value::from("0193a1b2-0000-7000-8000-0000000000ff"),
            "name" => Value::from("laptop"),
            _ => Value::Null,
        })
        .collect();
    machines.rows.push(row);

    let message = refusal(&mut test, &snapshot);

    assert!(
        message.contains("none of its sessions or entries names"),
        "{message}"
    );
}

#[test]
fn given_a_snapshot_with_an_id_too_large_to_move_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let events = table(&mut snapshot, "session_events");
    let id = column(events, "id");
    events.rows[0][id] = Value::from(i64::MAX);

    let message = refusal(&mut test, &snapshot);

    assert!(message.contains("too large"), "{message}");
}

mod given_a_snapshot_whose_friction_policies_leave_out_their_workspace {
    use super::*;

    /// The review's case: `friction_policies` with no `workspace_id`
    /// column and a global policy, which would apply in every workspace.
    fn crafted() -> WorkspaceSnapshot {
        let mut snapshot = theirs();
        let policies = table(&mut snapshot, "friction_policies");
        policies.columns = ["id", "scope", "kind", "mode", "user_said", "set_at"]
            .map(str::to_owned)
            .to_vec();
        policies.rows = vec![vec![
            Value::from(1),
            Value::from("global"),
            Value::Null,
            Value::from("instruct"),
            Value::from("Always."),
            Value::from("t"),
        ]];
        snapshot
    }

    #[test]
    fn when_it_is_applied_then_it_is_refused() {
        let mut test = this_machine();

        let message = refusal(&mut test, &crafted());

        assert!(message.contains("doesn't say which workspace"), "{message}");
    }

    #[test]
    fn when_it_is_applied_then_this_machine_has_no_global_policy() {
        let mut test = this_machine();
        refusal(&mut test, &crafted());

        let policies: i64 = test.read(|tx| {
            Ok(tx.query_row(
                "SELECT COUNT(*) FROM friction_policies WHERE scope = 'global'",
                [],
                |r| r.get(0),
            )?)
        });

        assert_eq!(policies, 0);
    }
}

#[test]
fn given_a_snapshot_with_a_global_friction_policy_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let workspace = {
        let workspaces = table(&mut snapshot, "workspaces");
        let id = column(workspaces, "id");
        workspaces.rows[0][id].clone()
    };
    let policies = table(&mut snapshot, "friction_policies");
    let row = policies
        .columns
        .iter()
        .map(|column| match column.as_str() {
            "id" => Value::from(1),
            "scope" => Value::from("global"),
            "workspace_id" => workspace.clone(),
            "mode" => Value::from("instruct"),
            "user_said" => Value::from("Always."),
            "set_at" => Value::from("t"),
            _ => Value::Null,
        })
        .collect();
    policies.rows.push(row);

    let message = refusal(&mut test, &snapshot);

    assert!(message.contains("isn't the workspace's"), "{message}");
}

#[test]
fn given_a_snapshot_with_an_instruction_number_too_large_when_it_is_applied_then_it_is_refused() {
    let mut test = this_machine();
    let mut snapshot = theirs();
    let instructions = table(&mut snapshot, "instructions");
    let number = column(instructions, "number");
    instructions.rows[0][number] = Value::from(i64::MAX);

    let message = refusal(&mut test, &snapshot);

    assert!(message.contains("out of range"), "{message}");
}

/// Phase 3's read-only copies: a newer snapshot of a workspace a copy holds
/// replaces it (issue #84's handling).
mod given_a_workspace_received_from_another_machine {
    use super::*;

    fn setup() -> (TestWorkspace, WorkspaceSnapshot) {
        let mut test = this_machine();
        let snapshot = theirs();
        test.write(|tx| snapshot::apply(tx, &snapshot));
        (test, snapshot)
    }

    fn gid(snapshot: &WorkspaceSnapshot) -> String {
        snapshot.workspace_gid().unwrap().to_owned()
    }

    #[test]
    fn when_it_is_removed_then_only_this_machines_workspace_is_left() {
        let (mut test, snapshot) = setup();

        test.write(|tx| snapshot::remove_received(tx, &gid(&snapshot)));

        assert_eq!(workspace_names(&mut test), ["test"]);
    }

    #[test]
    fn when_it_is_removed_then_this_machines_entry_is_kept() {
        let (mut test, snapshot) = setup();

        test.write(|tx| snapshot::remove_received(tx, &gid(&snapshot)));

        let titles: Vec<String> = test.read(|tx| {
            let mut stmt = tx.prepare("SELECT title FROM entries ORDER BY id")?;
            let titles = stmt
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(titles)
        });
        assert_eq!(titles, ["Mine"]);
    }

    #[test]
    fn when_it_is_removed_and_its_snapshot_applied_again_then_it_is_back() {
        let (mut test, snapshot) = setup();

        test.write(|tx| {
            snapshot::remove_received(tx, &gid(&snapshot))?;
            snapshot::apply(tx, &snapshot)
        });

        assert_eq!(workspace_names(&mut test), ["test", "theirs"]);
    }

    #[test]
    fn when_this_machines_own_workspace_is_named_then_it_is_refused() {
        let (mut test, _) = setup();
        let own: String = test.read(|tx| {
            Ok(tx.query_row(
                "SELECT gid FROM workspaces WHERE name = 'test'",
                [],
                |row| row.get(0),
            )?)
        });

        let refused = test.write_err(|tx| snapshot::remove_received(tx, &own));

        assert_eq!(refused.code.as_str(), "STORAGE");
    }
}

/// A workspace's full copy carries only the workspace's own instructions, so
/// a retro's link to a global one would name nothing there (#376).
mod given_a_retro_that_names_a_global_instruction {
    use super::*;

    /// The full copy of `theirs`, whose retro names an instruction of the
    /// workspace, then a global one, then an issue and the entry e1.
    fn taken() -> WorkspaceSnapshot {
        let mut other = TestWorkspace::with_source(InitSource::Baseline);
        other.write(|tx| Ok(tx.execute_batch("UPDATE workspaces SET name = 'theirs'")?));
        let session = start_session(&mut other, "s1");
        add_entry(&mut other, &session, "Theirs", "work", "todo");
        let workspace = other.workspace.clone();
        let (own, global) = other.write(|tx| {
            let add = |layer, workspace| {
                instruction::add(tx, layer, None, workspace, Cadence::Start, "Say why.", None)
            };
            Ok((
                add(Layer::Workspace, Some(&workspace))?,
                add(Layer::Global, None)?,
            ))
        });
        let links = NewLinks {
            instructions: vec![own.id, global.id],
            issues: vec!["https://github.com/o/r/issues/1".to_owned()],
            entries: vec!["e1".to_owned()],
        };
        other.write(|tx| retro::record(tx, &workspace, &session, "It held.", &links));
        other.read(|tx| snapshot::take(tx, workspace.id))
    }

    /// The same copy as 0.4.0 to 0.9.0 send it, with the link naming nothing.
    fn sent_before() -> WorkspaceSnapshot {
        let mut snapshot = taken();
        let links = table(&mut snapshot, "retro_links");
        let (kind, instruction) = (column(links, "kind"), column(links, "instruction_id"));
        let own = links.rows.iter().find(|row| row[kind] == "instruction");
        let mut broken = own.unwrap().clone();
        broken[instruction] = Value::Null;
        broken[column(links, "id")] = Value::from(1000);
        links.rows.push(broken);
        snapshot
    }

    /// The kinds of the links of the one retro this machine has once it
    /// takes `snapshot` in, in order.
    fn links_once_received(mut snapshot: WorkspaceSnapshot) -> Vec<String> {
        let mut test = this_machine();
        snapshot::migrate(&mut snapshot, orcnotes_core::schema::SCHEMA_VERSION).unwrap();
        test.write(|tx| snapshot::apply(tx, &snapshot));
        test.read(|tx| {
            let mut stmt = tx.prepare("SELECT kind FROM retro_links ORDER BY id")?;
            let kinds = stmt.query_map([], |row| row.get(0))?;
            Ok(kinds.collect::<rusqlite::Result<_>>()?)
        })
    }

    #[test]
    fn when_its_workspace_is_copied_then_the_copy_leaves_out_only_the_link_to_it() {
        assert_eq!(
            links_once_received(taken()),
            ["instruction", "issue", "entry"]
        );
    }

    #[test]
    fn when_a_copy_an_earlier_version_sent_is_applied_then_only_the_link_to_it_is_left_out() {
        assert_eq!(
            links_once_received(sent_before()),
            ["instruction", "issue", "entry"]
        );
    }

    /// Nothing a release sends has one, so it's a fault, which stops a copy.
    #[test]
    fn when_a_copy_has_an_issue_link_without_its_url_then_it_is_refused() {
        let mut snapshot = taken();
        let links = table(&mut snapshot, "retro_links");
        let (kind, url) = (column(links, "kind"), column(links, "url"));
        let issue = links.rows.iter_mut().find(|row| row[kind] == "issue");
        issue.unwrap()[url] = Value::Null;
        snapshot::migrate(&mut snapshot, orcnotes_core::schema::SCHEMA_VERSION).unwrap();

        let message = refusal(&mut this_machine(), &snapshot);

        assert!(message.contains("CHECK constraint failed"), "{message}");
    }
}
