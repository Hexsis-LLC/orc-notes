# Specification: Let a person delete a workspace

- Track: `workspace-delete`
- Type: `feature`
- Revision: 1
- Status: proposed

## Goal and scope

No command deletes a workspace. Connecting a machine to sync shares every workspace on it ([decision](../../../docs/product-decisions.md#share-every-workspace-when-a-machine-connects)), so a leftover one is shared along with the real work. On the owner's Omarchy laptop, a test workspace (`tmp-wojf2wtddr`, probably from an agent that ran `orcnotes init` in a `mktemp -d` repository against the real data folder) had to be shared, because sharing was all or nothing ([issue #96](https://github.com/Hexsis-LLC/orc-notes/issues/96)).

The owner decided on 2026-12-03, relayed by the orchestrator: "Connect, then work on deletion (human only via CLI or App; agent can still create". Asked this track's open questions the same day, the owner chose:

1. How the CLI tells a person from an agent: "Terminal + typed name".
2. A workspace already on the sync service: "Wait for sync phase 3". Then, asked "should deleting a workspace also erase it from the sync service?": "Erase it there too".
3. Backup and undo: "No backup".
4. Where the app offers it: "Settings › Workspaces".

Asked two follow-up questions the same day, the owner chose:

5. Connecting to another service while a delete waits unsent for the old one: "Refuse the switch".
6. The sync service's nightly backups after an erase: "Let them age out".

The orchestrator decided the fifth question, what a checkout of a deleted workspace sees, under the owner's standing rules: a refusal that tells the agent to ask the user, with `orcnotes init` unchanged.

So:

- Only a person deletes a workspace, from the CLI at a terminal by typing its name, or from the desktop app's Settings › Workspaces.
- Agents can't delete one. Agents can still create workspaces with `orcnotes init`, as now.
- There is no backup and no undo. The typed name is the safeguard.
- Deleting a shared workspace deletes it everywhere. The machine it belongs to removes it and records a `workspace.delete` operation. The sync service erases every operation it stores for that workspace, an exception to decision 13 ("the service keeps every operation for now"). Every other machine removes its read-only copy.
- Deleting everywhere builds on sync phase 3's operations, sending, and stream, so it waits until that phase is merged on `main`. The local delete, the CLI command, and the app's prototype don't depend on it, and can start now.
- **The release gate.** The owner said "Wait for sync phase 3", so a local-only delete never ships. No release carries `orcnotes workspace delete` or the app's Delete until deleting everywhere is merged with them (FR-025).

### In scope

- The CLI command, its terminal confirmation, its refusals, and the skill.
- The core's delete, the operation it records, and the record of deletions.
- The sync service erasing a deleted workspace, and every other machine removing its copy, including a machine that missed the delete.
- What a checkout or a `--workspace` name that pointed at a deleted workspace sees next.
- The app's Delete in Settings › Workspaces, its confirmation, and the change to ADR 0007's pinned lists.
- Register entries, a new ADR, and the amendments to ADRs 0004, 0007, 0015, 0017, and 0019, `GLOSSARY.md`, and the docs.

### Out of scope

- An undo, a restore, or a backup.
- Deleting from a machine that holds only another machine's read-only copy (FR-013). In phase 4, when several machines write to one workspace, deciding which of them may delete it belongs to that phase (Dependent-track impact).
- Rewriting the sync service's nightly backups: the owner chose "Let them age out" (FR-012).
- Renaming or merging workspaces, and any change to `orcnotes init`.
- Deleting sessions, entries, or instructions in the app. The app still changes no work beyond this one action.

## Functional Requirements

### The CLI

- FR-001: **The command.** `orcnotes workspace delete <name>` deletes the named workspace, from any folder; it doesn't need to run in the workspace's checkout. It takes no `--session`, because a person has no session, and no `--reason`: the person's typed confirmation stands in for one. `Command::kind()` gets a new kind, `Person`, for commands only a person completes. A `Person` command runs after `NOT_INSTALLED_CLI` and the data-folder move. It skips the skill gate, the session protocol, and the context check, because none concerns a person and none may block the only way to remove a workspace. `SYNC_MACHINE_REMOVED` still applies to a shared workspace (FR-015).
- FR-002: **Telling a person from an agent.** The command goes ahead only when standard input and standard output are both terminals (`std::io::IsTerminal`) and `--json` isn't given. Otherwise it refuses with `HUMAN_ONLY` before it reads the named workspace or opens the database for writing, exits 1, and changes nothing. Its message is pinned by exact text: "Only the user can delete a workspace. Don't look for another way to do it: ask the user to run `orcnotes workspace delete <name>` in their own terminal, or to delete it in the Orc Notes app under Settings › Workspaces." `details` is `{"workspace": <name>, "needs": "terminal"}`, in the usual error envelope under `--json`. The refusal goes in the refusal log like any other, so `orcnotes retro` shows an agent that tried.
- FR-003: **The confirmation.** At a terminal, the command looks up the workspace. It refuses an unknown name with `WORKSPACE_NOT_FOUND`, and another machine's read-only copy with `WORKSPACE_ON_OTHER_MACHINE` (FR-013). Otherwise it prints what deleting removes, then asks the person to type the workspace's name:
  - its name, and its repository path or "no repository";
  - how many sessions it has, naming the open ones; how many entries, and how many are unfinished; and how many fog items, log lines, and workspace instructions;
  - when the workspace is shared, the sync service's address, and that deleting erases it there and on the other machines (naming them), at once or, on a machine that is offline or paused, when this machine next reaches the service;
  - that this can't be undone, and that there is no backup.

  The prompt reads one line. When the line equals the name exactly (case-sensitive, with only the line ending removed), the delete runs. Anything else, or the end of input, refuses with `DELETE_NOT_CONFIRMED` ("Not deleted: you typed '<text>', not '<name>'.") and changes nothing. Open sessions and unfinished entries don't refuse the delete: the person has seen them and decides.
- FR-004: **The output.** On success the command prints `Deleted the workspace '<name>'.` and that a checkout of its repository now finds no workspace until `orcnotes init` makes a new one. For a shared workspace it also prints phase 3's sync line (`Sync: sent.`, or `Sync: queued, …` saying the other machines and the service keep it until the delete reaches them). It exits 0. It prints no `Instructions due:`, checkpoint, or friction, since it runs in no session.

### The core

- FR-005: **What deletion removes.** `orcnotes_core::workspace::delete` removes, in one `BEGIN IMMEDIATE` transaction, the `workspaces` row and every row that belongs to it:
  - its sessions and their events, check prints, and pending, acknowledged, and stored-close instructions;
  - its entries, versions, links, checklist items, and log lines with their entry links and follow-ups;
  - its fog items and their events;
  - its workflows, statuses, transitions, and workflow changes;
  - its workspace instructions, with their events and renumber records;
  - its checkpoints and their items;
  - its friction keys, occurrences, settlements, policies, and policy events;
  - its setting events, and its retros and their links;
  - the refusal log's rows that name it, because SQLite can give a later workspace the deleted one's `id`.

  It leaves untouched the global and harness instructions, global friction policies, machines, skill acknowledgements, `received_machine_shares`, and every other workspace's rows. There is no backup first and no undo.
- FR-006: **Every table covered.** A test reads every table at the current schema from `sqlite_master` and finds each one that refers to a workspace, directly or through a session, entry, fog item, instruction, workflow, checkpoint, friction key, log line, or retro. It fails when `delete` leaves a row in one, so a table added later, sync phase 3's included, must join `delete`.
- FR-007: **The record of deletions.** After the transaction commits, `delete` adds the deleted workspace's name, global ID, repository path, time, and the machine that deleted it to `deleted-workspaces.json` in the data folder. The file is written whole through a temporary file renamed into place, readable only by the user, machine-local, and never synced. Keeping it outside the database means no schema migration. If writing it fails, the delete still stands and the output says so. The only effect is that a checkout then sees `WORKSPACE_NOT_INITIALISED` rather than `WORKSPACE_DELETED`. A machine that applies another machine's delete (FR-011) adds to its own record the same way.
- FR-008: **A checkout of a deleted workspace.** When `workspace::find` finds no workspace for a repository, or none by a `--workspace` name, and the record names a deleted one for that path or name, the command refuses with `WORKSPACE_DELETED`: "The user deleted the workspace '<name>' for <path> on <date>. Don't recreate it on your own: ask the user whether to start a new one, then run `orcnotes init` if they agree." `details` is `{workspace, repo_root, deleted_at, deleted_on}`, the last being the machine that deleted it. A live workspace always wins. A synced workspace for the same Git remote still gives `WORKSPACE_NOT_LINKED` first. Once `orcnotes init` makes a new workspace there, the checkout finds it. `orcnotes init` is unchanged: an agent can run it, at a terminal or not.

### Sync

- FR-009: **The operations.** The core's `Operation` gains two kinds, with ADR 0019 amended:
  - `workspace.delete`: the workspace's global ID and nothing else. The envelope's `workspace`, `machine`, and `written_at` say which workspace, which machine, and when.
  - `operation.erased`: a placeholder that keeps an operation's `op`, `machine`, `machine_seq`, and `workspace` and holds no body, so a sequence keeps no gap and repeats still match. Every machine applies it as a no-op.

  Both are additions under ADR 0015's per-kind versions. A machine too old to read them stops with phase 3's `SYNC_UPDATE_REQUIRED`.
- FR-010: **The deleting machine.** When the workspace was ever shared with a sync service, `delete` does three more things in the same transaction:
  - it turns each of the workspace's unsent operations in `sync_outbox` into an `operation.erased` placeholder, keeping its `machine_seq`, so none of the workspace's work leaves the machine after the delete;
  - it records one `workspace.delete` operation;
  - it deletes the workspace's `shared:<service>:<gid>` keys.

  A workspace counts as shared when it has a `shared:` key or any operation in the outbox. Placeholders are used rather than dropping and renumbering because an operation sent without an answer may already be stored, so its `machine_seq` must keep its meaning. The CLI then sends as phase 3 sends after every write, and the app's worker sends anything queued. A workspace never shared with any service records nothing and sends nothing.
- FR-011: **Other machines.** A machine that receives `workspace.delete` from the workspace's own machine applies it in one transaction. It removes that workspace's every row from wherever phase 3 keeps the sending machine's work, as FR-005 does locally. It records the deletion (FR-007), so a checkout this machine linked to that workspace with `orcnotes workspace link` gets `WORKSPACE_DELETED`. It drops any of its own unsent operations for that workspace as `operation.erased` placeholders. The app's views of it return to the workspace list (FR-020). A `workspace.delete` for a workspace this machine never received is a no-op. Applying one is idempotent.
- FR-012: **The service erases it.** When the service stores a `workspace.delete`, it erases the workspace in the same transaction. Every stored operation with that `workspace` becomes an `operation.erased` placeholder, keeping its `seq`, `received_at`, `op`, `machine`, and `machine_seq`, so sequence checks, repeats, and cursors still work and no content remains. The `workspace.delete` itself is kept as the workspace's tombstone, holding only its global ID, so a machine that missed it still learns of it. An operation that arrives later for a deleted workspace is stored as a placeholder at once and relayed as one. The web UI stops listing the workspace. The service doesn't rewrite its nightly backups, as the owner chose ("Let them age out"): the erased workspace leaves the last of them after `ORCNOTES_SYNC_BACKUP_KEEP` nights (7 by default). `docs/operations/sync-service.md` says so, and that the admin can delete the backup files sooner by hand. The service still runs no rules: it reads only the envelope's `kind` and `workspace` (ADR 0017 amended). It logs the erase as an event with the workspace's global ID and the operation count, never a name or any work. This is the register's exception to decision 13 (FR-021).
- FR-013: **A read-only copy can't be deleted here.** A workspace that came from another machine (`received_at` set), including one linked here with `workspace link`, belongs to the machine that made it. `delete` refuses it with `WORKSPACE_ON_OTHER_MACHINE`: "The workspace '<name>' belongs to <machine>; delete it there, and it goes from every machine." `details` is `{workspace, machine}`. The app lists such a workspace labelled with its machine, and its Delete… is disabled with the same reason. The machine receiving a delete takes the workspace's own machine from its copy, so a delete from any other machine is ignored and logged (FR-011).
- FR-014: **A deleting machine that is offline or paused.** The delete happens locally at once, as every write does: an unreachable service never refuses a write. Its placeholders and `workspace.delete` wait in the outbox, and the output says so (FR-004). A connected machine sends them when it next reaches the service. A paused machine sends them when it connects again to the same service ([decision](../../../docs/product-decisions.md#treat-disconnecting-as-a-pause)). Until then the service and the other machines keep the workspace and show it as before.

  Connecting to another service while a `workspace.delete` waits unsent for the old one is refused, as the owner chose ("Refuse the switch"). Connecting there is a fresh first connect that drops writes still unsent to the old service, so the workspace would stay on it. `orcnotes sync connect` refuses with `SYNC_DELETE_UNSENT`, naming the workspaces and the old service, and advises connecting to the old service first so the deletes reach it. `--abandon-deletes` connects anyway, for an old service that is gone for good, after its confirmation names what stays there. Settings › Sync shows the same refusal and the same choice. Connecting again to the same service is unaffected, and sends the deletes.
- FR-015: **A removed machine.** A machine the admin removed can't reach the service, so it couldn't erase a shared workspace there. It refuses deleting a shared workspace with phase 2's `SYNC_MACHINE_REMOVED`, whose advice to connect again stands. A workspace it never shared deletes as usual.
- FR-016: **A machine that missed the delete.** A machine that was offline, paused, or not yet connected catches up as phase 3 does, from its cursor. The workspace's operations reach it only as placeholders, and the tombstone removes any copy it holds (FR-011). A machine that connects for the first time after the delete receives placeholders and a tombstone for a workspace it never had, which is a no-op. It never sees the workspace's work. A machine whose own copy of the workspace still has unsent operations for it drops them as placeholders when the tombstone arrives (FR-011).

### The desktop app

- FR-017: **Two commands.** The app gains two commands. `workspace_delete_preview(workspace)` reads, through the app's read-only store, what FR-003 shows, and whether the delete would be refused with `WORKSPACE_ON_OTHER_MACHINE` or `SYNC_MACHINE_REMOVED`. `workspace_delete(workspace, confirm)` deletes the workspace through the same `orcnotes_core::workspace::delete` as the CLI, operations included. It refuses with `DELETE_NOT_CONFIRMED` unless `confirm` equals the workspace's name. Like `sync_connect`, it opens the core's read-write store for this one write and closes it afterwards. It refuses on a database older than the app's schema, which the CLI migrates, and never migrates one itself. The sync worker sends the operation afterwards. Both commands join `AppManifest::commands` in `build.rs`, `capabilities/default.json`, and the pinned lists in `src-tauri/tests/boundary.rs`, and nothing else does.
- FR-018: **Where it lives.** Settings gains a Workspaces group, after Sync and before Versions, with one row per workspace:
  - the name;
  - the repository path in the mono face, or "No repository";
  - sessions and entries as counts;
  - "Shared" with the service when it is shared;
  - a Delete… button.

  Another machine's workspace shows its machine, and its Delete… is disabled with FR-013's reason. No workspace view (list, map, Kanban, activity, entry, session, or instructions) gains any action. The rule that no view offers an action on work still holds for every view, and the view test exempts exactly this one Settings button.
- FR-019: **The confirmation dialog.** Delete… opens a modal dialog that shows what FR-003 shows, then a text field labelled "Type <name> to confirm". Its Delete workspace button is disabled until the field equals the name. Cancel, Escape, and a click outside close it with nothing changed. Focus starts in the field, is trapped in the dialog, and returns to Delete… on close. A refusal shows in the dialog in the CLI's words. On success the dialog closes, the row leaves the list, and a toast says "Deleted <name>", adding "Erasing it from the other machines…" while the operation waits to be sent. The dialog follows `docs/design/desktop-app.md` and the `impeccable` craft floor. The destructive button doesn't use the accent, which is kept for what needs the human and for focus. It works from a 360 px window up.
- FR-020: **A view of a deleted workspace.** When the workspace a view shows disappears, whether deleted in the app, by the CLI in another process, or by another machine's delete, the app goes to the workspace list within the watcher's interval with a toast: "The workspace <name> was deleted". A route or `orcnotes://` reference to a deleted workspace opens the workspace list with the same toast, never an error screen.
- FR-021: **The prototype first.** Before the Settings group and the dialog are built, a prototype of both, in light and dark, at 360 px and at full width, is reviewed by the owner ([decision](../../../docs/product-decisions.md#design-the-desktop-app-functionally-with-strict-alignment)). Its screenshots come from a headless browser over the dev fixtures, never from a screen. The owner's comments go into the build.

### Decisions and docs

- FR-022: **The register.** `docs/product-decisions.md` gains a dated entry, "Let only a person delete a workspace", quoting the owner's words exactly as given above, with the orchestrator's decision on checkouts and the owner's two follow-up answers. Its dated Changed notes, each linking the new entry, go on:
  - "Build sync to the approved plan": decision 13 gains its exception for a deleted workspace, quoting "Erase it there too", with what erasing keeps (placeholders and a tombstone) and "Let them age out" for the nightly backups;
  - "Keep the desktop app read-only for work": the app may delete a workspace, its second exception after connecting;
  - "Make the CLI as strict as possible for agents": one command is for people only, and refuses agents;
  - "Share every workspace when a machine connects": a shared workspace can be deleted, everywhere;
  - every other decision the agreement search finds.

  The search covers every doc, ADR, the skill, `README.md`, `GLOSSARY.md`, and `.cadre/` file that says workspaces can't be deleted, the app changes no work, the CLI is only for agents, or the service keeps every operation, and records each outcome in the phase learning. `.cadre/` files change only through a Cadre refresh, and the phase lists what that refresh must change.
- FR-023: **The ADRs.** A new ADR, numbered after checking `docs/adr/` on `main`, "Let only a person delete a workspace", records:
  - the terminal check and the options considered (person or agent: a terminal and the typed name, the app only, a code from the app, the operating system's authentication; flags and harness detection, rejected);
  - no backup;
  - what's removed;
  - the record of deletions outside the database;
  - the operations, placeholders, and tombstone;
  - the service's erase;
  - the read-only copy, offline, removed, and missed-delete rules.

  It is listed in `docs/adr/README.md`. Amendments:
  - ADR 0004: the command, the `Person` kind, `sync connect --abandon-deletes`, and the five codes `HUMAN_ONLY`, `DELETE_NOT_CONFIRMED`, `WORKSPACE_DELETED`, `WORKSPACE_ON_OTHER_MACHINE`, and `SYNC_DELETE_UNSENT`, all additions, listed between `NOT_INSTALLED_CLI` and `STALE_SESSIONS` so the skill test covers them;
  - ADR 0007: the two commands, the read-write store opened for the one write, and Settings › Workspaces as the one place the app changes work;
  - ADRs 0015 and 0019: the two operation kinds;
  - ADR 0017: the erase.
- FR-024: **The glossary, the skill, and the docs.**
  - `GLOSSARY.md`'s Workspace says only a person deletes one, from the CLI at a terminal or from the app, and that deleting a shared one deletes it everywhere.
  - The skill gains a short rule: agents never delete a workspace. On `HUMAN_ONLY` an agent asks the user and tries nothing else. On `WORKSPACE_DELETED` it asks the user before it runs `orcnotes init`. Each new code gets its row.
  - `docs/development/cli.md` gains "Delete a workspace": the command, its confirmation, that it can't be undone, and what happens on the other machines.
  - `docs/operations/sync-service.md` says what an erase leaves in the database and in the nightly backups.
  - `docs/design/desktop-app.md` gains the commands, the Settings group, and the dialog.

### The release gate

- FR-025: **No local-only delete ships.** The owner said "Wait for sync phase 3", so no release may carry the delete before deleting everywhere. Two things enforce it:
  - **An integration branch.** The plan's phases 1 to 3 merge into the integration branch `track/workspace-delete`, never into `main`. The branch reaches `main` as one pull request, only once phase 2 is merged into it, and releases are cut from `main`.
  - **A release check.** The release scripts' preflight (`scripts/release/build-macos.sh` and `build-linux.sh`, and their dry runs) refuses to build a tree whose CLI has `orcnotes workspace delete` while the core lacks the `workspace.delete` operation or the service lacks its erase. It names what's missing, says the release gate of this track holds, and builds nothing. The check reads the tree, not a Cadre file, and is tested with stand-in trees as the release scripts' tests are. `docs/operations/release.md`'s "What the scripts refuse" lists it. It passes once phase 2 is in, and stays as a guard.

## Non-Functional Requirements

- NFR-001: **No real data.** No test, build, or try-out touches the real data folder (`~/Library/Application Support/com.hexsis.orcnotes`, `~/.local/share/com.hexsis.orcnotes`), `~/.claude`, or `~/.codex`. CLI tests run with temporary `HOME`, `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and `PATH`. App tests run through `scripts/test-desktop.sh`. Sync tests start the service in process on port 0 with a temporary database and never reach a real deployment. Nothing opens anything on the owner's desktop, and no screenshot or screen capture is taken of it.
- NFR-002: **Atomic.** A delete removes everything FR-005 lists, with its placeholders and operation, or nothing. A refused or failed delete leaves the database unchanged apart from the refusal log's row. The service's erase and a receiving machine's removal are each one transaction.
- NFR-003: **Terminal checks tested for real.** The terminal path is tested by driving the built CLI through a pseudo-terminal, with a test-only crate whose licence is checked as MIT-compatible and recorded in the learning. The non-terminal refusal is tested with piped and closed standard input and with `--json`.
- NFR-004: **Contract.** The CLI's contract only grows (ADR 0004): one command, four codes, and no change to any existing command's output. `orcnotes init` behaves exactly as before. The skill test's range covers the new codes. Operation kinds are additions under ADR 0015, and recorded streams from before the track still replay.
- NFR-005: **Speed.** Deleting a workspace the size of `task bench`'s reference (1,000 entries, 10,000 versions, 20 sessions) takes under 2 seconds after the confirmation, and the service's erase of its operations under 2 seconds. Both are measured once in tests and recorded in the learning.
- NFR-006: **Nothing left behind.** After a delete reaches the service, no row in the service's database and no row on any machine holds the workspace's name or any of its work, checked by tests over every table. Only global IDs, sequence numbers, and times remain, in placeholders and the tombstone. The nightly backups age out, as FR-012 says.
- NFR-007: **Checks.** `task check` passes at the end of every phase and before every push. Every test is Given/When/Then with `gwt-tester` and follows `docs/development/writing-tests.md`. Every Svelte change uses the `svelte` MCP server and passes `svelte-autofixer`. The layout tests cover Settings › Workspaces and the dialog at every width.

## Acceptance Criteria

- AC-001: `orcnotes workspace delete <name>` refuses with `HUMAN_ONLY`, exit 1, and FR-002's exact message when standard input is piped, standard input is closed, standard output is piped, or `--json` is given. The database is unchanged and the refusal log holds one row for it.
- AC-002: Driven through a pseudo-terminal, the command prints FR-003's summary for a seeded workspace, with no mention of a backup, and typing the name deletes it. Typing anything else, or ending input, refuses with `DELETE_NOT_CONFIRMED` and changes nothing.
- AC-003: After a delete, the FR-006 test finds no row in any table that belongs to the deleted workspace. Another workspace's rows, the global and harness instructions, global friction policies, machines, and skill acknowledgements are unchanged, and no backup file is written.
- AC-004: A checkout of the deleted workspace's repository, and `--workspace <name>` for a named one, refuse every command that needs the workspace with `WORKSPACE_DELETED` and FR-008's message and details. `orcnotes init` there, without a terminal, makes a new workspace, after which commands work. Without the record file, the checkout gets `WORKSPACE_NOT_INITIALISED` as before.
- AC-005: With two machines and the service in process, machine A deletes a shared workspace. A's unsent operations for it become placeholders with their `machine_seq` kept, and A records and sends `workspace.delete`. The service turns every stored operation of the workspace into a placeholder and keeps the tombstone. B removes its copy and records the deletion. Afterwards no row on the service, A, or B holds the workspace's name or work (NFR-006), and both machines' sends and catch-ups go on with no `SEQ_GAP`.
- AC-006: A deletes while the service doesn't answer, and while paused. The delete is local at once and says it's queued, and B keeps the workspace until A next reaches the service (connected) or connects again to the same service (paused), after which AC-005's end state holds.
- AC-007: B, offline during the delete, catches up afterwards and removes the workspace. C, connecting for the first time after it, never receives the workspace's work. A `workspace.delete` applied twice, or for a workspace never received, changes nothing.
- AC-008a: A paused machine with a `workspace.delete` unsent refuses `sync connect` to another service with `SYNC_DELETE_UNSENT`, naming the workspaces and the old service, and Settings › Sync shows the same refusal. `--abandon-deletes` connects. Connecting again to the old service sends the delete.
- AC-008: On B, deleting A's workspace from the CLI or the app refuses with `WORKSPACE_ON_OTHER_MACHINE`. A `workspace.delete` for A's workspace sent by B is ignored by every other machine. A removed machine refuses deleting a shared workspace with `SYNC_MACHINE_REMOVED` and deletes an unshared one.
- AC-009: `workspace_delete_preview` and `workspace_delete` are the only additions to the pinned command and capability lists. `workspace_delete` deletes through the core, records the operation, refuses a wrong `confirm` and an older schema, and leaves the views reading through the read-only store.
- AC-010: Settings › Workspaces lists the workspaces, labelling another machine's with its machine and disabling its Delete…. The dialog's Delete workspace button is enabled only while the field matches. Cancel and Escape change nothing. A delete removes the row and shows FR-019's toast. axe-core reports no violations, the dialog traps and restores focus, and the layout tests pass at every width from 360 px.
- AC-011: With a workspace view open, deleting the workspace from the CLI, or by another machine's delete, takes the app to the workspace list with FR-020's toast, and a reference to it does the same.
- AC-012a: The release check refuses a stand-in tree with the command and without the operation or the erase, naming what's missing, and passes on a tree with all three. On the integration branch before phase 2, `scripts/release/dry-run.sh` (or `dry-run-linux.sh`) refuses.
- AC-012: The register entry and its Changed notes, the new ADR, and the amendments to ADRs 0004, 0007, 0015, 0017, and 0019, `GLOSSARY.md`, the skill, `docs/development/cli.md`, `docs/operations/sync-service.md`, and `docs/design/desktop-app.md` exist. The skill test passes with the four codes.
- AC-013 (manual, the owner): the prototype of FR-021 is approved, with any comments recorded.
- AC-014 (manual, the owner): with two of the owner's machines connected to the deployed service, the owner deletes a leftover workspace from a terminal on the machine that made it. An agent in a harness is refused with `HUMAN_ONLY`. The workspace leaves the other machine's app and the service's web UI. The owner deletes another one from the app.

## Dependencies

None declared in Cadre. The orchestrator decided not to declare `sync-service`, because Cadre would hold this whole track until that track completes, phases 4 and 5 included. The plan gates on it instead:

- Phases 1 and 3 (the local delete, the CLI, and the app's prototype) start now.
- Phase 2 (deleting everywhere) starts only once `sync-service` phase 3, with its relayed operations (`POST /v1/ops`, `GET /v1/ops?after=`, the stream), its sending after each write, and its read-only view of other machines, is merged on `main`. A builder is implementing it now in `feat/sync-service-phase-3`.
- Phase 4 (the app's Delete) follows phase 2.
- The release gate (FR-025) keeps all of it off `main` until phase 2 is in.

The `sync-service` constraints this track designs against, 13 in all, are kept as reference material in the learning's Pattern Seed, with the hashes of the spec and learning they came from. The track designs only for phase 3's operations and stream. Phase 4's two-way sync inherits the two operation kinds (Dependent-track impact).

## Additional Information

### Settled with the owner

All questions are settled. The owner answered the first draft's four on 2026-12-03 ("Terminal + typed name", "Wait for sync phase 3" and then "Erase it there too", "No backup", and "Settings › Workspaces"), and the orchestrator decided the fifth (`WORKSPACE_DELETED`, with `init` unchanged). The owner then answered the second draft's two with its recommendations:

- **Connecting to another service while a delete waits for the old one:** "Refuse the switch". This is `SYNC_DELETE_UNSENT`, with `--abandon-deletes` for an old service that is gone for good (FR-014). The rejected options were connecting and warning, then dropping the deletes, and keeping them queued beside a second connection.
- **The service's nightly backups:** "Let them age out", with a line in the deploy guide (FR-012). The rejected option was rewriting every backup on each erase.

### Settled here, with the reasons

- **Another machine's workspace (FR-013):** refused on the machine that holds the read-only copy, naming the machine to delete it on. The rejected options were deleting it on its own machine by a request from here, which gives one machine authority over another's work, and hiding it locally, which brings it back with the next operation and hides the other machine's work from the owner.
- **Offline or paused (FR-014):** deleted locally at once and sent when the machine next reaches the service, like every write, rather than refused until the service answers. The cost: until it's sent, the other machines still show the workspace.
- **Missed deletes (FR-016):** the tombstone stays on the service for good, so a late or new machine learns of every delete without any machine having to remember it.
- **Placeholders rather than removing rows (FR-009, FR-010, FR-012):** they keep `machine_seq` and `seq` meaningful for gap checks, repeats, and cursors. They hold IDs and times only, never work.

### Constraints, risks, and assumptions

- **Terminal detection is a convention, not proof.** An agent whose harness gives it a pseudo-terminal, as Codex can, or that drives `script`, `expect`, or tmux, could pass the prompt. The skill's rule and the refusal log carry the rest, and the operating system's authentication remains a later option.
- **No undo.** A mistyped delete is permanent everywhere once it is sent. The typed name is the only safeguard, as the owner chose.
- **Built on code in progress.** Phase 2 waits for `sync-service` phase 3 on `main`. Phase 3's operation storage, cursor, read-only copy, and sending are being built now. Each task here reads the merged phase 3 first, and a design difference that changes behaviour goes to `revise`.
- **ID reuse:** SQLite may give a new workspace a deleted one's `id`, so nothing machine-local may keep the old `id` (FR-005). The record of deletions keys on name, path, and global ID.
- **ADR numbering** runs in parallel with other tracks. The phase checks `docs/adr/` on `main` before numbering.
- **References:** issue #96; ADRs 0004, 0007, 0015, 0016, 0017, 0019, and 0021; the `sync-service` spec and learning (phase 3, the notes for phase 3, and issues #82 to #84); `crates/orcnotes-core/src/workspace.rs` (`find`, `link`), `sync/outbox.rs`, `sync/snapshot.rs`, `sync/operation.rs`; `crates/orcnotes/src/cli.rs` (`Kind`); `crates/orcnotes-sync-server`; `apps/desktop/src-tauri/src/commands.rs`; `docs/design/desktop-app.md` (Settings, Toasts).

## Dependent-track impact

- `sync-service`: this track's phase 2 waits for its phase 3 on `main`. Its phase 4's replay must apply `workspace.delete` and `operation.erased` into the main database as this track does into the read-only view. It must treat a session's operations on a deleted workspace as moot, not as conflicts. It must decide whether a machine with the workspace linked, rather than only the machine that made it, may delete it. If that changes FR-013, it goes through `revise` on this track or a successor. Phase 3's read-only view must hold each copy so that FR-011 can remove one workspace whole, and FR-006's table test covers whatever tables phase 3 adds.
- `desktop-layout-linux`: Settings gains a group, which the layout tests cover. Whichever track lands second merges and adjusts.
- `retro-findings`: the refusal log gains rows for `HUMAN_ONLY`. No change to its behaviour.

## Approval

Pending. The orchestrator approves the track under the owner's standing rules, sending the digest. Every question is settled (see Settled with the owner), and FR-022 records the owner's answers in the register.
