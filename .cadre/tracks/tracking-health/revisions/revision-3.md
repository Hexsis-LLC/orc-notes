# Revision 3: tracking-health

- Source status: ready_for_review
- Target status: in_progress
- Base commit: b4e1259675a7cdabd0361e3e90817c0d0c6bc95e
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 5
- New plan revision: 6
- Revision commit: pending

## Requested change

Spec revision 2's FR-043 let any write that gives its subject a new next step pass an open checkpoint, so an agent could write through a checkpoint by changing next steps. The orchestrator decided under standing rule 5 to close that strictness hole before PR #38's review round 2. The checkpoint exemption is narrowed to what the deadlock fix of revision 2 needs: `entry next` itself passes the hold for its entry, and a write whose subject is a pending item's entry or fog item passes, as before. Every other write carrying `--next-step` (`entry edit`, `entry status`, `entry workflow`, `entry restore`, and follow-ups) stays held.

## Proposed artifact changes

- `spec.md` (revision 3): FR-043's checkpoint skip is limited to `entry next`; AC-059 added.
- `plan.md` (revision 6): new Phase 24 (T24.1, T24.2; one `fix:` commit) and Phase 25 (track-level verification). Completed phases 1 to 23 are unchanged.
- `learning.md`, `dependency-context.json`: revision counters only. `state.json`: track revision 3, `in_progress`.

## Affected work and provenance

Phase 20's T20.1 (`388785c`) is narrowed, not reverted: `entry next` keeps its check-5 skip, and the other commands lose theirs. The AC-058 deadlock test uses `entry next` and keeps passing; Phase 20's test that `entry edit` with a new next step passes the checkpoint is replaced by AC-059's refusal test. No schema or JSON change.

## Review and verification impact

The completion proposal prepared for `e5b8fa2` (digest `d0b896ac…457f`) was never applied and is void. A new execution runs Phases 24 and 25, then the Autonomous review and a fresh completion proposal. PR #38's review round 2 covers `f6aca4a` to the new head.

## Cascading dependency impact

None: no track depends on `tracking-health`.
