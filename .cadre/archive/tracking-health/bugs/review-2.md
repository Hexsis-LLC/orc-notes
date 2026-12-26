# Review Bugs: tracking-health @ 2026-11-29

- Review cycle: 2
- Status: approved
- Reviewed commit range: `fec87d03e1650acbba10352982db5c767f317762..8e4856f8e79c1f544cb50341ac18564ac8165a18`

Main's Autonomous review of the cumulative track after remediation cycle 1, with two read-only passes: the code fixes, and the skill, docs, contract, and coverage. Every cycle-1 finding is resolved, except an edge of BUG-002, reopened under its ID. There are no High or Medium findings. The repository's review rule fixes Lows before merge in one push, with no further round.

## BUG-016: The follow-up refusal's advice leaves out `--reason` when the target status itself requires one

- Finding ID: `follow-up-needs-human-advice-unfollowable`
- Severity: Low
- Evidence: `crates/ornotes-core/src/log.rs:282` (the `reason` flag is computed only from the lead-in statuses) and the `(true, false)` branch at `:309`.
- Impact: when no status without the human leads directly into the target, and the target requires a reason, the advised `ornotes entry status <id> <status> --human-note-file …` has no `--reason` and is refused with `REASON_REQUIRED`, so the advice of BUG-002 doesn't work as written in that case.
- Reproduction: workflow `esc` with `open` (to do), `review` (needs the human), `escalated` (needs the human, requires a reason), `done`; transitions `open -> review`, `review -> escalated`, `any -> done`; `log add … --follow-up-workflow esc --follow-up-status escalated`, then following the advice ends in `REASON_REQUIRED`.
- Approved remediation acceptance criteria: the advice adds `--reason <text>` when the target status requires a reason or any lead-in move does; a test with that workflow follows the advice to the target status.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-017: `NEXT_STEP_REQUIRED` advice on status, workflow, and restore leaves out `--session`

- Finding ID: `next-step-required-advice-no-session`
- Severity: Low
- Evidence: `crates/ornotes-core/src/entry.rs:1661`, `:1807`, `:2612` through `next_step::check_for_target`.
- Impact: the advised `ornotes entry status e1 waiting --next-step <text> --next-by <owner>` fails with `SESSION_REQUIRED` as written.
- Reproduction: `entry status e1 waiting --session s1` on an entry moving into an unfinished status; run the advice as written.
- Approved remediation acceptance criteria: the advice of all three refusals includes `--session <name>` with the acting session; a test runs the advice as written.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-018: `ENTRIES_OVERDUE` advice doesn't name `entry next` for an entry with no next step or one that drifts

- Finding ID: `entries-overdue-advice-omits-entry-next`
- Severity: Low
- Evidence: `crates/ornotes-core/src/staleness.rs:188`.
- Impact: for an overdue entry with no next step, or one that drifts, the advised `entry touch` is refused, so the agent reaches `entry next` only through a second refusal.
- Approved remediation acceptance criteria: the refusal names `ornotes entry next <entry> --next-step <text> --next-by <owner> --session <name>` first for each such entry; a test.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-019: Two incomplete statements in the skill and docs

- Finding ID: `skill-settle-text-gaps`
- Severity: Low
- Evidence: `skills/ornotes/SKILL.md:190` and ADR 0010's `open_fog` settle row; `skills/ornotes/SKILL.md:246` and `docs/development/cli.md:48`.
- Impact: moving a fog item to another session also settles its `open_fog` item, which neither says; the upgrade text says the first checkpoint raises `next_step_missing` for every unfinished entry with no next step, but an overdue one raises `overdue` (also settled with `entry next` first).
- Approved remediation acceptance criteria: both statements match the code.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.
