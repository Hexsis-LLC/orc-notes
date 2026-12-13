# Plan: Reduce agent friction at checkpoints and in everyday writes

- Track: `agent-friction`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

The track declares no Cadre dependency. Each delivery phase reaches `main` in its own pull request, which the orchestrator merges with a merge commit, never a squash, so every commit Cadre records stays reachable. Phase 1 runs on the branch `feat/reduce-agent-friction` in this checkout. Phase 2 starts from `main` once phase 1's pull request has merged, on `feat/reduce-agent-friction-p2`; if it must start sooner, it stacks on phase 1's branch and is retargeted at `main` when that merges. A branch takes `main` by merging it, never by rebasing.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`, and never point anything at `https://orc.ex3.dev`. Every try-out and test uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`; sync tests start the service in process. Never run `task app:dev` or `scripts/release/dry-run.sh`, never open anything on the owner's desktop, and never take a screenshot of it.
- Every tool comes from asdf through `.tool-versions`.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and asserts only what its name says. Write each test first and see it fail. Before adding a test beside others, search the tests for the names of its neighbours and run every file that names them.
- Before each push, run the affected checks: the touched crates' tests (the desktop crate only through `scripts/test-desktop.sh`, should it be touched), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, Prettier on touched docs (`task fmt`), and `scripts/check-names.sh` after `git add`. CI runs `task check`; read its conclusion at the head with `gh` before calling a pull request ready, and fix until it is green.
- If PR #206 has merged when a phase starts, merge `main` first and build on its replay. Should a schema change turn out to be needed, stop and revise the spec (NFR-004).
- Every User Manual Verification is the agents' to run, headless and with test data ([decision](../../../docs/product-decisions.md#let-agents-run-every-check-headless-never-the-owner)); a part no agent can reach is recorded as not checked.

## Phase 1: Checkpoint load

- Phase dependencies: none

### Outcome

Settling a checkpoint prints only what it settled and a count of what's left; one `checkpoint settle` records friction and settles its item; one `log add` can give its entry a new next step, and the drift refusal offers it; and the context check's refusal names `--reload`. The skill and the docs say so, and the two new body versions sync.

- [ ] T1.1 Test first, in `crates/orcnotes`: `checkpoint settle`'s text output of FR-001 (`commands/checkpoint.rs`'s `remaining`), using `checkpoint::pending_line` for the next item, with its JSON unchanged; update the existing tests that read the old list so each still asserts only what its name says (FR-001, AC-001).
  - Task dependencies: none
  - Commit group: settle-output
- [ ] T1.2 Test first: `checkpoint settle --friction-kind --friction-key [--friction-note]` in `cli.rs`, the core's `checkpoint::settle` recording each occurrence through `friction`'s own add before it settles, in one transaction, with the checks and write counts of FR-004 and `Friction due:` in the output; the refusals of FR-002 and FR-003; the friction item's `settle` and `alternatives` of FR-005; a test that runs the new alternative as given (`actionable-refusals`); `checkpoint.settle` body version 2 in `sync/operation.rs` and `operations/map.rs`, written only with friction, with readers of both versions; contract pins for the flags (FR-002 to FR-005, AC-002, AC-003).
  - Task dependencies: none
  - Commit group: friction-settle
- [ ] T1.3 Test first: `log add --next-step --next-by` with exactly one `--entry` (FR-006), through the core's `log` and `next_step` functions in the line's transaction, the line left out of the entry's drift; every rule and skip of FR-007, the drift and overdue skips going through the existing path for a write that gives its subject a new next step (`scope-guards-to-the-change`); the JSON `next` of the changed entry; `ENTRY_DRIFTING`'s new first advice for a one-entry `log add`, with a test that runs it (FR-008); `log.add` body version 2, written only with a next step, with readers of both versions; contract pins (FR-006 to FR-008, AC-004, AC-005).
  - Task dependencies: none
  - Commit group: log-next-step
- [ ] T1.4 Test first: the one-line `CONTEXT_CHECK` refusal naming the `--reload` form, with a test that runs it then the refused write (FR-009, AC-006).
  - Task dependencies: none
  - Commit group: context-check-advice
- [ ] T1.5 Two machines on an in-process sync service: a `checkpoint settle` with friction and a `log add --next-step` written on one replay on the other with the same occurrences, settlement, line, and next step; a body version 1 of each still replays (NFR-003, AC-011).
  - Task dependencies: T1.2, T1.3
  - Commit group: sync-replay
- [ ] T1.6 Update `skills/orcnotes/SKILL.md` (Checkpoints, Friction, Session log, Drift, After compaction, the order of refusals where it names these commands) and its tests; `docs/development/cli.md`; `docs/product/overview.md` where it describes settling or logging; and ADR 0019 with a dated note for the two body versions. Run the agreement search over `docs/`, the skill, and `.cadre/product.md` for the commands changed, and record its result in the learning. Run `task fmt` (FR-017).
  - Task dependencies: T1.1, T1.2, T1.3, T1.4
  - Commit group: p1-skill-docs
- [ ] T1.7 Run `task bench` and the affected checks, push, and open the phase's pull request to `main`, saying what was and wasn't checked. Read CI's `task check` conclusion at the head with `gh` and fix until it is green (NFR-001, NFR-002, AC-012).
  - Task dependencies: T1.5, T1.6
  - Commit group: p1-pull-request
- [ ] T1.8 User Manual Verification

- Phase completion commit: pending

## Phase 2: Paper cuts

- Phase dependencies: P1

### Outcome

A move no transition allows names the path and the command that adds the transition; the human-step refusal quotes the agent's step; the human-note refusal says how to keep the note; and `entry list --text` finds entries by what their next step, checklist, and log lines say, by `#<n>` as a number, with where each matched and how many finished entries match too.

- [ ] T2.1 Test first: `TRANSITION_NOT_ALLOWED`'s shortest path over the workflow's transitions, its commands with the flags each move needs, `details.path` and `details.add_transition`, and the add command when there's no path; tests that run the add command, then the move, and the path's commands with real values (FR-010, AC-007).
  - Task dependencies: none
  - Commit group: transition-advice
- [ ] T2.2 Test first: `HUMAN_STEP_NEEDS_HUMAN_STATUS` quoting the given `--next-step`, shell-quoted, on every path that gives one (`entry next`, `entry edit`, `entry status`, `entry workflow`, `entry restore`, `entry reopen`), with a test whose step holds a quote (FR-011, AC-008).
  - Task dependencies: none
  - Commit group: human-step-advice
- [ ] T2.3 Test first: `HUMAN_NOTE_REQUIRED`'s advice for a body change, and a test that runs its two commands and checks the note is unchanged and the body appended (FR-012, AC-009).
  - Task dependencies: none
  - Commit group: human-note-advice
- [ ] T2.4 Test first, in `orcnotes-core` and the CLI: `entry list --text` over next steps, checklist items, and naming log lines (FR-013); the `#<n>` whole-number match with `GLOB` (FR-014); `matched in:` and `matched_in` (FR-015); `finished_matches` and its line (FR-016); contract pins; and a bench case of 5,000 log lines (NFR-001, AC-010).
  - Task dependencies: none
  - Commit group: text-search
- [ ] T2.5 Update the skill (Workflows, Next steps, Human notes, Entries) and its tests, `docs/development/cli.md`, and `docs/product/overview.md`; run the agreement search and record it in the learning; run `task fmt` (FR-017).
  - Task dependencies: T2.1, T2.2, T2.3, T2.4
  - Commit group: p2-skill-docs
- [ ] T2.6 Run `task bench` and the affected checks, push, and open the phase's pull request to `main`, saying what was and wasn't checked. Read CI's `task check` conclusion at the head with `gh` and fix until it is green (NFR-001, NFR-002, AC-012).
  - Task dependencies: T2.5
  - Commit group: p2-pull-request
- [ ] T2.7 User Manual Verification

- Phase completion commit: pending

## Phase 3: Track-level User Manual Verification

### Outcome

The agents verify the complete track against the approved specification and acceptance criteria, headless and with test data.

- [ ] T3.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending: the orchestrator approves on the owner's behalf under the owner's standing rules.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
