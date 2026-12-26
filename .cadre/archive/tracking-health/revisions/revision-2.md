# Revision 2: tracking-health

- Source status: ready_for_review
- Target status: in_progress
- Base commit: f6aca4a35740b4a1af1af9f7e963412af03bad43
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

PR #38's separate review round 1 at `f6aca4a` found 0 High, 1 Medium, and 9 Low (reviews 6103597672, 6103602668, 6103619541). The orchestrator set all ten to be fixed now under standing rules 2 and 5, and decided two behaviour changes under rule 5:

- **Medium (6103602668, `log.rs:218`):** settling a `log_line` item with `--outcome follow-up` and `entry next` can refuse each other when the line's entry starts drifting or loses its next step while the checkpoint is open. `entry next`, and any write that gives its subject a new next step, goes through the checkpoint hold for that entry (an FR-043 amendment); `log::follow_up` drops its drift check unless a stated reason needs it.
- **FR-053 (6103619541, `instruction.rs:867`, `:868`, decided under rule 5):** an `every:<N>/<duration>` instruction's first due counts from the later of the session's latest start and its addition or cadence edit, with the write count then; after a plain `instructions ack`, the duration counts from the acknowledgement, as `--for` already does.
- **Lows, defects against the approved spec or its patterns:** one `NEXT_STEP_REQUIRED` details shape; `ENTRY_DRIFTING`'s several-entry shape documented; a `workspace set` threshold flag at its current value refused with `NO_CHANGE` and a combined call refused as a whole, with "Set …" lines only for changed values; backup and rollback steps safe with a write-ahead log; an entry moved out of a checkpoint's session settles its item of any kind; `--for` evidence for `friction add` and `friction policy set|clear`.

## Proposed artifact changes

- `spec.md` (revision 2): FR-043 (`entry next` and a write giving a new next step also skip check 5 for that entry); FR-053 (first due from the later of session start and the instruction's addition or cadence edit; duration after an acknowledgement); AC-056, AC-057, and AC-058 added.
- `plan.md` (revision 4): new Phase 20 (PR review remediation 1, T20.1 to T20.8, one commit group per finding or small group) and Phase 21 (track-level verification, T21.1). Completed phases 1 to 19, including the historical track-level verifications P12, P17, and P19, keep their tasks and commits.
- `learning.md`, `dependency-context.json`: revision counters only. `state.json`: track revision 2, `in_progress`.

## Affected work and provenance

No completed task changes. Phase 8's combined cadence (T8.3) and Phase 15's fixes (T15.1, T15.2) are extended, not reverted. No schema change: the instruction's addition or edit point per open session is stored in the existing event details. JSON changes: `NEXT_STEP_REQUIRED` details for a single entry move to the top level, and `--for` evidence gains friction occurrences and policy events.

## Review and verification impact

The clean-review proposal prepared for `8296beb` (digest `cd7fd357…ce50`) was never applied and is void; review readiness ends. A new execution runs Phase 20 and Phase 21, then the Autonomous review of the cumulative track, then the owner's completion approval. The separate PR review round 2 covers all fix commits.

## Cascading dependency impact

None: no track depends on `tracking-health`. The desktop-app branch merges this branch; it reads `NEXT_STEP_REQUIRED` only through the core's error type, and no stored data changes.
