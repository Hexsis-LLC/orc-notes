# Incremental Learning: Retro findings of 2026-12-01

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":6,"planRevision":6,"patterns":[{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"},{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"}]}
<!-- cadre:memory:end -->

- Spec revision: 6
- Plan revision: 6

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/core-invariant-guards.md` | The checklist finish check (FR-014), the human-step rule (FR-026, FR-029), and mixed link loops (FR-047) are core rules several commands can break, workflow-level and bulk changes included. | Put each check in the core, inside the command's transaction, after the change and before its versions; call it on every path that changes the guarded fields (`entry::ensure_finish_checks` and `ensure_finish_checks_all` for finishing; every next-step setter; every link path); test that each refused path changed nothing, no version included. |
| `patterns/scope-guards-to-the-change.md` | Data from before 0.4.0 already breaks the human-step rule and may hold mixed loops; the workflow-level guards of FR-029 run over many entries; revisit times change which entries count as overdue. | Compare before and after and check only the entries a change moved or set (FR-030, FR-049); let the command that resolves a hold skip it for its target; the refusal log is the one row a refused command writes, so scope it to the refusal and exclude it from the "changes nothing" comparisons explicitly. |
| `patterns/actionable-refusals.md` | Every new code (`CHECKLIST_OPEN`, `CHECKLIST_ITEM_NOT_FOUND`, `CHECKLIST_ITEM_NOT_OPEN`, `HUMAN_STEP_NEEDS_HUMAN_STATUS`, `REOPEN_NOT_ALLOWED`, `CONTEXT_CHECK`, `INSTRUCTION_BLOCK_EDITED`, `HARNESS_SETTINGS_INVALID`, the extended `LINK_LOOP`, `ENTRY_DELETED` on reopen) and the one-line hold form need advice an agent follows literally. | Exact backticked commands with their `--session`; `details` listing every entry, item, or status involved; never block the command that clears the refusal (tick and waive on a checklist item's entry, `entry next` with a non-human owner, `session resume` under the context check, `skills install` after a hand-edited block is removed); a test that runs each refusal's advice in order and then the original command; the one-line form still names the read that lists the hold. |
<!-- cadre:pattern-seed:end -->

## Phase 1: Decisions, research, and architecture records

### Inputs read

The Pattern Seed; `docs/product-decisions.md` (including PR #77's decisions on snapshots, shares, and pauses); `GLOSSARY.md`; `docs/product/overview.md`; ADRs 0004, 0006, 0010, 0019; a research subagent's primary-source report on harness instruction files and hooks.

### Task observations

- T1.1 (`f0d35c6`): two new decisions before `## Open`, and a Changed note at the end of each of thirteen decisions, each quoting the owner's answers.
- T1.2 (`a7c7ea6`): `docs/research/` is new; the note marks unconfirmed points (whether `CLAUDE_CONFIG_DIR` moves `CLAUDE.md`).
- T1.3 (`0260716`): glossary terms Checklist, Revisit time, Retro, Refusal log, Context check, Instruction block; overview amended.
- T1.4 (`f4f0587`): ADRs 0021 and 0022, numbered for now; Amended notes on 0004, 0006, 0010, 0019.
- `7d03727`: `scripts/check-names.allow` gained two line rules for old names the approved spec quotes.

### Decisions and corrections

- `.cadre/product.md` and `.cadre/guidelines.md` aren't hand-edited (the workflow allows `.cadre/` changes only through Cadre's commands); their scope and security lists are drift for the next Cadre refresh.
- The desktop app's Settings `skill_install` calls the core install per harness; P10 and P11 decide whether the block and hooks come with it.
- The spec quotes names from before the rename (a friction key and a folder path); `check-names.sh` needs a line rule per quote whose regex covers every old name on that line.

### Reusable pattern candidates

None.

### Phase completion

- Commit: `7d03727`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `7d03727`.

## Phase 2: Schema version 7, codes, and the refusal log

### Inputs read

Phase 1 learning; `schema.rs` and its tests; `sync/snapshot.rs`; `error.rs`; `main.rs`, `context.rs`, `store.rs`; the change-nothing and replay tests.

### Task observations

- T2.1 (`8b63985`): migration 7 rebuilds `session_events`, `workspace_setting_events`, and `checkpoint_items` with every row, global ID, and trigger; schema 6's table lists are frozen so a migration from 5 still backfills only its own tables.
- T2.2 (`0b50f95`): eight codes between `INSTRUCTION_RENUMBERED` and `STALE_SESSIONS`; `skill_text.rs` needs a skill row for each at once, so the rows land with the codes.
- T2.3 (`a2ceb3e`): the refusal log opens the database without creating or migrating it; usage errors find their command from clap's tree over argv.
- `3cf16d9`: the desktop schema test pinned 6; its older-schema helper must register the write scope's functions before building schema 6, whose history triggers call them.

### Decisions and corrections

- Run `task check` in a separate detached worktree (scratchpad `checkwt`) at the commit under test, so building continues meanwhile; but don't run cargo builds in parallel with its front-end step: a Playwright settle-animation test flaked under that load and passed when rerun alone.
- `refusals_change_nothing.rs` excludes only the `refusals` table and its `sqlite_sequence` row.

### Reusable pattern candidates

- A machine-local log written on refusal must open the database without creating, migrating, or moving it, and swallow every failure.

### Phase completion

- Commit: `3cf16d9`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `3cf16d9`.

## Phase 3: Guards for a human's step and mixed link loops

### Inputs read

Phase 2 learning; `next_step.rs`, `entry.rs` (insert, edit, set_next_step, status, workflow, restore), `log.rs` follow-ups, `workflow.rs` (set, merge, remove, move_rows), `link.rs`.

### Task observations

- T3.1 and T3.2 (`e5ce2b0`): `human_step.rs` checks after the status and next step are written; new entries are checked before insertion. Tests that gave the human a step on `todo`/`doing` now give it to a subagent or the agent.
- T3.3 (`ed0da04`): one breadth-first walk over "waits on" edges (child before parent, blocker before blocked) replaces both loop checks; `details.path` gives the shortest chain plus the new link.

### Decisions and corrections

- Spec AC-013's second example closes no loop as written; the real mixed part-of loop is a parent put under the entry its own child is blocked by. The tests use that case.
- The contract fixture's child was blocked by its parent (the #66 deadlock); it is only part of its parent now, and six pinned shapes lost a blocker.

### Reusable pattern candidates

- When a new guard refuses what a test fixture did, change the fixture to a legal case and re-pin only the shapes it changes, checking the pin diff for anything else.

### Phase completion

- Commit: `ed0da04`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `ed0da04`.

## Phase 4: Checklists

### Inputs read

Phase 2 learning; `version.rs` snapshots; `entry.rs` load, summaries, and finish checks; the CLI's entry commands, `render.rs`, the operation map and `prepare`; the contract, operations, and replay tests.

### Task observations

- T4.1 and T4.2 (`7d5ab51`): items live in `entry_checklist_items` and in the version snapshot, so `checklist` is a changed field like any other; the finish check sits in both shared finish checks.
- T4.3 (`a7da47d`): the typed operations and map arms landed with the CLI commands, since the map matches every write command; `--from-file` is inlined in `prepare`.
- T4.4 (`a1dabcf`): records and replay cases; a workspace shared on connect carries its checklist.

### Decisions and corrections

- A regroup that would finish entries is refused earlier by `REGROUP_CHANGES_DONE`; move-entries is the workflow-level path that reaches `CHECKLIST_OPEN`.
- `changes --since` merges versions per entry, so it says `checklist changed`; history and resumes itemise added, ticked, and waived items from the version's own time.
- Regenerate pinned shapes from the failing test's `left` list, then check that the only differences are the intended fields.
- Don't trust a grep for failures over `cargo test` output: a compile error prints no `test result` line. Capture to a file and check for `^error` too.

### Reusable pattern candidates

None.

### Phase completion

- Commit: `a1dabcf`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `a1dabcf`.

## Phase 7: Holds, cadence, and acknowledgement

### Inputs read

Phase 2 learning; `instruction.rs` cadences, `make_pending`, `due_within`, acknowledgements; the four hold refusal builders; `output.rs` failure printing; `main.rs`.

### Task observations

- T7.2 (`5467b97`): `every:<N>` joins `due_within` with a zero duration; `Cadence::is_due` covers start and close only.
- T7.3 (`2142176`): #31 was already built; its tests are named.
- T7.1 (`e6ba469`): `Error.hold` (boxed, never serialized) carries the fingerprint and one-line form; the CLI decides a repeat from the refusal log before logging the new refusal.

### Decisions and corrections

- Fingerprints add the session's write count for instructions, friction, and overdue: no write is counted while a hold stands, so the count marks the hold.
- `Failure.session` became `Option<Box<str>>`: one more pointer in `Error` pushed `Failure` past clippy's large-error limit.

### Reusable pattern candidates

None.

### Phase completion

- Commit: `e6ba469`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `e6ba469`.

## Phase 5: Reopening finished entries

### Inputs read

Phase 2 learning; `baseline.rs`, `schema.rs` (`after(7)`), `entry.rs` status changes and finish checks, `version.rs` version notes, the operations map, and the replay test.

### Task observations

- T5.1 (`35cf332`): reopen transitions are a `BaselineTransition` flag; the migration adds them only where a `work`, `question`, or `check` workflow still matches the baseline from before, ignoring check-within rules, and records each as a workflow change with no acting session.
- T5.2 and T5.3 (`01bca81`): `entry::reopen` moves to the first reachable unfinished status through the transitions; its version carries the `reopened` changed field through `VersionNote::also_changed`.

### Decisions and corrections

- The version says "reopened; status now todo" rather than FR-025's "reopened: done → todo"; reported as a deviation.
- In the replay day of work, the reopened child left session s2 unfinished, so the day drops it again after the reopen.

### Reusable pattern candidates

- A changed-field name a snapshot can't see (`reopened`, `touched`) goes through `VersionNote::also_changed`, so history and retros can find the change.

### Phase completion

- Commit: `01bca81`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `01bca81`.

## Phase 6: Revisit times and the new checkpoint kinds

### Inputs read

Phases 3 to 5 learning; `staleness.rs`, `checkpoint.rs` (`compute`, `EntryFacts`, `RESOLVED_ENTRY_ITEMS`, `Ways`), `next_step.rs`, and `human_step.rs`.

### Task observations

- T6.1 (`9bf2db7`): `revisit::resolve` reads the write's own time, so a replayed `--revisit 3d` resolves to the time the writer stored; finishing an entry or giving it a new next step without `--revisit` clears it.
- T6.2 (`2c358b6`): the order is overdue, drifting, next_step_missing, human_step_misplaced, blocker_finished, revisit_due, entry_not_updated, next_step_stale; checklist_open is raised beside the entry's other item.
- T6.3 (`6f87d6c`): the desktop app's reads carry `checklist` and `revisit_at` unchanged; showing them waits for #40.

### Decisions and corrections

- A NULL `next_by` broke the misplaced-step SQL; comparisons use `IFNULL(e.next_by, '') = 'human'`.
- FR-038's item doesn't name the blocker or when it finished; reported as a deviation.

### Reusable pattern candidates

- Any rule that compares times inside a write reads `clock::now()` and never the system clock, so replay judges it the same.

### Phase completion

- Commit: `6f87d6c`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `6f87d6c`, and the manual run raised and settled each new kind.

## Phase 8: Retros

### Inputs read

Phases 2, 5, and 6 learning; `carry_out.rs` evidence marks, `sync/operation.rs`, the operations map, `commands/log.rs` and `commands/changes.rs`, `entry::parse_since` and `since_time`, and the schema of the tables the report reads.

### Task observations

- T8.1 (`236ec94`): the report reads versions oldest first per entry; reopened is any move from a done-group status to an unfinished one, corrected excludes reopens, and overdue and human-wait time come from the spans between versions, clipped to the window.
- T8.2 (`c83659d`): the `retro` grammar is one `RetroArgs` with an optional subcommand, as `log` is, so the report command landed with record and list; the skill gained its Retros section now because `skill_text` requires every top-level command.
- T8.3 (`31603a1`): the report's CLI tests.

### Decisions and corrections

- An extra write in the replay day of work brought a workspace `every:50` instruction due before the day removed it; the retro write runs after the removal.
- The test harness settles each new session's first checkpoint, which the report counts; a test of an empty report turns that off.

### Reusable pattern candidates

- A read over history computes spans from consecutive versions of an entry, clipped to the window with `max(start, since)` and `min(end, until)`.

### Phase completion

- Commit: `31603a1`
- Human verification: not required at phase barriers in Track mode; manual run in temporary folders read every section, recorded r1, and read again from it.

## Phase 9: The context check

### Inputs read

Phases 7 and 8 learning; `session_work::session_write`, `session.rs` events and `START_WRITE_COUNT`, `instruction.rs` `latest_start`, `workspace.rs` thresholds, the CLI's `workspace set`, `session resume` and `show`, the operation map and `expect.rs`.

### Task observations

- T9.1 (`fa279e9`): start, resume, and reopen events already record the session's write count, so the check reads its base from the latest such event; it runs first in `session_write`.
- T9.2 (`6d80106`): the thresholds are two more `Threshold` variants, so `workspace set`, `show`, `NO_CHANGE`, and setting events needed no new machinery; `workspace.set` is body version 2.

### Decisions and corrections

- Tests of other things that pass 40 writes or age a session use `Env::relax_context_check`; the replay day raises the thresholds inside its existing `workspace set`, since one more write brings its `every:50` instruction due early.
- A never-acknowledged `every:<N>` does restart at a resume under FR-044; AC-018's unchanged count is for an acknowledged instruction.

### Reusable pattern candidates

- A new hold goes first or last in `session_write`, with `with_hold` for its fingerprint and `message_lists_details` when its message is its only line.

### Phase completion

- Commit: `6d80106`
- Human verification: not required at phase barriers in Track mode; manual run with shifted stored times passed, and `task check` passed on `6d80106`.

## Phase 10: The instruction block

### Inputs read

Phase 9 learning; the core and CLI skill modules (install, refresh, gate, `NOT_INSTALLED_CLI`), `whole_file.rs`, the test support's isolated folders, and the research note on instruction files.

### Task observations

- T10.1 (`90ffb13`): `CODEX_HOME` joins the isolation rule; the test support, bench, release dry run, and docs set it.
- T10.2 (`1f5b20b`): the block module builds content from this machine's open sessions and start instructions, writes between hashed markers atomically keeping permissions, and refuses hand edits.
- T10.3 (`1ce297e`): `skills install`, `remove`, and `status`, the gate's restore and refresh, and the refresh after session and instruction commands; `d15dc0a` and `ae7ddbb` followed the manual run and the names check.

### Decisions and corrections

- How a block was added is recorded on its own first line, inside the hash, not in a table: `skills install` must create no database, an existing contract.
- `check-names.sh` flags old names in doc comments and in this file too; write examples with the current name.

### Reusable pattern candidates

- To undo an edit to a person's file byte for byte, record what you added inside your own marked region.

### Phase completion

- Commit: `ae7ddbb`
- Human verification: not required at phase barriers in Track mode; the manual run passed, and `task check` passed on `ae7ddbb`.

## Phase 11: Hooks and `session context`

### Inputs read

Phase 10 learning; the research note's hook formats, `session.rs` events, `instruction.rs` `latest_start`, `commands/session.rs`, and the test support.

### Task observations

- T11.1 (`c58df31`): bindings by conversation ID, recorded in start and resume, never on replay.
- T11.2 (`8780169`): `session context` is `Kind::Skills`, so nothing refuses a hook; a `context_reloaded` event counts as a start for the context check and for start instructions.
- T11.3 to T11.5 (`b1cec1f`, `70c70de`, `afe65f7`): hooks edited as text with fixed insert strings; the manual run found that an insert into an empty `hooks` matched the whole-member form, fixed by giving the member its own line breaks.

### Decisions and corrections

- `serde_json` here sorts keys, and `preserve_order` would change every CLI JSON output, so settings are never re-serialised.
- Every insert form must differ from every other, or removal can take out what the person wrote.

### Reusable pattern candidates

- Byte-preserving edits of a person's JSON: insert fixed strings at fixed places found by a small scanner, remove exactly those strings, and parse the result before writing.

### Phase completion

- Commit: `afe65f7`
- Human verification: not required at phase barriers in Track mode; the real compaction check (FR-097) is for the track-level verification.

## Phase 12: Skill, contract, and hardening

### Inputs read

Every earlier phase's learning; `skills/orcnotes/SKILL.md`, `skill_text.rs`, the contract tests, `refusals_change_nothing.rs`, `advice_next_steps.rs`, `offline.rs`, `scripts/bench-cli.sh`, and `docs/development/cli.md`.

### Task observations

- T12.1 (`ad7b0fc`): the skill teaches every addition; the context check became check 6 of the refusal order, so the later check numbers moved up one.
- T12.2 (`a53b765`): one file proves each new refusal changes no table and that its advice works; `entry reopen`'s JSON shape was the one pin missing.
- T12.3 (`9665b1b`, `472ae71`): the bench meets every target; the first full runs failed silently, since `average_ms` swallowed a held write's error and the seeded checklists raised `checklist_open` items the settle step skipped.
- T12.4 (`1f8d1bc`): upgrade notes for schema version 7.

### Decisions and corrections

- The skill's mixed-loop example is a child blocked by its own parent, the case `LINK_LOOP` refuses.

### Reusable pattern candidates

- A bench step that times a write must fail loudly when the write is refused, or a hold looks like a fast write.

### Phase completion

- Commit: `472ae71`
- Human verification: not required at phase barriers in Track mode; the bench met NFR-001 and `task check` ran on `472ae71`.

## Phase 13: Review round 1 remediation

### Inputs read

Revision 2's spec and plan, the review findings relayed on 2026-12-02, Phases 7 to 12 learning, `block.rs`, `blocks.rs`, `instruction.rs`, `checkpoint.rs`, and the skill.

### Task observations

- T13.2 (`9ca8e53`): plain `every:N` now records its addition's write count, so it counts from the addition, not the session's start; three tests had relied on the old base.
- T13.4 (`e43cfa2`): `blocker_finished` is keyed on an item existing since the blocker finished, as `revisit_due` is; parking settles stale and overdue items.
- T13.1 and T13.3 (`4f4953a`, `a37131f`): install order, linked files, the gate ruling, Codex's two files, line endings, odd files, and the folder lock; Cadre needs a distinct commit per group, so T13.3 closed with `a37131f`.
- T13.5 (`227bd7c`): skill and ADR 0022.

### Decisions and corrections

- Only the file and the harness folder are checked for links; system folders such as `/var` are links on macOS.
- The manual run found a write failure's refusal lacked its fix (`5857263`).
- The orchestrator stopped the hook-only findings: the owner is removing the hooks and redesigning the context check.

### Reusable pattern candidates

- A refusal that wraps another error must carry the inner fix, and never print empty details.

### Phase completion

- Commit: `5857263`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `5857263`.

## Phase 14: The owner's redesign

### Inputs read

Revision 3's spec and plan (FR-118 to FR-126), the owner's redesign relayed on 2026-12-02, Phase 13 learning, `context_check.rs`, `session.rs`, `session_work.rs`, `instruction.rs`, `operations/map.rs`, `sync/operation.rs`, the register, ADRs 0004, 0006, 0021, and 0022, and the skill.

### Task observations

- T14.1 (`b2780ff`): removing the hooks, block, binding, and `session context` deleted 11 files and 4,092 lines; restoring main's `commands/skills.rs` and reverting the `CODEX_HOME` isolation brought `skills install` back to `{path, version}`.
- T14.2 (`525ac6a`): active time is summed in `record_write` from the write's own clock, falling back to the latest start, resume, reopen, or check event for the first write after one, so replay reproduces it; lowering the default to 25 writes broke no other test.
- T14.3 (`63d70e4`): the 2026-12-01 Changed notes about the block, hooks, and `CODEX_HOME` each gained a 2026-12-02 note instead of being deleted, so the register keeps the owner's trail.

### Decisions and corrections

- Plain `session check` adds a line naming `--have-all`, so the refusal's advice chain reaches a command that clears it (NFR-004).
- A `--missing` ID that exists but doesn't apply (removed, another harness) is `INVALID_INPUT`; one no instruction here has is `INSTRUCTION_NOT_FOUND`.
- The cue ends in an ellipsis only when the text has more than five words.
- `task bench` found a checkpoint-opening write at 745 ms, already 753 ms at Phase 13's head: the `blocker_finished` and `revisit_due` lookups from `e43cfa2` scanned every checkpoint item. Schema 7 gains `checkpoint_items(entry_id, kind)` (`61b3dd7`), bringing it to 71 ms. `task check` doesn't run the bench, so run `task bench` whenever a checkpoint query changes.

### Reusable pattern candidates

- Bound idle time by capping each gap between activity events rather than measuring wall-clock time since a reset.

### Phase completion

- Commit: `61b3dd7`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `61b3dd7` (4,298 Rust and 719 Vitest tests), and `task bench` met every target.

## Phase 15: Review round 2 remediation

### Inputs read

Revision 4's spec and plan (FR-127 to FR-131), PR #87's second review round relayed on 2026-12-02, the owner's confirmation "Keep the stricter --have-all rule", Phase 14 learning, `checkpoint.rs`, `context_check.rs`, `carry_out.rs`, `session.rs`, `sync/operation.rs`, `operations/map.rs`, ADRs 0019, 0021, and 0022, and the skill.

### Task observations

- T15.1 (`529c2409`): a blocker's finish time comes from its versions' snapshots (the first done-group version after its last version outside one), so a late edit no longer re-raises `blocker_finished`; four of the five new tests fail on the old code.
- T15.2 (`e0701ef5`): `sessions` is copied whole into snapshots, so the plain check's print record went into a separate machine-local table, `session_check_prints`, excluded from replay like the refusal log.
- T15.3 (`a4b2dc46`): the print-before-`--have-all` rule is recorded as the owner's decision, quoting them, not as the orchestrator's ruling.

### Decisions and corrections

- `--have-all` needs a print at or after both the latest counted write and the latest start, resume, reopen, or check: one rule whether or not the check is due.
- The bench times the plain check and `--reload`, since `--have-all` now needs a print first; `task bench` passed with the opening write at 67.7 ms.

### Reusable pattern candidates

- When a time means "when X happened", derive it from the history that recorded X, never from a row's `updated_at`, which any later change moves.

### Phase completion

- Commit: `a4b2dc46`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `a4b2dc46` (4,320 Rust and 719 Vitest tests), and `task bench` met every target.

## Phase 16: Review round 3 remediation

### Inputs read

Revision 6's spec and plan (FR-132), PR #87's third review round relayed on 2026-12-02 with the owner's decision "Fix in one push, merge", `retro.rs`, `context_check.rs`, and the context-check and checkpoint-kind tests.

### Task observations

- T16.1 (`ccda575e`): the print-first refusal shares `CONTEXT_CHECK` with the real hold but records no hold fingerprint, so the retro now filters on `hold LIKE 'context:%'`; the new retro test fails on the old query.

### Decisions and corrections

- The print-first refusal names `--reload` as well, so it never loops when a print can't count, such as after the clock steps back.

### Reusable pattern candidates

- A refusal that reuses a hold's code but isn't a hold must stay out of anything that counts holds: filter on the hold fingerprint, not the code.

### Phase completion

- Commit: `ccda575e`
- Human verification: not required at phase barriers in Track mode; `task check` passed on `ccda575e` (4,412 Rust and 720 Vitest tests), and `task bench` met every target.

## Phase 17: Track-level User Manual Verification

### Task observations

- T17.1 (`03eab0e`): a separate agent ran every track-level check for the orchestrator on a read-only backup copy of its database in temporary folders: migration 5 to 7 with its backup, retros, checklists, reopen, revisit times, the context check with each answer form, and the human-step refusal; `task check` passed. PR #87 merged as `9c7ac79`. The minor mismatches it found are issue #90, outside this track.

### Phase completion

- Commit: `03eab0e`
- Human verification: passed, relayed by the orchestrator under the owner's standing approval on 2026-12-02.
