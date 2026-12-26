# Plan: Remove old work for good

- Track: `prune-old-work`
- Spec revision: 4
- Plan revision: 4
- Status: proposed

Each phase is one pull request into `main`, useful alone, from its own branch off the latest `main`. Approval mode: `track`.

| Phase | Pull request | Size | Lane | Gives |
| --- | --- | --- | --- | --- |
| 1 | The service can forget replaced changes | Medium | A, first | Nothing visible yet. Live on merge, unused until phase 4 |
| 2 | Delete many entries, and the 200-entry hold | Medium | B, first | Agents clear finished work, and the 14 days start |
| 3 | Stale sessions | Medium | B, after 2 | Idle sessions get raised, and deleted with the user's words |
| 4 | Send full copies and drop the rest | Large | A, after 1 | **The 15,000 changes become about 100** |
| 5 | Remove deleted work for good | Large | A, after 3 and 4 | Deleted work goes everywhere, and the files are cleared of it |
| 6 | Two local backups | Small | A, after 5 | Old backups go |
| 7 | Old log lines and settled checkpoints | Medium | A, after 5 and 6 | The log of an open session stays short, and a removal alone sends a full copy once a week at most |

**Two agents at a time.** Lane A works in the service, `sync/`, `copies.rs`, `sync_now.rs`, and the app. Lane B works in entries, sessions, staleness, checkpoints, `cli.rs`, `operations/map.rs`, and `skills/orcnotes/SKILL.md`. Phases 2 and 3 share those last three files, so one agent does them in turn. Phase 6 comes after phase 5, whose daily removal it runs beside, in `main.rs`, `sync_now.rs`, and the app's worker. Both lanes edit `docs/product-decisions.md`, each only under its own decision.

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

- [x] T1.1 The service: `POST /v1/replaced`, its refusals, the placeholders, the secure delete, the hello's field, and tests that older machines' requests get the same answers (FR-001 to FR-003, NFR-002, AC-002). <!-- commit: 9b199a12e431d55f67e4bdcb23e13211aaf56f3b -->
  - Task dependencies: none
  - Commit group: service-drop
- [x] T1.2 Reading: an instruction not held yet, arrival times kept across a replaced workspace, and leftover parts (FR-004). <!-- commit: ff7393f36825e8e98386c5eed83bab7a58359398 -->
  - Task dependencies: none
  - Commit group: copy-reading
- [x] T1.3 Prove the drop end to end with a copy recorded by the test: 15,000 changes, a new machine, and one that was halfway (AC-001, and AC-003 without a removal). Update ADRs 0016 and 0017 with dated notes, and file the issues under "Left out". <!-- commit: a6281645d69c9b7347dcd57ca8994781aca94733 -->
  - Task dependencies: T1.1, T1.2
  - Commit group: drop-proof
- [x] T1.4 User Manual Verification <!-- commit: d15bbfb00ab7325ca2673f9e7ae4bdae855431ad -->

- Phase completion commit: `d15bbfb00ab7325ca2673f9e7ae4bdae855431ad`

## Phase 2: Delete many entries, and the 200-entry hold

- Phase dependencies: none

### Outcome

An agent clears a session's finished work in one command, and is asked to when 200 have piled up.

- [x] T2.1 `entry delete` with many entries, and `entry list --finished-for`. A test replays the operations as 0.8.0 reads them (FR-008). <!-- commit: 1aac72ffabf3910008cb4ec76db3ff774c08e9bb -->
  - Task dependencies: none
  - Commit group: delete-many
- [x] T2.2 The hold, `entry keep-finished`, and the tests that run the refusal's advice (FR-009, AC-008, AC-009). <!-- commit: b179b28828e0aa0e0f36ffaa0e3e379e2e16b514 -->
  - Task dependencies: T2.1
  - Commit group: finished-hold
- [x] T2.3 User Manual Verification <!-- commit: fc3e5dbf7e36650f11edd082cb9e1b84318982e3 -->

- Phase completion commit: `fc3e5dbf7e36650f11edd082cb9e1b84318982e3`

## Phase 3: Stale sessions

- Phase dependencies: P2

### Outcome

A session idle for 14 days is raised, closed ones too, and goes only with the user's words.

- [x] T3.1 The default, closed sessions, and keeping a closed one, with every read that shows staleness (FR-010, FR-011, AC-009). <!-- commit: a96022f22d8e3215112b6a668d58e7bd9ee7b059 -->
  - Task dependencies: none
  - Commit group: stale-default
- [x] T3.2 `session delete --user-said`, and every refusal and skill line that advises the old form. A test replays it as 0.8.0 reads it (FR-012, NFR-005, AC-008). <!-- commit: 6d68960e658ed02b65cd592ef51137ba3784765d -->
  - Task dependencies: T3.1
  - Commit group: delete-user-said
- [x] T3.3 User Manual Verification <!-- commit: 5221d0e32fff10dcf9980c8bcd258cdf326978ee -->

- Phase completion commit: `5221d0e32fff10dcf9980c8bcd258cdf326978ee`

## Phase 4: Send full copies and drop the rest

- Phase dependencies: P1

### Outcome

Once every machine is updated, the owner's 15,000 changes become about 100 by themselves, and stay few.

- [x] T4.1 The core: when a copy is due, the gate and its constant, emptying the outbox, and deleting emptied rows after 30 days (FR-005 to FR-007). <!-- commit: 5043c46c968404ca11958b0a610ec966dfcd59a4 -->
  - Task dependencies: none
  - Commit group: copy-core
- [x] T4.2 `sync now` and the app's worker send and ask. `sync status` and Settings › Sync name what holds it back. Use the `svelte` MCP server, and run `svelte-autofixer` until it reports nothing (FR-005, FR-006). <!-- commit: 8e01dd1d0e90c43c157de69781d9076ccf433fa4 -->
  - Task dependencies: T4.1
  - Commit group: copy-send
- [x] T4.3 Prove it: a listed 0.8.0 machine, the restored service, a kill at each step, and the timing (AC-002, AC-004, AC-005, NFR-004). <!-- commit: 5c4bf4ad -->
  - Task dependencies: T4.2
  - Commit group: copy-proof
- [x] T4.4 User Manual Verification <!-- commit: 89a108e8 -->

- Phase completion commit: `89a108e832df572f03de2829f34db33320cc87ff`

## Phase 5: Remove deleted work for good

- Phase dependencies: P3, P4

### Outcome

Deleted entries and sessions leave every machine and the service after 14 days, and the files hold no trace of them.

- [x] T5.1 The core: stubs, removed sessions, and what stays, with every read and refusal that meets a stub (FR-013, FR-017, NFR-001, AC-008, AC-009). <!-- commit: d075cd1f8da8f96e7ade05c5d7a0186776d056e2 -->
  - Task dependencies: none
  - Commit group: remove-core
- [x] T5.2 When it runs, on a machine with a service and on one with none, with its round in one transaction and the temporary indexes, and the app's words for a removed entry. Use the `svelte` MCP server, and run `svelte-autofixer` until it reports nothing (FR-005, FR-015 to FR-017). <!-- commit: c532c2c027509e7d402fd93def2a7f6831e816b5 -->
  - Task dependencies: T5.1
  - Commit group: remove-everywhere
- [x] T5.3 Clear the unused space of the machine's own file and of other machines' copies, which are replaced with secure delete on (NFR-002). <!-- commit: 2c8be6266cdfa2d4a1680ffdf7a6ccdea67095f5 -->
  - Task dependencies: T5.2
  - Commit group: remove-space
- [x] T5.4 Prove it: offline for weeks, killed midway, restored on day 13, the raw search, a linked project, a reader on 0.10.0 without phase 5, and the timing at 50 and 150 MB (AC-003 to AC-007, AC-011, NFR-004). <!-- commit: 215dd2692cb0d383eca3fe7f1b503e5130d9b664 -->
  - Task dependencies: T5.3
  - Commit group: remove-proof
- [x] T5.5 User Manual Verification <!-- commit: 9decae50eed67b1bb36fdf9f75738a04a32ac892 -->

- Phase completion commit: `9decae50eed67b1bb36fdf9f75738a04a32ac892`

## Phase 6: Two local backups

- Phase dependencies: none

### Outcome

Old backups go by themselves, and with them the removed work they still hold. The pull request leaves issue 28 open. It built "two, and none over 30 days" while the question was open, and the owner chose that on 2026-12-26. Phase 7 records it in the docs.

**For 0.10.0's release notes:** Orc Notes now keeps two of the backups it made of a database, and none over 30 days old. After the update, older ones go within a day or so of use. To keep them, copy the files named `orcnotes.db.backup-…` and `ornotes.db.backup-…` out of the data folder before you update. The notes give the folder's path on macOS, Linux, and Windows.

- [x] T6.1 Keep the right two and none over 30 days old, in a daily look alone. Tests on the choice of the two, names, both sides of the 30 days, unfinished backups, the copies' folders, files that aren't ours, a damaged database, and a delete that fails. The docs that say a backup stays until someone deletes it change, with what the old data folder keeps, and `docs/development/cli.md` gets a short section on going back with a `v<N>` backup, whose steps are first tried by hand on made-up data with the released 0.8.0 in a temporary folder (FR-018, AC-010). <!-- commit: fdab2d8417f77f857c27909c304f4a8078cfa739 -->
  - Task dependencies: none
  - Commit group: backups
- [x] T6.2 User Manual Verification <!-- commit: fdab2d8417f77f857c27909c304f4a8078cfa739 -->

- Phase completion commit: `fdab2d8417f77f857c27909c304f4a8078cfa739`

## Phase 7: Old log lines and settled checkpoints

- Phase dependencies: P5

### Outcome

An open session drops log lines and settled checkpoints after 30 days, and never one its next retro hasn't read. A removal alone sends a full copy at most once a week. The docs record the owner's two answers of 2026-12-26. The pull request leaves issue 28 open: entries that stay still store every version whole, which is the issue's second cause of growth.

**What this phase adds to the orderings of AC-003 to AC-011**, each with a test in T7.1 or T7.3:

| Criterion | What log lines and checkpoints add |
| --- | --- |
| AC-003 | A machine halfway through the old changes returns after the lines went and the writer opened its next checkpoint. |
| AC-004 | The service comes back from a backup made before the lines went: none is sent again. |
| AC-005 | The process ends between the removal's commit and each later step. |
| AC-006 | An unfinished entry, and a session, deleted before the removal and restored after it. |
| AC-007 | A raw search for the text of a line, of a settled item's note, and of its details, in a linked project too. |
| AC-009 | Both sides of the 30 days and of the last retro, for a line and for a checkpoint, and of the week. |
| AC-011 | A copy with a gap in the checkpoints and one that is partly kept takes the next checkpoint and its settlement. |

- [x] T7.1 The core removes old log lines, checkpoint items, and checkpoints in phase 5's transaction, with everything FR-014 keeps and the log marks, and `REMOVAL_STARTS_A_ROUND_EVERY` becomes a week. Tests on both sides of the 30 days, the last retro, and the week, one for each thing that stays, and that drift, the next checkpoint, and a retro's report read as before (FR-005, FR-014, FR-015, AC-009). <!-- commit: e3d6b10a639b778f2b83b8a34a2de091ee0e2b7c -->
  - Task dependencies: none
  - Commit group: remove-log
- [x] T7.2 Every read that reaches back past the limit says so, in text, JSON, and the app's Log tab, on a copy and in a linked project too, and `link` still sees the work. The skill says to keep what must last in an entry or a doc. Use the `svelte` MCP server, and run `svelte-autofixer` until it reports nothing. Once the app's line is built, the agent makes a page of it for the owner with made-up data in a headless browser, and gives the files to the orchestrator, who publishes them; the pull request doesn't wait for it (FR-019, AC-012). <!-- commit: 21be3b8f1e833c674cb442247bf5d190c6fb83d8 -->
  - Task dependencies: T7.1
  - Commit group: removed-log-reads
- [x] T7.3 Prove it: the orderings above, the raw search, and the timing at 50 and 150 MB again. The docs: the two answers in `docs/product-decisions.md`, dated and in the owner's words, in place of its open question; the "Built" note, which says that a closed session keeps its log until it's deleted; and every doc and comment that still says "planned", "decided, not built yet", or that the owner hasn't decided (AC-003 to AC-007, AC-011, NFR-004). <!-- commit: 67f65e8f3696c8ca5c1eaa9daeaa30cc0a474e14 -->
  - Task dependencies: T7.2
  - Commit group: remove-log-proof
- [x] T7.4 User Manual Verification <!-- commit: a496d504429dba5fc39a0a7d580fa40866baf0d5 -->

- Phase completion commit: `a496d504429dba5fc39a0a7d580fa40866baf0d5`

## Phase 8: Track-level User Manual Verification

### Outcome

Agents verify the whole track headless on `main`: two machines and a service in temporary folders go from old work to a delete, the 14 days, and a third machine that joins, with every acceptance criterion's evidence recorded. What no agent could check is recorded as not checked.

- [x] T8.1 User Manual Verification <!-- commit: 08d17bdf4e8bb4477323719e24c2f52ab431f179 -->

- Phase completion commit: `08d17bdf4e8bb4477323719e24c2f52ab431f179`

## Approval

Pending.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
