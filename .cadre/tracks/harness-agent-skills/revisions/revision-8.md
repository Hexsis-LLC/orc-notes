# Revision 8: harness-agent-skills

- Source status: planned
- Target status: planned
- Base commit: 6d2cd9ccf6f42a19ea7d8e122b2b345879c6a9cc
- Previous track revision: 7
- New track revision: 8
- Previous spec revision: 7
- New spec revision: 8
- Previous plan revision: 7
- New plan revision: 8
- Revision commit: pending

## Requested change

The orchestrator asked, on 2026-12-27, to bring the track up to date before building: check the vendors' pages again, check the decisions and ADRs since 2026-12-14, bring Windows and issues #230 and #351 in, cover machines on 0.10.0 or older, and cut what no person or agent would meet in ordinary use. The owner's answers Q1 to Q11 stay whole.

## Proposed artifact changes

- `spec.md` (revision 8), rewritten about a quarter shorter, with the section on Q1 to Q11 unchanged:
  - Added: Windows folders and the home found there (FR-002, #351); a `HOME` that contains the account's home is refused (FR-025, #230); older machines (FR-008); naming the skill in Codex, which stopped giving the model descriptions in 0.176.0 (FR-042); the harness `--harness` names on `session resume` (FR-022); the refusals' order (FR-024); known limits.
  - Cut: path rules for folders that don't exist, replaced by requiring that they exist; merging entries by canonical path; Grok Build's extra entries when a variable moves a folder; `skills status --harness`; `task app:dev`'s precondition with its toolchain and pnpm exports, replaced by the development build refusing Settings' three skill actions.
  - Kept: a foreign file is never overwritten or removed, no write through a link, no downgrade, and tests stay out of the real home.
- `plan.md` (revision 8): three pull requests in place of four, the last two side by side, then the track-level verification. It names the tests that must run on Windows. The start conditions are met, so their task goes.
- `learning.md`, `dependency-context.json`, `state.json`: revision counters, and the pattern's relevance table in step with the spec.

## Affected work and provenance

None. The track is `planned`, with no execution and no completed task.

## Review and verification impact

Agents run every check, as before. Acceptance criteria marked W must also pass in CI's Windows job, and the installer's check runs only on GitHub's runner.

## Cascading dependency impact

None. No track depends on `harness-agent-skills`, and it declares no Cadre dependency.

## Approval

Pending.
