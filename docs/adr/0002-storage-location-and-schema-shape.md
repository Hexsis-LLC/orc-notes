---
status: accepted
---

# Store OR Notes in one app-data database with whole entry versions

> Amended on 2026-12-04: schema 9 (the Cadre track `sync-service`, phase 5) adds `instructions.scope_machine`, the global ID of the one machine an instruction applies on, and `instructions.owner_machine`, the global ID of the machine that owns one another machine made, NULL for this machine's own. A machine instruction is stored as `layer = 'global'` with a `scope_machine`, and an instruction for one harness on one machine as `layer = 'harness'` with one, so the layer's `CHECK` and the table's triggers stay as they are and no table is rebuilt. Only storage sees this: the core's model, the CLI, the app, and the operation bodies say `machine` and machine and harness ([decision](../product-decisions.md#apply-global-and-harness-instructions-on-all-the-owners-machines)). Replay brings a schema 8 snapshot to 9 on arrival, on the migration chain [ADR 0024](0024-rename-a-workspace-with-former-names.md) started.

> Amended on 2026-12-04: a workspace outside any repository keeps the folder it was made in, still with a null `repo_root`, which stays the key a repository's workspace is found by. The folder is a machine-local row in `sync_state`, `folder:<workspace global ID>`, so no schema change was needed; the next schema change may move it into a column. `workspace::location` reads a workspace's location from either ([decision](../product-decisions.md#show-where-each-workspace-lives-on-every-machine)).

> Amended on 2026-12-04: a workspace outside any repository keeps the folder it was made in, still with a null `repo_root`, which stays the key a repository's workspace is found by. The folder is a machine-local row in `sync_state`, `folder:<workspace global ID>`, so no schema change was needed; the next schema change may move it into a column. A location another machine sent is kept apart, as `location:<workspace global ID>`, and read last, so it never stands for a checkout on this machine. `workspace::location` reads a workspace's location from `repo_root`, the folder, then the sent location ([decision](../product-decisions.md#show-where-each-workspace-lives-on-every-machine)).

> Amended on 2026-11-29: schema version 2 adds the **Session log** in two tables: `log_lines`, one row per line with its session, text, and time, and `log_line_entries`, the entries each line names as `(log_line_id, entry_id)`. Lines are only ever inserted. The core now takes the backup inside the migration's `BEGIN IMMEDIATE` transaction, after re-reading `user_version`, so processes opening an older database at once write one backup between them; a backup name already taken gets `-2`, `-3`, and so on ([decision](../product-decisions.md#keep-the-orchestrators-log-in-or-notes)).

> Amended on 2026-11-29: schema version 3 adds reasons, session, fog, and instruction events, staleness rules, human notes, soft resolution of fog and instructions, and the tables that hold pending instructions and acknowledgements; [ADR 0005](0005-schema-version-3-reasons-events-and-rules.md) records them ([decision](../product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)).

> Amended on 2026-11-29: schema version 4 adds `entries.checked_at`, the staleness clock an entry's check-within rule is measured from; [ADR 0005](0005-schema-version-3-reasons-events-and-rules.md)'s amendment records it ([decision](../product-decisions.md#enforce-the-staleness-rules-agents-declare)).

> Amended on 2026-11-29: `session start` also refuses a name a deleted session holds, ignoring case, so a new session never hides a deleted one from `session restore`. The `sessions` index still covers only sessions that aren't deleted, because data from before this rule can hold several deleted sessions of one name; `session restore --deleted-at <time>` picks one of them ([decision](../product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)).

> Amended on 2026-11-29: schema version 5 adds next steps, follow-ups, checkpoints, friction, and workspace thresholds, and an entry version's snapshot gains the entry's `next_step` and `next_by`; [ADR 0010](0010-tracking-health-schema-version-5.md) records them ([decision](../product-decisions.md#give-every-unfinished-entry-a-next-step)).

> Amended on 2026-11-30: with the rename to Orc Notes the database is `orcnotes.db` in `<app-data>/com.hexsis.orcnotes/`, and `ORCNOTES_DATA_DIR` replaces the folder. The first resolution after the rename moves the old `com.exaby73.ornotes` folder there once, keeping it renamed as a backup and leaving a plain file at its path; any `ORNOTES_*` variable is refused with `ENV_VAR_RENAMED` ([decision](../product-decisions.md#rename-or-notes-to-orc-notes), [ADR 0012](0012-rename-to-orc-notes.md)).

> Amended on 2026-12-01: schema version 6 is identity for sync ([sync-service FR-014](../../.cadre/tracks/sync-service/spec.md), [ADR 0015](0015-sync-operations-and-ids.md)). Every synced row (`workspaces`, `sessions`, `workflows`, `statuses`, `transitions`, `entries`, `fog_items`, `instructions`, `log_lines`, `instruction_acks`, the friction tables, `machines`) gains `gid`, a UUID version 7 with a unique index, beside its local integer key, which stays; the migration gives each existing row one in Rust, after its SQL. An `AFTER INSERT` trigger fills `gid` through `orcnotes_gid()`, a function every connection the core opens registers (`sync::scope::register`), so no insert in the core changes: within a write it makes the ID fresh and records it, and replaying an operation hands back the IDs it recorded, in the same order, so every machine names the rows an operation adds the same way. `checkpoints` and `checkpoint_items` are facts the writing machine judged, so their trigger (`orcnotes_fact_gid()`) always makes a fresh ID, which the operation's `effects` carry. Each history table gains `op`, `written_on`, and `applied_at`, filled by a trigger for new rows (the operation and machine only on a connected machine) and null for older ones. Every write runs in one scope, `Store::write`, which gives it one time, this machine's clock as it begins: `clock::now()` and the relative times rules judge return it, so every row a write touches carries that time, and a replay the time the operation was written. `workspaces.remote_url` holds a repository workspace's normalized Git remote; `sessions.machine_id` and `entries.runs_on` name rows of the new `machines` table; `sync_outbox` and `sync_state` are the machine's own sync bookkeeping, never sent as rows. A connection that hasn't registered the functions, such as the `sqlite3` shell, can't insert into a synced table; Orc Notes' own connections all register them. The migration backs up first, as every migration does, and invents nothing.

> Amended on 2026-12-04: schema version 8 adds `workspace_renames`, one row per rename of a workspace, so a workspace's `name` can now change while its row, `repo_root`, and global ID stay ([decision](../product-decisions.md#let-agents-rename-a-workspace), [ADR 0024](0024-rename-a-workspace-with-former-names.md)).

OR Notes keeps every workspace in one SQLite database ([ADR 0001](0001-sqlite-for-workspace-data-and-history.md)). This records where that database lives and the shape of its schema, which the CLI, the core, and the future desktop app all depend on.

## Location

The database is `ornotes.db` in the OS app-data folder under the identifier `com.exaby73.ornotes`: `dirs::data_dir()` joined with the identifier, which is the folder Tauri's `app_data_dir` resolves for an app with that identifier (on macOS `~/Library/Application Support/com.exaby73.ornotes/`). The environment variable `ORNOTES_DATA_DIR` replaces the folder. The core creates the folder with permissions for the user's account only (`0700` on Unix).

## Connection and migrations

- Every connection uses WAL mode, a 5-second busy timeout, and foreign keys.
- Each command runs in at most one transaction; writes take it with `BEGIN IMMEDIATE`, so concurrent writers queue on the busy timeout instead of failing halfway.
- `PRAGMA user_version` holds the schema version. Migrations only move forward. When a database that already existed is older than the CLI's schema, the core writes a backup (`VACUUM INTO ornotes.db.backup-v<old>-<time>`) in the same folder before it migrates. A database newer than the CLI is refused, never downgraded.
- Times are stored as UTC text, `YYYY-MM-DDTHH:MM:SS.mmmZ`, so text order is time order.

## Tables

| Table | Holds |
| --- | --- |
| `workspaces` | One row per **Workspace**: its unique slug `name`, the canonical `repo_root` of its main worktree (null for a workspace named for work outside any repository), and the next entry and fog numbers, which only grow. |
| `sessions` | One row per **Session**: workspace, `name` (unique among the workspace's sessions that aren't deleted, ignoring case), `harness`, `write_count`, `last_activity_at`, and `closed_at` and `deleted_at` marks. Deleting is a mark, so a deleted session and its entries can be restored. |
| `workflows` | One row per **Workflow**, named uniquely within its workspace, ignoring case. |
| `statuses` | One row per **Status**: workflow, name (unique within the workflow, ignoring case), `status_group` (`todo`, `in_progress`, `waiting`, or `done`), `needs_human`, and `position`. The first status by position is the workflow's first status. |
| `transitions` | One row per **Transition**: workflow, `from_status_id`, and `to_status_id`. A null `from_status_id` is a transition from any status, so it covers statuses added later. |
| `workflow_changes` | The workflow's history: one row per workflow change, with the acting session, the workflow's name, the change as JSON, and its time. Rows outlive a deleted workflow. |
| `entries` | The current state of each **Entry**: workspace, `number` (shown as `e<number>`), session, workflow, status, title, Markdown body, `parent_id` (its one "part of" link), latest `version`, creation and last-change times, and a `deleted_at` mark. |
| `links` | "blocked by" and "related to" **Links**, as `(entry_id, kind, target_id)`. "part of" is `entries.parent_id`. A "related to" link is stored once, in the direction it was made, and read in both directions. |
| `entry_versions` | Every **Version** of every entry, whole: a row with the entry, its version number, a global increasing `id` that orders every version in the database, the acting session, the time, the names of the fields that changed, and a JSON snapshot of the entry as it was: title, body, workflow and status names, status group, needs-the-human mark, session name, parent, "blocked by" and "related to" targets, and the deleted mark. |
| `fog_items` | Each **Fog item**: workspace, `number` (shown as `f<number>`), session, the entry it attaches to (null for the session's top level), and title. |
| `instructions` | Every instruction in all three layers: `layer` (`global`, `harness`, or `workspace`), `harness` (set only for the harness layer), `workspace_id` (set only for the workspace layer), `cadence` (`start`, `close`, or `every:<N>`), and text. Its `id` is never reused. |

## Writing versions

Every command that changes what an entry's snapshot shows writes one new version for that entry in the same transaction. Workflow changes use the same rule: after the change, every entry whose snapshot now differs from its latest version, because its status or workflow moved or was renamed or regrouped, gets a new version. Snapshots store names as they were, so history reads correctly after a rename.

## Considered Options

- **Store only the changed fields of each version.** Rejected: entries are small, and whole snapshots make reading any version and comparing two a single lookup, which the desktop app will also need.
- **A table per kind of instruction.** Rejected: one table with a layer column lets one query find every instruction that applies to a session.
- **"part of" as a row in `links`.** Rejected: an entry has one parent, which a column enforces directly.

Accepted on 2026-11-29 ([decision](../product-decisions.md#version-every-change-to-an-entry), [track](https://github.com/exaby73/or-notes/issues/3)).
