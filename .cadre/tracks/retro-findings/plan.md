# Plan: Retro findings of 2026-12-01

- Track: `retro-findings`
- Spec revision: 6
- Plan revision: 6
- Status: proposed

Implementation starts only after PR #77 has merged, on a branch from `main`. Every task follows `docs/development/writing-tests.md` and the `gwt-tester` skill, and `docs/development/cli.md` for contract pins. Each phase's manual verification ends with `task check` passing. No task sets the release version.

## Phase 1: Decisions, research, and architecture records

- Phase dependencies: none

### Outcome

The owner's words and choices are decisions in the register, each of the owner's answers is quoted ("Allow the refusal log", "Count from the ack", "Allow, baseline-only", "Marked block in the files" and "User-level only", "Yes, install the hook", and "Other harnesses get theirs as they gain hooks"), every decision this track changes has its note, the harness research is a dated note, the glossary and overview agree, and ADRs 0021 and 0022 and the Amended notes record the design before code depends on it. Manual verification: read the register, research note, glossary, overview, and ADRs against the spec; confirm each of the owner's answers is quoted on its decision; every relative link and anchor resolves; `task check` passes.

- [x] T1.1 Run `task setup`; record the two new decisions of FR-001 and the Changed notes of FR-002, dated 2026-12-01, quoting the owner's words and choices, following docs-governance (FR-001, FR-002, AC-001). <!-- commit: f0d35c6 -->
  - Task dependencies: none
  - Commit group: register
- [x] T1.2 Write the research note of FR-089 in `docs/research/`, from vendors' primary docs and source, and index it in `docs/README.md` (FR-089). <!-- commit: a7c7ea6 -->
  - Task dependencies: none
  - Commit group: research
- [x] T1.3 Run the agreement search of FR-003; amend `GLOSSARY.md` with the `domain-modeling` conventions, `docs/product/overview.md`, `docs/development/cli.md`, and `.cadre/product.md`'s and `.cadre/guidelines.md`'s scope and security lists; record each doc that mentions each topic and whether it agrees, was amended, or got a note (FR-003, AC-001). <!-- commit: 0260716 -->
  - Task dependencies: T1.1
  - Commit group: docs-agreement
- [x] T1.4 Write ADR 0021 (schema 7, refusal log, hold fingerprint, checkpoint kinds, reopen transitions and their migration) and ADR 0022 (context check, instruction block, hooks, harness-session binding, citing the research note), the Amended notes on ADRs 0004, 0006, 0010, and 0019, and list both in `docs/adr/README.md`, numbered for now and renumbered at merge (FR-004, AC-002). <!-- commit: f4f0587 -->
  - Task dependencies: T1.1, T1.2
  - Commit group: adrs
- [x] T1.5 User Manual Verification <!-- commit: 7d03727 -->

- Phase completion commit: `7d03727`

## Phase 2: Schema version 7, codes, and the refusal log

- Phase dependencies: P1

### Outcome

Schema 7 exists with its tables and columns, the new error codes are defined and pinned, and every CLI refusal writes a bounded, machine-local refusal log row that never changes the refusal. Manual verification: migrate a copy of a schema 6 database in temporary folders and read its tables; refuse a few commands and read the `refusals` rows; `task check` passes.

- [x] T2.1 Add migration 7 (FR-005): the tables and columns, the rebuilt `checkpoint_items` with every row, global ID, and trigger kept, global IDs and triggers for the synced tables, snapshot tables updated, and `refusals` and `harness_sessions` left out of every sync list and named as machine-local in `replay.rs`; update the tests that pin version 6; test that a fresh and a migrated database reach 7, back up first, and gain no row (FR-005, FR-006, AC-003). <!-- commit: 8b63985 -->
  - Task dependencies: none
  - Commit group: schema-7
- [x] T2.2 Add the error codes `CHECKLIST_OPEN`, `CHECKLIST_ITEM_NOT_FOUND`, `CHECKLIST_ITEM_NOT_OPEN`, `REOPEN_NOT_ALLOWED`, `HUMAN_STEP_NEEDS_HUMAN_STATUS`, `CONTEXT_CHECK`, `INSTRUCTION_BLOCK_EDITED`, and `HARNESS_SETTINGS_INVALID` inside the range `skill_text.rs` reads, with skill rows completed in P12, and pin them in the contract's code list (AC-017). <!-- commit: 0b50f95 -->
  - Task dependencies: T2.1
  - Commit group: codes
- [x] T2.3 Add the refusal log: a core function that inserts one row and trims to 10,000 in one batch and swallows every error, and the CLI hook in `main.rs` on every refusal after the data-move check (the skill gate, `--session` and `--for` misuse, the sync checks, and `commands::run`'s result), written with `ctx.store()?.write` and never `store_write`, so no sync operation is recorded, that records the code (`USAGE` for usage errors), the subcommand path, the resolved workspace, the given `--session`, and the time; test FR-058 to FR-062, that `NOT_INSTALLED_CLI` writes nothing, that the output and exit code are unchanged when the log can't be written, and the 10,001st row; make `refusals_change_nothing.rs` and its peers exclude the table (FR-058 to FR-062, NFR-003, NFR-005, AC-014). <!-- commit: a2ceb3e -->
  - Task dependencies: T2.1
  - Commit group: refusal-log
- [x] T2.4 User Manual Verification <!-- commit: 3cf16d9 -->

- Phase completion commit: `3cf16d9`

## Phase 3: Guards for a human's step and mixed link loops

- Phase dependencies: P2

### Outcome

A human's next step is refused outside a status that needs the human on every path, and a link that closes a mixed loop is refused, each with advice that works. Manual verification: in temporary folders, try `entry next --next-by human` on a `doing` entry and follow the advice; try `entry link` of a child to its parent; `task check` passes.

- [x] T3.1 Add the core check for `--next-by human` (FR-026, FR-027) at `next_step::check_for_target` and each path that sets a next step (`entry add`, `status`, `edit`, `next`, `workflow`, `restore`, `fog promote`, follow-ups on `log add` and `checkpoint settle`), with `details.statuses` and `details.reachable` and the follow-up advice of FR-028; test each path both ways and run each advice (FR-026 to FR-028, FR-030, NFR-004, AC-007). <!-- commit: e5ce2b0 -->
  - Task dependencies: none
  - Commit group: human-step
- [x] T3.2 Guard the workflow-level changes of FR-029 with a before/after check of the entries each moves or regroups, listing them under `details.entries`; test each change both ways (FR-029, FR-030, AC-007). <!-- commit: e5ce2b0 -->
  - Task dependencies: T3.1
  - Commit group: human-step
- [x] T3.3 Replace the separate loop walks in `link::apply` with one walk over "part of" and "blocked by" for both link kinds, refusing with `LINK_LOOP` and `details.path`, on every link path; test each path, an older loop not blocking other writes, and that a refused link changes nothing (FR-047 to FR-049, AC-013). <!-- commit: ed0da04 -->
  - Task dependencies: none
  - Commit group: link-loops
- [x] T3.4 User Manual Verification <!-- commit: ed0da04 -->

- Phase completion commit: `ed0da04`

## Phase 4: Checklists

- Phase dependencies: P2

### Outcome

Entries carry checklists that are added, ticked with evidence, and waived with a reason, shown in `entry show` and `entry list`, kept in history, synced as typed operations, and refuse finishing while any item is open. Manual verification: add 19 items from a file to an entry, try to finish it, tick and waive them, finish it, and read `entry show`, `entry history`, and `changes`; `task check` passes.

- [x] T4.1 Add the core checklist module: add (from arguments or file lines), tick, and waive, each one version naming `checklist` with the snapshot's `checklist`, item numbering, the refusals of FR-010 to FR-012, and moving, deleting, and restoring with the entry (FR-010 to FR-012, FR-016, FR-019). <!-- commit: 7d5ab51 -->
  - Task dependencies: none
  - Commit group: checklist-core
- [x] T4.2 Add `CHECKLIST_OPEN` to the shared finish checks, single and bulk, with `details.items` and `details.entries` and advice; test `entry status`, `entry restore`, and each workflow-level path, including `dropped` (FR-014, FR-015, AC-004). <!-- commit: 7d5ab51 -->
  - Task dependencies: T4.1
  - Commit group: checklist-core
- [x] T4.3 Add the CLI commands `entry checklist add|tick|waive`, the `entry show` and `entry list` text and JSON of FR-013, `describe_changes` for checklist changes (FR-018), the `Command` classifications (`kind`, `refuses_session`, `refuses_carry_out`), and the contract pins; test each command's output, refusals, and advice (FR-010 to FR-013, FR-018, AC-004). <!-- commit: a7da47d -->
  - Task dependencies: T4.2
  - Commit group: checklist-cli
- [x] T4.4 Add the typed operations `entry.checklist.add`, `entry.checklist.tick`, and `entry.checklist.waive`, mapped to and from the CLI commands, with `--for` evidence for checklist rows in `carry_out.rs`, `records!` cases in `operations.rs`, and the commands added to the recorded day of work in the replay test (FR-007, AC-016). <!-- commit: a1dabcf -->
  - Task dependencies: T4.3
  - Commit group: checklist-sync
- [x] T4.5 User Manual Verification <!-- commit: a1dabcf -->

- Phase completion commit: `a1dabcf`

## Phase 5: Reopen along the workflow's transitions

- Phase dependencies: P3, P4

### Outcome

The baseline workflows have reopen transitions, unchanged older baseline workflows gain them in the migration (the owner's "Allow, baseline-only"), and `entry reopen` moves a finished entry back along one with a reason, as a typed operation. Manual verification: in a new workspace reopen a done `check` entry and a dropped entry, try a deleted and an unfinished one, and try a workflow without the transition and follow the advice; migrate a copy of a schema 6 database with one changed and one unchanged `check` workflow; `task check` passes.

- [x] T5.1 Add FR-020's transitions to `baseline.rs`, and the migration step of FR-024 comparing each `work`, `question`, and `check` workflow with the previous baseline, recording each addition as a workflow change with no acting session; test new workspaces, an unchanged and a changed older workflow, and a workflow differing only in check-within rules (FR-020, FR-024, AC-006). <!-- commit: 35cf332 -->
  - Task dependencies: none
  - Commit group: reopen-transitions
- [x] T5.2 Add `entry::reopen` in the core: the first reachable unfinished status, the reason, next step, human note, and FR-026 checks, `REOPEN_NOT_ALLOWED` with its advice and the baseline-divergence sentence, the refusals of FR-023, clearing the revisit time, and one version shown as `reopened`; test each case and run the advice (FR-021 to FR-023, FR-025, AC-006). <!-- commit: 01bca81 -->
  - Task dependencies: T5.1
  - Commit group: reopen
- [x] T5.3 Add the CLI command `entry reopen`, its output, `Command` classifications, contract pins, advice tests, and the typed operation `entry.reopen` with its `records!` and replay cases (FR-007, FR-021, FR-025, AC-006, AC-016). <!-- commit: 01bca81 -->
  - Task dependencies: T5.2
  - Commit group: reopen
- [x] T5.4 User Manual Verification <!-- commit: 01bca81 -->

- Phase completion commit: `01bca81`

## Phase 6: Revisit times and the new checkpoint kinds

- Phase dependencies: P3, P4, P5

### Outcome

Entries can be parked until a revisit time, and checkpoints raise `checklist_open`, `human_step_misplaced`, `blocker_finished`, and `revisit_due` in the agreed order. Manual verification: with a shifted clock in temporary folders, park an entry, pass its time, finish a blocker, and settle each item a checkpoint raises; `task check` passes.

- [x] T6.1 Add `--revisit` to `entry next`, `entry touch`, and `entry status`: parsing, storing, clearing (FR-033), suppressing overdue and `next_step_stale` until the time and counting the rule from it after (FR-034), showing it (FR-035), and body version 2 of `entry.next`, `entry.touch`, and `entry.status` with version 1 readers kept (FR-007, FR-032 to FR-035, FR-037, AC-008). <!-- commit: 9bf2db7 -->
  - Task dependencies: none
  - Commit group: revisit
- [x] T6.2 Add the kinds `checklist_open`, `human_step_misplaced`, `blocker_finished`, and `revisit_due` to the checkpoint: raising in the order of FR-039, write resolution, outcomes, `settle` and `alternatives` advice, text and JSON, `changes` and `checkpoint::for_session`; test each kind raised, not raised, and settled each way (FR-017, FR-031, FR-036, FR-038 to FR-040, AC-005, AC-008, AC-009). <!-- commit: 2c358b6 -->
  - Task dependencies: T6.1
  - Commit group: checkpoint-kinds
- [x] T6.3 Check the desktop app against the new kinds and snapshot fields; change it only where its reads must parse them, and comment on #40 with the new read fields (FR-067). <!-- commit: 6f87d6c -->
  - Task dependencies: T6.2
  - Commit group: app-reads
- [x] T6.4 User Manual Verification <!-- commit: 6f87d6c -->

- Phase completion commit: `6f87d6c`

## Phase 7: Holds, cadence, and acknowledgement

- Phase dependencies: P2

### Outcome

A repeated refusal under the same hold prints one line, an instruction never comes due on the write that acknowledges it, and `instructions ack` with several IDs is covered. Manual verification: open a checkpoint and run five writes; acknowledge an `every:3` instruction with `--for` and count the writes to its next firing; `task check` passes.

- [x] T7.1 Compute each hold's fingerprint (FR-041) in the core, record it with the refusal, and print the one-line form for a repeat in text and JSON (FR-042, FR-043, FR-046); test first and repeated refusals for each of the four existing hold codes, a new hold printing in full, and the full form when the log can't be read (AC-010). <!-- commit: e6ba469 -->
  - Task dependencies: none
  - Commit group: hold-repeat
- [x] T7.2 Count `every:<N>` and `every:<N>/<duration>` from the latest acknowledgement in the session, so an acknowledging write never makes its instruction due (FR-044, #43), replacing the modulo in `Cadence::is_due`; test `instructions ack` and `--for` for both cadences and for `every:1`, and the first firing before any acknowledgement; update the tests that relied on `every:1` coming due on each write, such as `hold_advice.rs` (AC-011). <!-- commit: 5467b97 -->
  - Task dependencies: none
  - Commit group: cadence-from-ack
- [x] T7.3 Check `instructions ack` with several IDs against #31's acceptance; add any missing Given/When/Then tests (FR-045, AC-012). <!-- commit: 2142176 -->
  - Task dependencies: none
  - Commit group: ack-many
- [x] T7.4 User Manual Verification <!-- commit: e6ba469 -->

- Phase completion commit: `e6ba469`

## Phase 8: Retros

- Phase dependencies: P2, P5, P6

### Outcome

`orcnotes retro` reports a session's window from its refusal log, friction, versions, checkpoints, and instructions, and `retro record` and `retro list` record and read retros as typed operations. Manual verification: script a session in temporary folders with friction, refusals, a reopen, a status moved back, checkpoints, an added instruction, an overdue entry, and a human wait; read `orcnotes retro`, record one, and read again; `task check` passes.

- [x] T8.1 Add the core retro read: the window (FR-050, FR-056) and each section of FR-051 but context checks (added in P9), with overdue and human-wait time computed from versions; test each section with and without data (FR-050, FR-051, AC-015). <!-- commit: 236ec94 -->
  - Task dependencies: none
  - Commit group: retro-read
- [x] T8.2 Add `retro record` and `retro list` in the core and the CLI, with the checks of FR-053, `--for` and its evidence for retro rows in `carry_out.rs`, the `Retros` section of `changes`, and the typed operation `retro.record` with its `records!` and replay cases (FR-007, FR-053 to FR-057, AC-015, AC-016). <!-- commit: c83659d -->
  - Task dependencies: T8.1
  - Commit group: retro-record
- [x] T8.3 Add the CLI command `retro`: text and JSON of FR-052, `Command` classifications for `retro`, `retro record`, and `retro list`, and contract pins (FR-050 to FR-052, AC-014, AC-015). <!-- commit: 31603a1 -->
  - Task dependencies: T8.2
  - Commit group: retro-cli
- [x] T8.4 User Manual Verification <!-- commit: 31603a1 -->

- Phase completion commit: `31603a1`

## Phase 9: The context check

- Phase dependencies: P7, P8

### Outcome

A session that hasn't been resumed for 40 writes or 60 minutes has its writes held with a one-line `CONTEXT_CHECK` until `session resume`, without disturbing instruction cadences, with user-set thresholds and a retro section. Manual verification: with a shifted clock, run writes past each threshold, check what still goes through, resume, acknowledge, and write; `task check` passes.

- [x] T9.1 Add the context check to the core: due computation from the latest start, resume, reopen, or re-arm (FR-070), its place in `session_work::session_write`'s order (FR-073), the commands it doesn't hold, its fingerprint for the one-line form (FR-041), and the `session resume` and `show` line (FR-076); test each threshold, the order against every other hold, and that an `every:<N>` count is unchanged by a resume (FR-070, FR-072 to FR-074, FR-076, AC-018). <!-- commit: fa279e9 -->
  - Task dependencies: none
  - Commit group: context-check
- [x] T9.2 Add the thresholds to `workspace set` and `workspace show` with `--user-said` and `--clear-…` forms, `NO_CHANGE` as for the other thresholds, `workspace.set` body version 2, and the retro's Context checks section; contract pins (FR-007, FR-051, FR-071, AC-018). <!-- commit: 6d80106 -->
  - Task dependencies: T9.1
  - Commit group: context-check-settings
- [x] T9.3 User Manual Verification <!-- commit: 6d80106 -->

- Phase completion commit: `6d80106`

## Phase 10: The instruction block

- Phase dependencies: P9

### Outcome

`skills install` keeps a marked, hash-checked block in Claude Code's and Codex's user-level instruction files, refreshed when sessions or instructions change, removed by `skills remove`, never in a repository, and only under isolated folders for builds that aren't installed. Manual verification: in temporary folders with existing `CLAUDE.md` and `AGENTS.md`, install, start a session, add an instruction, hand-edit the block, follow the advice, and remove, comparing the files byte for byte; `git status` in the repository shows nothing; `task check` passes.

- [x] T10.1 Extend `NOT_INSTALLED_CLI`'s isolation to `CODEX_HOME`, in the CLI, the test support, the isolation tests, and `docs/development/cli.md` (FR-086, NFR-008). <!-- commit: 90ffb13 -->
  - Task dependencies: none
  - Commit group: codex-isolation
- [x] T10.2 Add the core block module: the content of FR-082 within 6,000 characters, the markers and hash of FR-081, edit detection (FR-084), atomic writes keeping permissions (NFR-007), and removal (FR-085); test each content case, the limit, hand edits, a missing end marker, two blocks, and byte-for-byte removal (FR-081, FR-082, FR-084, FR-085, FR-087, AC-019). <!-- commit: 1f5b20b -->
  - Task dependencies: T10.1
  - Commit group: block-core
- [x] T10.3 Wire the block into `skills install`, `skills remove`, `skills status`, the skill gate's restore (FR-088), and the refresh after each command FR-083 names, with `SKILL_REFRESH_FAILED` and `INSTRUCTION_BLOCK_EDITED` refusals and their advice tests; test that no file in the repository changes (FR-080, FR-083 to FR-085, FR-088, AC-019). <!-- commit: 1ce297e -->
  - Task dependencies: T10.2
  - Commit group: block-cli
- [x] T10.4 User Manual Verification <!-- commit: ae7ddbb -->

- Phase completion commit: `ae7ddbb`

## Phase 11: Claude Code and Codex hooks, and `session context`

- Phase dependencies: P10

### Outcome

`skills install` merges `SessionStart` and `PreCompact` hooks into Claude Code's user settings and a `SessionStart` hook into Codex's, and `session context` re-injects a bound session after compaction under 10,000 characters, re-arming it as resume does. Manual verification: in temporary folders, install into a `settings.json` with other hooks, install into a `hooks.json` for Codex, pipe hook input for each source and harness into `session context`, and remove; `task check` passes.

- [x] T11.1 Add the harness-session binding: `ORCNOTES_HARNESS_SESSION` recorded by `session start` and `resume` in `harness_sessions` (FR-093); test binding, replacement, and that no write's session comes from it. <!-- commit: c58df31 -->
  - Task dependencies: none
  - Commit group: binding
- [x] T11.2 Add `orcnotes session context --harness <harness> [--pre-compact]`: reading the hook input, the bound and unbound outputs within 10,000 characters, the re-arm and `context_reloaded` event (FR-092), the `CLAUDE_ENV_FILE` export (FR-093), the pre-compact text (FR-094), exit 0 for hook callers, JSON, and contract pins; test each source, bound and unbound, the cap, and that `--pre-compact` records nothing (FR-091 to FR-094, FR-098, FR-099, AC-021). <!-- commit: 8780169 -->
  - Task dependencies: T11.1
  - Commit group: session-context
- [x] T11.3 Merge, refresh, report, and remove the hooks in `<claude-config>/settings.json` from `skills install`, the skill gate, `skills status`, and `skills remove`, with `HARNESS_SETTINGS_INVALID` and atomic writes; test merging beside other hooks and keys, invalid JSON, refresh, and removal restoring the original content (FR-090, FR-096, NFR-007, AC-020). <!-- commit: b1cec1f -->
  - Task dependencies: T11.2
  - Commit group: hooks
- [x] T11.4 Merge, refresh, report, and remove the Codex `SessionStart` hook in `<codex-home>/hooks.json`, with the one-time trust notice, and read Codex's hook input in `session context`; test merging, removal, and each source (FR-100, AC-024). <!-- commit: 70c70de -->
  - Task dependencies: T11.3
  - Commit group: codex-hook
- [x] T11.5 Write the steps for checking the re-injection in a real compacted Claude Code session (FR-097), and in Codex once the user has trusted its hook, in the phase handoff, for the track-level verification. <!-- commit: b1cec1f -->
  - Task dependencies: T11.3
  - Commit group: hooks
- [x] T11.6 User Manual Verification <!-- commit: afe65f7 -->

- Phase completion commit: `afe65f7`

## Phase 12: Skill, contract, and hardening

- Phase dependencies: P3, P4, P5, P6, P7, P8, P9, P10, P11

### Outcome

The skill teaches everything this track added, the contract is pinned, every new refusal's advice is proved to work, the speed targets hold, and the upgrade notes are written. Manual verification: read the skill end to end against the spec; run `task bench` and read the averages; `task check` passes.

- [x] T12.1 Update `skills/orcnotes/SKILL.md`: checklists, reopen, the human-step rule, revisit times, the new checkpoint kinds and their order, the one-line hold form, the cadence change, mixed loops, the context check in the refusal order, the instruction block and hooks, the Retros and After compaction sections of FR-064 and FR-065, and an error-code row per new code; make `skill_text.rs` pass (FR-063 to FR-065, AC-017). <!-- commit: ad7b0fc -->
  - Task dependencies: none
  - Commit group: skill
- [x] T12.2 Audit the contract pins for every new command, flag, code, and field, and add, for each new refusal, a test that runs its advice and a test that it changes no work (NFR-003, NFR-004, AC-017). <!-- commit: a53b765 -->
  - Task dependencies: T12.1
  - Commit group: hardening
- [x] T12.3 Extend `task bench` with a checkpoint over checklists, revisit times, and blockers, a write that refreshes the block, `orcnotes retro`, and `session context`; run it and record the averages in the phase handoff; extend the offline test to the new commands (NFR-001, NFR-002, AC-023). <!-- commit: 472ae71 -->
  - Task dependencies: T12.2
  - Commit group: bench
- [x] T12.4 Write the upgrade notes of FR-066 in `docs/development/cli.md` and the breaking-change list for the pull request, saying the next release should be 0.4.0 (FR-066). <!-- commit: 1f8d1bc -->
  - Task dependencies: T12.3
  - Commit group: upgrade-notes
- [x] T12.5 User Manual Verification <!-- commit: 472ae71 -->

- Phase completion commit: `472ae71`

## Phase 13: Review round 1 remediation

- Phase dependencies: P12

### Outcome

The findings of PR #87's first review round that outlive the owner's decision to remove the harness hooks are fixed under FR-101 to FR-117: `skills install` never leaves the skill missing or a block half-written, a symbolic-linked instruction file is skipped and reported, `every:<N>` instructions come due under the context check, the gate refuses only where Orc Notes' block is installed, blocks survive line-ending changes and Codex's file switch, `blocker_finished` and parked entries are raised and settled as agents need, and the skill, ADR 0022, and the recorded deviations agree. Removing the hooks and redesigning the context check wait for a later revision. Manual verification: in temporary folders, install with a symlinked `CLAUDE.md`, an unwritable Codex folder, and a CRLF `CLAUDE.md`, remove, and compare byte for byte; run a session under `--context-check-every 4` with an unacknowledged `every:5`; `task check` passes.

- [x] T13.1 Fix `skills install`'s order: install the skill copy first, install each harness's block whole or not at all, and skip a symbolic-linked instruction file, reporting it in `skills install`, `skills status`, and `session resume`; test a failing harness leaves the skill and the other harness installed, and a symlinked file is left untouched (FR-101, FR-117, AC-025, AC-032). <!-- commit: 4f4953a -->
  - Task dependencies: none
  - Commit group: review-install
- [x] T13.2 Count `every:<N>` and `every:<N>/<duration>` before their first acknowledgement from the session's start or reopen, or the instruction's addition or cadence edit, never from a resume or context reload; test an unacknowledged `every:5` under `--context-check-every 4` (FR-044, AC-027). <!-- commit: 9ca8e53 -->
  - Task dependencies: none
  - Commit group: review-cadence
- [x] T13.3 Make the gate refuse where Orc Notes' block is installed, or should be, and its file can't be read, with `SKILL_REFRESH_FAILED` naming the file and the fix, and skip a harness where nothing of Orc Notes is installed, which `skills status` reports; check both Codex files in `remove`, `status`, and the refresh; hash with `\r\n` normalised and write the file's own line ending; refuse a read-only or hard-linked file with its fix; lock around each read-modify-rename; count left-out sessions and instructions apart with a `<name>` placeholder (FR-083, FR-103, FR-105, FR-106, FR-112, FR-114, FR-115, AC-028). <!-- commit: a37131f -->
  - Task dependencies: T13.1
  - Commit group: review-block
- [x] T13.4 Raise `blocker_finished` until an item about it exists in a checkpoint opened at or after the blocker finished, naming the blocker and when; resolve `next_step_stale` and `overdue` by a write that leaves the entry parked and offer `entry touch --revisit` in both kinds' advice; leave checklist-only versions out of staleness; add the human-step refusal tests of AC-007 for restore, reopen, a human follow-up, and the workflow removals (FR-038, FR-107, FR-108, FR-110, FR-111, AC-007, AC-030). <!-- commit: e43cfa2 -->
  - Task dependencies: none
  - Commit group: review-checkpoint
- [x] T13.5 Update the skill (reopen's `NO_CHANGE`, the baseline's reopen transitions, FR-033's revisit-clearing commands and the unparking touch, the gate ruling, symbolic links, `touch --revisit` in the kinds table), ADR 0022 (the gate ruling, line endings, symbolic links), and the PR's AC-013 wording (FR-103, FR-117, AC-031). <!-- commit: 227bd7c -->
  - Task dependencies: T13.4
  - Commit group: review-docs
- [x] T13.6 User Manual Verification <!-- commit: 5857263 -->

- Phase completion commit: `5857263`

## Phase 14: The owner's redesign

- Phase dependencies: P13

### Outcome

Under FR-118 to FR-126, the harness hooks, `session context`, the harness-conversation binding, the user-level instruction block, and the `CODEX_HOME` isolation they needed are gone, so `skills install` writes only the skill copy, as on `main`; and the context check is a forced acknowledgement: a session's write is refused with `CONTEXT_CHECK` after 25 session writes or 60 minutes of active writing since its last start, resume, reopen, or check, and `orcnotes session check --session <name>` shows the session's state and a five-word cue per standing instruction, cleared with `--have-all`, `--missing <ids>`, or `--reload`, without making any instruction pending. The register, ADRs, research note, glossary, skill, and upgrade notes say so. Manual verification: in temporary folders, run writes past each threshold, including an idle gap that doesn't count, answer each form of `session check`, and confirm `skills install` writes only the skill; `task check` passes.

- [x] T14.1 Remove the hooks, `session context`, the binding, the instruction block, and the `CODEX_HOME` isolation, with their schema (`harness_sessions`), codes (`INSTRUCTION_BLOCK_EDITED`, `HARNESS_SETTINGS_INVALID`), dependency (`sha2`), tests, bench steps, and contract pins (FR-118, FR-119, AC-033). <!-- commit: b2780ff -->
  - Task dependencies: none
  - Commit group: redesign-removal
- [x] T14.2 Rebuild the context check as a forced acknowledgement: the active-time count of FR-121, the 25-write and 60-minute defaults, the one-line refusal naming `session check`, `orcnotes session check` with `--have-all`, `--missing`, and `--reload`, its `context_checked` event, typed operation, JSON, and contract pins, and the retro's Context checks section; test each rule of AC-034 to AC-037 (FR-120 to FR-125, AC-034, AC-035, AC-036, AC-037). <!-- commit: 525ac6a -->
  - Task dependencies: T14.1
  - Commit group: redesign-check
- [x] T14.3 Record the redesign in the register (Changed notes quoting the owner on 2026-12-02), rewrite ADR 0022 around the context check, amend ADR 0021, the research note, the glossary, the overview, the skill (start steps and the After compaction section), and the upgrade notes (FR-126, AC-038). <!-- commit: 63d70e4 -->
  - Task dependencies: T14.2
  - Commit group: redesign-docs
- [x] T14.4 User Manual Verification <!-- commit: 61b3dd7 -->

- Phase completion commit: `61b3dd7`

## Phase 15: Review round 2 remediation

- Phase dependencies: P14

### Outcome

The findings of PR #87's second review round are fixed under FR-127 to FR-131: `blocker_finished` is keyed on when a blocker actually finished, a settled item keeps its blocker, an overdue entry with no next step can be parked, `session check` carries its honesty test in its own text and requires a plain print before `--have-all`, `--for` refusals come after `CONTEXT_CHECK`, a removed instruction in `--missing` is not found, short thresholds print in seconds, the first write after a reset measures from the latest event by ID, and `session.check`'s answer is a typed enum; stale comments, help, and ADR 0019 agree. Manual verification: in temporary folders, edit a finished blocker after its item, settle it `still-current`, park an overdue entry with no next step, and answer a due check with `--have-all` before and after the plain print; `task check` and `task bench` pass.

- [x] T15.1 Key `blocker_finished` on the blocker's finish time in the raise, the once-per-blocker, and the next-step tests and its details; keep stored details on an outcome-only settle without reporting them as what settled it; offer `entry next --revisit` for an overdue entry with no next step; test the edit-after-finish case, the `still-current` settle, and the new advice, and run `task bench` (FR-127, FR-128, FR-129, AC-039, AC-040). <!-- commit: 529c2409 -->
  - Task dependencies: none
  - Commit group: review2-checkpoint
- [x] T15.2 Reword plain `session check`'s answer lines and refuse `--have-all` without a plain print since the check came due; run the context check before `--for`'s refusals; refuse a removed `--missing` instruction as not found; print thresholds under a minute in seconds; take the reset event by ID; make `session.check`'s answer a serde enum and refuse an empty `missing`; fix the stale comments of `schema.rs` and `instruction.rs`, `workspace set --help`, and `ErrorCode::ContextCheck`'s doc; test each, and an unacknowledged `every:5` across a resume (FR-130, FR-131, AC-041, AC-042). <!-- commit: e0701ef5 -->
  - Task dependencies: none
  - Commit group: review2-context
- [x] T15.3 Update the skill, ADR 0022, ADR 0019's amendment (`session.check`, no bindings), and the upgrade notes for FR-127 to FR-131. <!-- commit: a4b2dc46 -->
  - Task dependencies: T15.1, T15.2
  - Commit group: review2-docs
- [x] T15.4 User Manual Verification <!-- commit: a4b2dc46 -->

- Phase completion commit: `a4b2dc46`

## Phase 16: Review round 3 remediation

- Phase dependencies: P15

### Outcome

The findings of PR #87's third review round are fixed under FR-132, in one push the owner approved ("Fix in one push, merge"): the retro counts only real context-check holds, the print-first refusal also names `--reload`, and a blocker that finishes again raises `blocker_finished` again. Manual verification: `task check` and `task bench` pass.

- [x] T16.1 Count only refusals under a context-check hold in the retro's Context checks, end the print-first refusal with `--reload` in its line and details, and test a refused `--have-all` isn't counted as held and a blocker finished again raises `blocker_finished` again (FR-132, AC-043, AC-044). <!-- commit: ccda575e -->
  - Task dependencies: none
  - Commit group: review3-fixes
- [x] T16.2 User Manual Verification <!-- commit: ccda575e -->

- Phase completion commit: `ccda575e`

## Phase 17: Track-level User Manual Verification

### Outcome

The orchestrator, for the owner, verifies the complete track against the approved specification and acceptance criteria: on a copy of its own database in temporary folders, it runs a retro, puts a plan's check list on an entry, reopens a finished check, parks an entry with a revisit time, and lets the context check hold a write and answers it with `session check`; and `session check` is tried in a real agent conversation; `task check` passes on a Mac.

- [x] T17.1 User Manual Verification <!-- commit: 03eab0e00eef47d39d57a07840940e10adcb87ae -->

- Phase completion commit: `03eab0e00eef47d39d57a07840940e10adcb87ae`

## Approval

Pending.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase task dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
