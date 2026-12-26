# Plan: Reduce agent friction at checkpoints and in everyday writes

- Track: `agent-friction`
- Spec revision: 4
- Plan revision: 5
- Status: proposed

The track declares no Cadre dependency. Each delivery phase reaches `main` in its own pull request, which the orchestrator merges with a merge commit, never a squash, so every commit Cadre records stays reachable. Phase 1 runs on the branch `feat/reduce-agent-friction` in this checkout. Phase 2 starts from `main` once phase 1's pull request has merged, on `feat/reduce-agent-friction-p2`; if it must start sooner, it stacks on phase 1's branch and is retargeted at `main` when that merges. Phase 3 starts from `main` once phase 2's pull request and sync phase 6's ([#206](https://github.com/Hexsis-LLC/orc-notes/pull/206)) have merged, on `feat/reduce-agent-friction-p3`. A branch takes `main` by merging it, never by rebasing.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`, and never point anything at `https://orc.ex3.dev`. Every try-out and test uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`; sync tests start the service in process. Never run `task app:dev` or `scripts/release/dry-run.sh`, never open anything on the owner's desktop, and never take a screenshot of it.
- Every tool comes from asdf through `.tool-versions`.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and asserts only what its name says. Write each test first and see it fail. Before adding a test beside others, search the tests for the names of its neighbours and run every file that names them.
- Before each push, run the affected checks: the touched crates' tests (the desktop crate only through `scripts/test-desktop.sh`, should it be touched), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, Prettier on touched docs (`task fmt`), and `scripts/check-names.sh` after `git add`. CI runs `task check`; read its conclusion at the head with `gh` before calling a pull request ready, and fix until it is green.
- If PR #206 has merged when a phase starts, merge `main` first and build on its replay. Phases 1 and 2 change no schema; phase 3's one step waits for #206 (NFR-004). Should any other schema change turn out to be needed, stop and revise the spec.
- Every User Manual Verification is the agents' to run, headless and with test data ([decision](../../../docs/product-decisions.md#let-agents-run-every-check-headless-never-the-owner)); a part no agent can reach is recorded as not checked.

## Phase 1: Checkpoint load

- Phase dependencies: none

### Outcome

Settling a checkpoint prints only what it settled and a count of what's left; one `checkpoint settle` records friction and settles its item; one `log add` can give its entry a new next step, and the drift refusal offers it; and the context check's refusal prints the standing instructions and counts as the print, so `--have-all` answers it next. The skill and the docs say so, and the two new body versions sync.

- [x] T1.1 Test first, in `crates/orcnotes`: `checkpoint settle`'s text output of FR-001 (`commands/checkpoint.rs`'s `remaining`), using `checkpoint::pending_line` for the next item, with its JSON unchanged; update the existing tests that read the old list so each still asserts only what its name says (FR-001, AC-001). <!-- commit: d4451907a23d7f37d49e1880d0c18c706c36ec1b -->
  - Task dependencies: none
  - Commit group: settle-output
- [x] T1.2 Test first: `checkpoint settle --friction-kind --friction-key [--friction-note]` in `cli.rs`, the core's `checkpoint::settle` recording each occurrence through `friction`'s own add before it settles, in one transaction, with the checks and write counts of FR-004 and `Friction due:` in the output; the refusals of FR-002 and FR-003; the friction item's `settle` and `alternatives` of FR-005; a test that runs the new alternative as given (`actionable-refusals`); `checkpoint.settle` body version 2 in `sync/operation.rs` and `operations/map.rs`, written only with friction, with readers of both versions; contract pins for the flags (FR-002 to FR-005, AC-002, AC-003). <!-- commit: f9e370973f6b7fe7fbdb6005588f9e60efabb55f -->
  - Task dependencies: none
  - Commit group: friction-settle
- [x] T1.3 Test first: `log add --next-step --next-by` with exactly one `--entry` (FR-006), through the core's `log` and `next_step` functions in the line's transaction, the line left out of the entry's drift; every rule and skip of FR-007, the drift and overdue skips going through the existing path for a write that gives its subject a new next step (`scope-guards-to-the-change`); the JSON `next` of the changed entry; `ENTRY_DRIFTING`'s new first advice for a one-entry `log add`, with a test that runs it (FR-008); `log.add` body version 2, written only with a next step, with readers of both versions; contract pins (FR-006 to FR-008, AC-004, AC-005). <!-- commit: eac362cc2a77bd90c9c9dc46fba343dd980b5afc -->
  - Task dependencies: none
  - Commit group: log-next-step
- [x] T1.4 Test first: the `CONTEXT_CHECK` refusal printing the session's state and each standing instruction's ID and first five words as plain `session check` does, recording the print in the machine-local check-prints record after the refused write rolls back, on every refusal, a repeated one included, naming `--have-all`, `--missing`, and `--reload`, with `details.instructions` in JSON; a test that runs `session check --have-all` straight after the refusal, then the write; a test that runs the `--reload` form, then the write; and a test that `--have-all` is still refused after a write that came after the refusal (FR-009, AC-006). <!-- commit: 137fe99a493d4a6d04897e0a5fd7db5c9bfad83b -->
  - Task dependencies: none
  - Commit group: context-check-advice
- [x] T1.5 Two machines on an in-process sync service: a `checkpoint settle` with friction and a `log add --next-step` written on one replay on the other with the same occurrences, settlement, line, and next step; a body version 1 of each still replays (NFR-003, AC-011). <!-- commit: 24036f23b68d7ad6b1733476f1e2a9162b8b1482 -->
  - Task dependencies: T1.2, T1.3
  - Commit group: sync-replay
- [x] T1.6 Update `skills/orcnotes/SKILL.md` (Checkpoints, Friction, Session log, Drift, After compaction, the order of refusals where it names these commands) and its tests; `docs/development/cli.md`; `docs/product/overview.md` where it describes settling or logging; ADR 0019 with a dated note for the two body versions; and ADR 0022 with a dated note that the `CONTEXT_CHECK` refusal counts as the print. Run the agreement search over `docs/`, the skill, and `.cadre/product.md` for the commands changed, and record its result in the learning. Run `task fmt` (FR-017). <!-- commit: 796ba70c87b29c3056385b50558f781bc47b6f97 -->
  - Task dependencies: T1.1, T1.2, T1.3, T1.4
  - Commit group: p1-skill-docs
- [x] T1.7 Run `task bench` and the affected checks, push, and open the phase's pull request to `main`, saying what was and wasn't checked. Read CI's `task check` conclusion at the head with `gh` and fix until it is green (NFR-001, NFR-002, AC-012). <!-- commit: 7db9e1eb915f0d01cdf1f08cef740f587544270d -->
  - Task dependencies: T1.5, T1.6
  - Commit group: p1-pull-request
- [x] T1.8 User Manual Verification <!-- commit: 7db9e1eb915f0d01cdf1f08cef740f587544270d -->

- Phase completion commit: `7db9e1eb915f0d01cdf1f08cef740f587544270d`

## Phase 2: Paper cuts

- Phase dependencies: P1

### Outcome

A move no transition allows names the path and the command that adds the transition; the human-step refusal quotes the agent's step; the human-note refusal says how to keep the note; and `entry list --text` finds entries by what their next step, checklist, and log lines say, by `#<n>` as a number, with where each matched and how many finished entries match too.

- [x] T2.1 Test first: `TRANSITION_NOT_ALLOWED`'s shortest path over the workflow's transitions, its commands with the flags each move needs, `details.path` and `details.add_transition`, and the add command when there's no path; tests that run the add command, then the move, and the path's commands with real values (FR-010, AC-007). <!-- commit: afd7ebf21bfa322475230119f802d2341b692c36 -->
  - Task dependencies: none
  - Commit group: transition-advice
- [x] T2.2 Test first: `HUMAN_STEP_NEEDS_HUMAN_STATUS` quoting the given `--next-step`, shell-quoted, on every path that gives one (`entry next`, `entry edit`, `entry status`, `entry workflow`, `entry restore`, `entry reopen`), with a test whose step holds a quote (FR-011, AC-008). <!-- commit: d57a02dcc4276fe714bb6c01f18224d017b14ca0 -->
  - Task dependencies: none
  - Commit group: human-step-advice
- [x] T2.3 Test first: `HUMAN_NOTE_REQUIRED`'s advice for a body change, and a test that runs its two commands and checks the note is unchanged and the body appended (FR-012, AC-009). <!-- commit: 81131ee5563967712d954fc2bc3bd0aadc926e23 -->
  - Task dependencies: none
  - Commit group: human-note-advice
- [x] T2.4 Test first, in `orcnotes-core` and the CLI: `entry list --text` over next steps, checklist items, and naming log lines (FR-013); the `#<n>` whole-number match with `GLOB` (FR-014); `matched in:` and `matched_in` (FR-015); `finished_matches` and its line (FR-016); contract pins; and a bench case of 5,000 log lines (NFR-001, AC-010). <!-- commit: b579b8595162131a563887bea824f426c4319ffd -->
  - Task dependencies: none
  - Commit group: text-search
- [x] T2.5 Update the skill (Workflows, Next steps, Human notes, Entries) and its tests, `docs/development/cli.md`, and `docs/product/overview.md`; run the agreement search and record it in the learning; run `task fmt` (FR-017). <!-- commit: c0091c3001c9ee6a7143badacc694643c630e5e3 -->
  - Task dependencies: T2.1, T2.2, T2.3, T2.4
  - Commit group: p2-skill-docs
- [x] T2.6 Run `task bench` and the affected checks, push, and open the phase's pull request to `main`, saying what was and wasn't checked. Read CI's `task check` conclusion at the head with `gh` and fix until it is green (NFR-001, NFR-002, AC-012). <!-- commit: 9a000ec956f6e25d395f0029f52fb6a51fae561b -->
  - Task dependencies: T2.5
  - Commit group: p2-pull-request
- [x] T2.7 User Manual Verification <!-- commit: 9a000ec956f6e25d395f0029f52fb6a51fae561b -->

- Phase completion commit: `9a000ec956f6e25d395f0029f52fb6a51fae561b`

## Phase 3: The owner's answers of 2026-12-14

- Phase dependencies: P1, P2

### Outcome

A log line can declare that it promises nothing, and a declared `log add` goes through an open checkpoint; an agent can confirm a still-right next step with a note to restart its drift count; and progress can be appended to a needs-human entry while saying its note still holds. One schema step and three body versions carry them, after sync phase 6, and they sync between machines.

- [x] T3.1 Gate: check with `gh` that #206 has merged on `main`, merge `main` into `feat/reduce-agent-friction-p3`, and read the latest schema number on `main` and the latest body version of `log.add`, `entry.next`, and `entry.edit`. If #206 hasn't merged, stop and report to the orchestrator. Record the number and versions taken in the phase learning (NFR-004). <!-- commit: dfe6b487d97e9875b8a902a6a2a2a297ef400554 -->
  - Task dependencies: none
  - Commit group: p3-gate
- [x] T3.2 Test first, in `orcnotes-core`: the schema step of FR-024 adding `log_lines.no_promise` and `entry_versions.human_note_unchanged` at the next free number, with its backup; tests that a database at the schema before migrates with every existing line and version reading false; the step in `sync/snapshot.rs` and a test that a workspace snapshot from the schema before arrives; the machine-share step left empty (FR-024, AC-016). <!-- commit: 3100fa910476751bcc0f5b4e22c433fa8b8ea2a1 -->
  - Task dependencies: T3.1
  - Commit group: p3-schema
- [x] T3.3 Test first: `log add --no-promise` (FR-018), kept on the line, refused with `--follow-up`, shown as `(no promise)` and `no_promise` in JSON; checkpoints raising no `log_line` item for a declared line; a declared `log add`, with or without `--next-step`, going through `CHECKPOINT_PENDING` and meeting every other hold, while an undeclared one stays held (FR-019, `scope-guards-to-the-change`); `GOES_THROUGH` and `pending_error`'s list updated; `log.add`'s next body version with `no_promise`, written only with it, and readers of every version; contract pins (FR-018, FR-019, FR-025, AC-013). <!-- commit: a3121e16174501cb24e7aad7325720452daff3f6 -->
  - Task dependencies: T3.2
  - Commit group: p3-no-promise
- [x] T3.4 Test first: `entry next --still-current --note` (FR-020) writing a `next_step_confirmed` version with the note as its reason and restarting the drift count and staleness clock, the next step's text, owner, and revisit time unchanged; its exits 2 without `--note` and with `--next-step`, `--next-by`, or `--revisit`; the rules and skips of FR-021, settling a pending `drifting` or `next_step_stale` item as `resolved`; the exact repeat with `"changed": false`; `next step confirmed: <note>` in history and changes; `ENTRY_DRIFTING`'s advice and the `drifting` item's alternatives offering it, with a test that runs each as given (`actionable-refusals`); `entry.next` body version 3 with `still_current`, and readers of every version; contract pins (FR-020, FR-021, FR-025, AC-014). <!-- commit: 43910379f02f5ae20b66c916caff24362d809452 -->
  - Task dependencies: T3.2
  - Commit group: p3-still-current
- [x] T3.5 Test first: `entry edit --append --human-note-unchanged` on an entry in a status that needs the human (FR-022), the note unchanged and the version recording `human_note_unchanged`; its `INVALID_INPUT` refusals with a body, clear-body, or human-note flag, without `--append`, and on an entry in another status; `human note kept` in history and the JSON field; `HUMAN_NOTE_REQUIRED`'s advice for an `--append` giving the new form first, with a test that runs it (FR-023); `entry.edit` body version 2, and readers of both versions; contract pins (FR-022, FR-023, FR-025, AC-015). <!-- commit: c7d3c5f2fa2f61d99d9798199162739a71fcca12 -->
  - Task dependencies: T3.2
  - Commit group: p3-human-note-unchanged
- [x] T3.6 Two machines on an in-process sync service: a `log add --no-promise`, an `entry next --still-current`, and an `entry edit --append --human-note-unchanged` written on one replay on the other with the same declaration, confirmation, and kept note, the drift count restarting where it replays; the earlier body versions of each still replay (FR-025, NFR-003, AC-016). <!-- commit: 2147288ea90d05a49d0a94100911204da66e32a9 -->
  - Task dependencies: T3.3, T3.4, T3.5
  - Commit group: p3-sync-replay
- [x] T3.7 Check that the desktop app's version views show a `next_step_confirmed` version and a kept human note readably; if they don't, make them, with the desktop crate's tests run through `scripts/test-desktop.sh` and `svelte-autofixer` on every touched component (FR-020, FR-022). <!-- commit: 49dc1481149ee9f417120dfa56735daa864fe844 -->
  - Task dependencies: T3.4, T3.5
  - Commit group: p3-desktop-views
- [x] T3.8 Update `skills/orcnotes/SKILL.md` (Session log, Checkpoints, Next steps, Drift, Human notes, the order of refusals) and its tests; `docs/development/cli.md`; `docs/product/overview.md`; ADR 0019 with a dated note for the three body versions; and ADR 0002 with a dated note for the schema step. Run the agreement search over `docs/`, the skill, and `.cadre/product.md` for the commands changed, and record its result in the learning. Run `task fmt` (FR-017). <!-- commit: 2c5e09de32e83980f01b1395e8e504653c03895b -->
  - Task dependencies: T3.3, T3.4, T3.5, T3.6, T3.7
  - Commit group: p3-skill-docs
- [x] T3.9 Run `task bench` and the affected checks, push, and open the phase's pull request to `main`, saying what was and wasn't checked. Read CI's `task check` conclusion at the head with `gh` and fix until it is green (NFR-001, NFR-002, AC-012). <!-- commit: dc8fba97fe2fd18a71bd41487c46ee40ab1f865c -->
  - Task dependencies: T3.8
  - Commit group: p3-pull-request
- [x] T3.10 User Manual Verification <!-- commit: dc8fba97fe2fd18a71bd41487c46ee40ab1f865c -->

- Phase completion commit: `dc8fba97fe2fd18a71bd41487c46ee40ab1f865c`

## Phase 4: Track-level User Manual Verification

### Outcome

The agents verify the complete track against the approved specification and acceptance criteria, headless and with test data.

- [x] T4.1 User Manual Verification <!-- commit: 47526da6cdae12b7e86663de86769a5bbeb34624 -->

- Phase completion commit: `47526da6cdae12b7e86663de86769a5bbeb34624`

## Phase 5: Review remediation 1, an overdue confirmation and the drift wording

- Phase dependencies: P4

### Outcome

Review cycle 1's two bugs (`bugs/review-1.md`) are fixed. `entry next --still-current` with nothing to confirm counts as a check of an overdue entry, as a repeat of `entry next` does, so it writes a `touched` version and the session's other writes go through. The drift wording says the count runs from when the next step last changed or was confirmed, in the refusals, the glossary, the skill, and the overview. This phase starts from `main` on its own branch and merges through its own pull request with a merge commit.

Manual verification:
- BUG-001's reproduction, on temporary data: after `--still-current` on the overdue e1, `entry edit e2` succeeds, and the same command on an entry that isn't overdue still gives `changed: false`;
- BUG-002's reproduction: the refusal after a confirmation and three more lines says "since its next step last changed or was confirmed";
- the touched crates' tests pass, and CI's `task check` is green at the pull request's head.

- [x] T5.1 Test first, Given/When/Then with `gwt-tester`, in `crates/orcnotes`: given an overdue entry whose next step isn't stale, when `entry next --still-current --note` runs, then its latest version's changed field is `touched` with the note as its reason, and the session's next write to another entry isn't refused with `ENTRIES_OVERDUE`; given an entry that isn't overdue, the repeat still exits 0 with `changed: false` and writes no version. Then, in `orcnotes-core`'s `entry::confirm_next_step`, call `check_if_overdue` with the note in the repeat case before returning `NO_CHANGE`. Add one sentence to the skill's Next steps section saying that on an overdue entry with nothing to confirm, `--still-current` counts as a check, as a repeat of `entry next` does, with a `skill_text` test (BUG-001, `still-current-overdue-repeat`, FR-021). <!-- commit: 27fca361548ea003a03770260614f1a8428069ac -->
  - Task dependencies: none
  - Commit group: still-current-overdue
- [x] T5.2 Test first, Given/When/Then: a `log add --entry` refused after a confirmation and three more lines says the count runs since the entry's next step last changed or was confirmed. Then change the wording in `crates/orcnotes-core/src/drift.rs`'s one-entry and several-entry `ENTRY_DRIFTING` messages, `GLOSSARY.md`'s **Drift**, the opening of the skill's Drift section, and `docs/product/overview.md`'s drift bullet. Update each test that pins the old message so it still asserts only what its name says, and run `task fmt` (BUG-002, `drift-wording-after-confirmation`, FR-017, FR-020). <!-- commit: cd32982e457dbc614088d285fdc2c281984213b2 -->
  - Task dependencies: none
  - Commit group: drift-wording
- [x] T5.3 Run the affected checks: the `orcnotes-core` and `orcnotes` tests these tasks touch, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, and `scripts/check-names.sh` after `git add`. Push, open the phase's pull request to `main` saying what was and wasn't checked, read CI's `task check` conclusion at its head with `gh`, and fix until it is green. <!-- commit: 5e68c430f73396aea0bd3e08e04ef386d1af2cfb -->
  - Task dependencies: T5.1, T5.2
  - Commit group: p5-pull-request
- [x] T5.4 User Manual Verification <!-- commit: 5e68c430f73396aea0bd3e08e04ef386d1af2cfb -->

- Phase completion commit: `5e68c430f73396aea0bd3e08e04ef386d1af2cfb`

## Phase 6: Track-level User Manual Verification

### Outcome

The agents verify the complete track again, after review remediation 1, against the approved specification and acceptance criteria, headless and with test data, as Phase 4 did: each AC in its own new workspace on temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, with `target/debug/orcnotes` built from `main` after Phase 5's merge, the two reproductions in `bugs/review-1.md` now giving the approved results, and CI's `task check` green at that head.

- [x] T6.1 User Manual Verification <!-- commit: 87a4ab5b5a4f41ce48a4e913df24d31094636366 -->

- Phase completion commit: `87a4ab5b5a4f41ce48a4e913df24d31094636366`

## Approval

Pending: the orchestrator approves on the owner's behalf under the owner's standing rules.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
