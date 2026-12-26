# Revision 2: prune-old-work

- Source status: in_progress
- Target status: in_progress
- Base commit: 7456531a730125ee471136ff18473ef6bf0e787c
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

Take in what phases 1 to 4 taught, settle phase 5's design against the code as it is now, and mark the finished phases done.

## Proposed artifact changes

- **Spec, as built:** what the service always keeps (FR-002), when a round starts and what it copies, and the retry and the lasting refusal (FR-005), and the gate at 0.10.0 and schema 16 (FR-006).
- **Spec, phase 5:** what a stub and a removed session keep (FR-013, FR-017), what old log lines stay (FR-014), when each machine removes (FR-015), no check across a linked project's parts (FR-016), and removed text cleared from unused space (NFR-002, AC-007). NFR-004 names two sizes and each step. AC-011 is new. Open question 2 is new, and the list of what is left out grows.
- **Design:** the owner's decision behind each rule, a stub that keeps one emptied version, removed sessions, temporary indexes, and clearing the unused space with its measured cost. "Vacuuming after a removal: not needed" goes.
- **Plan:** phases 1 to 4 are done, with their commits. Phase 5 splits in two: deleted work stays phase 5, and old log lines and settled checkpoints become phase 7. Phase 6 keeps its number. The track's verification becomes phase 8.
- **Learning and dependency context:** reassessed for the new revisions. The three patterns still apply, unchanged.

## Affected work and provenance

Phases 1 to 4 and their 14 tasks keep their IDs, titles, dependencies, commit groups, and commits. No work is in progress. The pending tasks of phases 5 and 7 are renumbered. No product commit is reverted.

## Review and verification impact

The track isn't ready for review yet, so nothing is lost there. Each remaining phase keeps its own verification, and the track's verification stays last. The current execution is superseded with its evidence, and phase 5 starts a new one.

## Cascading dependency impact

No track depends on this one.

## Approval

Pending the orchestrator's approval of the exact digest.
