# Revision 14: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: 05a7b302e9307b3952a25d151b5c616f347ca3fe
- Previous track revision: 13
- New track revision: 14
- Previous spec revision: 13
- New spec revision: 14
- Previous plan revision: 13
- New plan revision: 14
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed round 3 of the review of #135 and #136. The owner chose "Fix, light check, merge".

- **#136, Medium 1:** a permanent failure writing this machine's own database left the copy waiting forever, with no reason logged, reported, or stored. Surface the reason through `Applied`, the sync report, and `sync status`, and stop the copy with it after a bounded number of tries.
- **#136, Medium 2:** the first try commits the copy's removal and then fails, so the retry finds nothing in the copy, loses the copy from the record, and judges the delete ignored. Keep the removed name for the retry.
- **#135, Low 1:** test that the backup just written is never pruned.
- **#135, Low 2:** at the next `machine_seq`, store a marked operation past the limit only when its marker names a workspace this machine first sent.

## Choices made

- **Five tries, then a rebuild.** Every try counts, and a sync can make two (applying the page, then its pull again), so five tries pass within a few syncs. The copy then stops under the rebuild version: the next Sync now rebuilds it and tries the delete again, rather than waiting for another version of Orc Notes, which can't fix a database this machine can't write.
- **The name is kept in the copy.** The copy's transaction keeps the removed workspace's name under `delete_pending:<gid>` until the record of deletions names it. The other option offered, writing the record before the own database, would record before knowing the linked checkout.

## Proposed artifact changes

- `spec.md` revision 14:
  - **FR-011:** the retried delete's reason in `retrying` (`{machine, seq, tries, why}`) from `sync status` and `sync now`, and in the app's log; the stop after five tries, rebuilt at the next Sync now; a success clearing it; and the copy keeping the removed name so the retry records the copy and isn't judged ignored.
  - **FR-009 and FR-012:** a marked operation past the limit, stored new at the next `machine_seq`, must name in its marker a workspace that machine first sent.
- `plan.md` revision 14: T2.2 and T2.3 note the changes.
- `learning.md`: the memory block moves to revisions 14 and 14, and phase 2's learning records round 3.
- `dependency-context.json`: revisions 14 and 14, still no dependencies.
- `state.json`: track revision 14.

ADR 0004 gains a note for `retrying` in `sync status` and `sync now`, and `docs/design/desktop-app.md` lists it in `sync_now`'s result; both are on #136.

## Affected work and provenance

- T2.2 is on PR #135 at `67d58bb`.
- T2.3 is on PR #136 at `05a7b30`: `f77e246`'s fixes, then #135 merged in.
- Completed tasks keep their recorded commits.

## Review and verification impact

The focused re-check covers both PRs. Every new test fails with its fix undone:

- the reason in `sync status`;
- the copy stopping, saying why, after five tries;
- a success clearing the retry;
- the record naming the copy's workspace, the linked checkout, and the copy;
- with nothing linked, the record naming the copy and the delete not judged ignored;
- the backup just written surviving;
- a marker naming a workspace another machine first sent, or none the service knows, refused.

## Cascading dependency impact

No track depends on `workspace-delete`.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
