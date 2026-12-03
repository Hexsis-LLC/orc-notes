# Plan: Let a person delete a workspace

- Track: `workspace-delete`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

The track declares no Cadre dependency; the plan gates on `sync-service` instead:

- **Now:** phase 1 (the decisions, the local delete, and the CLI) and phase 3 (the app's prototype) can start now.
- **Phase 2 gate:** phase 2 (deleting everywhere) starts only once `sync-service` phase 3, with its relayed operations, sending, stream, and read-only view of other machines, is merged on `main`. T2.1 checks that first.
- **Phase 4:** the app's Delete follows phases 2 and 3.
- **The release gate (FR-025):** the owner said "Wait for sync phase 3", so no release may carry the delete before deleting everywhere. Every phase merges into the integration branch `track/workspace-delete`, never `main`, and T4.4 opens the one pull request to `main` after phase 4's work. T1.5 adds a release-script check that refuses a tree with the command but without the operation and the service's erase.

Every question is settled: the owner's answers and the orchestrator's decision on checkouts are in the spec, and T1.1 records them in the register.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`. Every try-out uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and on Linux the XDG folders too. Sync tests start the service in process with a temporary database and never reach a real deployment.
- Never open anything on the owner's desktop, and never take a screenshot or screen capture of it. Screenshots come from a headless browser over the dev fixtures.
- Read the merged code of `sync-service` phase 3 before building on it. A difference from what the spec assumes that changes behaviour goes to `revise`.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and each asserts only what its name says.
- Every Svelte change goes through the `svelte` MCP server's docs, and `svelte-autofixer` runs on each changed component until it reports nothing.
- Each phase ends with `task check` passing on its tree, and every push is chained on it (`task check && git push`).
- Each phase's pull request targets `track/workspace-delete`, never `main`, until T4.4. `main` comes into that branch by merge, never rebase.

## Phase 1: Decisions, the local delete, and the CLI

- Phase dependencies: none

### Outcome

The register, glossary, and a new ADR record that only a person deletes a workspace, with no backup, and that deleting a shared one erases it everywhere. `orcnotes workspace delete <name>` refuses agents with `HUMAN_ONLY`. At a terminal it shows what goes, takes the typed name, and removes every row of the workspace in one transaction. Another machine's copy is refused with `WORKSPACE_ON_OTHER_MACHINE`. A checkout of a deleted workspace gets `WORKSPACE_DELETED`. The skill and `docs/development/cli.md` describe it.

Manual verification:
- with temporary folders, the command run from a pipe refuses with `HUMAN_ONLY`, and run at a terminal deletes after the typed name;
- the checkout then gets `WORKSPACE_DELETED`, and `orcnotes init` makes a new workspace;
- `scripts/release/dry-run.sh` (or `dry-run-linux.sh`) on this tree refuses at the release gate;
- `task check` passes.

- [ ] T1.1 Create the integration branch `track/workspace-delete` from `main`, and target every phase's pull request at it (FR-025). Load the `docs-governance` and `domain-modeling` skills. Add the register entry "Let only a person delete a workspace", quoting the owner's words of 2026-12-03, the orchestrator's decision on checkouts, and the follow-up answers "Refuse the switch" and "Let them age out" exactly. Add the dated Changed notes FR-022 lists, the one on "Build sync to the approved plan" recording decision 13's exception and quoting "Erase it there too". Run the agreement search and record each outcome, and what the next Cadre refresh must change in `.cadre/`, in the phase learning. Update `GLOSSARY.md`'s Workspace. Check `docs/adr/` on `main` for the next free number, write the ADR of FR-023 with its options considered, and list it in `docs/adr/README.md`. Amend ADR 0004 with the command, the `Person` kind, and the four codes phase 1 adds (FR-022, FR-023, FR-024, AC-012).
  - Task dependencies: none
  - Commit group: decisions
- [ ] T1.2 Test first, in `orcnotes-core`, covering:
  - `workspace::delete` in one `BEGIN IMMEDIATE` transaction removing every row FR-005 lists, the refusal log's rows included, with no backup;
  - the test of FR-006, which reads every table at the current schema from `sqlite_master` (phase 3's tables included) and fails on any row left that belongs to the workspace;
  - `WORKSPACE_ON_OTHER_MACHINE` for a workspace with `received_at` set, linked or not (FR-013);
  - `deleted-workspaces.json` written whole through a temporary file, readable only by the user, after the commit (FR-007);
  - `workspace::find` refusing with `WORKSPACE_DELETED` for a repository path or a name in the record, with a live workspace and `WORKSPACE_NOT_LINKED` taking precedence (FR-008).

  Add the four `ErrorCode`s between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`. Test that other workspaces, global and harness instructions, global friction policies, machines, and skill acknowledgements are untouched and no backup file appears. Time a delete of the reference workspace and record it in the learning (FR-005 to FR-008, FR-013, AC-003, AC-004, NFR-002, NFR-005).
  - Task dependencies: T1.1
  - Commit group: core-delete
- [ ] T1.3 Test first, in `crates/orcnotes`:
  - `orcnotes workspace delete <name>` with the new `Kind::Person` classified in `Command::kind()`, skipping the skill gate, the session protocol, and the context check, and running after `NOT_INSTALLED_CLI`;
  - `HUMAN_ONLY` with FR-002's exact message and details when standard input or standard output isn't a terminal or `--json` is given, before the workspace is read, and its row in the refusal log;
  - at a terminal, through a pseudo-terminal test crate whose licence is checked and recorded, FR-003's summary without a backup, the typed name, `DELETE_NOT_CONFIRMED` for anything else or the end of input, and FR-004's output;
  - `orcnotes init` unchanged without a terminal after a delete, and every command in the deleted workspace's checkout refusing with `WORKSPACE_DELETED`.

  Pin the command, its output, and the four codes in the contract tests. Per the `actionable-refusals` pattern, pin `HUMAN_ONLY`'s advice by exact text rather than running it, saying why in the test's comment, and run `WORKSPACE_DELETED`'s `orcnotes init` advice in a test (FR-001 to FR-004, FR-008, AC-001, AC-002, AC-004, NFR-003, NFR-004).
  - Task dependencies: T1.2
  - Commit group: cli-delete
- [ ] T1.4 Update `skills/orcnotes/SKILL.md`: agents never delete a workspace; on `HUMAN_ONLY` ask the user and try nothing else; on `WORKSPACE_DELETED` ask the user before `orcnotes init`. Add a row for each of the four codes, and check that the skill text test covers them. Add "Delete a workspace" to `docs/development/cli.md`: the command, the confirmation, that it can't be undone, and what happens on the other machines (FR-024, AC-012).
  - Task dependencies: T1.3
  - Commit group: cli-docs
- [ ] T1.5 Test first, read `docs/operations/release.md` first: the release gate's check in the preflight of `scripts/release/build-macos.sh` and `build-linux.sh`, which their dry runs reach. It refuses a tree whose CLI has `orcnotes workspace delete` while the core lacks the `workspace.delete` operation or the service lacks its erase, naming what's missing and building nothing. Test it with stand-in trees and stand-in programs on `PATH`, as the release scripts' tests are, so it reaches nothing. List it in `release.md`'s "What the scripts refuse" (FR-025, AC-012a).
  - Task dependencies: T1.3
  - Commit group: release-gate
- [ ] T1.6 User Manual Verification

- Phase completion commit: pending

## Phase 2: Deleting everywhere

- Phase dependencies: P1

### Outcome

Deleting a shared workspace turns its unsent operations into placeholders and records and sends `workspace.delete`. The service erases every operation of the workspace, keeping placeholders and the tombstone. Every other machine removes its copy, whether it was online, offline, or connected for the first time later. An offline or paused machine sends the delete when it next reaches the service. Connecting to another service with a delete still unsent follows the owner's answer to open question 1. After a delete, nothing on the service or any machine holds the workspace's name or work.

Manual verification:
- the two-machine tests with the service in process pass, and their end state, every table on the service and on each machine, is read in the learning;
- the release gate's check now passes on this tree;
- `task check` passes.

- [ ] T2.1 **Gate:** first check that `sync-service` phase 3 (its tasks T3.1 to T3.8: relayed operations, sending, the stream, and the read-only view) is merged on `main`, and merge `main` into `track/workspace-delete`. Until it is, stop and report; build nothing. Then, test first, in `orcnotes-core`, covering:
  - the `workspace.delete` and `operation.erased` kinds in `Operation`, with their body versions and `SYNC_UPDATE_REQUIRED` for a reader that doesn't know them (FR-009);
  - `delete` of a shared workspace (one with a `shared:` key or any outbox operation) turning each of its unsent operations into a placeholder with its `machine_seq` kept, recording one `workspace.delete`, and deleting its `shared:` keys, all in the delete's transaction (FR-010);
  - a workspace never shared recording nothing;
  - a removed machine refusing a shared workspace with `SYNC_MACHINE_REMOVED` and deleting an unshared one (FR-015).

  Amend ADRs 0015 and 0019 (FR-009, FR-010, FR-015, AC-008).
  - Task dependencies: none
  - Commit group: sync-operations
- [ ] T2.2 Test first, in `crates/orcnotes-sync-server`, against the service in process, covering:
  - storing a `workspace.delete` and, in the same transaction, turning every stored operation of that workspace into a placeholder that keeps `seq`, `received_at`, `op`, `machine`, and `machine_seq`;
  - keeping the tombstone, and storing and relaying any later operation for the workspace as a placeholder;
  - no `SEQ_GAP`, repeat, or cursor change for any machine afterwards;
  - the web UI no longer listing the workspace, and the erase event holding only its global ID and the count;
  - the service reading only `kind` and `workspace`.

  Time the erase of the reference workspace's operations. Amend ADR 0017, and say in `docs/operations/sync-service.md` what an erase leaves and what happens to the nightly backups, that the nightly backups age out, as the owner chose ("Let them age out"), and that the admin can delete them sooner by hand (FR-012, AC-005, NFR-005, NFR-006).
  - Task dependencies: T2.1
  - Commit group: service-erase
- [ ] T2.3 Test first, on a receiving machine, covering:
  - a `workspace.delete` from the workspace's own machine removing that workspace's every row from where phase 3 keeps the sender's work, in one transaction;
  - recording it in `deleted-workspaces.json`, so a checkout linked to it gets `WORKSPACE_DELETED`;
  - turning this machine's own unsent operations for it into placeholders;
  - ignoring and logging a delete sent by any other machine;
  - a placeholder being a no-op, and a delete for a workspace never received, or applied twice, changing nothing (FR-011, FR-013, FR-016, AC-007, AC-008).
  - Task dependencies: T2.1
  - Commit group: receive-delete
- [ ] T2.4 Test first, with two or three machines and the service in process:
  - AC-005's whole round trip;
  - a delete while the service doesn't answer and while paused, sent on the next reach or on connecting again to the same service (FR-014, AC-006);
  - a machine offline during the delete catching up, and a machine first connected after it never receiving the workspace's work (FR-016, AC-007);
  - connecting to another service with a `workspace.delete` unsent refused with `SYNC_DELETE_UNSENT`, as the owner chose ("Refuse the switch"), naming the workspaces and the old service, with `--abandon-deletes` connecting anyway and Settings › Sync showing the same; amend ADR 0004 and the skill (FR-014, AC-008a);
  - a check over every table on the service and each machine that nothing holds the workspace's name or work (NFR-006).

  (FR-010 to FR-016, AC-005 to AC-008, NFR-006.)
  - Task dependencies: T2.2, T2.3
  - Commit group: sync-round-trip
- [ ] T2.5 User Manual Verification

- Phase completion commit: pending

## Phase 3: The app's prototype

- Phase dependencies: none

### Outcome

A prototype of Settings › Workspaces and the confirmation dialog, built over the dev fixtures in the app's own components and tokens. Its screenshots come from headless Chromium, in light and dark, at 360 px and full width, and cover:
- the list, with a shared workspace and another machine's labelled, disabled row;
- the empty dialog and the matched dialog;
- a refusal in the dialog;
- the toasts.

The owner reviews it, and their comments are recorded for phase 4.

Manual verification:
- the owner reviews the prototype's screenshots and approves it, or asks for changes, which are recorded in the learning (AC-013).

- [ ] T3.1 Load `impeccable` and read `docs/design/desktop-app.md`'s Settings, Toasts, and Visual design. Build the prototype in `docs/design/prototypes/workspace-delete/` with a README. Use the app's tokens and spacing scale, keep the accent off the destructive button, and lay out every width from 360 px. Take its screenshots offscreen in headless Chromium and publish them for the owner's review, with a link in the learning (FR-018, FR-019, FR-021).
  - Task dependencies: none
  - Commit group: prototype
- [ ] T3.2 User Manual Verification

- Phase completion commit: pending

## Phase 4: Delete in the app

- Phase dependencies: P2, P3

### Outcome

Settings › Workspaces lists the workspaces, labelling another machine's. Its Delete… opens the approved dialog, which deletes through the core with the typed name, in a read-write store opened for that one write, and the sync worker sends the operation. Both commands join ADR 0007's pinned lists, and nothing else does. A view of a deleted workspace returns to the workspace list with a toast, whoever deleted it. The design doc and ADR 0007 describe it.

Manual verification:
- the app run with temporary data folders deletes a workspace from Settings and shows the toast;
- another machine's workspace can't be deleted;
- a workspace deleted with the CLI while its view is open returns the app to the workspace list;
- `task check` passes, the layout tests included.

- [ ] T4.1 Test first, in `apps/desktop/src-tauri`:
  - `workspace_delete_preview` through the read-only store;
  - `workspace_delete` through `orcnotes_core::workspace::delete`, operations included, in a read-write store opened and closed for that one write, refusing a wrong `confirm` with `DELETE_NOT_CONFIRMED`, another machine's workspace with `WORKSPACE_ON_OTHER_MACHINE`, a removed machine's shared workspace with `SYNC_MACHINE_REMOVED`, and a database older than the app's schema, and never migrating;
  - the sync worker sending the operation;
  - both commands in `AppManifest::commands`, `capabilities/default.json`, and `tests/boundary.rs`'s pinned lists, and the views' store still read-only.

  Amend ADR 0007, and add both commands to `docs/design/desktop-app.md`'s command contract (FR-017, FR-023, AC-009).
  - Task dependencies: none
  - Commit group: app-commands
- [ ] T4.2 Test first, in the front end:
  - the typed client functions and fixture answers for both commands;
  - Settings › Workspaces between Sync and Versions;
  - the dialog with the typed-name field, the button disabled until it matches, Cancel and Escape, the focus trap and its return, refusals in the CLI's words, and the toasts;
  - the view test exempting exactly this one Settings button from "no action on work", with every view still checked;
  - the layout tests covering the group and the dialog at every width, with axe-core reporting nothing.

  Follow the approved prototype and the owner's comments, and run `svelte-autofixer` on every changed component. Add the group and the dialog to `docs/design/desktop-app.md`'s Settings (FR-018, FR-019, AC-010, NFR-007).
  - Task dependencies: T4.1
  - Commit group: app-settings
- [ ] T4.3 Test first: when the workspace a view shows disappears, whether by the app's delete, by the CLI in another process, or by another machine's delete, the app goes to the workspace list within the watcher's interval with "The workspace <name> was deleted". A route or `orcnotes://` reference to a deleted workspace does the same, never showing an error screen (FR-020, AC-011).
  - Task dependencies: T4.1
  - Commit group: app-deleted-view
- [ ] T4.4 Merge `main` into `track/workspace-delete`, run `task check`, and run the release dry run, which must pass the release gate. Then open the one pull request from `track/workspace-delete` to `main`, with the whole track, for review under `docs/agents/review.md`. It merges only after this phase's manual verification (FR-025).
  - Task dependencies: T4.2, T4.3
  - Commit group: integrate
- [ ] T4.5 User Manual Verification

- Phase completion commit: pending

## Phase 5: Track-level User Manual Verification

### Outcome

The owner verifies the complete track against the approved specification and acceptance criteria. With two of their machines connected to the deployed service, they:
- delete a leftover workspace from a terminal on the machine that made it, and see an agent refused with `HUMAN_ONLY`;
- see the workspace leave the other machine's app and the service's web UI;
- delete another workspace from the app (AC-014).

- [ ] T5.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending. The orchestrator approves the track under the owner's standing rules. Every question is settled, and T1.1 records the answers in the register.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
