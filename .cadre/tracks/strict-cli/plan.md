# Plan: Strict CLI for agents

- Track: `strict-cli`
- Spec revision: 4
- Plan revision: 6
- Status: proposed

Phase 1 rebases onto `main` after PRs #21, #23, #24, and #25 merge, then lands the docs and ADRs. Phase 2 lands schema version 3, every new error code, and the shared plumbing, so no later phase adds a migration or an error code. After Phase 2, three lanes run in parallel, split by the area of code they change:

- **Lane A, entries and workflows:** Phase 3 (finish checks) → Phase 4 (reasons and history) → Phase 5 (no silent success and input validation) → Phase 9 (workflow integrity).
- **Lane B, sessions and instructions:** Phase 6 (session and workspace identity) → Phase 7 (instruction acknowledgement).
- **Lane C, the skill and output:** Phase 8 (skill strictness and notices).

Phase 10 (staleness rules) joins lanes A and B. Phase 11 (skill text, contract pins, and 0.2.0) joins everything, then Phase 12 hardens it and prepares the dogfood check. Every new guard follows `.cadre/patterns/core-invariant-guards.md`: in the core, on every path that can break its rule, inside the command's transaction, with a full rollback on refusal and a Given/When/Then test that nothing changed, including no new version. Every test follows `docs/development/writing-tests.md` and the `gwt-tester` skill. Each task updates the pinned contract lists and the CLI's integration tests for the commands it changes. Only asdf-managed tools are used, and every phase ends with `task check` passing on its tree; after integrating parallel lanes, `task check` runs on the merged tree.

## Phase 1: Rebase, decisions, and architecture records

- Phase dependencies: none

### Outcome

The branch sits on `main` with #21, #23, #24, and #25 merged, the owner's seven decisions are in the register, every doc that described lenient behaviour agrees with them, and ADRs 0005 and 0006 record the schema and the acknowledgement model before code depends on them. Manual verification: read the register, the overview, the glossary, and the ADRs against issue #26; every relative link and anchor resolves; `task check` passes.

- [x] T1.1 Once #21, #23, #24, and #25 have merged, rebase `feat/strict-cli` onto `main`, run `scripts/bootstrap.sh` and `task setup`, confirm the schema is at version 2 (`log_lines` present) and `ENTRY_HOLDS_FOG` exists, and run `task check`; commit any `skills-lock.json` change (spec Dependencies). <!-- commit: 894c3821ae63e2789dc6b2cfa2a1a2492a03df2b -->
  - Task dependencies: none
  - Commit group: register
- [x] T1.2 Record in `docs/product-decisions.md`, dated 2026-11-29 and linking #26: the principle "Make the CLI as strict as possible for agents"; the Changed note extending standing rule 5; and decisions 2 to 7 as new entries or Changed notes on the entries they change; and the eighth decision as the entry "Add human notes to entries" (FR-001, FR-050, AC-001, AC-063). <!-- commit: 894c3821ae63e2789dc6b2cfa2a1a2492a03df2b -->
  - Task dependencies: T1.1
  - Commit group: register
- [x] T1.3 Run the agreement search and amend: the decisions "Install and update the skill from the CLI", "Organise work into resumable orchestration sessions", "Let agents define and evolve their own workflows", "Borrow wayfinder's map and fog", "Give each session harness-aware instructions", and "Version every change to an entry" (Changed notes); `docs/product/overview.md` (update notice, default first status, staleness, stale sessions, fog dismissal, explicit sessions, instructions acknowledgement, reasons, and human notes in Entries); and `GLOSSARY.md` (Harness's closed set, Fog item's two endings, Instructions and Cadence acknowledgement, new **Staleness rule**, **Acknowledgement**, and **Human note**, using the `domain-modeling` conventions); name every doc that mentions each topic and whether it agrees, was amended, or got a note (FR-001, FR-050, AC-001, AC-063). <!-- commit: 87a8928631b77e01c78d09e8e01e5342317f31fe -->
  - Task dependencies: T1.2
  - Commit group: docs-agreement
- [x] T1.4 Write ADR 0005, schema version 3: every column and table in FR-004, null reasons for rows written before it, human notes stored in their own columns outside the version snapshot so no snapshot read carries them, soft resolution of fog and instructions instead of deletes, events tables instead of versioning sessions and fog, staleness rules stored as seconds on `statuses` and `workspaces`, and the considered options (FR-002, FR-004, AC-002). <!-- commit: a1483ea7cc7f29d9764da48c6f389dd7161d0931 -->
  - Task dependencies: T1.1
  - Commit group: adrs
- [x] T1.5 Write ADR 0006, the acknowledgement model: pending instructions per session and moment, acknowledgements as history, close instructions acknowledged since the latest start, the refusal order (`NOT_INSTALLED_CLI`, the skill gate, `INSTRUCTIONS_PENDING`, `ENTRIES_OVERDUE`), the exemptions that prevent a deadlock, skill acknowledgements per version and content hash, and the per-release update acknowledgement for the future update check (FR-002, FR-007, FR-008, FR-016, FR-017, AC-002). <!-- commit: a1483ea7cc7f29d9764da48c6f389dd7161d0931 -->
  - Task dependencies: T1.2
  - Commit group: adrs
- [x] T1.6 Amend ADR 0004 (notices on standard output, the envelope's `session` field, exit 1 on a failed output write, the new error codes) with an Amended note, add Amended notes to ADRs 0002 and 0003 (including the `ornotes://<workspace>/entry/<entry>/human-note` reference form), and list ADRs 0005 and 0006 in `docs/adr/README.md` (FR-002, FR-049, AC-002). <!-- commit: a1483ea7cc7f29d9764da48c6f389dd7161d0931 -->
  - Task dependencies: T1.4, T1.5
  - Commit group: adrs
- [x] T1.7 User Manual Verification <!-- commit: a1483ea7cc7f29d9764da48c6f389dd7161d0931 -->

- Phase completion commit: `a1483ea7cc7f29d9764da48c6f389dd7161d0931`

## Phase 2: Schema version 3, error codes, and shared plumbing

- Phase dependencies: P1

### Outcome

The core migrates any database to version 3 with a backup, knows every new error code, and offers the shared pieces later phases use: a reason type, the harness set, versions that carry a reason, and test support that isolates both folders. Manual verification: with `ORNOTES_DATA_DIR` pointing at a copy of a version-2 database, run `ornotes entry list` and check the backup file, `user_version` 3, and that the data reads back; `task check` passes.

- [x] T2.1 Add migration 3 exactly as ADR 0005 records it, and core tests that a new database reaches version 3 and that a version-2 database with sessions, entries, versions, fog, instructions, and log lines is backed up to `ornotes.db.backup-v2-<time>` and keeps every row (FR-004, AC-004, NFR-004). <!-- commit: a107fc51e19158c15c18e02da6f7effd759e867b -->
  - Task dependencies: none
  - Commit group: schema-v3
- [x] T2.2 Add every new error code of FR-043 to `ErrorCode`, `ErrorCode::ALL`, and `as_str`, and update the contract test that pins the code list, with a comment that the additions are the reviewed set from issue #26 (FR-043). <!-- commit: 000e6363ee2af3fb6196525a5d7b43d311719f6e -->
  - Task dependencies: none
  - Commit group: error-codes
- [x] T2.3 Add the shared plumbing: a core `Reason` type that refuses blank text with `INVALID_INPUT`; the closed harness list (`claude-code`, `codex`, `t3-code`) and its validator; an optional reason on `version::write_version` and `sweep_workflow`, stored in `entry_versions.reason`; a way for core tests to age rows (set stored times directly) without a clock override in the shipped binary; and CLI test support that always sets both `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` to temporary folders (FR-012, FR-026, NFR-006). <!-- commit: f153d2b9c54dd3658278a55789855a51709d8097 -->
  - Task dependencies: T2.1
  - Commit group: plumbing
- [x] T2.4 User Manual Verification <!-- commit: f153d2b9c54dd3658278a55789855a51709d8097 -->

- Phase completion commit: `f153d2b9c54dd3658278a55789855a51709d8097`

## Phase 3: Finish checks

- Phase dependencies: P2

### Outcome

No path finishes an entry that is blocked, has unfinished children, or holds open fog; no command but `entry status` puts an entry in a done status; and deleting an entry can't get around the close rule. Manual verification: in a temporary repository, try each refusal of AC-026 to AC-030 with and without `--json`, and check that each refused entry keeps its status and version.

- [x] T3.1 Add `ENTRY_BLOCKED` and `ENTRY_HAS_UNFINISHED_CHILDREN` beside #25's `ENTRY_HOLDS_FOG` and the closed-session rule in one core finish check, run inside the transaction after the change and before the version, on `entry status` and on `entry restore` of an entry in a done status; core tests for each refused path and for the allowed ones (FR-020, AC-026, AC-027, NFR-002). <!-- commit: 94399a995f98877aa2f6482c8ff994c6e9d87482 -->
  - Task dependencies: none
  - Commit group: finish-guards
- [x] T3.2 Refuse a done-group target with `STATUS_DONE_NOT_ALLOWED` on `entry workflow`, `entry add`, and `fog promote`; make `--status` required on `entry add` and `fog promote`; core and CLI tests (FR-021, FR-022, AC-028, AC-029). <!-- commit: 0f142892ef786c4ffd0e422e3fe216fde388ebf4 -->
  - Task dependencies: T3.1
  - Commit group: done-targets
- [x] T3.3 Make `entry delete` require `--reason`, stored on its version, and refuse `ENTRY_UNFINISHED`, `ENTRY_HAS_CHILDREN`, `ENTRY_HAS_DEPENDENTS`, and `ENTRY_HOLDS_FOG`, listing what blocks it; remove the move of fog to the top level on delete and its tests; core and CLI tests (FR-023, AC-030, NFR-002). <!-- commit: b550c63dea9e62080f710529b320f547bac517ec -->
  - Task dependencies: T3.1
  - Commit group: delete-guards
- [x] T3.4 User Manual Verification <!-- commit: b550c63dea9e62080f710529b320f547bac517ec -->

- Phase completion commit: `1b9c93a6d3489d4f7196c1a34914235e629294dc`

## Phase 4: Reasons and history

- Phase dependencies: P3

### Outcome

Statuses and transitions can require a reason, the baseline requires one for `dropped` and reopening `done`, links and fog keep their history, fog ends only by promotion or dismissal, and entries carry a versioned human note that every path into a status that needs the human requires, that stays fresh while the entry waits there, and that agents see only when they ask. Manual verification: in a new workspace, drop and reopen entries with and without reasons, replace a parent, unlink, dismiss and move fog, and read `entry history`, `fog history`, and `changes`; then try every needs-human path of AC-053 to AC-058 with and without a human note, edit a waiting entry's body with and without one, and check that only `entry human-note` and its reference print the note.

- [x] T4.1 Add `requires_reason` to statuses and transitions: `--requires-reason` on `status add`, `--requires-reason` and `--not-requires-reason` on `status set`, `--requires-reason` on `transition add`, the new `transition set`, `entry status --reason` with `REASON_REQUIRED`, `--reason` when `entry workflow` reopens a finished entry, and the marks in `workflow show`, the workflow reference, and `entry transitions`; core and CLI tests (FR-021, FR-024, AC-031, AC-032). <!-- commit: 712305493450efd9de05e493b88bbfd3815b581c -->
  - Task dependencies: none
  - Commit group: requires-reason
- [x] T4.2 Mark every baseline `dropped` status and the `work` transition `done`→`doing` as requiring a reason, and copy the marks in `init --from`; tests that a new baseline workspace refuses an unreasoned drop and reopen (FR-025, AC-031). <!-- commit: ea97eee6932c08a7c1791f4a8f4466b3b7975240 -->
  - Task dependencies: T4.1
  - Commit group: baseline-reasons
- [x] T4.3 Show each version's reason in `entry history`, `entry show --version`, `entry diff`, and `changes`, in text and JSON (`reason`), with "no reason recorded" for older versions (FR-026, AC-031). <!-- commit: c9ad95e0186d177a7aac9c0e3c45a6eaa41cba87 -->
  - Task dependencies: T4.1
  - Commit group: reason-history
- [x] T4.4 Make `entry unlink` require `--reason` for every link kind, and refuse `entry link --part-of` on an entry with a parent with `LINK_EXISTS` unless `--replace --reason` is given; core and CLI tests (FR-027, AC-034). <!-- commit: 89efd7400457e22839e45ad8c59e6f4401b82dcd -->
  - Task dependencies: none
  - Commit group: link-reasons
- [x] T4.5 Replace `fog remove` with `fog dismiss <fog> --reason`, keep promoted and dismissed fog as resolved rows, count only open fog in `ENTRY_HOLDS_FOG`, `SESSION_NOT_EMPTY`, and `entry list`, write `fog_events` for every add, retitle, move (with `--reason` now required, and when it moves with its entry), promotion, and dismissal, add `fog history`, list fog events in `changes`, and show dismissed fog with its reason in `fog list`, `map`, `entry show`, and `session resume`; core and CLI tests (FR-028, AC-035, AC-036). <!-- commit: b25e1af4dc318d2c0e6eaaa9793e510552b91571 -->
  - Task dependencies: T4.4
  - Commit group: fog-dismissal
- [x] T4.6 Add the human note field: versioned writes into `entries.human_note` and `entry_versions.human_note` with the changed field `human_note`; `--human-note` and `--human-note-file` on `entry add`, `status`, `workflow`, `edit`, `restore`, and `fog promote`; `entry human-note set <entry> --text|--file` (`NO_CHANGE`, `NOT_IN_ACTING_SESSION`) and `entry human-note <entry> [--version <n>]`; `has_human_note` in the JSON of the normal entry views and no note text in any of them, text or JSON; and the `ornotes://<workspace>/entry/<entry>/human-note` reference through `link entry --human-note` and `show`; core and CLI tests (FR-045, FR-046, FR-049, AC-052, AC-060, AC-061, AC-062). <!-- commit: b3c922e0bc69d68c806a389a9f4b85051a437f70 -->
  - Task dependencies: T4.3
  - Commit group: human-note-field
- [x] T4.7 Refuse `HUMAN_NOTE_REQUIRED` on every single-entry path into a status that needs the human (`entry status`, `entry add --status`, `entry workflow`, `entry restore`, `fog promote --status`), unless the same command writes the note, and on body edits of an entry in such a status unless the note is rewritten; inside the transaction, with refused-path tests that nothing moved and no version was written (FR-047, FR-048, AC-053, AC-054, AC-055, AC-056, AC-059, NFR-002). <!-- commit: 904de6fd828604fde2b059a8cb366f777ca9e127 -->
  - Task dependencies: T4.5, T4.6
  - Commit group: human-note-guards
- [x] T4.8 Refuse `HUMAN_NOTE_REQUIRED` on every workflow-level path that puts entries into a status that needs the human (`status set --needs-human` on an occupied status, alone or with `--group`, `status merge --into`, `status remove --move-to`, `workflow delete --move-to`, `move-entries`), listing every affected entry, unless `--human-notes <path>` maps exactly the affected entries to non-blank notes (`INVALID_INPUT` otherwise); refused-path tests per path (FR-047, AC-057, AC-058, NFR-002). <!-- commit: 904de6fd828604fde2b059a8cb366f777ca9e127 -->
  - Task dependencies: T4.7
  - Commit group: human-note-guards
- [x] T4.9 User Manual Verification <!-- commit: 904de6fd828604fde2b059a8cb366f777ca9e127 -->

- Phase completion commit: `e3908672df0a30d0b6d7bb6e564545dd418dffef`

## Phase 5: No silent success and input validation

- Phase dependencies: P4

### Outcome

A write that changes nothing is refused with `NO_CHANGE`, and every input that names something or carries text is validated. Manual verification: run each no-op of FR-029 that belongs to entries, fog, and instructions and see `NO_CHANGE` with an unchanged write count; mistype each filter and see the not-found code; try a padded title, an empty body, a future `--since`, and a wrongly cased status.

- [x] T5.1 Refuse no-op writes with `NO_CHANGE` on `entry edit`, `entry status`, `entry workflow`, `entry move`, `fog edit`, `fog move`, and `instructions edit`, before any write is counted or instruction made due; tests that the write count, versions, and events are unchanged (FR-029, AC-037). <!-- commit: 232acea105da9e9650f39edd0e33e2c2605b5d3e -->
  - Task dependencies: none
  - Commit group: no-change
- [x] T5.2 Refuse an empty or whitespace-only `--body` and `--body-file` content, and add `entry edit --clear-body`, conflicting with `--body`, `--body-file`, and `--append` (FR-030, AC-038). <!-- commit: 206ef25cba8a95b075eaf098881cdab67d4a55e9 -->
  - Task dependencies: none
  - Commit group: body-validation
- [x] T5.3 Validate every filter value on `entry list`, `fog list`, `changes`, `map`, `log`, and `link view`: `--session`, `--workflow`, `--status`, `--parent`, and `--entry` (FR-031, AC-039). <!-- commit: 72e7c7ac61c6c4e2cde3490a19ccdb2bd03e06cd -->
  - Task dependencies: none
  - Commit group: filter-validation
- [x] T5.4 Refuse entry and fog titles with surrounding whitespace or control characters, a `--since` in the future, and a zero duration (FR-032, FR-033, AC-040, AC-041). <!-- commit: e76bd45efa51bae97f2bc5d823cb2b638ea57693 -->
  - Task dependencies: none
  - Commit group: input-validation
- [x] T5.5 Match workflow, status, and session names exactly, and name the stored spelling in the refusal and `details.did_you_mean` (FR-034, AC-042). <!-- commit: d74d1b288c91646ca897a88b7a64998c4ee49344 -->
  - Task dependencies: T5.3
  - Commit group: exact-names
- [x] T5.6 User Manual Verification <!-- commit: d74d1b288c91646ca897a88b7a64998c4ee49344 -->

- Phase completion commit: `d74d1b288c91646ca897a88b7a64998c4ee49344`

## Phase 6: Session and workspace identity

- Phase dependencies: P2

### Outcome

Every session write names its session explicitly, harnesses come from the closed set, an agent writes only to its own session's work except an explicit takeover, every session lifecycle change is recorded with its reason, and workspaces resolve only one way. Manual verification: in two sessions, try writes without `--session`, with `ORNOTES_SESSION`, with an unknown harness, and against the other session's entry; take an entry over; reopen, delete, and restore a session with reasons and read `session resume` and `changes`; try the three workspace refusals.

- [x] T6.1 Require `--session` on every session write and remove `ORNOTES_SESSION` (the `SESSION_REQUIRED` message names it when it is set); end the text of every write that acts in a session with `Session: <name>.` and add the envelope's `session` field; update the output contract tests (FR-011, AC-014). <!-- commit: 82915a0d69308c6df8a1171879ffe49b48f09949 -->
  - Task dependencies: none
  - Commit group: explicit-session
- [x] T6.2 Refuse harness names outside the closed set with `HARNESS_UNKNOWN` on every `--harness`, and require a `--harness` from the set to resume a session whose stored harness isn't in it (FR-012, AC-015). <!-- commit: d04dc66577c88950b58f84a9e6317f0a28428d4c -->
  - Task dependencies: none
  - Commit group: harness-set
- [x] T6.3 Refuse writes to another session's entries and fog with `NOT_IN_ACTING_SESSION` on every path FR-013 lists, make `entry move` require `--reason` (stored on the version), and allow another session's entry to move only to the acting session; core and CLI tests (FR-013, AC-016, NFR-002). <!-- commit: fb86a018a1a1387e954c4f261bca85ab0568cf08 -->
  - Task dependencies: T6.1
  - Commit group: acting-session
- [x] T6.4 Write `session_events` for every lifecycle change, require `--reason` on `session reopen`, `delete`, and `restore`, record and print `harness_changed`, show the 10 most recent events in `session resume`, and list session events in `changes` (FR-014, AC-017, AC-018). <!-- commit: c2b43f727a1d677ae803f653f8cfd98a0320cea0 -->
  - Task dependencies: T6.2
  - Commit group: session-events
- [x] T6.5 Refuse `WORKSPACE_MISMATCH`, `GIT_LAYOUT_INVALID`, and `WORKSPACE_NAME_TAKEN`, and remove the `-2` suffix; tests against real repositories and linked worktrees (FR-015, AC-019). <!-- commit: f122a1f7c6769cc67ba8fbbb2ff1aadc3b9521dc -->
  - Task dependencies: none
  - Commit group: workspace-identity
- [x] T6.6 User Manual Verification <!-- commit: f122a1f7c6769cc67ba8fbbb2ff1aadc3b9521dc -->

- Phase completion commit: `e892305319755cb7059c8d894cc718d18f0e01b6`

## Phase 7: Instruction acknowledgement

- Phase dependencies: P6

### Outcome

Due instructions become pending, session writes wait for each to be acknowledged, close instructions are acknowledged before the session closes, and instruction removals keep their history. Manual verification: start a session with start, every-2, and close instructions; meet `INSTRUCTIONS_PENDING` on writes and on close; acknowledge each with and without a note; reopen a session and see its start instructions pending; remove an instruction with a reason and list removed ones.

- [x] T7.1 Add pending instructions and acknowledgements in the core: start instructions pending on start, resume, and reopen, every-N instructions pending when a write reaches a multiple of N, `INSTRUCTIONS_PENDING` checked inside every session write's transaction, `instructions ack <id> [--note]` (not counted as a write, `INSTRUCTION_NOT_PENDING` otherwise), `instructions pending`, and pending instructions in `session resume`; core and CLI tests (FR-016, AC-020, AC-021, AC-022, NFR-002). <!-- commit: 566e6ddedb8db90fca6629d67908062c13150191 -->
  - Task dependencies: none
  - Commit group: instruction-acks
- [x] T7.2 Rework `session close` to refuse, in FR-017's order, pending instructions, a non-empty session, and unacknowledged close instructions, print the close instructions on each refused attempt and none after closing, and accept acknowledgements of close instructions that apply to the session (FR-017, AC-023). <!-- commit: ce86886a0f037232080f4ad6636a1eacd2565902 -->
  - Task dependencies: T7.1
  - Commit group: close-acks
- [x] T7.3 Refuse `ornotes instructions` without `--session` or `--harness` with `SESSION_REQUIRED` (FR-018, AC-024). <!-- commit: 0850de34eef8fce4c3ed6a6b299dade32994d5d9 -->
  - Task dependencies: none
  - Commit group: instructions-scope
- [x] T7.4 Make `instructions remove` require `--reason` and soft-delete, write `instruction_events` for adds, edits, and removals, add `instructions list --removed`, and stop a removed instruction from blocking the sessions where it was pending, listing them in the removal event (FR-019, AC-025). <!-- commit: 7cf797c0c8b80d88ff5c6cdd56dc5380c83f95b5 -->
  - Task dependencies: T7.1
  - Commit group: instruction-history
- [x] T7.5 User Manual Verification <!-- commit: 7cf797c0c8b80d88ff5c6cdd56dc5380c83f95b5 -->

- Phase completion commit: `7cf797c0c8b80d88ff5c6cdd56dc5380c83f95b5`

## Phase 8: Skill strictness and notices

- Phase dependencies: P2

### Outcome

Only the installed CLI runs against real folders, writes wait until the skill is present, current, not downgraded, and acknowledged, and no notice goes to standard error. Manual verification: run a debug build with and without both variables; remove, age, and break the installed copy and try a write each time; add an older project copy; acknowledge a refresh; check that a read after a refresh prints its notice on standard output; run the checks with the network off.

- [x] T8.1 Refuse every command from a build that isn't the installed CLI with `NOT_INSTALLED_CLI` unless both `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` are set and non-empty, reusing #21's `is_running` and `ornotes_on_path`, and let such an isolated build refresh its temporary copy (replacing #21's notice); update CLI test support so every test runs isolated (FR-005, AC-005, NFR-006). <!-- commit: 6c5a8b523a90e48a793c7929c3303a260bda3230 -->
  - Task dependencies: none
  - Commit group: installed-cli
- [x] T8.2 Classify each command as a read or a write, and refuse writes with `SKILL_MISSING`, `SKILL_REFRESH_FAILED`, `SKILL_NEWER_THAN_CLI` (comparing marker versions, never overwriting a newer copy), and `SKILL_PROJECT_COPY_OUTDATED` (the worktree's or the main worktree's `.claude/skills/ornotes/SKILL.md`), with a current project copy satisfying a missing global one; integration tests for each (FR-006, AC-006, AC-007, AC-008, AC-009). <!-- commit: 05ed9c6282a66a30c529a199d28f9aaeec986e18 -->
  - Task dependencies: T8.1
  - Commit group: skill-gate
- [x] T8.3 Add `ornotes skills ack` over `skill_acks` (one per version and content hash; `NO_CHANGE` when acknowledged; refused while the copy isn't current), refuse writes with `SKILL_ACK_REQUIRED` after a refresh or install until acknowledged, report `acknowledged` in `skills status`, and make CLI test support install and acknowledge the skill when it sets up a workspace (FR-007, FR-029, AC-010). <!-- commit: d58680e67c5db2cb7d2703548c3b1444e3625b9b -->
  - Task dependencies: T8.2
  - Commit group: skill-ack
- [x] T8.4 Print every remaining text notice on standard output as `notice:` lines before the output, keep JSON `notices` unchanged, and add a test that the gate and acknowledgements make no network call (FR-008, FR-009, AC-011, AC-012, NFR-003). <!-- commit: ef35b510713c94b1f27987acdd206f31a6ec32b9 -->
  - Task dependencies: T8.3
  - Commit group: notices
- [x] T8.5 User Manual Verification <!-- commit: ef35b510713c94b1f27987acdd206f31a6ec32b9 -->

- Phase completion commit: `a527abb7e7b8d43d5d9e2e4866b7c5fde25bb3ae`

## Phase 9: Workflow integrity

- Phase dependencies: P5

### Outcome

Workflow-level changes can't finish entries around the finish checks, can't strand an unfinished status, and can't move entries silently or without a reason. Manual verification: regroup an occupied status into done, remove a status whose entries hold fog, strand a status by removing transitions, merge statuses with and without a reason, and run `move-entries` on an empty status and a no-op `status set`.

- [x] T9.1 Run the finish checks of Phase 3 on every entry that status set `--group`, merge, remove, workflow delete, and `move-entries` finish; refuse `REGROUP_CHANGES_DONE` when a regroup would change any entry's finished state; list every affected entry in text and JSON `affected`; core tests for each path (FR-035, AC-043, NFR-002). <!-- commit: fc371ff0ed7632bb681333946957bf521ff51a5e -->
  - Task dependencies: none
  - Commit group: bulk-finish
- [x] T9.2 Refuse `NO_PATH_TO_DONE` on status add, regroup, merge, and remove, and transition add, set, and remove, naming each stranded unfinished status; core tests, including that the baseline passes (FR-036, AC-044). <!-- commit: e008df9de484958d16e1f864cdf8a00eb0bc0ae2 -->
  - Task dependencies: T9.1
  - Commit group: path-to-done
- [x] T9.3 Require `--reason` on status merge, status remove `--move-to`, workflow delete `--move-to`, and `move-entries`, store it on the workflow change and each moved entry's version, refuse `move-entries` matching nothing and every no-op workflow change (`workflow rename`, `status rename`, `status set`, `transition set`) with `NO_CHANGE` (FR-029, FR-037, AC-033, AC-045). <!-- commit: bc9b7fd9a89fe14d45d64146c67b73d41c45bae6 -->
  - Task dependencies: T9.1
  - Commit group: workflow-reasons
- [x] T9.4 User Manual Verification <!-- commit: bc9b7fd9a89fe14d45d64146c67b73d41c45bae6 -->

- Phase completion commit: `bc9b7fd9a89fe14d45d64146c67b73d41c45bae6`

## Phase 10: Staleness rules

- Phase dependencies: P7, P9

### Outcome

Agents declare when entries and sessions go stale, and the CLI enforces their rules: overdue entries block the session's writes until moved or touched, and stale sessions block starting and resuming until closed or kept. Manual verification: set `--check-within` on a status and `--idle-after` on the workspace, age rows in a temporary database, and clear `ENTRIES_OVERDUE` with `entry touch` and a status move and `STALE_SESSIONS` with `session keep` and `session close`.

- [x] T10.1 Add `--check-within` to `status add` and `status set` and `--clear-check-within` to `status set`, refuse a rule on a done-group status and a regroup into done that keeps a rule, and show rules in `workflow show` and the workflow reference (FR-038, FR-033, AC-041). <!-- commit: 986c5557503a4fc7302fffb4bfa4a825b3e71ea5 -->
  - Task dependencies: none
  - Commit group: status-rules
- [x] T10.2 Add `entry list --overdue` and `entry touch <entry> --note`, and refuse session writes with `ENTRIES_OVERDUE` while the acting session holds an overdue entry, after `INSTRUCTIONS_PENDING` and except the resolving writes FR-040 names; core and CLI tests with aged rows (FR-039, FR-040, AC-046, NFR-002). <!-- commit: ced82f2bbea991b311b5c2943d8ef7793696e50a -->
  - Task dependencies: T10.1
  - Commit group: overdue
- [x] T10.3 Add `workspace set --idle-after` and `--clear-idle-after`, mark stale sessions in `session list`, add `session keep <name> --reason` (a `kept` event), and refuse `session start` and `session resume` with `STALE_SESSIONS`, leaving out the session being resumed (FR-029, FR-041, AC-047). <!-- commit: 0528425013b5847f0f486161c029cdd007d9d58d -->
  - Task dependencies: none
  - Commit group: stale-sessions
- [x] T10.4 User Manual Verification <!-- commit: 0528425013b5847f0f486161c029cdd007d9d58d -->

- Phase completion commit: `0528425013b5847f0f486161c029cdd007d9d58d`

## Phase 11: Skill text, contract pins, and 0.2.0

- Phase dependencies: P8, P10

### Outcome

The skill describes the strict CLI, the contract tests pin the whole new contract, and the CLI, core, and skill are at 0.2.0. Manual verification: read `SKILL.md` as an agent would and follow it from a fresh session; `ornotes --version` prints 0.2.0; `task check` passes.

- [x] T11.1 Rewrite `skills/ornotes/SKILL.md` for the strict CLI as FR-042 lists, including how to add the baseline's reason marks and staleness rules to a workspace from before 0.2.0, and a "Human notes" section with the ASD-STE100 and Wait What style rule, a good and a poor example, when a note is required, the judgement on larger or central entries versus filler, and writing one when a person asks through the deep link; extend the skill tests to every top-level command, every new error code, and the section (FR-042, FR-050, AC-048, AC-063). <!-- commit: d705702d4ac51a80db5f36a463d485def84f077a -->
  - Task dependencies: none
  - Commit group: skill-text
- [x] T11.2 Reconcile the pinned contract across all lanes: the command and flag list, the JSON field lists, and the error-code list; update `docs/development/cli.md` for the isolated-build rule, the skill gate, and acknowledging the skill when trying a build (FR-043, AC-049). <!-- commit: db6b8f3 -->
  - Task dependencies: none
  - Commit group: contract-pins
- [x] T11.3 Bump the workspace version to 0.2.0 and update the tests that name the version (FR-003, AC-003). <!-- commit: cd645c397236cdf576625ca4557a422c8c4ed05d -->
  - Task dependencies: T11.1, T11.2
  - Commit group: version-bump
- [x] T11.4 User Manual Verification <!-- commit: cd645c397236cdf576625ca4557a422c8c4ed05d -->

- Phase completion commit: `cd645c397236cdf576625ca4557a422c8c4ed05d`

## Phase 12: Hardening and dogfood readiness

- Phase dependencies: P11

### Outcome

A failed output write exits non-zero, the whole strict loop and the migration of a version-2 database are tested end to end, the response-time targets hold, every guard has its refused-path test, and the upgrade steps for an existing install are written down. Manual verification: run the strict-loop test, the migration test, `task bench`, and `task check`, and walk through the upgrade steps against a copy of a real database.

- [x] T12.1 Exit 1 with `error: couldn't write the output: <cause>` when standard output can't be written, including after a committed write (FR-010, AC-013). <!-- commit: 9953828e43a7d15c05e7071f8875d4dc5baa16c0 -->
  - Task dependencies: none
  - Commit group: output-failure
- [x] T12.2 Add the strict-loop integration test and the version-2 migration fixture test of FR-044 (FR-044, AC-047, AC-050). <!-- commit: 2e2e9600b4d388b7dd764136cd805c25dbad3db3 -->
  - Task dependencies: none
  - Commit group: strict-loop
- [x] T12.3 Audit every guard added by this track against `.cadre/patterns/core-invariant-guards.md` (every path, inside the transaction, full rollback, a refused-path test that checks no version was written) and fill any gap; run `task bench` and record the averages (NFR-001, NFR-002, AC-050, AC-051). <!-- commit: fe6d2edf8d6200aabe74c82d7dbd977f60ef2ee4 -->
  - Task dependencies: T12.2
  - Commit group: hardening-audit
- [x] T12.4 Write the upgrade steps for an existing install in `docs/development/cli.md`: back up `ornotes.db`, `task install`, `ornotes skills ack`, resume and acknowledge start instructions, stop using `ORNOTES_SESSION`, and add reason marks and staleness rules; record the breaking-change list for the pull request and the `.cadre/` refresh handoff of FR-003 in the phase handoff (FR-003, AC-064). <!-- commit: 183bec476cdfbd89666fd4d192860aaa54f843b2 -->
  - Task dependencies: T12.3
  - Commit group: upgrade-notes
- [x] T12.5 User Manual Verification <!-- commit: 183bec476cdfbd89666fd4d192860aaa54f843b2 -->

- Phase completion commit: `4589b2419992c42e2ad6a8b213aa3e9da1540998`

## Phase 13: Track-level User Manual Verification

### Outcome

The orchestrator verifies the complete track against the approved specification and acceptance criteria: it backs up its live database, installs 0.2.0 with `task install`, confirms the migration and its automatic backup, and dogfoods the strict CLI for real with every new refusal and acknowledgement in the loop, including a human note written for the owner (AC-064), filing each friction as a `dogfood` issue.

- [x] T13.1 User Manual Verification <!-- commit: e34bc9fa7a0a9ac9b8b3d230f681003a4479b617 -->

- Phase completion commit: `e34bc9fa7a0a9ac9b8b3d230f681003a4479b617`

## Phase 14: Review remediation 1

- Phase dependencies: P13

### Outcome

The four Medium findings of review cycle 1 (`bugs/review-1.md`, round 1 of the PR #27 review) are fixed, each in its own `fix:` commit with a test that fails before the fix: `entry workflow` follows transitions and reason marks, a finished entry never sits under unfinished work, only entry-level changes restart the staleness clock, and a pending instruction of any layer can't be removed instead of acknowledged. Manual verification: `task check` passes, and each finding's reproduction is refused.

- [x] T14.1 Refuse `entry workflow` to the entry's own workflow (`INVALID_INPUT`, pointing at `ornotes entry status`), and refuse a move to another workflow whose target status requires a reason with `REASON_REQUIRED` when `--reason` is missing; finished entries still need `--reason`; refused-and-unchanged tests (BUG-001, `entry-workflow-skips-transitions`). <!-- commit: 0f483e6061cb20a0639e450244722d70f1fe481a -->
  - Task dependencies: none
  - Commit group: entry-workflow-transitions
- [x] T14.2 Hold the invariant "a finished entry has no unfinished blocker and no unfinished child" on every path: refuse a blocked-by link from a finished entry to an unfinished one (`ENTRY_BLOCKED`), an unfinished child under a finished entry by link, replace, add, or fog promote (`ENTRY_HAS_UNFINISHED_CHILDREN`), and reopening, restoring, or workflow-moving a child or blocker of a finished entry into an unfinished status (naming the finished entry, reopen it first); rebuild the `finish_checks.rs` fixture; state the invariant in an ADR amendment and the skill's Finish checks section; refused-and-unchanged tests (BUG-002, `finished-entry-under-unfinished-work`). <!-- commit: 79e504b9890836a323e150eee975a9d01d126ddf -->
  - Task dependencies: none
  - Commit group: finished-entry-invariant
- [x] T14.3 Measure overdue from a staleness clock that moves only on entry-level changes to the entry (status, workflow, body, title, human note, session move) or `entry touch`, not on workflow-wide sweeps or links made from other entries; if it needs a column, add it in its own forward migration with a backup that sets it sensibly for existing rows; amend ADR 0005; tests for a workflow rename and back, a status rename and back, and a related-to link from another entry (BUG-003, `overdue-clock-moves-on-unrelated-changes`). <!-- commit: 198987955d889d7666fac4153b1ad9c1310cacd7 -->
  - Task dependencies: none
  - Commit group: overdue-clock
- [x] T14.4 Refuse `instructions remove` and `instructions edit` of an instruction pending in any open session with `INSTRUCTIONS_PENDING` naming the sessions, and run global and harness changes given `--session` through `session_work::session_write`, recording that session as the actor; tests (BUG-004, `pending-instruction-removable`). <!-- commit: 311e08b3979640db407042b8e02e7b0f09866b72 -->
  - Task dependencies: none
  - Commit group: pending-instruction-removal
- [x] T14.5 User Manual Verification <!-- commit: 311e08b3979640db407042b8e02e7b0f09866b72 -->

- Phase completion commit: `311e08b3979640db407042b8e02e7b0f09866b72`

## Phase 15: Review remediation 2

- Phase dependencies: P14

### Outcome

The Medium finding of round 2 of the PR #27 review (review 6101318575) is fixed: a refused `session close` stores the session's unacknowledged close instructions as pending, so they can't be removed or edited to dodge the close, and they block the session's writes until acknowledged. Manual verification: `task check` passes, and after a refused close, removing the close instruction or changing its cadence is refused with `INSTRUCTIONS_PENDING` naming the session.

- [x] T15.1 Store the unacknowledged close instructions of a refused `session close` as pending (moment `close`; schema 4 lets `pending_instructions.moment` hold it), so the pending-instruction refusal of T14.4 covers them for `instructions remove` and edits of text or cadence; `instructions ack` clears them and the next close succeeds; with no close attempted, editing or removing a close instruction stays allowed; update ADR 0006 and the skill's Closing a session section; tests written first: the dodge (remove, edit to another cadence) refused after a refused close and nothing changed (no version, event, or write count), edit allowed with no close attempted, ack then close succeeds (FR-017, FR-019, AC-023). <!-- commit: 4485deb575abb5969b2648feeceb25e7bddfeb60 -->
  - Task dependencies: none
  - Commit group: close-instructions-pending
- [x] T15.2 User Manual Verification <!-- commit: 4485deb575abb5969b2648feeceb25e7bddfeb60 -->

- Phase completion commit: `4485deb575abb5969b2648feeceb25e7bddfeb60`

## Phase 16: Review remediation 3

- Phase dependencies: P15

### Outcome

Round 3 of the PR #27 review (review 6101383530) and the twelve deferred round-1 Lows (reviews 6101201941, 6101207078, 6101208011) are fixed in one push, one commit per Low or small group, together with the flaky `output_failure` test; round 3's spec Low is fixed by this revision. Manual verification: `task check` passes, and each Low's reproduction behaves as its fix describes.

- [x] T16.1 Make stored close-moment pending rows hold only `session close` and edits or removals of that instruction, not the session's other writes; update the refusal text, ADR 0006, and SKILL.md; test that after a refused close a `log add` and an entry move succeed, a remove or edit of the close instruction is still refused, and a second close is refused until the ack (round 3 Low 2, FR-016, FR-017, AC-023). <!-- commit: d93c2ca73ba9a1a06277705f06458fc48220b35b -->
  - Task dependencies: none
  - Commit group: close-rows-scope
- [x] T16.2 Print `human note changed` in `entry diff`'s text when only the human note changed, and `no changes` only when nothing changed (round 1, review 6101201941 Low 3). <!-- commit: a9e9d80f05c4cf495411cdfbfe579286e2c1d86a -->
  - Task dependencies: none
  - Commit group: diff-human-note
- [x] T16.3 Refuse `--session` with `INVALID_INPUT` on commands that neither act in a session nor filter by one, on `session` subcommands, and together with `map --entry` (round 1, review 6101201941 Low 4 and review 6101208011 Low 3; FR-011). <!-- commit: bd3f759180ba353473d9299fb1bc8f85e5bbfd1f -->
  - Task dependencies: none
  - Commit group: session-flag-scope
- [x] T16.4 Keep the stricter reason mark when a status merge redirects a transition onto an existing one (round 1, review 6101207078 Low 2). <!-- commit: 56e93d982c89573cd1c97729f7b909532f593f42 -->
  - Task dependencies: none
  - Commit group: merge-reason-mark
- [x] T16.5 Resolve `--move-to` on `status remove` and `workflow delete` even when nothing moves, refusing a target that doesn't exist (round 1, review 6101207078 Low 3). <!-- commit: 31ea31945cc3432720413c744714d44045fe7d9e -->
  - Task dependencies: none
  - Commit group: move-to-validated
- [x] T16.6 List each workflow's stranded statuses in `workflow show` and the workflow reference (JSON `stranded`), and record the NO_PATH_TO_DONE exemption for already-stranded statuses in ADR 0005 (round 1, review 6101207078 Low 4; FR-036). <!-- commit: 398a731ed17f102bda8b3ad77476c3608d52671c -->
  - Task dependencies: none
  - Commit group: stranded-statuses
- [x] T16.7 Refuse duplicate keys in a `--human-notes` file with `INVALID_INPUT` (round 1, review 6101207078 Low 5). <!-- commit: dfdf5c8cda44761583c28579460302edd8e5a62e -->
  - Task dependencies: none
  - Commit group: human-notes-duplicates
- [x] T16.8 Match the transition keyword `any` exactly, and refuse `any` in any case as a status name on add and rename with `INVALID_NAME` (round 1, review 6101207078 Low 6; FR-034). <!-- commit: c9b5ec4a7eb0173ea774aadc947d1972a0edd105 -->
  - Task dependencies: none
  - Commit group: any-keyword
- [x] T16.9 Accept only `todo`, `in_progress`, `waiting`, and `done` for `--group`, refusing other spellings with `INVALID_INPUT` (round 1, review 6101207078 Low 7; FR-034). <!-- commit: 111e4ab67d87b0431c52132ec71759198aa65cbf -->
  - Task dependencies: none
  - Commit group: group-spellings
- [x] T16.10 When a refresh restores a version and content hash that are already acknowledged, say no acknowledgement is needed instead of asking for `skills ack`, and have `skills ack` check for an existing acknowledgement first (round 1, review 6101208011 Low 2). <!-- commit: da76cb321e2145bde500621db4742aee452ec786 -->
  - Task dependencies: none
  - Commit group: refresh-notice-acked
- [x] T16.11 Amend ADR 0006 so argument parsing and validation come before the pending check, and reword SKILL.md and `docs/development/cli.md` so reads, `skills install`, and `skills status` always pass the skill gate while `skills ack` needs a current copy (round 1, review 6101208011 Lows 4 and 5). <!-- commit: aa557880ecdb7e32b1ddb4b322d88ff55b3597b3 -->
  - Task dependencies: none
  - Commit group: gate-docs
- [x] T16.12 Make the `output_failure` tests give the CLI a read-only file as standard output instead of a closed pipe, removing the race behind the flaky `then_it_exits_1`. <!-- commit: d0987b9c35541eb2a889f9e605b690ea6b58076b -->
  - Task dependencies: none
  - Commit group: output-failure-test
- [x] T16.13 User Manual Verification <!-- commit: d0987b9c35541eb2a889f9e605b690ea6b58076b -->

- Phase completion commit: `d0987b9c35541eb2a889f9e605b690ea6b58076b`

## Phase 17: Review remediation 4, entries, links, and workflows

- Phase dependencies: P16

### Outcome

The round 4 findings of reviews 6101547851 and 6101549984, and review 6101552819's Medium on `entry.rs:1040`, are fixed, one commit per finding or small group, test-first. Every refusal's advice leads to a sequence that works, and each Medium has a test that follows the advice to the end. Manual verification: `task check` passes on the phase tree, and each finding's reproduction behaves as its fix describes.

- [x] T17.1 Let `entry unlink` act on a deleted entry of the acting session (`get` plus `ensure_in_acting_session`, not `get_live`), writing a version that carries the reason; test the round 4 sequence end to end: blocked-by link, both done, delete e2, reopen e1, `entry restore e2` refused with `ENTRY_BLOCKED`, the advised unlink succeeds with the reason on its version, and the restore then succeeds (review 6101547851 Medium 1; FR-027, AC-065). <!-- commit: fe4e1197d122e0419574d3dcb6814dab7bc83b60 -->
  - Task dependencies: none
  - Commit group: unlink-deleted-entry
- [x] T17.2 In `ensure_reopened_not_under_finished` (children and blockers) and `ensure_deletable` (children), when the finished entry or the child belongs to a deleted session, name that session in the message and `details.deleted_sessions`, and give advice that works from the acting session, as `workflow::ensure_closed_sessions_stay_done` does: `session restore <session> --reason`, `entry move <entry> --to-session <acting> --reason`, then reopen it first or remove the link (or delete the child); tests run each advised sequence end to end from session B: reopening a blocker, reopening a child, and deleting a parent (reviews 6101547851 Medium 2 and 6101552819 Medium on `entry.rs:1040`; FR-020, FR-023, AC-066). <!-- commit: c79b8cfb43815e6909920b5a2adfbdb7248dcbb7 -->
  - Task dependencies: T17.1
  - Commit group: deleted-session-guards
- [x] T17.3 In `map`, show dismissed fog whose entry is deleted, or belongs to another session, with the session's top-level fog, naming the entry it was on; tests for both cases (review 6101547851 Low 1; FR-028). <!-- commit: 762e07187e98ad9fc86f12b6616db57be80248d2 -->
  - Task dependencies: none
  - Commit group: map-dismissed-fog
- [x] T17.4 Require `--reason` on `entry restore`, stored on the version; pin it in `contract.rs`, the skill, and `docs/development/cli.md`; update every test and doc that restores an entry (review 6101547851 Low 2; FR-023, FR-026, AC-056, AC-069). <!-- commit: 03dade484f26fa40122a9b728bb686ee67c124fc -->
  - Task dependencies: T17.2
  - Commit group: restore-reason
- [x] T17.5 When a status merge's source status requires a reason and the target doesn't, mark each transition redirected into the target as requiring one, raising an existing one too, and list it in the change record's kept marks; test the baseline `work` case of the review (review 6101549984 Low on `workflow.rs:1551`; FR-037). <!-- commit: fe0c2428728fd6077c9911d62027fde0320c509d -->
  - Task dependencies: none
  - Commit group: merge-source-mark
- [x] T17.6 Refuse `--human-notes` with `INVALID_INPUT` when the change puts no live entry into a status that needs the human, and refuse an empty object in `HumanNotes::parse`; tests for `move-entries`, `status set`, and `status remove` without `--move-to` (review 6101549984 Low on `workflow.rs:827` and `:700`; FR-047). <!-- commit: c3769bc9908378718e2cab18c94f43e833e41f26 -->
  - Task dependencies: T17.5
  - Commit group: human-notes-unused
- [x] T17.7 User Manual Verification <!-- commit: c3769bc9908378718e2cab18c94f43e833e41f26 -->

- Phase completion commit: `c3769bc9908378718e2cab18c94f43e833e41f26`

## Phase 18: Review remediation 4, sessions, instructions, and output

- Phase dependencies: P16

### Outcome

The rest of review 6101552819's round 4 findings are fixed, one commit per finding, test-first. Manual verification: `task check` passes on the phase tree, and each finding's reproduction behaves as its fix describes.

- [x] T18.1 Refuse `session start` with `SESSION_EXISTS` while a deleted session holds the name, ignoring case, naming it and saying to restore it or pick another name; refuse `session restore <name>` with `INVALID_INPUT` when several deleted sessions hold that exact name, listing each one's deletion time in `details.deleted`, and add `--deleted-at <time>` to pick one; reword the live-name refusal of `session restore` to say to close and delete that session, then restore with `--deleted-at`; pin the flag in the contract and the skill; tests follow each refusal's advice to the end, including a database that already holds two deleted sessions of one name (review 6101552819 Medium on `session.rs:188`; FR-014, AC-067). <!-- commit: 9278a1ab5e34a73e896aa3958d3187b94ef48f09 -->
  - Task dependencies: none
  - Commit group: deleted-session-names
- [x] T18.2 Accept `instructions ack` for a close instruction only while it is pending, that is, after a `session close` refused over it stored it, removing the no-row close path; the refusal says to run `session close`; amend ADR 0006 and the skill's Closing a session section; tests: ack right after start refused, ack after a close refused with `SESSION_NOT_EMPTY` refused, ack after the close refused over it succeeds and the close then succeeds (review 6101552819 Low on `instruction.rs:970`; FR-016, FR-017, AC-068). <!-- commit: acfe8fb56373d37744c949a43162cc81a13a600d -->
  - Task dependencies: none
  - Commit group: close-ack-pending
- [x] T18.3 Correct the `output.rs` doc comment and add an Amended note to ADR 0004 for FR-010: the Rust runtime reopens a closed descriptor 1 on `/dev/null`, so a closed standard output can't be detected; the command succeeds and its output is lost (review 6101552819 Low on `output.rs:151`; FR-010). <!-- commit: a31d084c2fc5c4510f888283cdc3163aba3d8140 -->
  - Task dependencies: none
  - Commit group: closed-stdout-docs
- [x] T18.4 In text mode, write the refusal to standard error even when writing the notices to standard output fails, then report the output failure and exit 1; test with a read-only standard output and a notice due (review 6101552819 Low on `output.rs:114`; FR-010, AC-013). <!-- commit: 0cfdaf15047ad968d7efa10ccfd5958f220ddee3 -->
  - Task dependencies: T18.3
  - Commit group: refusal-after-notice
- [x] T18.5 Refuse a `.git` symlink that doesn't resolve with `GIT_LAYOUT_INVALID`, checking for the entry with `symlink_metadata`; test with a dangling symlink (review 6101552819 Low on `detect.rs:66`; FR-015, AC-019). <!-- commit: 886062e2023a0bd3a7ada0a06e94de2f6d1aa2a7 -->
  - Task dependencies: none
  - Commit group: git-symlink
- [x] T18.6 User Manual Verification <!-- commit: 886062e2023a0bd3a7ada0a06e94de2f6d1aa2a7 -->

- Phase completion commit: `760804af0f4c2ccda81fa307edf869c9c6c45f9c`

## Phase 19: Track-level User Manual Verification

### Outcome

The complete track, including review remediations 1 to 4, is verified against the approved specification and acceptance criteria: `task check` passes on the final head, and the strict loop still works with the remediated rules.

- [x] T19.1 User Manual Verification <!-- commit: ab4f22806f01bfcead54b0ce617276fc8efc7f9a -->

- Phase completion commit: `ab4f22806f01bfcead54b0ce617276fc8efc7f9a`

## Phase 20: Review remediation 5

- Phase dependencies: P19

### Outcome

The two Low findings of review cycle 2 (`bugs/review-2.md`, review 6101788789 of the round 4 fix range) are fixed, each in its own `fix:` commit with a test that fails before the fix: the deleted-session advice names an exact `--deleted-at` when the session's name is shared, and it ends by hiding the restored session again. Manual verification: `task check` passes, and each finding's reproduction follows the advice to the end.

- [x] T20.1 Give each item of `details.deleted_sessions` its `deleted_at` (`{session, deleted_at}`) on `ENTRY_BLOCKED`, `ENTRY_HAS_UNFINISHED_CHILDREN`, and `ENTRY_HAS_CHILDREN`, and add `--deleted-at <time>` to the advised `session restore` whenever another deleted session shares the name; test with two deleted sessions of one name made the way the reviewer did (a database that already holds a duplicate), following the advice to the end (review 6101788789 Low on `entry.rs:1127`; FR-020, FR-023, AC-066). <!-- commit: ec6dfe328030022e5d2cfdd639bcc113a0c10cdc -->
  - Task dependencies: none
  - Commit group: deleted-session-handle
- [x] T20.2 End the deleted-session advice with "then hide it again with `ornotes session delete <session> --reason <text>`"; the AC-066 sequence tests run that step and check that the session is hidden again and the taken-over entry stays in the acting session (review 6101788789 Low on `entry.rs:1101`; FR-020, FR-023, AC-066). <!-- commit: 6085b13261c54f430889feb34f921176b378d5db -->
  - Task dependencies: T20.1
  - Commit group: deleted-session-rehide
- [x] T20.3 User Manual Verification <!-- commit: 6085b13261c54f430889feb34f921176b378d5db -->

- Phase completion commit: `6085b13261c54f430889feb34f921176b378d5db`

## Phase 21: Track-level User Manual Verification

### Outcome

The complete track, including review remediations 1 to 5, is verified against the approved specification and acceptance criteria: `task check` passes on the final head, and the strict loop still works with the remediated rules.

- [x] T21.1 User Manual Verification <!-- commit: 6085b13261c54f430889feb34f921176b378d5db -->

- Phase completion commit: `6085b13261c54f430889feb34f921176b378d5db`

## Approval

Pending the owner's single approval of the specification and this plan.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
