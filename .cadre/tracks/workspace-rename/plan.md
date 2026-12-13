# Plan: Let agents rename a workspace

- Track: `workspace-rename`
- Spec revision: 5
- Plan revision: 6
- Status: proposed

The track declares no Cadre dependency. The plan gates on `sync-service` instead. Here "phase N" means a phase of this plan, and "`sync-service` phase N" a phase of that track.

- **Before phase 1:** once this spec and plan are on `main`, create the integration branch `track/workspace-rename` from `main`, make a checkout of it, and run `implement` there (FR-024).
- **Now:** phase 1 (the decisions, schema 8, the command, former names, the earlier-identity refusal, the operation, and migrating older snapshots) can start once this spec and plan are on `main`. Phase 3 (the app following a rename) follows phase 1.
- **Phase 2 gate:** phase 2 (the service's name, copies, and the copy tests across the bump) starts only once `sync-service` phase 3 (PR #101: relayed operations, sending, the stream, and the read-only copies) is merged on `main`. T2.1 checks that first.
- **The integration branch (FR-024):** phases 1 to 3 merge into `track/workspace-rename`, never `main`. Phase 4 opens the one pull request from it to `main` once phase 2's copy tests across the bump (AC-010) pass there and phase 3 is complete, and it merges after phase 4's manual verification. Releases from `main`, a hotfix included, stay possible meanwhile and carry no schema 8.
- **Phase 5:** the owner's track-level check, after the merge.
- **Q1** (renaming in the app): the owner chose "Agents only (Recommended)" on 2026-12-04, so the app makes no rename.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`. Every try-out uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and on Linux the XDG folders too. Sync tests start the service in process with a temporary database and never reach a real deployment.
- Never open anything on the owner's desktop, and never take a screenshot or screen capture of it.
- Before building on `sync-service` phase 3 or workspace-delete code, read it as merged on `main`. A difference from what the spec assumes that changes behaviour goes to `revise`.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and each asserts only what its name says.
- Every Svelte change goes through the `svelte` MCP server's docs, and `svelte-autofixer` runs on each changed component until it reports nothing.
- Each phase ends with `task check` passing on its tree, and every push is chained on it (`task check && git push`).
- Phases 1 to 3 run in a checkout of `track/workspace-rename`, and their pull requests target it, never `main`. Phase 4 runs there too, and its T4.1 opens the one pull request from that branch to `main`. `main` comes into that branch by merge, never rebase, at the start of each phase and before T4.1. Resolve a `.cadre/tracks.md` conflict with Cadre's `tracks_render`, never by hand. Stop on a conflict in this track's own `.cadre/` files for an approved Cadre repair (FR-024).

## Phase 1: Decisions, schema 8, the command, and former names

- Phase dependencies: none

### Outcome

The register, glossary, and a new ADR record that agents may rename a workspace with a reason, that the CLI refuses a former name with a pointer, and that former names stay reserved.

Schema 8 keeps every rename. `orcnotes workspace rename <new-name> --reason --session` renames the current workspace in one transaction, with FR-002's refusals, the earlier-identity refusal included. Every lookup by name answers a former name with `WORKSPACE_RENAMED`, with exact advice, and the refusal log names the renamed workspace. `workspace show`, `workspace list`, and `changes` show renames. The rename records a `workspace.rename` operation, which replays into a fresh database. Replay applies a schema 7 snapshot by migrating it on arrival. The skill and `docs/development/cli.md` describe it.

Manual verification (AC-013), by the orchestrator, with temporary folders:
- a rename;
- an old reference refused with the pointer, and its advice working;
- a taken name refused;
- `task check` passes.

- [x] T1.1 Load the `docs-governance` and `domain-modeling` skills. Then do the docs work: <!-- commit: 5f97489c -->
  - **The register.** Add the entry "Let agents rename a workspace", quoting the owner's words of 2026-12-04 exactly ("Add rename workspace as a feature for agents"), recording the orchestrator's decisions (the spec's Settled sections, the earlier-identity refusal included) and the owner's answer to Q1, "Agents only (Recommended)". Add the two dated Changed notes FR-021 names, plus any the agreement search finds.
  - **The agreement search.** Run it and record each outcome in the phase learning, with what the next Cadre refresh must change in `.cadre/`.
  - **The glossary.** Update Workspace in `GLOSSARY.md`, and add Former name.
  - **The ADRs.** Check `docs/adr/` on `main` for the next free number. Write FR-022's ADR with its options considered, and list it in `docs/adr/README.md`. Amend ADRs 0003, 0004, and 0005 (FR-021, FR-022, FR-023, AC-012).
  - Task dependencies: none
  - Commit group: decisions
- [x] T1.2 First, before anything changes the schema, capture a `workspace.snapshot` envelope with this schema 7 build, as connecting records one, and commit it as a test fixture under `crates/orcnotes/tests/fixtures/`, saying in a README beside it how it was made (FR-016, AC-007, AC-010). Then, test first, in `orcnotes-core`, after checking `main`'s schema number: <!-- commit: 4b18bf8a -->
  - **Schema 8:** `workspace_renames` (FR-005) as a history table like `workspace_setting_events`, with `op`, `written_on`, `applied_at`, its `history_trigger`, no `gid`, and an index on `(from_name COLLATE NOCASE)`. The migration backs up first and changes no row. `read_only`'s readable range moves to 3 to 8, with the app's schema-range pin and a read test on a schema 7 database.
  - **`workspace::rename`,** in the session write's transaction, giving FR-002's refusals in order:
    - `WORKSPACE_ON_OTHER_MACHINE` for `received_at` set, linked or not;
    - `WORKSPACE_ON_OTHER_MACHINE` with `earlier_identity` for a workspace whose earliest outbox row among the current service's identities wasn't written by the current identity. It goes through one shared identity check with the per-service rule. That check reuses workspace-delete's `identity:<machine id>` keys if they are on `main`, and otherwise builds them: written on connecting, kept through a switch of service. If workspace-delete's check is on `main` with its revision 7 rule (the earliest row overall), it is replaced with this one. The record of a connection made before the keys, in the CLI's first write transaction on that connection, connected or paused, and before it sends, is built here if it isn't on `main`. Reading `sync.json` alone records nothing. An identity with no record counts as the current service's. Test FR-004's example (S2 as I2, S1 as I3, re-added as I4), that an identity on another service alone doesn't count, and that the app reading `sync.json` records no identity (FR-004);
    - `INVALID_NAME`;
    - `NO_CHANGE`;
    - `WORKSPACE_NAME_TAKEN` for another workspace's name or former name, ignoring case, with FR-002's details.

    Taking back the workspace's own former name succeeds. The two ownership refusals are in a function of their own, which the rename's command handler calls before the rename unless it is replaying (T1.3). The rename itself checks only the name, on every path (FR-004, FR-012).
  - **`init`'s names:** live and former names compared ignoring case. A live name keeps `WORKSPACE_EXISTS` for `--name` and `--workspace`, and `WORKSPACE_NAME_TAKEN` for a default name. A former name gets `WORKSPACE_NAME_TAKEN` (FR-007).
  - **Lookups:** `find_by_name` and `find` give `WORKSPACE_RENAMED` with FR-008's message, details, and precedence. `RepositoryNamed` gives it in place of `WORKSPACE_MISMATCH` for the repository's own former name. If workspace-delete's record of deletions is on `main`, its `former_names` too (FR-017).
  - **Reserving former names:** `init --name`, `init --workspace`, and a taken default name refuse a former name with `WORKSPACE_NAME_TAKEN` (FR-007).
  - **Reading renames:** `workspace_renames` read for `workspace show`, `workspace list`'s `former_names`, and `changes` in a window, filtered by session.

  Add `WORKSPACE_RENAMED`, and `WORKSPACE_ON_OTHER_MACHINE` unless workspace-delete already put it on `main`, between `NOT_INSTALLED_CLI` and `STALE_SESSIONS` in `ErrorCode::ALL`. Test that every refused rename changes no work. Cover NFR-003's inputs after a second workspace tries to take the former name (FR-001 to FR-009, AC-002 to AC-005, NFR-002, NFR-003).
  - Task dependencies: T1.1
  - Commit group: core-rename
- [x] T1.3 Test first, in `crates/orcnotes`: <!-- commit: b6c5bd9c -->
  - `orcnotes workspace rename <new-name> --reason <text>`, classified `Kind::Write` and using `--session` in `Command::kind()` and `refuses_session()`, through the skill gate, the session protocol, and the context check, and refused by a pending instruction or an overdue entry like any session write;
  - `--reason` over 2,000 characters refused with `INVALID_INPUT`, naming the limit (FR-001);
  - FR-003's text and JSON on an unconnected machine, naming the session (T1.4 adds the sync line);
  - `workspace show`'s Renamed section and `renames`, `workspace list --json`'s `former_names`, and `changes`' "Workspace renames" section and `workspace_renames`, with `--session`;
  - `WORKSPACE_RENAMED` with FR-008's exact advice, per the `actionable-refusals` pattern, with a test that runs each advised command, for:
    - `--workspace` outside any repository;
    - inside a repository, without `--workspace`;
    - `reference show`;
    - `init --copy-from`;
    - `workspace link`, with the received workspace placed by replaying another machine's `workspace.create` and `workspace.rename` into the database;
  - `init --name old` in another repository and `init --workspace old` outside any repository, both refused with `WORKSPACE_NAME_TAKEN`;
  - `Context::is_replaying()`, and the rename's handler calling the ownership check before the core's rename only when it isn't replaying (FR-004);
  - the refusal log's row of a `WORKSPACE_RENAMED` refusal naming the workspace in `details.now`: for `--workspace` outside a repository, and for a reference given outside any repository and inside another repository's checkout. `orcnotes retro` shows it for that workspace (`main.rs`, FR-009).

  Pin the command, its flags, its JSON, and the codes in the contract tests. Amend ADR 0021 for the refusal log's workspace (FR-009, FR-022). Time a rename with `task bench`'s reference workspace and record it in the learning (FR-001 to FR-009, AC-001 to AC-003, AC-005, NFR-004, NFR-005).
  - Task dependencies: T1.2
  - Commit group: cli-rename
- [x] T1.4 Test first: the `workspace.rename` operation (FR-011, FR-012). <!-- commit: 2bc0206c -->
  - Its kind in `Operation`, at body version 1, with `args` `{from, to, reason}`, `expect` recording `Expect::WorkspaceRename { workspace: Ref }`, and the envelope's `workspace` the global ID. It is recorded in the outbox in the rename's transaction on a connected machine, through T1.3's command, and nothing is recorded on an unconnected one.
  - The rename's sync line and `sync` JSON field on a connected machine (FR-003).
  - Replay through `operations::replay`, which runs the rename's command handler in a replaying `Context`, by global ID, judging no hold, checking no `expect`, which `sync-service` T5.1 and T5.2 own, and making no ownership check. Test both ways: a rename replayed into a workspace with `received_at` set applies, and the same rename run from the CLI on that workspace is refused with `WORKSPACE_ON_OTHER_MACHINE` (AC-006).
  - A recorded stream with two renames replaying into a fresh database with the same name and `workspace_renames` rows.
  - A workspace's snapshot carrying `workspace_renames`, and applying them.
  - `CopyFrom`'s `was` and other recorded `Ref.was` names left unchanged by a rename.

  Amend ADR 0015 (FR-003, FR-010 to FR-012, AC-006).
  - Task dependencies: T1.3
  - Commit group: rename-operation
- [x] T1.5 Test first: migrating an older snapshot on arrival (FR-016). <!-- commit: fccf4758 -->
  - Replay brings a `workspace.snapshot` from an older schema to this build's schema, one step per schema. The step from 7 to 8 accepts a snapshot without `workspace_renames`, tested with T1.2's schema 7 fixture.
  - Check whether schema 7's changes allow a step from 6 to 7, build it if they do, and record which steps exist in the learning.
  - Invert `tests/replay.rs`'s `when_its_snapshot_is_from_another_schema_then_replaying_it_is_refused` for an older schema, and keep it refusing a newer schema or one with no step.
  - Typed operations written at schema 7 still replay.

  Amend ADR 0019: the kind, and migrating older snapshots on arrival (FR-016, FR-022, AC-007).
  - Task dependencies: T1.4
  - Commit group: snapshot-migration
- [x] T1.6 Update `skills/orcnotes/SKILL.md` with FR-023's rules and a row for each new code, and check that the skill text test covers them. Add "Rename a workspace" to `docs/development/cli.md`: the command, its refusals, former names, what other machines see, and what a rename leaves as it was. (FR-023, AC-012). <!-- commit: 1ee2beca -->
  - Task dependencies: T1.4, T1.5
  - Commit group: cli-docs
- [x] T1.7 User Manual Verification <!-- commit: 1ee2beca -->

- Phase completion commit: `1ee2beca`

## Phase 2: Renaming across machines

- Phase dependencies: P1

### Outcome

A shared workspace's rename reaches the sync service, whose web UI shows the new name, and every other machine's read-only copy, which the app's Other machines page shows. The service takes a rename only from the workspace's first sender, and an erased workspace never gets a name again. Copies rebuild across the schema bump in both directions, which the integration branch's pull request waits for. Offline and paused machines send the rename later, and a switch of service carries it in the snapshot.

Manual verification:
- the two-machine tests with the service in process pass, and their end state (the service's `workspaces` row, B's copy, and A's outbox) is recorded in the learning;
- AC-010's copy tests pass on the integration branch;
- `task check` passes.

- [x] T2.1 **Gate.** First check that `sync-service` phase 3 (its T3.1 to T3.9) is merged on `main`, and merge `main` into this phase's branch. Until it is, stop and report; build nothing. Then, test first, in `crates/orcnotes-sync-server`, against the service in process: <!-- commit: 04c7503b -->
  - `ops::read` taking a `workspace.rename`'s `to` as the workspace's name, and the store setting `workspaces.name` in the transaction that stores the operation;
  - the web UI showing the new name;
  - the service taking a workspace's name only from its first sender, from every source: `workspace.create`, `workspace.snapshot`, an `operation.part`'s `workspace_name`, and `workspace.rename`, reusing workspace-delete's lookup if it is on `main`, or building it for both. A create, snapshot, or part from another machine is stored and sets no name;
  - a rename from another machine refused with `WORKSPACE_ON_OTHER_MACHINE` as an error of the API, storing nothing, and the sending machine keeping it queued and reporting it in `sync status`;
  - if workspace-delete's erase is on `main`, a rename for an erased workspace stored as an erased operation and setting no name;
  - the service reading no other part of the body.

  Amend ADR 0017, and add FR-023's line to `docs/operations/sync-service.md` (FR-013, FR-017, AC-008).
  - Task dependencies: none
  - Commit group: service-name
- [x] T2.2 Test first, on a receiving machine, after reading `copies` and `other_machines` as merged: <!-- commit: a320de7e -->
  - `copies::apply` replaying a `workspace.rename` into the sender's read-only copy, and the `other_machines` read showing the new name;
  - a schema 8 machine rebuilding its copy of a machine whose schema 7 snapshot was queued at connect, using T1.2's fixture, the copy matching the writer;
  - a copy stopped by a schema 8 operation starting again on another version (`copies::restart_stopped`) and applying the whole stream. The test writes the stopped copy as a schema 7 build would: a copy database at schema 7, stopped at that operation, with an older version string in its stopped record.

  These are AC-010, which the integration branch's pull request waits for (FR-012, FR-016, FR-024, AC-008, AC-010).
  - Task dependencies: T2.1
  - Commit group: copies-rename
- [x] T2.3 Test first, with two machines and the service in process: <!-- commit: c268a385 -->
  - AC-008's round trip;
  - a rename while the service doesn't answer, and while paused, sent on the next reach or on connecting again to the same service, with the service and B showing the name it had before until then (FR-015, AC-009);
  - a switch to another service whose fresh snapshot carries the new name and the rename rows;
  - a machine removed and added again refusing to rename a workspace it first shared under its earlier identity, so nothing stalls on the service (FR-004);
  - if workspace-delete's plan phase 2 is on `main`, a rename queued before a delete becoming an erased operation, and the record of deletions keeping former names (FR-017).

  Record the end state in the learning (FR-004, FR-013 to FR-017, AC-008, AC-009).
  - Task dependencies: T2.1, T2.2
  - Commit group: sync-round-trip
- [x] T2.4 User Manual Verification <!-- commit: c268a385 -->

- Phase completion commit: `c268a385`

## Phase 3: The app follows a rename

- Phase dependencies: P1

### Outcome

The app shows the new name everywhere. Every app command that takes a workspace name answers a former name with `WORKSPACE_RENAMED`. One path in the front end opens the same place under the current name with the toast "The workspace <old> is now <new>.", whether a route, a back or forward stop, or an `orcnotes://` reference named the former name. The stored view moves to the new name. No command is added, and ADR 0007's pinned lists are unchanged.

Manual verification:
- with a temporary data folder and `task app:dev`, a rename by the CLI in another process takes an open view to the new name with the toast;
- an old reference opens the same place;
- `task check` passes, the layout tests included.

- [x] T3.1 Test first, in `apps/desktop/src-tauri`: <!-- commit: 9e27b4f0 -->
  - every command that takes a workspace name, `workspace`, `workspace_instructions`, and `resolve_reference` among them, answering a former name with `WORKSPACE_RENAMED` and `details.now` through the core's lookup;
  - `workspaces` cards gaining `former_names`;
  - the pinned command and capability lists in `tests/boundary.rs` unchanged;
  - the views' store still read-only.

  Amend ADRs 0007 and 0009 (FR-018, FR-022, AC-011).
  - Task dependencies: none
  - Commit group: app-commands
- [x] T3.2 Test first, in the front end: <!-- commit: 9b0187a2 -->
  - the typed client and fixtures for `former_names` and the refusal;
  - one handler in the typed client for `WORKSPACE_RENAMED` from any command, which opens the same place under the new name, replaces the history entry, and shows the toast, for a route, a back or forward stop, and an `orcnotes://` reference;
  - a workspace counted as deleted only on `WORKSPACE_DELETED` or `WORKSPACE_NOT_FOUND`: a rename, or a name gone from the list, shows no "was deleted" toast, and its stored view moves rather than being removed (FR-017);
  - open views, the sidebar, the lineage, and Waiting on you showing the new name within the watcher's interval;
  - moving `orcnotes.view.<old>` to `orcnotes.view.<new>` once, unless the new key is set, and removing the old key, with every storage access caught.

  Run `svelte-autofixer` on every changed component. Add following a rename, its toast, and the stored view to `docs/design/desktop-app.md` (FR-018 to FR-020, AC-011, NFR-006).
  - Task dependencies: T3.1
  - Commit group: app-follow
- [x] T3.3 User Manual Verification <!-- commit: 9b0187a2 -->

- Phase completion commit: `9b0187a2`

## Phase 4: The pull request to main

- Phase dependencies: P2, P3

### Outcome

The integration branch, with `main` merged in, passes `task check`, and its one pull request to `main` is open with the whole track and this track's Cadre state, journals, and receipts. It merges after this phase's manual verification and a final review round at the head that merges.

Manual verification, by the orchestrator, the last check before the merge:
- AC-010's copy tests and the two-machine tests pass on the integration branch;
- with temporary folders, a rename, the old reference's refusal, and the app following it;
- `task check` passes.

- [x] T4.1 Merge `main` into `track/workspace-rename` and run `task check`. Then open the one pull request from `track/workspace-rename` to `main`, for review under `docs/agents/review.md`. Its description says what the notes of the first release with schema 8 must say: upgrade the service before the machines, then update every connected machine. Earlier rounds may review it as it stands. The final round runs only after T4.2 and phase 4's completion commit are on the branch, so the reviewed head is the head that merges (FR-016, FR-024). <!-- commit: 439d0f8f -->
  - Task dependencies: none
  - Commit group: integrate
- [x] T4.2 User Manual Verification <!-- commit: f4207a9a -->

- Phase completion commit: `f4207a9a`

## Phase 5: Track-level User Manual Verification

### Outcome

After the merge, in a checkout of `main`, continuing this track's execution or starting a new one through `implement` (FR-024). The owner verifies the complete track against the approved specification and acceptance criteria. On this Mac, with builds from `main`, the service on loopback, and two machines in temporary folders, set up as workspace-delete's AC-018 sets them up (AC-014):
- A renames a shared workspace from the CLI while A's app shows it;
- A's app follows with the toast;
- B's `orcnotes workspace list` and the service's web UI show the new name;
- an old reference is refused on A with the pointer.

Every temporary folder is removed afterwards.

- [x] T5.1 User Manual Verification <!-- commit: 9bbb25d7 -->

- Phase completion commit: `9bbb25d7`

## Phase 6: Review remediation 1, machine-qualified rename advice

- Phase dependencies: P5

### Outcome

Review cycle 1's finding (`bugs/review-1.md`, issue #190) is fixed: `WORKSPACE_RENAMED`'s advice for a reference that names a machine keeps the machine and names the new name, for every reference form `show` accepts, with a test that fails before the fix.

Manual verification:
- the advice for `orcnotes://<machine>@<old>/entry/<id>` runs as given, on the renaming machine and on another machine reading its copy;
- the `orcnotes` crate's tests pass, and CI's `task check` passes on the pull request.

- [x] T6.1 Test first, in `crates/orcnotes`: `renamed_workspace_advice` in `main.rs` splits a reference's host as the reference parser does, keeps the machine before `@` as written, and names the new name for the former one, ignoring case. Unit tests cover every path with and without a machine, an encoded machine name, other capitals, and the references it must leave alone. `tests/workspace_rename.rs` runs the advice for `orcnotes://mac@repo/entry/e1` on the connected machine `mac` and on another machine reading `mac`'s copy (BUG-001, `machine-qualified-rename-advice`, FR-008). <!-- commit: 71382c06 -->
  - Task dependencies: none
  - Commit group: machine-qualified-advice
- [x] T6.2 User Manual Verification <!-- commit: 71382c067ed17275140a9a39a2068902a8009985 -->

- Phase completion commit: `71382c067ed17275140a9a39a2068902a8009985`

## Phase 7: Track-level User Manual Verification

### Outcome

The orchestrator verifies the complete track, after review remediation 1, against the approved specification and acceptance criteria: the reproduction in `bugs/review-1.md` now gives advice that runs, with temporary folders and the service in process, and CI's `task check` passes on the pull request to `main`.

- [x] T7.1 User Manual Verification <!-- commit: 71382c067ed17275140a9a39a2068902a8009985 -->

- Phase completion commit: `71382c067ed17275140a9a39a2068902a8009985`

## Approval

Pending. The orchestrator approves the track under the owner's standing rules. The owner answered Q1 on 2026-12-04: "Agents only (Recommended)".

- Plan revision 2, 2026-12-04: records spec revision 2, a wording fix for the names check. The graph is unchanged. See `revisions/revision-2.md`.
- Plan revision 3, 2026-12-04: review round 1 of PR #107. See `revisions/revision-3.md`.
- Plan revision 4, 2026-12-04: review round 2 of PR #107. See `revisions/revision-4.md`.
- Plan revision 5, 2026-12-04: review round 3 of PR #107. See `revisions/revision-5.md`.
- Plan revision 6, 2026-12-12: review cycle 1 appends Phase 6, remediating issue #190, and Phase 7, the track-level verification after it. See `bugs/review-1.md`.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
