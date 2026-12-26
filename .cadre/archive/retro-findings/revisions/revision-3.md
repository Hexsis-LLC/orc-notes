# Revision 3: retro-findings

- Source status: in_progress
- Target status: in_progress
- Base commit: 75927abbeb5c892c36fe4b602a054944ba26fde0
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

The orchestrator relayed the owner's redesign of 2026-12-02 under the owner's standing approval. The owner said: "Let's simplify. Let's remove hooks. Keep this only as it would work... it works for any harness, and we don't rely on a hooks API that might change. ...instead of calling it session resume... maybe it's acknowledge. The forced resume becomes a forced acknowledge..." and, of the user-level instruction block, "Remove it too", and of the design, "Yes, build it". Remove the harness hooks, `session context`, the harness-conversation binding, and the user-level instruction block; rebuild the context check as a forced acknowledgement answered with `orcnotes session check`, triggered after 25 session writes or 60 minutes of active writing.

## Proposed artifact changes

- `spec.md`: revision 3. FR-080 to FR-101, FR-103, FR-105, FR-106, FR-112, FR-114, FR-115, FR-117, NFR-007, NFR-008, and AC-019 to AC-022, AC-024, AC-025, AC-028, and AC-032 are marked removed; FR-070 to FR-076 and AC-018 are marked replaced; NFR-001 is revised. New FR-118 (the removal), FR-119 (schema and codes), FR-120 (the trigger), FR-121 (active time: each write adds the time since the previous one, capped at 5 minutes), FR-122 to FR-124 (`session check`, its answers, its refusals and JSON), FR-125 (thresholds, retro, cadences), and FR-126 (docs), with AC-033 to AC-038.
- `plan.md`: revision 3. Phase 13's tasks and phase carry their commit markers from execution 2026-12-02T02-02-28-138Z. A new Phase 14, "The owner's redesign", holds T14.1 (removal), T14.2 (the forced acknowledgement), T14.3 (docs), and its manual verification, each in a fresh commit group; the track-level verification becomes Phase 15 (T15.1), which tries `session check` in a real agent conversation instead of a compacted harness session.
- `learning.md`: the memory block and seed name spec and plan revision 3; phase history unchanged.
- `dependency-context.json`: spec and plan revision 3; no dependencies.
- `state.json`: track revision 3.

## Affected work and provenance

Phases 1 to 13 stay complete with their verified commits. The work of Phases 10 and 11 (the block, hooks, `session context`, and binding) and parts of Phases 9 and 13 are superseded by Phase 14's removal and rebuild, delivered as additive commits; no history is rewritten or reverted. Execution 2026-12-02T02-02-28-138Z is superseded; a new execution starts for the revised graph with the same modes (track approval, sequential).

## Review and verification impact

The track wasn't ready for review. Phase 14 ends with its own manual verification; Phase 15's track-level verification needs the orchestrator or the owner, and no longer includes a compacted session in a real harness.

## Cascading dependency impact

No track depends on `retro-findings`. The `agent-skills` track (PR #41) no longer has a block or hooks to extend; `sync-service` phase 3 still carries the refusal log's exclusion; the desktop app's #40 loses the binding and gains the `context_checked` event: reseed-only.

## Recovery evidence

- Previous execution graph: e095232d41328370e44e57d292d58a85bf34b4c7673c21a119fd29dd37332fa4
- Previous execution plan commit: 9c14f412e96f584108dcdc61eb6553c8eba2a86b

## Approval

Approved by the orchestrator under the owner's standing approval, as relayed on 2026-12-02 ("my approval of the digest is given here under the owner's standing approval, so report the digest and carry on").
