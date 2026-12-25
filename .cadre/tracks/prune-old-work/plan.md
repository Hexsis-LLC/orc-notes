# Plan: Remove old work for good

- Track: `prune-old-work`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

Each phase is one pull request into `main`, useful alone, from its own branch off the latest `main`. Approval mode: `track`.

| Phase | Pull request | Size | Lane | Gives |
| --- | --- | --- | --- | --- |
| 1 | The service can forget replaced changes | Medium | A, first | Nothing visible yet. Live on merge, unused until phase 4 |
| 2 | Delete many entries, and the 200-entry hold | Medium | B, first | Agents clear finished work, and the 14 days start |
| 3 | Stale sessions | Medium | B, after 2 | Idle sessions get raised, and deleted with the user's words |
| 4 | Send full copies and drop the rest | Large | A, after 1 | **The 15,000 changes become about 100** |
| 5 | Remove for good | Large | after 3 and 4 | Deleted work goes everywhere |
| 6 | Two local backups | Small | any time | Old backups go |

**Two agents at a time.** Lane A works in the service, `sync/`, `copies.rs`, `sync_now.rs`, and the app. Lane B works in entries, sessions, staleness, checkpoints, `cli.rs`, `operations/map.rs`, and `skills/orcnotes/SKILL.md`. Phases 2 and 3 share those last three files, so one agent does them in turn. Phase 6 works in `store.rs`, beside either lane. Both lanes edit `docs/product-decisions.md`, each only under its own decision.

This follows the suggested order except that phase 1 starts beside phase 2, not after it. It shares no files with it, it's the first step to what the owner asked for, and its reading fix must be on every machine before phase 4 can act, so it should be in the next release.

Rules for every task:

- Write the failing test first, as Given/When/Then per `docs/development/writing-tests.md`.
- Run `orcnotes` and tests only with a temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, never against the owner's data or service.
- Change no schema, and add no operation kind or field (NFR-003).
- Run the affected tests, format, lint, clippy, and `scripts/check-names.sh` after `git add`. Merge on a separate agent's review and green CI at the head.
- Each phase updates the glossary, the docs, the skill, and its decision's "Decided, not built yet" line for what it builds.

`User Manual Verification` tasks are done by agents, headless, as the owner decided. None asks the owner to check anything.

## Phase 1: The service can forget replaced changes

- Phase dependencies: none

### Outcome

The deployed service answers the new request and says so in its hello, and no machine uses it. The next release reads copies that come after a drop.

- [ ] T1.1 The service: `POST /v1/replaced`, its refusals, the placeholders, the secure delete, the hello's field, and tests that older machines' requests get the same answers (FR-001 to FR-003, NFR-002, AC-002).
  - Task dependencies: none
  - Commit group: service-drop
- [ ] T1.2 Reading: an instruction not held yet, arrival times kept across a replaced workspace, and leftover parts (FR-004).
  - Task dependencies: none
  - Commit group: copy-reading
- [ ] T1.3 Prove the drop end to end with a copy recorded by the test: 15,000 changes, a new machine, and one that was halfway (AC-001, and AC-003 without a removal). Update ADRs 0016 and 0017 with dated notes, and file the issues under "Left out".
  - Task dependencies: T1.1, T1.2
  - Commit group: drop-proof
- [ ] T1.4 User Manual Verification

- Phase completion commit: pending

## Phase 2: Delete many entries, and the 200-entry hold

- Phase dependencies: none

### Outcome

An agent clears a session's finished work in one command, and is asked to when 200 have piled up.

- [ ] T2.1 `entry delete` with many entries, and `entry list --finished-for`. A test replays the operations as 0.8.0 reads them (FR-008).
  - Task dependencies: none
  - Commit group: delete-many
- [ ] T2.2 The hold, `entry keep-finished`, and the tests that run the refusal's advice (FR-009, AC-008, AC-009).
  - Task dependencies: T2.1
  - Commit group: finished-hold
- [ ] T2.3 User Manual Verification

- Phase completion commit: pending

## Phase 3: Stale sessions

- Phase dependencies: P2

### Outcome

A session idle for 14 days is raised, closed ones too, and goes only with the user's words.

- [ ] T3.1 The default, closed sessions, and keeping a closed one, with every read that shows staleness (FR-010, FR-011, AC-009).
  - Task dependencies: none
  - Commit group: stale-default
- [ ] T3.2 `session delete --user-said`, and every refusal and skill line that advises the old form. A test replays it as 0.8.0 reads it (FR-012, NFR-005, AC-008).
  - Task dependencies: T3.1
  - Commit group: delete-user-said
- [ ] T3.3 User Manual Verification

- Phase completion commit: pending

## Phase 4: Send full copies and drop the rest

- Phase dependencies: P1

### Outcome

Once every machine is updated, the owner's 15,000 changes become about 100 by themselves, and stay few.

- [ ] T4.1 The core: when a copy is due, the gate and its constant, emptying the outbox, and deleting emptied rows after 30 days (FR-005 to FR-007).
  - Task dependencies: none
  - Commit group: copy-core
- [ ] T4.2 `sync now` and the app's worker send and ask. `sync status` and Settings › Sync name what holds it back. Use the `svelte` MCP server, and run `svelte-autofixer` until it reports nothing (FR-005, FR-006).
  - Task dependencies: T4.1
  - Commit group: copy-send
- [ ] T4.3 Prove it: a listed 0.8.0 machine, the restored service, a kill at each step, and the timing (AC-002, AC-004, AC-005, NFR-004).
  - Task dependencies: T4.2
  - Commit group: copy-proof
- [ ] T4.4 User Manual Verification

- Phase completion commit: pending

## Phase 5: Remove for good

- Phase dependencies: P3, P4

### Outcome

Deleted work leaves every machine and the service after 14 days, and old log lines and settled checkpoints after 30.

- [ ] T5.1 The core: stubs, removed sessions, and what stays, with every read and refusal that meets a stub (FR-013, FR-017, NFR-001, NFR-002).
  - Task dependencies: none
  - Commit group: remove-core
- [ ] T5.2 Old log lines and settled checkpoints, up to the last retro (FR-014, AC-009).
  - Task dependencies: T5.1
  - Commit group: remove-log
- [ ] T5.3 When it runs, with its full copy in one transaction, linked projects, and the app's words for a removed entry (FR-015 to FR-017).
  - Task dependencies: T5.1, T5.2
  - Commit group: remove-everywhere
- [ ] T5.4 Prove it: offline for weeks, killed midway, restored on day 13, the raw search, a linked project, and the timing again (AC-003 to AC-007, NFR-004).
  - Task dependencies: T5.3
  - Commit group: remove-proof
- [ ] T5.5 User Manual Verification

- Phase completion commit: pending

## Phase 6: Two local backups

- Phase dependencies: none

### Outcome

Old backups go by themselves, and with them the removed work they still hold. The pull request finishes issue 28.

- [ ] T6.1 Keep the two newest and none over 30 days old, with tests on names, ages, copies' folders, and foreign files (FR-018, AC-010).
  - Task dependencies: none
  - Commit group: backups
- [ ] T6.2 User Manual Verification

- Phase completion commit: pending

## Phase 7: Track-level User Manual Verification

### Outcome

Agents verify the whole track headless on `main`: two machines and a service in temporary folders go from old work to a delete, the 14 days, and a third machine that joins, with every acceptance criterion's evidence recorded. What no agent could check is recorded as not checked.

- [ ] T7.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
