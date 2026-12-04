# Plan: Let agents rename a workspace

- Track: `workspace-rename`
- Spec revision: 3
- Plan revision: 3
- Status: proposed

The track declares no Cadre dependency. The plan gates on `sync-service` instead. Here "phase N" means a phase of this plan, and "`sync-service` phase N" a phase of that track.

- **Now:** phase 1 (the decisions, schema 8, the command, former names, the earlier-identity refusal, the operation, and migrating older snapshots) can start once this spec and plan are on `main`. Phase 3 (the app following a rename) follows phase 1.
- **Phase 2 gate:** phase 2 (the service's name, copies, and the copy tests across the bump) starts only once `sync-service` phase 3 (PR #101: relayed operations, sending, the stream, and the read-only copies) is merged on `main`. T2.1 checks that first.
- **The release gate (FR-016):** no release carries schema 8 until phase 2's copy tests (AC-010) pass on `main`. T1.6 adds the gate to `docs/operations/release.md`'s release checklist, and T2.2 removes it. Each phase merges into `main` through its own pull request.
- **Q1** (renaming in the app): the owner chose "Agents only (Recommended)" on 2026-12-04, so the app makes no rename.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`. Every try-out uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and on Linux the XDG folders too. Sync tests start the service in process with a temporary database and never reach a real deployment.
- Never open anything on the owner's desktop, and never take a screenshot or screen capture of it.
- Before building on `sync-service` phase 3 or workspace-delete code, read it as merged on `main`. A difference from what the spec assumes that changes behaviour goes to `revise`.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and each asserts only what its name says.
- Every Svelte change goes through the `svelte` MCP server's docs, and `svelte-autofixer` runs on each changed component until it reports nothing.
- Each phase ends with `task check` passing on its tree, and every push is chained on it (`task check && git push`). Bring `main` into a phase branch by merge, never rebase.

## Phase 1: Decisions, schema 8, the command, and former names

- Phase dependencies: none

### Outcome

The register, glossary, and a new ADR record that agents may rename a workspace with a reason, that the CLI refuses a former name with a pointer, and that former names stay reserved.

Schema 8 keeps every rename. `orcnotes workspace rename <new-name> --reason --session` renames the current workspace in one transaction, with FR-002's refusals, the earlier-identity refusal included. Every lookup by name answers a former name with `WORKSPACE_RENAMED`, with exact advice, and the refusal log names the renamed workspace. `workspace show`, `workspace list`, and `changes` show renames. The rename records a `workspace.rename` operation, which replays into a fresh database. Replay applies a schema 7 snapshot by migrating it on arrival. The skill, `docs/development/cli.md`, and the release gate describe it.

Manual verification (AC-013), by the orchestrator, with temporary folders:
- a rename;
- an old reference refused with the pointer, and its advice working;
- a taken name refused;
- the release gate in `release.md`;
- `task check` passes.

- [ ] T1.1 Load the `docs-governance` and `domain-modeling` skills. Then do the docs work:
  - **The register.** Add the entry "Let agents rename a workspace", quoting the owner's words of 2026-12-04 exactly ("Add rename workspace as a feature for agents"), recording the orchestrator's decisions (the spec's Settled sections, the earlier-identity refusal included) and the owner's answer to Q1, "Agents only (Recommended)". Add the two dated Changed notes FR-021 names, plus any the agreement search finds.
  - **The agreement search.** Run it and record each outcome in the phase learning, with what the next Cadre refresh must change in `.cadre/`.
  - **The glossary.** Update Workspace in `GLOSSARY.md`, and add Former name.
  - **The ADRs.** Check `docs/adr/` on `main` for the next free number. Write FR-022's ADR with its options considered, and list it in `docs/adr/README.md`. Amend ADRs 0003, 0004, and 0005 (FR-021, FR-022, FR-023, AC-012).
  - Task dependencies: none
  - Commit group: decisions
- [ ] T1.2 Test first, in `orcnotes-core`, after checking `main`'s schema number:
  - **Schema 8:** `workspace_renames` (FR-005) as a history table like `workspace_setting_events`, with `op`, `written_on`, `applied_at`, its `history_trigger`, no `gid`, and an index on `(from_name COLLATE NOCASE)`. The migration backs up first and changes no row. `read_only`'s readable range moves to 3 to 8, with the app's schema-range pin and a read test on a schema 7 database.
  - **`workspace::rename`,** in the session write's transaction, giving FR-002's refusals in order:
    - `WORKSPACE_ON_OTHER_MACHINE` for `received_at` set, linked or not;
    - `WORKSPACE_ON_OTHER_MACHINE` with `earlier_identity` for a workspace whose earliest outbox row came from an earlier identity of this machine on the current service. This reuses workspace-delete's `identity:<machine id>` keys if they are on `main`, and otherwise builds them: written on connecting, kept through a switch of service, recorded on first read of `sync.json` for a connection made before them. An identity with no record counts as the current service's. Test that an identity on another service doesn't count (FR-004);
    - `INVALID_NAME`;
    - `NO_CHANGE`;
    - `WORKSPACE_NAME_TAKEN` for another workspace's name or former name, ignoring case, with FR-002's details.

    Taking back the workspace's own former name succeeds.
  - **Lookups:** `find_by_name` and `find` give `WORKSPACE_RENAMED` with FR-008's message, details, and precedence. `RepositoryNamed` gives it in place of `WORKSPACE_MISMATCH` for the repository's own former name. If workspace-delete's record of deletions is on `main`, its `former_names` too (FR-017).
  - **A lookup for the refusal log:** a function that resolves a name or locator to its workspace, following a former name, so a refusal can name it (FR-009).
  - **Reserving former names:** `init --name`, `init --workspace`, and a taken default name refuse a former name with `WORKSPACE_NAME_TAKEN` (FR-007).
  - **Reading renames:** `workspace_renames` read for `workspace show`, `workspace list`'s `former_names`, and `changes` in a window, filtered by session.

  Add `WORKSPACE_RENAMED`, and `WORKSPACE_ON_OTHER_MACHINE` unless workspace-delete already put it on `main`, between `NOT_INSTALLED_CLI` and `STALE_SESSIONS` in `ErrorCode::ALL`. Test that every refused rename changes no work. Cover NFR-003's inputs after a second workspace tries to take the former name (FR-001 to FR-009, AC-002 to AC-005, NFR-002, NFR-003).
  - Task dependencies: T1.1
  - Commit group: core-rename
- [ ] T1.3 Test first, in `crates/orcnotes`:
  - `orcnotes workspace rename <new-name> --reason <text>`, classified `Kind::Write` and using `--session` in `Command::kind()` and `refuses_session()`, through the skill gate, the session protocol, and the context check, and refused by a pending instruction or an overdue entry like any session write;
  - FR-003's text and JSON on an unconnected machine, naming the session (T1.4 adds the sync line);
  - `workspace show`'s Renamed section and `renames`, `workspace list --json`'s `former_names`, and `changes`' "Workspace renames" section and `workspace_renames`, with `--session`;
  - `WORKSPACE_RENAMED` with FR-008's exact advice, per the `actionable-refusals` pattern, with a test that runs each advised command, for:
    - `--workspace` outside any repository;
    - inside a repository, without `--workspace`;
    - `reference show`;
    - `init --copy-from`;
    - `workspace link`;
  - `init --name old` in another repository and `init --workspace old` outside any repository, both refused with `WORKSPACE_NAME_TAKEN`;
  - the refusal log row of a `WORKSPACE_RENAMED` refusal naming the renamed workspace, and `orcnotes retro` showing it (`main.rs`, FR-009).

  Pin the command, its flags, its JSON, and the codes in the contract tests. Time a rename with `task bench`'s reference workspace and record it in the learning (FR-001 to FR-009, AC-001 to AC-003, AC-005, NFR-004, NFR-005).
  - Task dependencies: T1.2
  - Commit group: cli-rename
- [ ] T1.4 Test first: the `workspace.rename` operation (FR-011, FR-012).
  - Its kind in `Operation`, at body version 1, with `args` `{from, to, reason}`, `expect` recording `Expect::WorkspaceRename { workspace: Ref }`, and the envelope's `workspace` the global ID. It is recorded in the outbox in the rename's transaction on a connected machine, through T1.3's command, and nothing is recorded on an unconnected one.
  - The rename's sync line and `sync` JSON field on a connected machine (FR-003).
  - Replay through the same core function, by global ID, judging no hold, and checking no `expect`, which `sync-service` T5.1 and T5.2 own.
  - A recorded stream with two renames replaying into a fresh database with the same name and `workspace_renames` rows.
  - A workspace's snapshot carrying `workspace_renames`, and applying them.
  - `CopyFrom`'s `was` and other recorded `Ref.was` names left unchanged by a rename.

  Amend ADR 0015 (FR-003, FR-010 to FR-012, AC-006).
  - Task dependencies: T1.3
  - Commit group: rename-operation
- [ ] T1.5 Test first: migrating an older snapshot on arrival (FR-016).
  - Replay brings a `workspace.snapshot` from an older schema to this build's schema, one step per schema. The step from 7 to 8 accepts a snapshot without `workspace_renames`.
  - Check whether schema 7's changes allow a step from 6 to 7, build it if they do, and record which steps exist in the learning.
  - Invert `tests/replay.rs`'s `when_its_snapshot_is_from_another_schema_then_replaying_it_is_refused` for an older schema, and keep it refusing a newer schema or one with no step.
  - Typed operations written at schema 7 still replay.

  Amend ADR 0019: the kind, and migrating older snapshots on arrival (FR-016, FR-022, AC-007).
  - Task dependencies: T1.4
  - Commit group: snapshot-migration
- [ ] T1.6 Update `skills/orcnotes/SKILL.md` with FR-023's rules and a row for each new code, and check that the skill text test covers them. Add "Rename a workspace" to `docs/development/cli.md`: the command, its refusals, former names, what other machines see, and what a rename leaves as it was. Add FR-016's release gate to `docs/operations/release.md`'s release checklist: no release carries schema 8 until AC-010's copy tests pass on `main` (FR-016, FR-023, AC-012).
  - Task dependencies: T1.4, T1.5
  - Commit group: cli-docs
- [ ] T1.7 User Manual Verification

- Phase completion commit: pending

## Phase 2: Renaming across machines

- Phase dependencies: P1

### Outcome

A shared workspace's rename reaches the sync service, whose web UI shows the new name, and every other machine's read-only copy, which the app's Other machines page shows. The service takes a rename only from the workspace's first sender, and an erased workspace never gets a name again. Copies rebuild across the schema bump in both directions, and the release gate is gone. Offline and paused machines send the rename later, and a switch of service carries it in the snapshot.

Manual verification:
- the two-machine tests with the service in process pass, and their end state (the service's `workspaces` row, B's copy, and A's outbox) is recorded in the learning;
- `release.md` no longer holds the schema 8 gate;
- `task check` passes.

- [ ] T2.1 **Gate.** First check that `sync-service` phase 3 (its T3.1 to T3.9) is merged on `main`, and merge `main` into this phase's branch. Until it is, stop and report; build nothing. Then, test first, in `crates/orcnotes-sync-server`, against the service in process:
  - `ops::read` taking a `workspace.rename`'s `to` as the workspace's name, and the store setting `workspaces.name` in the transaction that stores the operation;
  - the web UI showing the new name;
  - the service taking the rename only from the workspace's first sender, reusing workspace-delete's lookup if it is on `main`, or building it for both;
  - a rename from another machine refused with `WORKSPACE_ON_OTHER_MACHINE` as an error of the API, storing nothing, and the sending machine keeping it queued and reporting it in `sync status`;
  - if workspace-delete's erase is on `main`, a rename for an erased workspace stored as an erased operation and setting no name;
  - the service reading no other part of the body.

  Amend ADR 0017, and add FR-023's line to `docs/operations/sync-service.md` (FR-013, FR-017, AC-008).
  - Task dependencies: none
  - Commit group: service-name
- [ ] T2.2 Test first, on a receiving machine, after reading `copies` and `other_machines` as merged:
  - `copies::apply` replaying a `workspace.rename` into the sender's read-only copy, and the `other_machines` read showing the new name;
  - a schema 8 machine rebuilding its copy of a machine whose schema 7 snapshot was queued at connect, the copy matching the writer;
  - a copy stopped by a schema 8 operation starting again on another version (`copies::restart_stopped`) and applying the whole stream.

  Remove the schema 8 gate from `docs/operations/release.md` once these pass (FR-012, FR-016, AC-008, AC-010).
  - Task dependencies: T2.1
  - Commit group: copies-rename
- [ ] T2.3 Test first, with two machines and the service in process:
  - AC-008's round trip;
  - a rename while the service doesn't answer, and while paused, sent on the next reach or on connecting again to the same service, with the service and B showing the name it had before until then (FR-015, AC-009);
  - a switch to another service whose fresh snapshot carries the new name and the rename rows;
  - a machine removed and added again refusing to rename a workspace it first shared under its earlier identity, so nothing stalls on the service (FR-004);
  - if workspace-delete's plan phase 2 is on `main`, a rename queued before a delete becoming an erased operation, and the record of deletions keeping former names (FR-017).

  Record the end state in the learning (FR-004, FR-013 to FR-017, AC-008, AC-009).
  - Task dependencies: T2.1, T2.2
  - Commit group: sync-round-trip
- [ ] T2.4 User Manual Verification

- Phase completion commit: pending

## Phase 3: The app follows a rename

- Phase dependencies: P1

### Outcome

The app shows the new name everywhere. Every app command that takes a workspace name answers a former name with `WORKSPACE_RENAMED`. One path in the front end opens the same place under the current name with the toast "The workspace <old> is now <new>.", whether a route, a back or forward stop, or an `orcnotes://` reference named the former name. The stored view moves to the new name. No command is added, and ADR 0007's pinned lists are unchanged.

Manual verification:
- with a temporary data folder and `task app:dev`, a rename by the CLI in another process takes an open view to the new name with the toast;
- an old reference opens the same place;
- `task check` passes, the layout tests included.

- [ ] T3.1 Test first, in `apps/desktop/src-tauri`:
  - every command that takes a workspace name, `workspace`, `workspace_instructions`, and `resolve_reference` among them, answering a former name with `WORKSPACE_RENAMED` and `details.now` through the core's lookup;
  - `workspaces` cards gaining `former_names`;
  - the pinned command and capability lists in `tests/boundary.rs` unchanged;
  - the views' store still read-only.

  Amend ADR 0007 (FR-018, AC-011).
  - Task dependencies: none
  - Commit group: app-commands
- [ ] T3.2 Test first, in the front end:
  - the typed client and fixtures for `former_names` and the refusal;
  - one handler in the typed client for `WORKSPACE_RENAMED` from any command, which opens the same place under the new name, replaces the history entry, and shows the toast, for a route, a back or forward stop, and an `orcnotes://` reference;
  - open views, the sidebar, the lineage, and Waiting on you showing the new name within the watcher's interval;
  - moving `orcnotes.view.<old>` to `orcnotes.view.<new>` once, unless the new key is set, and removing the old key, with every storage access caught.

  Run `svelte-autofixer` on every changed component. Add following a rename, its toast, and the stored view to `docs/design/desktop-app.md` (FR-018 to FR-020, AC-011, NFR-006).
  - Task dependencies: T3.1
  - Commit group: app-follow
- [ ] T3.3 User Manual Verification

- Phase completion commit: pending

## Phase 4: Track-level User Manual Verification

### Outcome

The owner verifies the complete track against the approved specification and acceptance criteria. On this Mac, with builds from `main`, the service on loopback, and two machines in temporary folders, set up as workspace-delete's AC-018 sets them up (AC-014):
- A renames a shared workspace from the CLI while A's app shows it;
- A's app follows with the toast;
- B's `orcnotes workspace list` and the service's web UI show the new name;
- an old reference is refused on A with the pointer.

Every temporary folder is removed afterwards.

- [ ] T4.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending. The orchestrator approves the track under the owner's standing rules. The owner answered Q1 on 2026-12-04: "Agents only (Recommended)".

- Plan revision 2, 2026-12-04: records spec revision 2, a wording fix for the names check. The graph is unchanged. See `revisions/revision-2.md`.
- Plan revision 3, 2026-12-04: review round 1 of PR #107. See `revisions/revision-3.md`.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
