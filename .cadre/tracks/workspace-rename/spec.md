# Specification: Let agents rename a workspace

- Track: `workspace-rename`
- Type: `feature`
- Revision: 2
- Status: proposed

## Goal and scope

A workspace's name is set once, by `orcnotes init` (`--name`, `--workspace`, or the repository's folder), and no command changes it ([issue #106](https://github.com/Hexsis-LLC/orc-notes/issues/106)). The owner said on 2026-12-04, relayed by the orchestrator: "Add rename workspace as a feature for agents".

So an agent renames a workspace with `orcnotes workspace rename`, a session write with a required reason. This is unlike `workspace delete`, which only a person may run ([workspace-delete](../workspace-delete/spec.md)).

A workspace's name appears in references already handed out, in `--workspace`, in `workspace link` and `init --copy-from`, in the app's routes and stored views, and on the sync service and the owner's other machines. This track settles what each of them does after a rename:

- **The CLI refuses a former name with a pointer.** A name the workspace had before is refused with `WORKSPACE_RENAMED`, naming the current one. Nothing resolves it silently. This follows the strict CLI ([decision](../../../docs/product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)), and the two refusals with a pointer that are already there: `INSTRUCTION_RENUMBERED` and `REFERENCE_SCHEME_RENAMED` ([ADR 0003](../../../docs/adr/0003-references-and-ids.md)).
- **The app follows a former name.** It opens the same place under the new name and says so in a toast, as it does for a reference with the scheme from before the rename to Orc Notes (`REFERENCE_SCHEME_RENAMED`). The app is for people, so their experience comes first there.
- **A former name is never reused.** On the machine that holds the workspace, no other workspace can take a former name, so an old reference never names another workspace. This follows the precedent that "an old number always answers with a pointer, never with another instruction" (ADR 0003).
- **Shared workspaces rename everywhere.** A shared workspace's rename is a `workspace.rename` operation. The sync service and the other machines' read-only copies show the new name.

In this spec, "plan phase N" means a phase of this track's plan, and "`sync-service` phase N" a phase of that track.

### In scope

- The command, its refusals, its output, and where the rename shows in history.
- Schema 8, which keeps every rename and its reason, and the former-name lookups in the core.
- What every input that names a workspace does with a former name.
- The `workspace.rename` operation, its replay, the sync service's workspace name, and other machines' read-only copies.
- The app following a rename: views, routes, references, back and forward, and stored views.
- The register entry, a new ADR, amendments to ADRs 0003, 0004, 0005, 0007, 0015, 0017, and 0019, `GLOSSARY.md`, the skill, and the docs.

### Out of scope

- Renaming a workspace in the desktop app. Asked, the owner chose "Agents only (Recommended)" (Q1, Settled with the owner).
- Changing a workspace's repository, or moving a checkout to another workspace.
- Rewriting text that mentions the old name: entry bodies, human notes, log lines, instructions, retro summaries, and the `was` names that recorded operations keep as history.
- Renaming another machine's workspace from this machine (FR-004).
- Settling two workspaces with one name across machines. `sync-service` phase 4 settles that when it folds the read-only copies into the main database (Dependent-track impact).

## Functional Requirements

### The command

- FR-001: **The form.** `orcnotes workspace rename <new-name> --reason <text> --session <name>` renames the workspace the command runs in. It finds that workspace as every session write does: the current repository's workspace, or `--workspace <name>` outside a repository.
  - It is a session write (`Kind::Write`, using `--session`). It goes through the skill gate, the session protocol, pending instructions, overdue entries, and the context check, and it counts as a write, like `workspace set`.
  - `--reason` is required. Renaming changes every reference and name an agent or person holds, so it is a consequential change ([decision](../../../docs/product-decisions.md#require-a-reason-for-every-consequential-change)). The orchestrator approves a newly required `--reason` under standing rule 5.
  - It takes no `--user-said`.
  - On a removed machine it is refused with `SYNC_MACHINE_REMOVED`, as every write is.
- FR-002: **Its refusals,** after the session protocol and in this order. Each changes no work.
  1. **Another machine's workspace:** `WORKSPACE_ON_OTHER_MACHINE` (FR-004).
  2. **An invalid name:** `INVALID_NAME`, from `validate_slug`, as `init` gives: lowercase letters and digits joined by single hyphens, at most 63 characters.
  3. **The same name:** `NO_CHANGE` ("the workspace is already named '<name>'; nothing changed").
  4. **A taken name:** `WORKSPACE_NAME_TAKEN`. A name is taken, compared ignoring case, when it is:
     - the name of another workspace in this machine's database;
     - a former name of another workspace here (FR-007);
     - from plan phase 2, the name of a workspace in a read-only copy this machine holds (FR-013).

     The message names the workspace that has the name, and its machine for a copy. `details` is `{name, workspace, machine}`, where `workspace` is that workspace's current name and `machine` is null for this machine.

  A workspace may take back one of its own former names.

  Workspace names are slugs, which are lowercase, so comparing them ignoring case changes nothing today. It keeps the check right if the slug rule ever allows capitals, and matches the case rule for every other name ([ADR 0003](../../../docs/adr/0003-references-and-ids.md)).
- FR-003: **Its output.**
  - Text: `Renamed the workspace '<old>' to '<new>'.`, then a line saying that from now on references and `--workspace` that name '<old>' are refused with `WORKSPACE_RENAMED`, naming '<new>'. On a connected machine, the sync line follows (`Sync: sent.` or `Sync: queued, …`).
  - JSON: `{workspace, renamed: {from, to, reason, session, renamed_at}}`, with `sync` as on every write.
  - The output names the session it acted in, as every write's does ([decision](../../../docs/product-decisions.md#make-every-write-explicit)).
- FR-004: **Another machine's workspace.** A workspace that came from another machine (`received_at` set), linked here with `workspace link` or not, belongs to the machine that made it. Renaming it here is refused with `WORKSPACE_ON_OTHER_MACHINE`: "The workspace '<name>' belongs to <machine>; rename it there, and the new name reaches every machine." `details` is `{workspace, machine}`. The workspace-delete track defines the same code for delete (its FR-013). Whichever track reaches `main` first adds the code, and the other reuses it with its own message.

### History

- FR-005: **Schema 8.** A migration adds `workspace_renames`, which keeps every rename:
  - `workspace_id`, `old_name`, `new_name`, and `reason`, all required;
  - the acting `session_id`, and `renamed_at`;
  - `gid`, `op`, `written_on`, and `applied_at`, as schema 6 gave every history table ([ADR 0015](../../../docs/adr/0015-sync-operations-and-ids.md)).

  The table is a synced fact table: replay rebuilds it, and a workspace's snapshot carries its rows. The migration backs the database up first, as every migration does. It changes no row: workspaces from before it have no former names. It is checked against `main` before it is numbered, because other tracks may add a schema too. The app reads schema 8, and its readable range is pinned at 3 to 8 ([ADR 0007](../../../docs/adr/0007-desktop-app-read-only-boundary.md)).
- FR-006: **Where the rename shows.**
  - **`orcnotes workspace show`** gains a "Renamed" section and a `renames` field: each rename's `from`, `to`, `reason`, `session`, `renamed_at`, and `written_on`, oldest first.
  - **`orcnotes changes --since`** gains a "Workspace renames" section, in the window it reports, filtered by `--session` as its other sections are. The JSON gains `workspace_renames`.
  - **The retro** doesn't list renames, because a rename isn't something that slipped. A `WORKSPACE_RENAMED` refusal goes into the refusal log like every refusal, so `orcnotes retro` shows an agent that kept using a former name.
  - **The session log** gets no line from the CLI: log lines are the agent's own. The rename's reason is kept on its row.
  - **`orcnotes workspace list`** shows the current names only. Its JSON gains `former_names`, oldest first.

### Former names

- FR-007: **Former names.** A workspace's former names are the `old_name`s of its `workspace_renames` rows, other than its current name. On this machine, no other workspace can take one while the workspace lives:
  - `init --name`, `init --workspace`, and a repository's default name refuse it with `WORKSPACE_NAME_TAKEN`, naming the workspace that had it and its current name. For a default name, the advice to pass `--name` stands.
  - Another workspace's rename refuses it as FR-002 says.
- FR-008: **`WORKSPACE_RENAMED`.** Every lookup of a workspace by name gives this refusal when the name is a former name of a workspace here: `workspace::find_by_name`, and `workspace::find` for `--workspace`. That covers:
  - `--workspace <name>` outside a repository;
  - `--workspace <name>` inside a repository whose own workspace had that name. There it takes over from `WORKSPACE_MISMATCH`, which now names only another workspace;
  - every `orcnotes://<workspace>/…` reference the CLI reads, such as `orcnotes reference show`;
  - `orcnotes workspace link <name>`;
  - `orcnotes init --copy-from <name>`;
  - from the workspace-delete track, `orcnotes workspace delete <name>`.

  Its message: "The workspace '<old>' is now named '<new>': it was renamed on <date> (<reason>). Use '<new>' from now on." Where the CLI can rebuild the input with the new name, the message gives the exact command in backticks: a reference as `orcnotes://<new>/…`, and `--workspace <new>`. `details` is `{workspace: <old>, now: <new>, renamed_at}`.

  Precedence:
  1. A live workspace with the name always wins.
  2. Then a former name gives `WORKSPACE_RENAMED`.
  3. Then the record of deletions gives `WORKSPACE_DELETED` (workspace-delete FR-008).
  4. Then `WORKSPACE_NOT_FOUND`.

  The code joins `ErrorCode::ALL` between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`, so the skill test covers it.
- FR-009: **Recorded operations keep their names.** An operation names a workspace by global ID, and keeps the name its writer used only for people to read (`Ref.was`), so a rename never changes what it means ([ADR 0019](../../../docs/adr/0019-typed-sync-operations.md)). `init --copy-from`'s `CopyFrom` keeps the source's name as `was`, and its replay finds the source by global ID, renamed or not. The rename rewrites no recorded operation.

### Sync

- FR-010: **The operation.** The core's `Operation` gains `workspace.rename`, at body version 1, an addition under ADR 0015's per-kind versions:
  - `args` holds `from`, `to`, and `reason`;
  - the envelope's `workspace` is the workspace's global ID;
  - `expect` is the old name, as for a workflow's rename;
  - `session` is the acting session.

  It is recorded in the outbox in the rename's own transaction, as every write's operation is. Plan phase 1 builds it, because recording and replay are on `main` already (`sync-service` phase 2). An unconnected machine records nothing, as for every write.
- FR-011: **Replay.** Replay applies `workspace.rename` through the same core function as the CLI, finding the workspace by global ID. It checks again what replay checks again ([decision](../../../docs/product-decisions.md#build-sync-to-the-approved-plan)): the workspace resolves, `expect`'s old name still holds, and the new name is valid and free. It never judges holds again. A rename whose workspace has already gone, such as one deleted since, is moot, not a conflict.
  - In `sync-service` phase 3, another machine's operations replay into that machine's read-only copy (`orcnotes::copies`), so the copy's workspace takes the new name. The app's Other machines page shows it. A copy on a build that doesn't know the kind, or schema 8, stops and says why, as phase 3's copies do, and starts again once the machine is updated.
  - A recorded stream with renames replays into a fresh database, reproducing the name and the `workspace_renames` rows.
- FR-012: **The service's workspace name.** The service names workspaces in its web UI from `workspaces (gid, name)`. It fills that table from the name in a `workspace.create` or a `workspace.snapshot`, the one place it reads a body (`sync-service` phase 3, `ops::read`). It reads a `workspace.rename`'s `to` the same way, and sets `workspaces.name` in the transaction that stores the operation. It still runs no rule and reads no other part of the body. ADR 0017 is amended to say so.
  - The service takes a new name only from the machine that first sent the workspace's operations, the owner that workspace-delete's FR-012 defines. It refuses a `workspace.rename` from any other machine with `WORKSPACE_ON_OTHER_MACHINE`, as an error of its API, and stores nothing. That can't happen while FR-004 holds. If it does, the sending machine handles it as it handles any refused send in `sync-service` phase 3: it keeps the operation queued and reports it in `sync status`.
  - Whichever of this track and workspace-delete builds the first-sender lookup, the other reuses it.
- FR-013: **Names across machines.** Every machine's database keeps workspace names unique. Two machines can still each have a workspace with the same name, because `init` on each can choose it, and `sync-service` phase 3 keeps other machines' work in separate copies. A rename adds no new kind of clash. From plan phase 2, a rename is refused with `WORKSPACE_NAME_TAKEN`, naming the machine, when a read-only copy here holds a workspace with that name. A race between two machines that aren't up to date with each other can still end with two workspaces of one name. Folding the copies into the main database is `sync-service` phase 4's, and it must settle duplicate workspace names, whether they came from `init` or a rename (Dependent-track impact).
- FR-014: **Offline, paused, and switching services.**
  - A rename happens locally at once, as every write does. An unreachable service never refuses it. Its operation waits in the outbox, and the output says `Sync: queued, …`. A connected machine sends it when it next reaches the service.
  - A paused machine sends it when it connects again to the same service ([decision](../../../docs/product-decisions.md#treat-disconnecting-as-a-pause)). Until then, the service and the other machines show the old name.
  - Connecting to another service is a fresh first connect. Its snapshot carries the current name and the `workspace_renames` rows, so nothing about the rename is lost. Unlike a queued delete, a queued rename needs no refusal of the switch.
- FR-015: **Schema 8 across machines.** Operations and snapshots carry their schema.
  - A service older than schema 8 refuses an operation written at 8. The service deploys from `main` ([operations/sync-service.md](../../../docs/operations/sync-service.md)), so merging plan phase 1 upgrades it before any release carries schema 8.
  - A machine on schema 7 can't apply a schema 8 snapshot or operation. Its copy of that machine stops and says why, until the machine is updated, as `sync-service` NFR-008 and ADR 0019 provide.
  - The release notes for the first release with schema 8 say to update every connected machine.

### Interaction with workspace-delete

- FR-016: **Deleting a renamed workspace, and renaming a deleted one.**
  - **Delete removes the history.** `workspace_renames` is owned by its workspace in workspace-delete's FR-006 table map, so deleting the workspace removes its rows. If this track reaches `main` first, the integration branch `track/workspace-delete` places the table when it next merges `main`, as that map requires.
  - **The record of deletions keeps former names.** It gains `former_names`, so a deleted workspace's former name gives `WORKSPACE_DELETED`, as its last name does (workspace-delete FR-007, FR-008). This extends that track's carve-out for the record, which already keeps the name and repository path. Whichever track reaches `main` second adds it.
  - **No rename after a delete.** Once the workspace is deleted here, `workspace rename` is refused, as for any missing workspace: `WORKSPACE_DELETED` from the record, or `WORKSPACE_NOT_FOUND`. That holds even while the delete waits unsent for the service.
  - **A queued rename before a delete.** A rename still in the outbox when the workspace is deleted becomes an erased operation with every other outbox row of the workspace (workspace-delete FR-010). A rename the service already holds is erased with the rest (workspace-delete FR-012).
  - **Delete needs the current name.** Typing a former name at `workspace delete`'s confirmation doesn't confirm it. `workspace delete <former name>` at a terminal is refused with `WORKSPACE_RENAMED`. Off a terminal, `HUMAN_ONLY` comes first, as that track says.
  - **`was` names stay as history.** A rename leaves `CopyFrom`'s `was` names alone. Delete blanks the `was` names that point at a deleted workspace whatever it was called.

### The desktop app

- FR-017: **The app follows a rename.** The app makes no rename. It shows the new name everywhere, within the watcher's interval: the workspace list, the sidebar, every view's header and lineage, Waiting on you, and the Other machines page for a copy.
  - When a route names a former name, the app opens the same place under the current name and replaces that history entry. This holds for a route open when the rename happens, an `orcnotes://` reference opened from outside, and a stop in back and forward. It shows a toast: "The workspace <old> is now <new>." This follows the approved toast ([decision](../../../docs/product-decisions.md#confirm-actions-that-show-nothing-with-a-small-toast)), and the app's handling of references with the scheme from before the rename (ADR 0003).
  - The app's `workspace(name)` command answers a former name with the core's `WORKSPACE_RENAMED` and its `details.now`, and `workspaces` gains each card's `former_names`. No command is added, and ADR 0007's pinned lists don't change.
- FR-018: **The stored view.** The app moves the remembered view, the `orcnotes.view.<old>` key in the webview's storage (`src/lib/prefs/preferences.svelte.ts`), to `orcnotes.view.<new>` when it first sees the rename, unless the new key is already set, and removes the old key. A failure to read or write storage is caught and stops nothing.
- FR-019: **No prototype.** The app gains no control and no screen. Its only new visible behaviour is FR-017's toast, whose copy follows the approved toast, so no prototype is needed. The owner chose no rename in the app (Q1).

### Decisions and docs

- FR-020: **The register.** `docs/product-decisions.md` gains a dated entry, "Let agents rename a workspace". It quotes the owner's words of 2026-12-04 exactly, records the orchestrator's decisions and the owner's answer to Q1 ("Agents only (Recommended)"), and links this track and the new ADR. Dated Changed notes, each linking the new entry, go on:
  - "Require a reason for every consequential change": renaming a workspace requires a reason, kept on its rename;
  - "Scope workspaces to repositories and keep data out of them": a workspace's name can change, its repository can't, and a former name stays reserved;
  - every other decision the agreement search finds.

  The agreement search covers every doc, ADR, the skill, `README.md`, `GLOSSARY.md`, and `.cadre/` file that says a workspace's name is fixed, set once, or the only way to name it. It records each outcome in the phase learning. `.cadre/` files change only through a Cadre refresh, and the phase lists what that refresh must change.
- FR-021: **The ADRs.** A new ADR, numbered after checking `docs/adr/` on `main`, "Rename a workspace and answer its former names with a pointer". It records:
  - schema 8's `workspace_renames`;
  - former names refused with `WORKSPACE_RENAMED` in the CLI and followed in the app, with the options considered: an alias that resolves silently, a refusal with a pointer, and freeing old names;
  - former names reserved on the machine;
  - `workspace.rename`, its replay, and the service's name.

  It is listed in `docs/adr/README.md`. Amendments:
  - ADR 0003: names can change, a former name is refused with a pointer, and references keep their form;
  - ADR 0004: the command, `WORKSPACE_RENAMED` and `WORKSPACE_ON_OTHER_MACHINE`, `WORKSPACE_MISMATCH`'s narrower meaning, and the JSON fields `renamed`, `renames`, `former_names`, and `workspace_renames`;
  - ADR 0005: the rename's reason is kept on `workspace_renames`;
  - ADR 0007: the readable range 3 to 8, `former_names`, and the app following a rename with no new command;
  - ADRs 0015 and 0019: the kind `workspace.rename`;
  - ADR 0017: the service reading the new name, and the first-sender check.
- FR-022: **The glossary, the skill, and the docs.**
  - `GLOSSARY.md`:
    - **Workspace** says an agent can rename one, with a reason, and that its former names answer with a pointer to the new name;
    - a new term, **Former name**: a name a workspace had before a rename, which the CLI refuses with `WORKSPACE_RENAMED`, naming the current name, the app follows, and no other workspace on the machine can take. _Avoid_: alias, old name.
  - **The skill:**
    - the command, and that `--reason` says why;
    - after a rename, use the new name in every reference and `--workspace`, and give the user any reference they hold again;
    - on `WORKSPACE_RENAMED`, use `details.now` and run the command again;
    - on `WORKSPACE_ON_OTHER_MACHINE`, rename it on its own machine, or ask the user;
    - a row for each code.
  - `docs/development/cli.md` gains "Rename a workspace": the command, its refusals, former names, what other machines see, and what a rename leaves as it was: text that mentions the old name, and the `was` names in recorded operations.
  - `docs/design/desktop-app.md`: following a rename, its toast, and the stored view.
  - `docs/operations/sync-service.md`: the web UI shows a workspace's current name once its rename arrives.

## Non-Functional Requirements

- NFR-001: **No real data.** No test, build, or try-out touches the real data folder (`~/Library/Application Support/com.hexsis.orcnotes`, `~/.local/share/com.hexsis.orcnotes`), `~/.claude`, or `~/.codex`.
  - CLI tests run with temporary `HOME`, `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and `PATH`.
  - App tests run through `scripts/test-desktop.sh`.
  - Sync tests start the service in process on port 0 with a temporary database.
  - Nothing opens anything on the owner's desktop, and no screenshot or screen capture is taken of it.
- NFR-002: **Atomic.** A rename changes the name, adds its `workspace_renames` row, records its operation, and counts its write in one transaction, or does none of it. A refused rename changes no work: its only write is the refusal log's row, as for every refusal.
- NFR-003: **No reference names another workspace.** On a machine, a reference, `--workspace`, or `--copy-from` that named a workspace before a rename never resolves to a different workspace afterwards. Tests cover each input in FR-008 after a rename, and after a second workspace tries to take the former name.
- NFR-004: **Contract.** The CLI's contract grows by one subcommand, one code (`WORKSPACE_RENAMED`, plus `WORKSPACE_ON_OTHER_MACHINE` if this track reaches `main` before workspace-delete), and the JSON fields of FR-003, FR-006, and FR-017 (ADR 0004).
  - One existing output changes: `--workspace <name>` inside a repository whose workspace had that name gives `WORKSPACE_RENAMED` rather than `WORKSPACE_MISMATCH`. That situation can't arise before this track, so no output an agent sees today changes.
  - `workspace.rename` is an addition under ADR 0015, and recorded streams from before still replay.
  - The skill test's range covers the new codes.
- NFR-005: **Speed.** A rename takes no longer than other writes: under `task bench`'s 100 ms average for writes on its reference workspace. A former-name lookup adds one indexed query to a lookup that misses. The time is recorded in the learning.
- NFR-006: **Checks.** `task check` passes at the end of every plan phase and before every push. Every test is Given/When/Then with `gwt-tester` and follows `docs/development/writing-tests.md`. Every Svelte change uses the `svelte` MCP server and passes `svelte-autofixer`.

## Acceptance Criteria

- AC-001: In a temporary repository, `orcnotes workspace rename new-name --reason "…" --session s` renames the repository's workspace. It prints FR-003's text and JSON, naming the session, and `workspace show` lists the rename with its reason. Without `--reason` the command is refused by the parser, and without `--session` as every session write is.
- AC-002: Each FR-002 refusal changes no work and leaves one refusal-log row:
  - another machine's workspace, linked or not: `WORKSPACE_ON_OTHER_MACHINE`;
  - `New-Name` or `a--b`: `INVALID_NAME`;
  - the current name: `NO_CHANGE`;
  - another workspace's name or former name: `WORKSPACE_NAME_TAKEN`, with FR-002's details.

  Taking back the workspace's own former name succeeds. A pending instruction or an overdue entry holds the rename like any session write.
- AC-003: After a rename from `old` to `new`, each input refuses `old` with `WORKSPACE_RENAMED`, FR-008's message and details:
  - `--workspace old` outside a repository;
  - `--workspace old` inside the repository;
  - `orcnotes reference show orcnotes://old/entry/e1`;
  - `orcnotes init --copy-from old`;
  - `orcnotes workspace link old`, on a machine with a received workspace renamed from `old`.

  A test runs the advised command and it succeeds. `orcnotes init --workspace old` and `init --name old` are refused with `WORKSPACE_NAME_TAKEN`, and the checkout still finds its workspace by its repository.
- AC-004: The schema 8 migration backs up first, adds `workspace_renames`, and changes no other row. The app reads a schema 8 database, and its readable range is pinned at 3 to 8. A schema 7 database still opens in the app through the copy in memory.
- AC-005: `orcnotes changes --since` lists the rename in "Workspace renames", and with `--session` only that session's renames. `workspace list --json` gives `former_names`. A `WORKSPACE_RENAMED` refusal shows in `orcnotes retro`'s refusals.
- AC-006: On a connected machine, the rename records one `workspace.rename` in the outbox in its own transaction. A recorded stream with two renames replays into a fresh database, giving the same name and `workspace_renames` rows. A replay whose `expect` no longer holds is refused as replay refuses a changed name, and a rename of a deleted workspace is moot.
- AC-007: With two machines and the service in process, A renames a workspace it shares:
  - the service's web UI shows the new name;
  - B's read-only copy and the app's Other machines page show it;
  - a `workspace.rename` for A's workspace sent by B is refused with `WORKSPACE_ON_OTHER_MACHINE` and stores nothing;
  - on B, renaming to a name held by A's workspace in its copy is refused with `WORKSPACE_NAME_TAKEN`, naming A.
- AC-008: A renames while the service doesn't answer, and again while paused. The rename is local at once and says it's queued. The service and B show the old name until A next reaches the service, or connects again to the same service, after which AC-007's end state holds. After a switch to another service, the fresh snapshot carries the new name and the rename rows.
- AC-009: With a view of a workspace open, a rename by the CLI in another process takes the app to the same place under the new name within the watcher's interval, with FR-017's toast. The back stack and an `orcnotes://old/…` reference opened from outside do the same. The stored view moves to `orcnotes.view.new`, and a storage failure doesn't stop it. ADR 0007's pinned command and capability lists are unchanged.
- AC-010: These exist:
  - the register entry and its Changed notes, plus any the agreement search finds;
  - the new ADR and the amendments of FR-021;
  - `GLOSSARY.md`'s Workspace and Former name;
  - the skill, with the skill test passing on the new codes;
  - `docs/development/cli.md`, `docs/design/desktop-app.md`, and `docs/operations/sync-service.md`.
- AC-011 (manual, the orchestrator, after plan phase 1): with temporary folders, an agent's rename, the old reference's refusal and its advice, and the refusal of a taken name.
- AC-012 (manual, the owner, the track-level check): on this Mac, with builds from `main`, the service on loopback, and two machines in temporary folders, as workspace-delete's AC-018 sets them up:
  1. A renames a shared workspace from the CLI while A's app shows it.
  2. A's app follows the rename with the toast.
  3. B's `orcnotes workspace list` and the service's web UI show the new name.
  4. An old reference is refused on A with the pointer.

## Dependencies

None declared in Cadre. Cadre would hold this whole track until `sync-service` completes, phases 4 and 5 included, so the plan gates on it instead, as workspace-delete does:

- **Plan phase 1** (the command, schema 8, former names, the operation and its replay) and **plan phase 3** (the app following a rename) don't depend on `sync-service` phase 3. They can start once this spec and plan are on `main`.
- **Plan phase 2** (the service's name, copies, and checks across machines) starts only once `sync-service` phase 3 is merged on `main`. That phase is in [PR #101](https://github.com/Hexsis-LLC/orc-notes/pull/101), not merged yet. T2.1 checks this first.

The plan needs no release gate. A release with plan phase 1 alone renames locally and records the operation, and phase 3's copies apply it. Only the web UI's name lags until plan phase 2, and the copy-name check isn't there yet. Nothing is lost or wrong in a way a later release can't correct.

The `sync-service` and `workspace-delete` constraints this track designs against are kept as reference material in the learning's Pattern Seed, with the hashes of the files they came from.

## Additional Information

### Settled with the owner

All questions are settled.

- **Q1. Can a person rename a workspace in the app?** Asked on 2026-12-04, relayed by the orchestrator, the owner chose "Agents only (Recommended)". So the app follows renames and makes none. The app changes no work beyond its two exceptions, connecting and deleting ([decision](../../../docs/product-decisions.md#keep-the-desktop-app-read-only-for-work)). A person who wants a new name asks an agent, which records their reason. The rejected option was a Rename… button beside Delete… in Settings › Workspaces, with a dialog for the new name and a reason. It would have been a third exception to the read-only boundary, and would have needed a person's path with no session and a prototype first.

### Settled here, with the reasons (for the orchestrator under the owner's standing rules)

- **A pointer, not an alias (FR-008, FR-017).** The CLI refuses a former name with `WORKSPACE_RENAMED`, and the app follows it.
  - An alias that resolves silently was rejected. The strict CLI never forgives silently, and an agent that keeps the old name would never learn the new one.
  - The split follows `REFERENCE_SCHEME_RENAMED`, where the CLI refuses and the app opens the same place, and the principle "Strict CLI, friendly app".
  - Standing rule 4: it follows existing decisions.
- **Former names stay reserved (FR-007).** Freeing them was rejected, because an old reference would then name another workspace. That breaks the precedent "an old number always answers with a pointer, never with another instruction" (ADR 0003). The cost: the person can't reuse a former name for another workspace on that machine. The workspace itself can take one back.
- **`--reason` is required (FR-001).** Every consequential change records why, and standing rule 5 covers a newly required `--reason`.
- **Schema 8 (FR-005).** Former names must be found, synced, and kept in a snapshot. A table is the only way to do that, because the workspace's own row holds one name. A file outside the database, as workspace-delete's record is, was rejected: it wouldn't sync or replay.
- **The service's ownership check (FR-012).** It matches delete's. A rename isn't destructive, but a stray operation shouldn't change what the web UI calls a workspace.
- **No refusal of a service switch (FR-014).** A fresh connect's snapshot carries the new name, so nothing is lost, unlike a queued delete.
- **No prototype (FR-019).** The only visible change is a toast in the approved pattern.

### Constraints, risks, and assumptions

- **Built on code in progress.** Plan phase 2 waits for `sync-service` phase 3 on `main`. Its copies, `ops::read`, and the service's `workspaces` table are read from PR #101 at `558e85a`. Each task there reads the merged code first, and a design difference that changes behaviour goes to `revise`.
- **Two tracks add the same code.** `WORKSPACE_ON_OTHER_MACHINE` and the service's first-sender lookup are in workspace-delete too. Whichever reaches `main` second reuses them, and a merge conflict in `ErrorCode::ALL` is resolved by keeping both tracks' codes in the skill test's range.
- **Schema numbering.** Another track may add a schema at the same time. T1.2 checks `main` before numbering, and so does the ADR.
- **Renaming breaks what people hold outside Orc Notes.** References in chat, pull requests, and notes keep the old name. The CLI's pointer and the app's redirect cover them on the machine that renamed. Another machine, once the rename reaches it, follows the copy's current name.
- **References:**
  - issue #106; workspace-delete's spec and learning (FR-006 to FR-013);
  - `sync-service`'s spec and learning, and PR #101;
  - ADRs 0003, 0004, 0005, 0007, and 0015 to 0019;
  - `crates/orcnotes-core/src/workspace.rs` (`find`, `find_by_name`, `link`, `init`, `refuse_taken_default`), `types.rs` (`validate_slug`), `workflow.rs` (`rename`, the precedent), `instruction.rs` (`INSTRUCTION_RENUMBERED`, the precedent), `reference.rs`, `sync/operation.rs`, and `sync/snapshot.rs`;
  - `crates/orcnotes/src/cli.rs` and `commands/reference.rs`;
  - `crates/orcnotes-sync-server/src/ops.rs` and `store.rs` on PR #101;
  - `apps/desktop/src/lib/prefs/preferences.svelte.ts` and `apps/desktop/src-tauri/src/commands.rs`.

## Dependent-track impact

- **`workspace-delete`:**
  - FR-006's table map places `workspace_renames` as owned;
  - the record of deletions keeps `former_names`, and FR-008's lookup checks them (FR-016);
  - `workspace delete <former name>` gives `WORKSPACE_RENAMED`;
  - `WORKSPACE_ON_OTHER_MACHINE` and the first-sender lookup are shared.

  Whichever track reaches `main` second wires these in.
- **`sync-service`:**
  - phase 3's `ops::read` gains the rename's name (plan phase 2);
  - phase 4's fold of the read-only copies must settle duplicate workspace names across machines, from `init` or a rename, and replay `workspace.rename` into the main database. Its moot rule covers a rename of a deleted workspace;
  - a schema 8 machine and a schema 7 machine don't apply each other's snapshots until both update (FR-015).
- **`desktop-layout-linux`:** none. No layout changes.
- **`retro-findings`:** none in behaviour. `WORKSPACE_RENAMED` refusals reach its refusal log as every refusal does.

## Approval

Pending. The orchestrator approves the track under the owner's standing rules, sending the digest. The owner answered Q1 on 2026-12-04: "Agents only (Recommended)". FR-020 records the answer in the register.

- Revision 2, 2026-12-04: `scripts/check-names.sh` refused two lines that named the reference scheme from before the rename to Orc Notes. They now describe it without its name. Wording only. See `revisions/revision-2.md`.
