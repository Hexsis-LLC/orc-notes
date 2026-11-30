# Revision 17: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 1c7e3c64ad4f6840bf13ca1a0f26e2ad871963d6
- Previous track revision: 16
- New track revision: 17
- Previous spec revision: 14
- New spec revision: 14
- Previous plan revision: 16
- New plan revision: 17
- Revision commit: pending

## Requested change

Review round 2 of PR #22 (review 6104159218, L3) found that two plan lines still claim NFR-005 hand timings that weren't taken, even with revision 16's note above them:

- T9.3, still checked, says "check the list, filter, and map interaction targets by hand".
- Phase 9's manual-verification line says that hand check "is recorded in the handoff".

The orchestrator approved the fix under standing rule 2: add a revision-16 note to each, so neither claims timings that weren't taken.

## Proposed artifact changes

- **plan.md (revision 17):**
  - T9.3 gains a note: only the debug-build launch timing was taken, which doesn't count towards the interaction targets, and the three targets are timed in T10.1.
  - The Phase 9 manual-verification line gains the same note.
  - T9.3's title, dependencies, commit group, and commit marker are unchanged.
- **learning.md, dependency-context.json:** plan revision 17. The spec stays at revision 14, and the pattern seed still applies unchanged.
- **state.json:** track revision 17, and the status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T18-07-41-758Z` is at a quiescent boundary: no worker runs, Phases 1 to 9 are complete, and T10.1 is blocked on the first Homebrew release (#46). It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task and phase keeps its commit and evidence, and nothing is reverted.

## Review and verification impact

No Cadre review cycle exists. Nothing about verification changes: T10.1 still times NFR-005's three targets on the release build.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none.

## Approval

The orchestrator approves this revision under standing rule 2, as the fix for review 6104159218's L3.
