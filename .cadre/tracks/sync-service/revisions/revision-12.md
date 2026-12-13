# Revision 12: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 28ef256213503fc1ecc8124ffb62aab7edaa8b52
- Previous track revision: 11
- New track revision: 12
- Previous spec revision: 9
- New spec revision: 10
- Previous plan revision: 11
- New plan revision: 12
- Revision commit: pending

## Requested change

Revision 11 was written before the round-1 review fixes of PRs #209 to #212 were built, and two of its sentences don't say what the fixes do. The orchestrator asked that the spec and code stay consistent.

1. **FR-039 (#209 M3):** the advice for a same-named workspace already here named `orcnotes workspace rename` of this machine's one. That can't work: a workspace's former name stays reserved, so the link meets `WORKSPACE_RENAMED`. The built advice, which a test follows, renames the other machine's one on that machine, in one of its sessions in its checkout, then runs `orcnotes sync now` here and the link again.
2. **FR-019 (#210 M1), with the orchestrator's answer of 2026-12-12:** a rewind the undo log can't make was to become a sync conflict holding the own operation's session, which would be an `sc<N>` only this machine has, against FR-020. Dropping the arrival here instead, as the first staging of this revision proposed, leaves this machine without a write every other machine has, a silent divergence (NFR-005), and the orchestrator didn't approve it. So:
   - **The known cause succeeds.** A global instruction's pending row names a session this machine started ahead of the service's order, and is never rewound. The rewind sets aside each row outside the rewound operations that names a row it takes back, and puts it back by its global ID once the operation that makes that row is applied again. The rewind, the arrival, and the reapplying run as one step. Deferring foreign keys alone wasn't enough: the arrival can take the session's row ID, and the pending row would then name the arrival's session.
   - **Otherwise the workspace is rebuilt** from the sync service: every operation of it the service numbered, then this machine's unnumbered own operations from the outbox, committing as it goes. Writes to it are refused with `SYNC_WORKSPACE_STOPPED` (new) until the rebuild finishes.
   - **A rebuild that fails stops that workspace's sync,** shown in `sync status` and Settings › Sync with the reason and `orcnotes sync rebuild <workspace> --reason <text>` (new). Every other workspace keeps syncing.
   - The rebuild replaces a workspace in this machine's database, as T6.7's snapshot on another service does, and it reads the service's log from its start over many commands, so it's a task of its own, T6.10, after T6.7. PR #210 builds the first and third parts under T6.4's commit group: until T6.10, a rewind that can't be made stops the workspace's sync at once. So that `SYNC_WORKSPACE_STOPPED`'s advice is a command an agent can run, PR #210 also adds `orcnotes sync rebuild <workspace> --reason <text>` in a smaller form, which retries the workspace from where it stopped; T6.10 widens it into the rebuild from the service. The orchestrator asked for this on 2026-12-12.
3. **FR-019 (#212 H1):** an own operation judged a conflict, held by one, or applied as nothing ahead of the service's number is now judged again at every rewind, as an unconfirmed operation is.

## Proposed artifact changes

- `spec.md`: spec revision 10. FR-039's `WORKSPACE_EXISTS` advice; FR-019's rewinding paragraph; FR-042 and AC-037 showing a workspace whose sync stopped; the Risks note on the undo log; AC-045 (new); and one Approval line.
- `plan.md`: plan revision 12 against spec revision 10. T6.10 is new (rebuilding a workspace, commit group `rebuild`, after T6.4 and T6.7), the User Manual Verification becomes T6.11, T6.8 shows a stopped workspace, phase 6's outcome names the rebuild, and one Approval line.
- `learning.md`: the Pattern Seed moves to spec revision 10 and plan revision 12, with a reassessment line covering `SYNC_WORKSPACE_STOPPED` and T6.10; the patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 10 and plan revision 12.
- `state.json`: track revision 12.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.6 keep their text, dependencies, commit groups, and commits. The fixes are fix commits on PRs #209, #210, and #212, under the commit groups of T6.3, T6.4, and T6.6.
- **Pending:** T6.7 to T6.9 and phases 7 and 8 are unchanged except that T6.8 also shows a stopped workspace; T6.10 is new and the manual verification is renumbered T6.11; none has started. No execution has run since revision 11 superseded execution `2026-12-12T12-29-34-186Z`. The next one keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None to readiness: the track isn't in review. PR #210's fix commits test the set-aside rows and the stop (AC-045's first and last parts), T6.10 tests the rebuild, and T6.9's interleavings and phase 8's headless check cover the rest.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
