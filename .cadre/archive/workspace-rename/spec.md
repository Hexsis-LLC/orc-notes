# Specification: Let agents rename a workspace

- Track: `workspace-rename`
- Type: `feature`
- Revision: 5
- Status: proposed

## Goal and scope

A workspace's name is set once, by `orcnotes init` (`--name`, `--workspace`, or the repository's folder), and no command changes it ([issue #106](https://github.com/Hexsis-LLC/orc-notes/issues/106)). The owner said on 2026-12-04, relayed by the orchestrator: "Add rename workspace as a feature for agents".

So an agent renames a workspace with `orcnotes workspace rename`, a session write with a required reason. This is unlike `workspace delete`, which only a person may run ([workspace-delete](../workspace-delete/spec.md)).

A workspace's name appears in references already handed out, in `--workspace`, in `workspace link` and `init --copy-from`, in the app's routes and stored views, and on the sync service and the owner's other machines. This track settles what each of them does after a rename:

- **The CLI refuses a former name with a pointer.** A name the workspace had before is refused with `WORKSPACE_RENAMED`, naming the current one. Nothing resolves it silently. This follows the strict CLI ([decision](../../../docs/product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)), and the two refusals with a pointer that are already there: `INSTRUCTION_RENUMBERED` and `REFERENCE_SCHEME_RENAMED` ([ADR 0003](../../../docs/adr/0003-references-and-ids.md)).
- **The app follows a former name.** It opens the same place under the new name and says so in a toast, as it does for a reference with the scheme from before the rename to Orc Notes (`REFERENCE_SCHEME_RENAMED`). The app is for people, so their experience comes first there.
- **A former name is never reused.** On the machine that holds the workspace, no other workspace can take a former name, so an old reference never names another workspace. This follows the precedent that "an old number always answers with a pointer, never with another instruction" (ADR 0003).
- **Shared workspaces rename everywhere.** A shared workspace's rename is a `workspace.rename` operation. The sync service and the other machines' read-only copies show the new name.
- **Schema 8 doesn't strand older snapshots.** Replay migrates a snapshot from an older schema on arrival, as ADR 0019 planned, so machines on either side of the bump catch up once both are updated (FR-016).
- **An integration branch keeps schema 8 off `main` until it's proven.** Plan phases 1 to 3 merge into `track/workspace-rename`, which reaches `main` in one pull request once copies are proven across the schema bump (FR-024).

In this spec, "plan phase N" means a phase of this track's plan, and "`sync-service` phase N" a phase of that track.

### In scope

- The command, its refusals, its output, and where the rename shows in history.
- Schema 8, which keeps every rename and its reason, the former-name lookups in the core, and the refusal log's workspace for a former name.
- What every input that names a workspace does with a former name.
- The `workspace.rename` operation, its replay, the sync service's workspace name, and other machines' read-only copies.
- Migrating an older schema's snapshot on arrival, and an integration branch that keeps schema 8 off `main` until that is proven with copies on both sides of the bump.
- The refusal of a rename for a workspace this machine first shared under an earlier identity.
- The app following a rename: views, routes, references, back and forward, and stored views.
- The register entry, a new ADR, amendments to ADRs 0003, 0004, 0005, 0007, 0015, 0017, and 0019, `GLOSSARY.md`, the skill, and the docs.

### Out of scope

- Renaming a workspace in the desktop app. Asked, the owner chose "Agents only (Recommended)" (Q1, Settled with the owner).
- Changing a workspace's repository, or moving a checkout to another workspace.
- Rewriting text that mentions a former name: entry bodies, human notes, log lines, instructions, retro summaries, and the `was` names that recorded operations keep as history.
- Renaming another machine's workspace from this machine (FR-004).
- Checking `expect` on replay, and what replaying a rename of a deleted workspace means. Both belong to `sync-service` (Dependent-track impact).
- Settling two workspaces with one name across machines. `sync-service` phase 4 settles that when it folds the read-only copies into the main database (FR-013).

## Functional Requirements

### The command

- FR-001: **The form.** `orcnotes workspace rename <new-name> --reason <text> --session <name>` renames the workspace the command runs in. It finds that workspace as every session write does: the current repository's workspace, or `--workspace <name>` outside a repository.
  - It is a session write (`Kind::Write`, using `--session`). It goes through the skill gate, the session protocol, pending instructions, overdue entries, and the context check, and it counts as a write, like `workspace set`.
  - `--reason` is required. Renaming changes every reference and name an agent or person holds, so it is a consequential change ([decision](../../../docs/product-decisions.md#require-a-reason-for-every-consequential-change)). The orchestrator approves a newly required `--reason` under standing rule 5.
  - `--reason` is at most 2,000 characters; a longer one is refused with `INVALID_INPUT`, naming the limit. That keeps a rename's operation far below the 256 KiB at which `sync-service` phase 3 sends an operation in parts. So every `workspace.rename` reaches the service whole, where it can read `to` and check the sender (FR-013). Carrying `to` in a rename's parts was rejected: the service can't tell a part's kind or check its sender without reading its text.
  - It takes no `--user-said`.
  - On a removed machine it is refused with `SYNC_MACHINE_REMOVED`, as every write is.
- FR-002: **Its refusals,** after the session protocol and in this order. Each changes no work.
  1. **Another machine's workspace:** `WORKSPACE_ON_OTHER_MACHINE` (FR-004).
  2. **A workspace first shared under this machine's earlier identity:** `WORKSPACE_ON_OTHER_MACHINE`, explaining the earlier identity (FR-004).
  3. **An invalid name:** `INVALID_NAME`, from `validate_slug`, as `init` gives: lowercase letters and digits joined by single hyphens, at most 63 characters.
  4. **The same name:** `NO_CHANGE` ("the workspace is already named '<name>'; nothing changed").
  5. **A taken name:** `WORKSPACE_NAME_TAKEN`, when the name, compared ignoring case, is another workspace's name in this machine's database, or a former name of another workspace here (FR-007). The message names the workspace that has the name. `details` is `{name, workspace}`, where `workspace` is that workspace's current name.

  Refusals 1 and 2 are skipped when the handler runs in a replaying `Context` (FR-004, FR-012).

  A workspace may take back one of its own former names.

  Workspace names are slugs, which are lowercase, so comparing them ignoring case changes nothing today. It keeps the check right if the slug rule ever allows capitals, and matches the case rule for every other name ([ADR 0003](../../../docs/adr/0003-references-and-ids.md)).
- FR-003: **Its output.**
  - Text: `Renamed the workspace '<old>' to '<new>'.`, then a line saying that from now on references and `--workspace` that name '<old>' are refused with `WORKSPACE_RENAMED`, naming '<new>'. On a connected machine, the sync line follows (`Sync: sent.` or `Sync: queued, …`).
  - JSON: `{workspace, renamed: {from, to, reason, session, renamed_at}}`, with `sync` as on every write.
  - The output names the session it acted in, as every write's does ([decision](../../../docs/product-decisions.md#make-every-write-explicit)).
- FR-004: **Whose workspace it is.** The sync service takes a rename only from the machine that first sent the workspace's operations (FR-012), so the machine refuses locally any rename the service would refuse. Otherwise a refused send would hold every later operation of this machine behind it.
  - **Another machine's workspace.** A workspace that came from another machine (`received_at` set), linked here with `workspace link` or not, belongs to the machine that made it. Renaming it here is refused with `WORKSPACE_ON_OTHER_MACHINE`: "The workspace '<name>' belongs to <machine>; rename it there, and the new name reaches every machine." `details` is `{workspace, machine}`.
  - **A workspace first shared under an earlier identity.** After the admin removes this machine and adds it again, it connects under a new identity (`sync-service` T3.2), while the service records the workspace's operations under the old one. Renaming such a workspace is refused with `WORKSPACE_ON_OTHER_MACHINE`. The message explains that this machine first shared the workspace under its earlier identity, which the service still holds as the workspace's owner. It says the workspace can't be renamed until `sync-service` phase 4 decides who owns it, and that the user decides what to do meanwhile. `details` is `{workspace, machine, earlier_identity}`.
    - This is workspace-delete's check (its FR-015, with the per-service rule of its revision 8 in PR #108), applied to renames as the orchestrator decided. It uses the same mechanism: `identity:<machine id>` keys in `sync_state`, valued with the service's ID, written on connecting and kept through a switch of service.
    - **One shared function.** The core has one identity check with this per-service rule, which both tracks call. If workspace-delete's version reaches `main` first with the rule of its revision 7 (the earliest row overall), T1.2 replaces it with this one.
    - An identity of the current service is the current identity, one recorded with the current service's ID, or one with no record. A workspace counts as first shared under an earlier identity when, among its outbox rows written by identities of the current service, the earliest wasn't written by the current identity. Rows written by an identity on another service are passed over, so a switch of service never trips the check.
    - For example: a machine connected to S2 as I2, then to S1 as I3, then removed and added again to S1 as I4. Its workspace's earliest row overall is I2's, on S2, but its earliest row on S1 is I3's, so renaming it as I4 is refused. S1 would refuse it too.
    - **Required, whichever track lands first:** for a connection made before the keys existed, the machine records its current identity with the current service's ID in the CLI's first write transaction on that connection, connected or paused, and again before it sends. The current identity is the live or paused connection's. Merely reading `sync.json`, as the app does, records nothing. An identity with no record counts as the current service's. That can refuse a rename the service would take, with advice, but never stalls the outbox.
    - The refusal stays until `sync-service` phase 4 decides ownership.
  - **Only when not replaying.** Replay runs the CLI's own command handler: `operations::replay` builds the CLI's `Command` and runs `commands::run` with a replaying `Context` (`crates/orcnotes/src/operations/mod.rs`). So the rename's handler makes both checks, through a function of the core, before the core's rename runs, and skips them when its `Context` is replaying. `Context` gains `is_replaying()`, since its `replaying` field is private and no command reads it today. Replay sets `received_at` on every workspace it creates or applies (`operations::reconcile` on `main`; `sync::snapshot` on PR #101), so making these checks in replay would refuse every replayed rename and stop the copy for good. The core's rename still checks the name in both cases (FR-012).
  - The workspace-delete track defines the same code and keys. Whichever track reaches `main` first adds them, and the other reuses them with its own message.

### History

- FR-005: **Schema 8.** A migration adds `workspace_renames`, a history table like `workspace_setting_events` ([ADR 0015](../../../docs/adr/0015-sync-operations-and-ids.md)):
  - `workspace_id`, `from_name`, `to_name`, and `reason`, all required;
  - the acting `session_id`, and `renamed_at`;
  - `op`, `written_on`, and `applied_at`, with its `history_trigger`, and no `gid`;
  - an index on `(from_name COLLATE NOCASE)` for the former-name lookup.

  Replay rebuilds its rows, and a workspace's snapshot carries them, as it carries `workspace_setting_events`. The migration backs the database up first, as every migration does. It changes no row: workspaces from before it have no former names. The schema number is checked against `main` before it is used, because other tracks may add a schema too. The app reads schema 8, and its readable range is pinned at 3 to 8 ([ADR 0007](../../../docs/adr/0007-desktop-app-read-only-boundary.md)).
- FR-006: **Where the rename shows.**
  - **`orcnotes workspace show`** gains a "Renamed" section and a `renames` field: each rename's `from`, `to`, `reason`, `session`, `renamed_at`, and `written_on`, oldest first.
  - **`orcnotes changes --since`** gains a "Workspace renames" section, in the window it reports, filtered by `--session` as its other sections are. The JSON gains `workspace_renames`.
  - **The retro** doesn't list renames, because a rename isn't something that slipped. A `WORKSPACE_RENAMED` refusal goes into the refusal log, naming the renamed workspace (FR-009), so `orcnotes retro` shows an agent that kept using a former name.
  - **The session log** gets no line from the CLI: log lines are the agent's own. The rename's reason is kept on its row.
  - **`orcnotes workspace list`** shows the current names only. Its JSON gains `former_names`, oldest first.

### Former names

- FR-007: **Former names.** A workspace's former names are the `from_name`s of its `workspace_renames` rows, other than its current name. On this machine, no other workspace can take one while the workspace lives:
  - `init --name`, `init --workspace`, and a repository's default name refuse it with `WORKSPACE_NAME_TAKEN`, naming the workspace that had it and its current name. For a default name, the advice to pass `--name` stands.
  - A live workspace's name keeps today's codes: `WORKSPACE_EXISTS` for `--name` and `--workspace`, and `WORKSPACE_NAME_TAKEN` for a default name. Today `init` compares a live name exactly, with case. It now compares live and former names ignoring case, as `rename` does. Names are lowercase slugs, so no input that works today is refused.
  - Another workspace's rename refuses it as FR-002 says.
- FR-008: **`WORKSPACE_RENAMED`.** Every lookup of a workspace by name gives this refusal when the name is a former name of a workspace here: `workspace::find_by_name`, and `workspace::find` for `--workspace`. That covers:
  - `--workspace <name>` outside a repository;
  - `--workspace <name>` inside a repository whose own workspace had that name. There it takes over from `WORKSPACE_MISMATCH`, which now names only another workspace;
  - every `orcnotes://<workspace>/…` reference the CLI reads, such as `orcnotes reference show`;
  - `orcnotes workspace link <name>`;
  - `orcnotes init --copy-from <name>`;
  - from the workspace-delete track, `orcnotes workspace delete <name>`.

  Its message: "The workspace '<old>' is now named '<new>': it was renamed on <date> (<reason>)." Then exact advice for the input, in backticks:
  - for `--workspace` outside a repository: the command with `--workspace <new>`;
  - inside a repository: the command without `--workspace`, which the repository's own workspace doesn't need;
  - for a reference: the same reference as `orcnotes://<new>/…`;
  - for `--copy-from`: `orcnotes init … --copy-from <new>`;
  - for `workspace link`: `orcnotes workspace link <new>`.

  `details` is `{workspace: <old>, now: <new>, renamed_at}`.

  Precedence:
  1. A live workspace with the name always wins.
  2. Then a former name gives `WORKSPACE_RENAMED`.
  3. Then the record of deletions gives `WORKSPACE_DELETED` (workspace-delete FR-008).
  4. Then `WORKSPACE_NOT_FOUND`.

  The code joins `ErrorCode::ALL` between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`, so the skill test covers it.
- FR-009: **The refusal log names the workspace.** The CLI keeps a refusal's workspace only when `workspace::find` returns one for the command's locator (`crates/orcnotes/src/main.rs`), which a former name never does. So for `WORKSPACE_RENAMED`, it takes the workspace from the refusal's `details.now`, the current name, and records that workspace's ID. That holds wherever the former name came from: `--workspace` outside a repository, or a reference or `--copy-from` given as an argument outside a repository or inside another repository's checkout. The row then counts in the renamed workspace's retro. Other refusals keep today's lookup.
- FR-010: **Recorded operations keep their names.** An operation names a workspace by global ID, and keeps the name its writer used only for people to read (`Ref.was`), so a rename never changes what it means ([ADR 0019](../../../docs/adr/0019-typed-sync-operations.md)). `init --copy-from`'s `CopyFrom` keeps the source's name as `was`, and its replay finds the source by global ID, renamed or not. The rename rewrites no recorded operation.

### Sync

- FR-011: **The operation.** The core's `Operation` gains `workspace.rename`, at body version 1, an addition under ADR 0015's per-kind versions:
  - `args` holds `from`, `to`, and `reason`;
  - the envelope's `workspace` is the workspace's global ID;
  - `expect` records `Expect::WorkspaceRename { workspace: Ref }`, the workspace with the name it had (`was`), as other renames record theirs;
  - `session` is the acting session.

  It is recorded in the outbox in the rename's own transaction, as every write's operation is. Plan phase 1 builds it, because recording and replay are on `main` already (`sync-service` phase 2). An unconnected machine records nothing, as for every write.
- FR-012: **Replay.** Replay applies `workspace.rename` through the same core function as the CLI, finding the workspace by global ID, as every replayed command does. Its checks of the name, that it is valid and free, run as on any path. FR-004's ownership refusals don't run, because the handler skips them in a replaying `Context` (FR-004), so a replayed rename of a workspace with `received_at` set applies. Replay judges no hold again ([decision](../../../docs/product-decisions.md#build-sync-to-the-approved-plan)).
  - Replay doesn't check `expect` on `main` or in `sync-service` phase 3. That is `sync-service` T5.1 and T5.2, which this track doesn't change. Likewise, what replaying a rename of a workspace deleted since should do belongs to `sync-service`'s replay (Dependent-track impact).
  - In `sync-service` phase 3, another machine's operations replay into that machine's read-only copy (`orcnotes::copies`), so the copy's workspace takes the new name. The app's Other machines page shows it.
  - A recorded stream with renames replays into a fresh database, reproducing the name and the `workspace_renames` rows.
- FR-013: **The service's workspace name.** The service names workspaces in its web UI from `workspaces (gid, name)`. It fills that table from the name in a `workspace.create` or a `workspace.snapshot`, the one place it reads a body (`sync-service` phase 3, `ops::read`). It reads a `workspace.rename`'s `to` the same way, and sets `workspaces.name` in the transaction that stores the operation. It still runs no rule and reads no other part of the body. ADR 0017 is amended to say so.
  - The service takes a workspace's name only from the machine that first sent the workspace's operations, the owner that workspace-delete's FR-012 defines. That holds for every source of a name: `workspace.create`, `workspace.snapshot`, an `operation.part`'s `workspace_name`, and `workspace.rename`. On PR #101, the store takes a name from any machine's create, snapshot, or part (`store.rs`), so plan phase 2 changes that too. A create, snapshot, or part from another machine is still stored, as now, and sets no name. A `workspace.rename` from any other machine is refused with `WORKSPACE_ON_OTHER_MACHINE`, as an error of the service's API, and stores nothing. FR-004's two local refusals keep that from happening. If it happens anyway, the sending machine handles it as it handles any refused send in `sync-service` phase 3: it keeps the operation queued and reports it in `sync status`.
  - A workspace the service has erased (workspace-delete FR-012) is never listed again. A `workspace.rename` that arrives for it is stored as an erased operation, as every later operation for it is, and sets no name.
  - Whichever of this track and workspace-delete builds the first-sender lookup, the other reuses it.
- FR-014: **Names across machines.** Every machine's database keeps workspace names unique. Two machines can still each have a workspace with the same name, because `init` on each can choose it, and `sync-service` phase 3 keeps other machines' work in separate copies. A rename adds no new kind of clash.
  - This track checks no name against the read-only copies, so `rename` and `init` stay symmetric.
  - A check against the copies would be partial at best: it couldn't see a copy not yet received, or a race, and for the same reason it would need copies' former names too.
  - Folding the copies into the main database is `sync-service` phase 4's, and it must settle duplicate workspace names, whether they came from `init` or a rename (Dependent-track impact).
- FR-015: **Offline, paused, and switching services.**
  - A rename happens locally at once, as every write does. An unreachable service never refuses it. Its operation waits in the outbox, and the output says `Sync: queued, …`. A connected machine sends it when it next reaches the service.
  - A paused machine sends it when it connects again to the same service ([decision](../../../docs/product-decisions.md#treat-disconnecting-as-a-pause)). Until then, the service and the other machines show the name it had before.
  - Connecting to another service is a fresh first connect. Its snapshot carries the current name and the `workspace_renames` rows, so nothing about the rename is lost. Unlike a queued delete, a queued rename needs no refusal of the switch.
- FR-016: **Schema 8 across machines.** Operations and snapshots carry the schema they were written at. Today replay applies a `workspace.snapshot` only at the reading build's own schema (`crates/orcnotes/src/operations/mod.rs`, pinned by `tests/replay.rs`'s `when_its_snapshot_is_from_another_schema_then_replaying_it_is_refused`). A snapshot queued at connect keeps its schema (`sync::outbox::record`). Without a change, a schema 8 machine could never apply another machine's schema 7 snapshot, even after both update. So:
  - **Migrate on arrival (plan phase 1).** Replay applies a snapshot from an older schema by bringing its tables to this build's schema first, one step per schema, as ADR 0019 planned. The step from 7 to 8 accepts a snapshot without `workspace_renames`, which is right, since schema 7 had no renames. A step from 6 to 7 is built the same way if schema 7's changes to the snapshot's tables allow it. The phase learning records which steps exist. A snapshot from a schema with no step, or from a newer schema, is still refused. The pinned test is inverted for an older schema, and kept for a newer one.
  - **Older operations.** A typed operation written at schema 7 replays on a schema 8 build as it does today.
  - **Newer on older.** A schema 7 machine can't read a schema 8 operation or snapshot. Its read-only copy of that machine stops and says why, and starts again when the machine runs another version (`copies::restart_stopped`). The rebuilt copy then applies the whole stream, older snapshots included, through the migration.
  - **The service.** A service older than schema 8 refuses an operation written at 8 (`UNSUPPORTED_OPERATION`). The machine keeps it queued and reports it in `sync status`, and sends it once the service is upgraded. The deploy guide ([operations/sync-service.md](../../../docs/operations/sync-service.md)) says to build the service from a release tag, and to upgrade it before the machines. The owner's own service redeploys from `main`, but that is their setup, not the documented rule. So the notes of the first release with schema 8 say to upgrade the service before the machines.
  - **Proven both ways.** Plan phase 2 rebuilds a copy across the bump: a schema 8 machine's copy of a schema 7 machine whose snapshot was queued at connect, and a copy stopped by a schema 8 operation, started again on another version, applying everything. Both tests, and AC-007's, read a schema 7 `workspace.snapshot` committed as a test fixture, captured with the schema 7 build before T1.2 bumps the schema, so they use a real older snapshot.
  - **Kept off `main` until proven.** Plan phases 1 to 3 merge into the integration branch `track/workspace-rename`, never into `main`. It reaches `main` only once those copy tests pass there (FR-024). The notes of the first release with schema 8 say to upgrade the service first, then every connected machine.

### Interaction with workspace-delete

- FR-017: **Deleting a renamed workspace, and renaming a deleted one.**
  - **Delete removes the history.** `workspace_renames` is owned by its workspace in workspace-delete's FR-006 table map, so deleting the workspace removes its rows. If this track reaches `main` first, the integration branch `track/workspace-delete` places the table when it next merges `main`, as that map requires.
  - **The record of deletions keeps former names.** It gains `former_names`, so a deleted workspace's former name gives `WORKSPACE_DELETED`, as its last name does (workspace-delete FR-007, FR-008). This extends that track's carve-out for the record, which already keeps the name and repository path. Whichever track reaches `main` second adds it.
  - **The app forgets every name's stored view.** When a workspace is deleted, the app removes `orcnotes.view.<name>` for its last name and for each former name in the record (workspace-delete FR-019, FR-020). A former name's key can still be there if the app never saw the rename.
  - **A rename is never a delete.** The app counts a workspace as deleted only when the core answers `WORKSPACE_DELETED` or `WORKSPACE_NOT_FOUND`, never because a name it showed has gone from the list. A rename shows no "was deleted" toast, and its stored view moves rather than being removed (FR-018, FR-019, AC-011). Workspace-delete's FR-020 follows this rule too.
  - **No rename after a delete.** Once the workspace is deleted here, `workspace rename` is refused, as for any missing workspace: `WORKSPACE_DELETED` from the record, or `WORKSPACE_NOT_FOUND`. That holds even while the delete waits unsent for the service.
  - **A queued rename before a delete.** A rename still in the outbox when the workspace is deleted becomes an erased operation with every other outbox row of the workspace (workspace-delete FR-010). A rename the service already holds is erased with the rest, and one that arrives later sets no name (FR-013).
  - **Delete needs the current name.** Typing a former name at `workspace delete`'s confirmation doesn't confirm it. `workspace delete <former name>` at a terminal is refused with `WORKSPACE_RENAMED`. Off a terminal, `HUMAN_ONLY` comes first, as that track says.
  - **`was` names stay as history.** A rename leaves `CopyFrom`'s `was` names alone. Delete blanks the `was` names that point at a deleted workspace whatever it was called.

### The desktop app

- FR-018: **The app follows a rename.** The app makes no rename. It shows the new name everywhere, within the watcher's interval: the workspace list, the sidebar, every view's header and lineage, Waiting on you, and the Other machines page for a copy.
  - **The commands.** Every app command that takes a workspace name, `resolve_reference` included, answers a former name with the core's `WORKSPACE_RENAMED` and its `details.now`, because each looks the workspace up through the core. `workspaces` gains each card's `former_names`. No command is added, and ADR 0007's pinned lists don't change.
  - **Not a delete.** A name gone from the `workspaces` list, or a `WORKSPACE_RENAMED` answer, is never treated as a deleted workspace (FR-017).
  - **One path in the front end.** The typed client handles `WORKSPACE_RENAMED` from any command in one place. It opens the same place under the current name, replaces that history entry, and shows the toast "The workspace <old> is now <new>." This holds for:
    - a route that is open when the rename happens;
    - an `orcnotes://` reference opened from outside;
    - a stop in back and forward.

    The toast follows the approved pattern ([decision](../../../docs/product-decisions.md#confirm-actions-that-show-nothing-with-a-small-toast)), as does the app's handling of references with the scheme from before the rename to Orc Notes (ADR 0003).
- FR-019: **The stored view.** The app moves the remembered view, the `orcnotes.view.<old>` key in the webview's storage (`src/lib/prefs/preferences.svelte.ts`), to `orcnotes.view.<new>` when it first sees the rename: a `WORKSPACE_RENAMED` refusal, or a `workspaces` card whose `former_names` include a name with a stored key. So a rename the app never met as a refusal moves the key too. It moves it unless the new key is already set, and removes the old key. A failure to read or write storage is caught and stops nothing.
- FR-020: **No prototype.** The app gains no control and no screen. Its only new visible behaviour is FR-018's toast, whose copy follows the approved toast, so no prototype is needed. The owner chose no rename in the app (Q1).

### Decisions and docs

- FR-021: **The register.** `docs/product-decisions.md` gains a dated entry, "Let agents rename a workspace". It quotes the owner's words of 2026-12-04 exactly, records the orchestrator's decisions and the owner's answer to Q1 ("Agents only (Recommended)"), and links this track and the new ADR. Dated Changed notes, each linking the new entry, go on:
  - "Require a reason for every consequential change": renaming a workspace requires a reason, kept on its rename;
  - "Scope workspaces to repositories and keep data out of them": a workspace's name can change, its repository can't, and a former name stays reserved;
  - every other decision the agreement search finds.

  The agreement search covers every doc, ADR, the skill, `README.md`, `GLOSSARY.md`, and `.cadre/` file that says a workspace's name is fixed, set once, or the only way to name it. It records each outcome in the phase learning. `.cadre/` files change only through a Cadre refresh, and the phase lists what that refresh must change.
- FR-022: **The ADRs.** A new ADR, numbered after checking `docs/adr/` on `main`, "Rename a workspace and answer its former names with a pointer". It records:
  - schema 8's `workspace_renames`;
  - former names refused with `WORKSPACE_RENAMED` in the CLI and followed in the app, with the options considered: an alias that resolves silently, a refusal with a pointer, and freeing former names;
  - former names reserved on the machine;
  - the refusal for an earlier identity;
  - `workspace.rename`, its replay, and the service's name.

  It is listed in `docs/adr/README.md`. Amendments:
  - ADR 0003: names can change, a former name is refused with a pointer, and references keep their form;
  - ADR 0004: the command, `WORKSPACE_RENAMED` and `WORKSPACE_ON_OTHER_MACHINE`, `WORKSPACE_MISMATCH`'s narrower meaning, and the JSON fields `renamed`, `renames`, `former_names`, and `workspace_renames`;
  - ADR 0005: the rename's reason is kept on `workspace_renames`;
  - ADR 0007: the readable range 3 to 8, `former_names`, and the app following a rename with no new command;
  - ADR 0009: the app's routes and references are keyed on workspace names, and a route or reference naming a former name opens the same place under the current one;
  - ADR 0021: the refusal log's workspace for `WORKSPACE_RENAMED` is taken from `details.now` (FR-009);
  - ADR 0015: the kind `workspace.rename`;
  - ADR 0019: the kind, and migrating an older snapshot on arrival, which replaces "until that's built, it refuses a snapshot whose `schema` isn't its own" for older schemas;
  - ADR 0017: the service reading the new name, the first-sender check, and no name for an erased workspace.
- FR-023: **The glossary, the skill, and the docs.**
  - `GLOSSARY.md`:
    - **Workspace** says an agent can rename one, with a reason, and that its former names answer with a pointer to the new name;
    - a new term, **Former name**: a name a workspace had before a rename, which the CLI refuses with `WORKSPACE_RENAMED`, naming the current name, the app follows, and no other workspace on the machine can take. _Avoid_: alias, old name.
  - **The skill:**
    - the command, and that `--reason` says why;
    - after a rename, use the new name in every reference and `--workspace`, and give the user any reference they hold again;
    - on `WORKSPACE_RENAMED`, follow the advice, which uses `details.now`;
    - on `WORKSPACE_ON_OTHER_MACHINE`, rename it on its own machine, or for an earlier identity ask the user;
    - a row for each code.
  - `docs/development/cli.md` gains "Rename a workspace": the command, its refusals, former names, what other machines see, and what a rename leaves as it was: text that names the workspace, and the `was` names in recorded operations.
  - `docs/design/desktop-app.md`: following a rename, its toast, and the stored view.
  - `docs/operations/sync-service.md`: the web UI shows a workspace's current name once its rename arrives.
  - The integration branch's pull request says what the notes of the first release with schema 8 must say: upgrade the service before the machines, then update every connected machine (FR-016).

### Delivery

- FR-024: **The integration branch.** The orchestrator decided after review round 2 of PR #107 that this track uses an integration branch, as workspace-delete does (its FR-025, FR-026). A note in `docs/operations/release.md` would have frozen every release from `main` until plan phase 2, hotfixes included.
  - **The branch.** `track/workspace-rename` is made from `main` once this spec and plan are on `main`. `implement` runs in a checkout of it, so phase and task worktrees branch from it and integrate back into it. Its execution journals and this track's `state.json` change only there. On `main`, the track stays `planned` until the merge.
  - **What merges into it.** Plan phases 1 to 3 merge into it, never into `main`. `main` comes in by merge, never rebase, at the start of each phase and before the pull request. A conflict in `.cadre/tracks.md` is resolved by rendering it again with Cadre (`tracks_render`), never by hand. A conflict in this track's own `.cadre/` files stops for an approved Cadre repair.
  - **The pull request to `main`.** The branch reaches `main` in one pull request, opened in plan phase 4, once plan phase 2's copy tests across the bump (AC-010) pass on it and plan phase 3 is complete. Its final review round runs after plan phase 4's manual verification and completion commit, so the reviewed head is the head that merges.
  - **Releases meanwhile.** `main` carries no part of this track until then, so releases from `main`, a hotfix included, stay possible and carry no schema 8.
  - **Cadre on the branch.** Workspace-delete's wisp (its phase 1 learning, 2026-12-04) found that Cadre bases and integrates an execution on such a branch, and continues it from `main` after the merge. If an execution still can't continue from `main` after this merge, the track-level verification starts a new one through `implement`, or the work stops for `revise`.
  - **No release check in the build scripts.** Schema 8 reaches `main` only through that pull request, after AC-010. Workspace-delete's marker check guards a command that must not ship without its sync half; nothing of this track is on `main` before both halves are.

## Non-Functional Requirements

- NFR-001: **No real data.** No test, build, or try-out touches the real data folder (`~/Library/Application Support/com.hexsis.orcnotes`, `~/.local/share/com.hexsis.orcnotes`), `~/.claude`, or `~/.codex`.
  - CLI tests run with temporary `HOME`, `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and `PATH`.
  - App tests run through `scripts/test-desktop.sh`.
  - Sync tests start the service in process on port 0 with a temporary database.
  - Nothing opens anything on the owner's desktop, and no screenshot or screen capture is taken of it.
- NFR-002: **Atomic.** A rename changes the name, adds its `workspace_renames` row, records its operation, and counts its write in one transaction, or does none of it. A refused rename changes no work: its only write is the refusal log's row, as for every refusal.
- NFR-003: **No reference names another workspace.** On a machine, a reference, `--workspace`, or `--copy-from` that named a workspace before a rename never resolves to a different workspace afterwards. Tests cover each input in FR-008 after a rename, and after a second workspace tries to take the former name.
- NFR-004: **Contract.** The CLI's contract grows by one subcommand, one code (`WORKSPACE_RENAMED`, plus `WORKSPACE_ON_OTHER_MACHINE` if this track reaches `main` before workspace-delete), and the JSON fields of FR-003, FR-006, and FR-018 (ADR 0004).
  - One existing output changes: `--workspace <name>` inside a repository whose workspace had that name gives `WORKSPACE_RENAMED` rather than `WORKSPACE_MISMATCH`. That situation can't arise before this track, so no output an agent sees today changes.
  - `workspace.rename` is an addition under ADR 0015, and recorded streams from before still replay.
  - A snapshot from an older schema that was refused before now applies. Nothing that applied before is refused.
  - The skill test's range covers the new codes.
- NFR-005: **Speed.** A rename takes no longer than other writes: under `task bench`'s 100 ms average for writes on its reference workspace. A former-name lookup adds one indexed query to a lookup that misses. The time is recorded in the learning.
- NFR-006: **Checks.** `task check` passes at the end of every plan phase and before every push. Every test is Given/When/Then with `gwt-tester` and follows `docs/development/writing-tests.md`. Every Svelte change uses the `svelte` MCP server and passes `svelte-autofixer`.

## Acceptance Criteria

- AC-001: In a temporary repository, `orcnotes workspace rename new-name --reason "…" --session s` renames the repository's workspace. It prints FR-003's text and JSON, naming the session, and `workspace show` lists the rename with its reason. Without `--reason` the command is refused by the parser, and without `--session` as every session write is.
- AC-002: Each FR-002 refusal changes no work and leaves one refusal-log row:
  - another machine's workspace, linked or not: `WORKSPACE_ON_OTHER_MACHINE`;
  - a workspace whose earliest outbox row among the current service's identities came from an earlier identity: `WORKSPACE_ON_OTHER_MACHINE`, with `earlier_identity`. That includes FR-004's example: S2 as I2, then S1 as I3, then re-added to S1 as I4. After a switch to another service, an identity on the old service doesn't trip it. A connection made before the keys existed records its current identity in its first write, not when the app reads `sync.json`;
  - `New-Name` or `a--b`: `INVALID_NAME`;
  - the current name: `NO_CHANGE`;
  - another workspace's name or former name: `WORKSPACE_NAME_TAKEN`, with FR-002's details.

  Taking back the workspace's own former name succeeds. A pending instruction or an overdue entry holds the rename like any session write.
- AC-003: After a rename from `old` to `new`, each input refuses `old` with `WORKSPACE_RENAMED`, FR-008's message and details, and its exact advice:
  - `--workspace old` outside any repository;
  - `--workspace old` inside the repository, advising the command without `--workspace`;
  - `orcnotes reference show orcnotes://old/entry/e1`;
  - `orcnotes init --copy-from old`;
  - `orcnotes workspace link old`, on a machine with a received workspace renamed from `old`. The test places that workspace by replaying another machine's `workspace.create` and `workspace.rename` into the database, as a receiving machine would.

  A test runs each advised command and it succeeds. `orcnotes init --name old` in another repository, and `orcnotes init --workspace old` outside any repository, are refused with `WORKSPACE_NAME_TAKEN`. The renamed checkout still finds its workspace by its repository.
- AC-004: The schema 8 migration backs up first, adds `workspace_renames` and its index, and changes no other row. The app reads a schema 8 database, and its readable range is pinned at 3 to 8. A schema 7 database still opens in the app through the copy in memory.
- AC-005: `orcnotes changes --since` lists the rename in "Workspace renames", and with `--session` only that session's renames. `workspace list --json` gives `former_names`. A `WORKSPACE_RENAMED` refusal is logged with the renamed workspace's ID, taken from `details.now`, including for a reference given outside any repository, and shows in `orcnotes retro`'s refusals for that workspace.
- AC-006: On a connected machine, the rename records one `workspace.rename` in the outbox in its own transaction, with `Expect::WorkspaceRename` naming the workspace. A recorded stream with two renames replays into a fresh database, giving the same name and `workspace_renames` rows. A rename replayed into a workspace with `received_at` set, as in a copy, applies, and the same rename run from the CLI on that workspace is refused with `WORKSPACE_ON_OTHER_MACHINE`.
- AC-007: Replay applies the committed schema 7 `workspace.snapshot` fixture, with no `workspace_renames`, into a schema 8 database, and the inverted test passes. A snapshot from a newer schema is still refused.
- AC-008: With two machines and the service in process, A renames a workspace it shares:
  - the service's web UI shows the new name;
  - B's read-only copy and the app's Other machines page show it;
  - a `workspace.rename` for A's workspace sent by B is refused with `WORKSPACE_ON_OTHER_MACHINE` and stores nothing, and a create, snapshot, or part for it from B is stored and sets no name;
  - a rename that reaches the service after the workspace was erased sets no name, if workspace-delete's erase is on `main`.
- AC-009: A renames while the service doesn't answer, and again while paused. The rename is local at once and says it's queued. The service and B show the name it had before until A next reaches the service, or connects again to the same service, after which AC-008's end state holds. After a switch to another service, the fresh snapshot carries the new name and the rename rows.
- AC-010: Across the schema bump, with copies:
  - a schema 8 machine rebuilds its copy of a machine whose schema 7 snapshot was queued at connect, and the copy matches;
  - a copy stopped by a schema 8 operation starts again on another version and applies the whole stream. The test writes the stopped copy as a schema 7 build would: a copy database at schema 7, stopped at that operation, with an older version string in its stopped record.

  Both read the committed schema 7 fixture. The integration branch then merges into `main` (FR-024).
- AC-011: With a view of a workspace open, a rename by the CLI in another process takes the app to the same place under the new name within the watcher's interval, with FR-018's toast. The back stack and an `orcnotes://old/…` reference opened from outside do the same, through the one front-end path. The stored view moves to `orcnotes.view.new` rather than being removed, no "was deleted" toast shows, and a storage failure doesn't stop it. ADR 0007's pinned command and capability lists are unchanged.
- AC-012: These exist:
  - the register entry and its Changed notes, plus any the agreement search finds;
  - the new ADR and the amendments of FR-022;
  - `GLOSSARY.md`'s Workspace and Former name;
  - the skill, with the skill test passing on the new codes;
  - `docs/development/cli.md`, `docs/design/desktop-app.md`, and `docs/operations/sync-service.md`.
- AC-013 (manual, the orchestrator, after plan phase 1): with temporary folders, an agent's rename, the old reference's refusal and its advice, and the refusal of a taken name.
- AC-014 (manual, the owner, the track-level check): on this Mac, with builds from `main`, the service on loopback, and two machines in temporary folders, as workspace-delete's AC-018 sets them up:
  1. A renames a shared workspace from the CLI while A's app shows it.
  2. A's app follows the rename with the toast.
  3. B's `orcnotes workspace list` and the service's web UI show the new name.
  4. An old reference is refused on A with the pointer.

## Dependencies

None declared in Cadre. Cadre would hold this whole track until `sync-service` completes, phases 4 and 5 included, so the plan gates on it instead, as workspace-delete does:

- **Plan phase 1** (the command, schema 8, former names, the earlier-identity refusal, the operation and its replay, and migrating older snapshots) and **plan phase 3** (the app following a rename) don't depend on `sync-service` phase 3. They can start once this spec and plan are on `main`.
- **Plan phase 2** (the service's name, copies, and the copy tests across the bump) starts only once `sync-service` phase 3 is merged on `main`. That phase is in [PR #101](https://github.com/Hexsis-LLC/orc-notes/pull/101), not merged yet. T2.1 checks this first.
- **The integration branch (FR-024).** Plan phases 1 to 3 merge into `track/workspace-rename`, which reaches `main` in one pull request in plan phase 4, once plan phase 2's copy tests pass there and plan phase 3 is complete.

The `sync-service` and `workspace-delete` constraints this track designs against are kept as reference material in the learning's Pattern Seed, with the hashes of the files they came from.

## Additional Information

### Settled with the owner

All questions are settled.

- **Q1. Can a person rename a workspace in the app?** Asked on 2026-12-04, relayed by the orchestrator, the owner chose "Agents only (Recommended)". So the app follows renames and makes none. The app changes no work beyond its two exceptions, connecting and deleting ([decision](../../../docs/product-decisions.md#keep-the-desktop-app-read-only-for-work)). A person who wants a new name asks an agent, which records their reason. The rejected option was a Rename… button beside Delete… in Settings › Workspaces, with a dialog for the new name and a reason. It would have been a third exception to the read-only boundary, and would have needed a person's path with no session and a prototype first.

### Settled here, with the reasons (for the orchestrator under the owner's standing rules)

- **A pointer, not an alias (FR-008, FR-018).** The CLI refuses a former name with `WORKSPACE_RENAMED`, and the app follows it.
  - An alias that resolves silently was rejected. The strict CLI never forgives silently, and an agent that keeps the former name would never learn the new one.
  - The split follows `REFERENCE_SCHEME_RENAMED`, where the CLI refuses and the app opens the same place, and the principle "Strict CLI, friendly app".
  - Standing rule 4: it follows existing decisions.
- **Former names stay reserved (FR-007).** Freeing them was rejected, because an old reference would then name another workspace. That breaks the precedent "an old number always answers with a pointer, never with another instruction" (ADR 0003). The cost: the person can't reuse a former name for another workspace on that machine. The workspace itself can take one back.
- **`--reason` is required (FR-001).** Every consequential change records why, and standing rule 5 covers a newly required `--reason`.
- **Schema 8 (FR-005).** Former names must be found, synced, and kept in a snapshot. A table is the only way to do that, because the workspace's own row holds one name. A file outside the database, as workspace-delete's record is, was rejected: it wouldn't sync or replay.
- **The service's ownership check (FR-013).** It matches delete's. A rename isn't destructive, but a stray operation shouldn't change what the web UI calls a workspace. After review round 2 it covers every source of a name, which is recommended over limiting the claim to renames: otherwise a stray create, snapshot, or part could still change the name.
- **The earlier-identity refusal (FR-004).** The orchestrator decided it after review round 1 of PR #107, consistent with workspace-delete's FR-015: otherwise the service would refuse the rename and hold every later operation behind it. After review round 2 it counts only the current service's identities, and the record for older connections is required.
- **Ownership checked only when not replaying (FR-004, FR-012).** Review round 2 found that replay sets `received_at` on every workspace it applies, so the ownership refusals in replay would stop every copy. Review round 3 found that replay runs the CLI's own command handler, so the handler skips them in a replaying `Context`.
- **No name check against the copies (FR-014).** Recommended after review round 1: a check against copies would be partial and asymmetric with `init`, and `sync-service` phase 4 must settle duplicates anyway. The rejected option was checking `init` and the copies' former names too, which still couldn't see a copy not yet received.
- **Migrating older snapshots on arrival (FR-016).** Review round 1 found that schema 8 would strand every schema 7 snapshot. Migration on arrival was already ADR 0019's plan, and every later schema bump needs it.
- **An integration branch, not a note in `release.md` (FR-024).** The orchestrator decided it after review round 2: the note would have frozen every release from `main`.
- **No refusal of a service switch (FR-015).** A fresh connect's snapshot carries the new name, so nothing is lost, unlike a queued delete.
- **No prototype (FR-020).** The only visible change is a toast in the approved pattern.

### Constraints, risks, and assumptions

- **Built on code in progress.** Plan phase 2 waits for `sync-service` phase 3 on `main`. Its copies, `ops::read`, and the service's `workspaces` table are read from PR #101 at `558e85a`. Each task there reads the merged code first, and a design difference that changes behaviour goes to `revise`.
- **Two tracks add the same code and keys.** `WORKSPACE_ON_OTHER_MACHINE`, the `identity:` keys, and the service's first-sender lookup are in workspace-delete too. Whichever reaches `main` second reuses them, and a merge conflict in `ErrorCode::ALL` is resolved by keeping both tracks' codes in the skill test's range.
- **A long-lived branch** drifts from `main`. It takes `main` by merge at every phase's start and before its pull request (FR-024).
- **An identity with no record** counts as the current service's (FR-004). On a machine that switched services before the keys existed, that can refuse a rename the service would take. The refusal has advice, and the owner has one service today.
- **Schema numbering.** Another track may add a schema at the same time. T1.2 checks `main` before numbering, and so does the ADR.
- **Renaming breaks what people hold outside Orc Notes.** References in chat, pull requests, and notes keep the former name. The CLI's pointer and the app's redirect cover them on the machine that renamed. Another machine, once the rename reaches it, follows the copy's current name.
- **References:**
  - issue #106; workspace-delete's spec and learning (FR-006 to FR-015);
  - `sync-service`'s spec and learning, and PR #101;
  - ADRs 0003, 0004, 0005, 0007, and 0015 to 0019;
  - `crates/orcnotes-core/src/workspace.rs` (`find`, `find_by_name`, `link`, `init`, `refuse_taken_default`), `types.rs` (`validate_slug`), `workflow.rs` (`rename`, the precedent), `instruction.rs` (`INSTRUCTION_RENUMBERED`, the precedent), `reference.rs`, `sync/operation.rs`, `sync/outbox.rs`, and `sync/snapshot.rs`;
  - `crates/orcnotes/src/cli.rs`, `main.rs` (the refusal log's workspace), `operations/mod.rs` (the snapshot's schema check), `commands/reference.rs`, and `tests/replay.rs`;
  - `crates/orcnotes-sync-server/src/ops.rs` and `store.rs` on PR #101;
  - `apps/desktop/src/lib/prefs/preferences.svelte.ts`, and `apps/desktop/src-tauri/src/commands.rs` and `ipc.rs`.

## Dependent-track impact

- **`workspace-delete`:**
  - FR-006's table map places `workspace_renames` as owned;
  - the record of deletions keeps `former_names`, FR-008's lookup checks them, and the app removes every name's stored view (FR-017);
  - the app counts a workspace as deleted only on `WORKSPACE_DELETED` or `WORKSPACE_NOT_FOUND`, never because a name has gone from the list, so a rename never shows "was deleted" (FR-017);
  - one shared identity check, with the per-service rule of workspace-delete's revision 8 (PR #108); a version with the older rule is replaced (FR-004);
  - `workspace delete <former name>` gives `WORKSPACE_RENAMED`;
  - `WORKSPACE_ON_OTHER_MACHINE`, the `identity:` keys, and the first-sender lookup are shared;
  - the earlier-identity rule counts only the current service's identities, and recording a connection's current identity in the CLI's first write on it is required, whichever track lands first (FR-004);
  - the service sets no name from a rename of an erased workspace.

  Whichever track reaches `main` second wires these in.
- **`sync-service`:**
  - phase 3's `ops::read` gains the rename's name, and its store takes a workspace's name, from every source, only from the workspace's first sender (plan phase 2, FR-013);
  - phase 3's T3.2 and T3.3 forget other identities' `shared:` and `machine_seq:` keys, and must keep the `identity:` keys, whichever lands first;
  - **migration on arrival:** replay brings an older snapshot to its schema (FR-016). Every later schema bump must add its step, and phase 4's fold of the copies into the main database must use it;
  - T5.1 and T5.2's `expect` check covers `Expect::WorkspaceRename`, and phase 4's replay decides what a rename of a workspace deleted since means;
  - phase 4's fold must settle duplicate workspace names across machines, from `init` or a rename, and replay `workspace.rename` into the main database;
  - phase 4 decides who owns a workspace after a machine is re-added, which lifts FR-004's earlier-identity refusal.
- **`desktop-layout-linux`:** none. No layout changes.
- **`retro-findings`:** none in behaviour. `WORKSPACE_RENAMED` refusals reach its refusal log, naming the renamed workspace (FR-009).

## Approval

Pending. The orchestrator approves the track under the owner's standing rules, sending the digest. The owner answered Q1 on 2026-12-04: "Agents only (Recommended)". FR-021 records the answer in the register.

- Revision 2, 2026-12-04: `scripts/check-names.sh` refused two lines that named the reference scheme from before the rename to Orc Notes. They now describe it without its name. Wording only. See `revisions/revision-2.md`.
- Revision 3, 2026-12-04: review round 1 of PR #107 at `17d7438e` found 1 High, 4 Medium, and 6 Low issues. See `revisions/revision-3.md`.
- Revision 4, 2026-12-04: review round 2 of PR #107 at `766c92b6` found 1 High, 3 Medium, and 7 Low issues. See `revisions/revision-4.md`.
- Revision 5, 2026-12-04: review round 3 of PR #107 at `a6f85ddd`, a full round, found the round 2 High partly fixed, 1 Medium, and 8 Low issues. The owner chose "Fix, light check, merge". See `revisions/revision-5.md`.
