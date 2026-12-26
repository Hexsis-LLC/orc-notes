# Revision 10: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: 5527b6615e64cec2356a7f0b711321fd28e07c76
- Previous track revision: 9
- New track revision: 10
- Previous spec revision: 9
- New spec revision: 10
- Previous plan revision: 9
- New plan revision: 10
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator asked for three changes:
1. **FR-005's same-name sentence.** Revision 9, approved before the orchestrator corrected the M4 fix, says a session of another workspace with the same name loses its name in `details`. The code keeps a shared name, so the spec says so, and recommends that new `details` name sessions by global ID.
2. **Receivers strip names too.** The owner's "Erase it there too": a receiver also strips the deleted workspace's session names from the copy's instruction-event `details`, by the same rule, judged within that copy.
3. **Resending a carried operation.** A sent operation kept whole near the limit stays in the outbox a little over 256 KiB once scrubbed. If a restored service asks again (`resend_from`), a send would split it into parts with new op IDs, which nothing could replace. The orchestrator chose the recommended fix: it goes again whole, under its own op ID, within the lone-delete bound.

## Proposed artifact changes

- `spec.md` revision 10:
  - **FR-005:** a name is stripped only when no session of any other workspace has it; a shared name stays; new `details` should name sessions by global ID (a follow-up outside this track).
  - **FR-009:** a recovery resend never splits a row the `workspace.delete` carries; it goes again whole under its own op ID, and the service accepts an operation whose body carries the `scrubbed` marker up to 256 KiB plus 16 KiB.
  - **FR-011:** a receiver strips the deleted workspace's session names from the copy's instruction-event `details` by FR-005's rule within that copy.
- `plan.md` revision 10: T2.2 gains the resend rule and the service's bound for a scrubbed operation; T2.3 gains the receiver's stripping.
- `learning.md`: the memory block moves to revisions 10 and 10, and a note records the changes and why revision 9 was prepared twice.
- `dependency-context.json`: revisions 10 and 10, still no dependencies.
- `state.json`: track revision 10.

## The resend options

1. **Chosen: resend it whole under its own op ID.** The service may not hold it at all after a restore, so it must get the operation itself; sent whole, it's within the lone-delete bound, which the service accepts for an operation carrying the `scrubbed` marker.
2. **Rewrite it in parts under its existing op ID.** Rejected: parts take their own op IDs, so the service would hold parts that nothing replaces, and no whole for the delete to match.

## Affected work and provenance

- **Plan phases 1 and 3, T2.1, and T2.2** keep their commits. T2.2 (`08078f4`, PR #135) gains the resend rule and the service's bound. T2.3 (PR #136) gains the receiver's stripping; it is recorded complete in the new execution after this revision.

## Review and verification impact

PR #135's and #136's reviews cover the additions.

## Cascading dependency impact

No track depends on `workspace-delete`.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
