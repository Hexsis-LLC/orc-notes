# Revision 4: retro-findings

- Source status: in_progress
- Target status: in_progress
- Base commit: dbfc11a5f51aa4324b88dd9a32a992e31ec3b4d7
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 4
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

The orchestrator relayed PR #87's second review round at dbfc11a (one Medium, twelve Low) under the owner's standing approval, with a ruling within the owner's design: print first, then answer, so `session check --have-all` needs a plain `session check` since the check came due. Key `blocker_finished` on when a blocker actually finished; keep a settled item's details; offer parking for an overdue entry with no next step; carry the honesty test in `session check`'s own text; order `--for` refusals after `CONTEXT_CHECK`; refuse a removed `--missing` instruction as not found; type `session.check`'s answer; and fix the stale comments, help, and ADR 0019.

## Proposed artifact changes

- `spec.md`: revision 4. FR-122 to FR-124 note their revision; new FR-127 (a blocker's finish time), FR-128 (a settled item keeps its details), FR-129 (parking an overdue entry with no next step), FR-130 (`session check`'s honesty text and print-before-`--have-all`), and FR-131 (a removed `--missing` instruction, and the typed answer), with AC-039 to AC-042.
- `plan.md`: revision 4. Phase 14's tasks and phase carry their commit markers from execution 2026-12-02T04-16-32-528Z. A new Phase 15, "Review round 2 remediation", holds T15.1 (checkpoint), T15.2 (the context check), T15.3 (docs), and its manual verification, each in a fresh commit group; the track-level verification becomes Phase 16 (T16.1).
- `learning.md`: the memory block and seed name spec and plan revision 4; phase history unchanged.
- `dependency-context.json`: spec and plan revision 4; no dependencies.
- `state.json`: track revision 4.

## Affected work and provenance

Phases 1 to 14 stay complete with their verified commits. Parts of Phases 6, 13, and 14 are corrected by Phase 15's additive commits; no history is rewritten or reverted. Execution 2026-12-02T04-16-32-528Z is superseded; a new execution starts for the revised graph with the same modes (track approval, sequential).

## Review and verification impact

The track wasn't ready for review. Phase 15 ends with its own manual verification; Phase 16's track-level verification needs the orchestrator or the owner.

## Cascading dependency impact

No track depends on `retro-findings`. `sync-service` phase 3 carries the `session.check` operation and leaves the session's print record out: reseed-only.

## Recovery evidence

- Previous execution graph: 7036d7f91a0b383823d7c7c13259e206d4095f9d63f62b21c57b0301c284ea75
- Previous execution plan commit: fae3ea3a45fd88e16b2b2d2ef3caaf93a95db338

## Approval

Approved by the orchestrator under the owner's standing approval, as relayed on 2026-12-02 ("my approval of the digest is given here under the owner's standing approval").
