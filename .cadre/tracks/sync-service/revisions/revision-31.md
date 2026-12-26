# Revision 31: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: d4c7bf1cb32e84990e06e7e1abf9276fd6e09c8e
- Previous track revision: 30
- New track revision: 31
- Previous spec revision: 27
- New spec revision: 27
- Previous plan revision: 30
- New plan revision: 31
- Revision commit: pending

## Requested change

The orchestrator asked for the smallest revise that lets T6.20, phase 6's User Manual Verification, be recorded: a new decision baseline, with no requirement, scope, or task changed.

[PR #405](https://github.com/Hexsis-LLC/orc-notes/pull/405) refreshed `.cadre/product.md`, `.cadre/tech-stack.md`, and `.cadre/guidelines.md`. Execution 2026-12-25T02-39-36-998Z was authorized against the files before it (baseline `e755896e…`; it is `62a7f041…` at the base commit), so Cadre refuses every checkpoint in it until the track is revised.

## Proposed artifact changes

- `plan.md`: plan revision 31 against spec revision 27, with a line in its Approval section, and the completion markers the execution's journal already holds: the checkbox and commit of T6.14, T6.15, T6.16, and T7.1 to T7.6, and phase 7's completion commit. A new execution takes completed work from the plan, so without them it would list this work as pending again.
- `state.json`: track revision 31, and the design assessment Cadre 4.6.0 requires of every revised track: no `design.md`, since the spec and the ADRs give the design. Adding it is why Cadre asks for a new plan revision.
- `learning.md`: the Pattern Seed moves to plan revision 31, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: schema version 2, which Cadre 4.6.0 requires of every revised track, and plan revision 31. It still declares no dependency.
- `spec.md` is unchanged.

## Affected work and provenance

- **Completed tasks** keep their text, dependencies, commit groups, and commits. T6.1 to T6.19 and phase 7 stay completed.
- **Pending tasks:** T6.20 is the only one left in phase 6. Phases 8 to 14 haven't started.
- **Execution:** 2026-12-25T02-39-36-998Z is superseded with no task running. Phase 6 is open in it, waiting only for T6.20. T6.20 is recorded in the execution that follows.

## Review and verification impact

None to readiness, since the track isn't in review. No recorded verification is invalidated: no product file changes.

## Cascading dependency impact

None: no track declares `sync-service` as a dependency.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
