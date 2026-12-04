# Plan: Let agents rename a workspace

- Track: `workspace-rename`
- Spec revision: 2
- Plan revision: 2
- Status: proposed

The track declares no Cadre dependency. The plan gates on `sync-service` instead. Here "phase N" means a phase of this plan, and "`sync-service` phase N" a phase of that track.

- **Now:** phase 1 (the decisions, schema 8, the command, former names, and the operation) can start once this spec and plan are on `main`. Phase 3 (the app following a rename) follows phase 1.
- **Phase 2 gate:** phase 2 (the service's name, copies, and checks across machines) starts only once `sync-service` phase 3 (PR #101: relayed operations, sending, the stream, and the read-only copies) is merged on `main`. T2.1 checks that first.
- **No release gate:** a release with phase 1 alone loses nothing (spec, Dependencies). Each phase merges into `main` through its own pull request.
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

Schema 8 keeps every rename. `orcnotes workspace rename <new-name> --reason --session` renames the current workspace in one transaction, with FR-002's refusals. Every lookup by name answers a former name with `WORKSPACE_RENAMED`. `workspace show`, `workspace list`, and `changes` show renames. The rename records a `workspace.rename` operation, which replays into a fresh database. The skill and `docs/development/cli.md` describe it.

Manual verification (AC-011), by the orchestrator, with temporary folders:
- a rename;
- an old reference refused with the pointer, and its advice working;
- a taken name refused;
- `task check` passes.

- [ ] T1.1 Load the `docs-governance` and `domain-modeling` skills. Then do the docs work:
  - **The register.** Add the entry "Let agents rename a workspace", quoting the owner's words of 2026-12-04 exactly ("Add rename workspace as a feature for agents"), recording the orchestrator's decisions (the spec's Settled section) and the owner's answer to Q1 as relayed. Add the two dated Changed notes FR-020 names, plus any the agreement search finds.
  - **The agreement search.** Run it and record each outcome in the phase learning, with what the next Cadre refresh must change in `.cadre/`.
  - **The glossary.** Update Workspace in `GLOSSARY.md`, and add Former name.
  - **The ADRs.** Check `docs/adr/` on `main` for the next free number. Write FR-021's ADR with its options considered, and list it in `docs/adr/README.md`. Amend ADRs 0003, 0004, and 0005 (FR-020, FR-021, FR-022, AC-010).
  - Task dependencies: none
  - Commit group: decisions
- [ ] T1.2 Test first, in `orcnotes-core`, after checking `main`'s schema number:
  - **Schema 8:** `workspace_renames` (FR-005) as a synced fact table with its `gid` and history triggers, a migration that backs up first and changes no row, and `read_only`'s readable range moved to 3 to 8, with the app's schema-range pin and a read test on a schema 7 database.
  - **`workspace::rename`,** in the session write's transaction, giving FR-002's refusals in order:
    - `WORKSPACE_ON_OTHER_MACHINE` for `received_at` set, linked or not;
    - `INVALID_NAME`;
    - `NO_CHANGE`;
    - `WORKSPACE_NAME_TAKEN` for another workspace's name or former name, ignoring case, with FR-002's details.

    Taking back the workspace's own former name succeeds.
  - **Lookups:** `find_by_name` and `find` give `WORKSPACE_RENAMED` with FR-008's message, details, and precedence. `RepositoryNamed` gives it in place of `WORKSPACE_MISMATCH` for the repository's own former name. If workspace-delete's record of deletions is on `main`, its `former_names` (FR-016).
  - **Reserving former names:** `init --name`, `init --workspace`, and a taken default name refuse a former name with `WORKSPACE_NAME_TAKEN` (FR-007).
  - **Reading renames:** `workspace_renames` read for `workspace show`, `workspace list`'s `former_names`, and `changes` in a window, filtered by session.

  Add `WORKSPACE_RENAMED`, and `WORKSPACE_ON_OTHER_MACHINE` unless workspace-delete already put it on `main`, between `NOT_INSTALLED_CLI` and `STALE_SESSIONS` in `ErrorCode::ALL`. Test that every refused rename changes no work. Cover NFR-003's inputs after a second workspace tries to take the former name (FR-001 to FR-009, AC-002 to AC-005, NFR-002, NFR-003).
  - Task dependencies: T1.1
  - Commit group: core-rename
- [ ] T1.3 Test first, in `crates/orcnotes`:
  - `orcnotes workspace rename <new-name> --reason <text>`, classified `Kind::Write` and using `--session` in `Command::kind()` and `refuses_session()`, through the skill gate, the session protocol, and the context check, and refused by a pending instruction or an overdue entry like any session write;
  - FR-003's text and JSON, naming the session, with the sync line on a connected machine;
  - `workspace show`'s Renamed section and `renames`, `workspace list --json`'s `former_names`, and `changes`' "Workspace renames" section and `workspace_renames`, with `--session`;
  - `WORKSPACE_RENAMED` for `--workspace` outside and inside a repository, `reference show`, `init --copy-from`, and `workspace link`, with a test that runs the advised command, per the `actionable-refusals` pattern;
  - `init --workspace` and `init --name` refusing a former name.

  Pin the command, its flags, its JSON, and the codes in the contract tests. Time a rename with `task bench`'s reference workspace and record it in the learning (FR-001 to FR-008, AC-001 to AC-003, AC-005, NFR-004, NFR-005).
  - Task dependencies: T1.2
  - Commit group: cli-rename
- [ ] T1.4 Test first: the `workspace.rename` operation (FR-010, FR-011).
  - Its kind in `Operation`, at body version 1, with `args` `{from, to, reason}`, `expect` the old name, and the envelope's `workspace` the global ID, recorded in the outbox in the rename's transaction on a connected machine, and nothing recorded on an unconnected one.
  - Replay through the same core function, by global ID, checking `expect`, the name's validity, and that it's free, and judging no hold. A rename of a workspace already gone is moot.
  - A recorded stream with two renames replaying into a fresh database with the same name and `workspace_renames` rows.
  - A workspace's snapshot carrying `workspace_renames`, and applying them.
  - `CopyFrom`'s `was` and other recorded `Ref.was` names left unchanged by a rename.

  Amend ADRs 0015 and 0019 (FR-009 to FR-011, AC-006).
  - Task dependencies: T1.2
  - Commit group: rename-operation
- [ ] T1.5 Update `skills/orcnotes/SKILL.md` with FR-022's rules and a row for each new code, and check that the skill text test covers them. Add "Rename a workspace" to `docs/development/cli.md`: the command, its refusals, former names, what other machines see, and what a rename leaves as it was (FR-022, AC-010).
  - Task dependencies: T1.3, T1.4
  - Commit group: cli-docs
- [ ] T1.6 User Manual Verification

- Phase completion commit: pending

## Phase 2: Renaming across machines

- Phase dependencies: P1

### Outcome

A shared workspace's rename reaches the sync service, whose web UI shows the new name, and every other machine's read-only copy, which the app's Other machines page shows. The service takes a rename only from the workspace's first sender. A rename is refused for a name a read-only copy here holds. Offline and paused machines send it later, and a switch of service carries it in the snapshot.

Manual verification:
- the two-machine tests with the service in process pass, and their end state (the service's `workspaces` row, B's copy, and A's outbox) is recorded in the learning;
- `task check` passes.

- [ ] T2.1 **Gate.** First check that `sync-service` phase 3 (its T3.1 to T3.9) is merged on `main`, and merge `main` into this phase's branch. Until it is, stop and report; build nothing. Then, test first, in `crates/orcnotes-sync-server`, against the service in process:
  - `ops::read` taking a `workspace.rename`'s `to` as the workspace's name, and the store setting `workspaces.name` in the transaction that stores the operation;
  - the web UI showing the new name;
  - the service taking the rename only from the workspace's first sender, reusing workspace-delete's lookup if it is on `main`, or building it for both;
  - a rename from another machine refused with `WORKSPACE_ON_OTHER_MACHINE` as an error of the API, storing nothing, and the sending machine keeping it queued and reporting it in `sync status`;
  - the service reading no other part of the body.

  Amend ADR 0017, and add FR-022's line to `docs/operations/sync-service.md` (FR-012, AC-007).
  - Task dependencies: none
  - Commit group: service-name
- [ ] T2.2 Test first, on a receiving machine:
  - `copies::apply` replaying a `workspace.rename` into the sender's read-only copy, and the `other_machines` read showing the new name;
  - a copy that can't read schema 8 or the kind stopping, saying why, and starting again on an updated build (FR-015);
  - `workspace rename` refused with `WORKSPACE_NAME_TAKEN`, naming the machine, for a name a read-only copy here holds, ignoring case (FR-013).

  Read `copies` and `other_machines` as merged before building (FR-011, FR-013, FR-015, AC-007).
  - Task dependencies: T2.1
  - Commit group: copies-rename
- [ ] T2.3 Test first, with two machines and the service in process:
  - AC-007's round trip;
  - a rename while the service doesn't answer, and while paused, sent on the next reach or on connecting again to the same service, with the service and B showing the old name until then (FR-014, AC-008);
  - a switch to another service whose fresh snapshot carries the new name and the rename rows;
  - if workspace-delete's plan phase 2 is on `main`: a rename queued before a delete becoming an erased operation, and the record of deletions keeping former names (FR-016).

  Record the end state in the learning (FR-012 to FR-016, AC-007, AC-008).
  - Task dependencies: T2.1, T2.2
  - Commit group: sync-round-trip
- [ ] T2.4 User Manual Verification

- Phase completion commit: pending

## Phase 3: The app follows a rename

- Phase dependencies: P1

### Outcome

The app shows the new name everywhere. A route, a back or forward stop, or an `orcnotes://` reference that names a former name opens the same place under the current name, with the toast "The workspace <old> is now <new>." The stored view moves to the new name. No command is added, and ADR 0007's pinned lists are unchanged.

Manual verification:
- with a temporary data folder and `task app:dev`, a rename by the CLI in another process takes an open view to the new name with the toast;
- an old reference opens the same place;
- `task check` passes, the layout tests included.

- [ ] T3.1 Test first, in `apps/desktop/src-tauri`:
  - `workspace(name)` answering a former name with `WORKSPACE_RENAMED` and `details.now`;
  - `workspaces` cards gaining `former_names`;
  - the pinned command and capability lists in `tests/boundary.rs` unchanged;
  - the views' store still read-only.

  Amend ADR 0007 (FR-017, AC-009).
  - Task dependencies: none
  - Commit group: app-commands
- [ ] T3.2 Test first, in the front end:
  - the typed client and fixtures for `former_names` and the refusal;
  - a route, a back or forward stop, and an `orcnotes://` reference naming a former name opening the same place under the new name, replacing the history entry, with the toast;
  - open views, the sidebar, the lineage, and Waiting on you showing the new name within the watcher's interval;
  - moving `orcnotes.view.<old>` to `orcnotes.view.<new>` once, unless the new key is set, and removing the old key, with every storage access caught.

  Run `svelte-autofixer` on every changed component. Add following a rename, its toast, and the stored view to `docs/design/desktop-app.md` (FR-017 to FR-019, AC-009, NFR-006).
  - Task dependencies: T3.1
  - Commit group: app-follow
- [ ] T3.3 User Manual Verification

- Phase completion commit: pending

## Phase 4: Track-level User Manual Verification

### Outcome

The owner verifies the complete track against the approved specification and acceptance criteria. On this Mac, with builds from `main`, the service on loopback, and two machines in temporary folders, set up as workspace-delete's AC-018 sets them up (AC-012):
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

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
