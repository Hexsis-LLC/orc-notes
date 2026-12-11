# Revision 11: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: 2d0d9f0eff92dafe606b570fbc68a2467317b15f
- Previous track revision: 10
- New track revision: 11
- Previous spec revision: 10
- New spec revision: 11
- Previous plan revision: 10
- New plan revision: 11
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed the review of PRs #135 (T2.2) and #136 (T2.3): 1 High, 7 Medium, and 6 Low. The fixes are on the PRs; this revision says what they change in the spec, as the orchestrator asked for a revise where a fix changes the plan's scope.

## Proposed artifact changes

- `spec.md` revision 11:
  - **FR-010, unsent rows:** revision 9's split of unsent rows before recording is narrowed. The service may hold an unsent row after a send that timed out, so an unsent row kept scrubbed within the limit stays whole and is carried, replaced by op ID if held; one the marker takes past the limit is split, its first part keeping the row's op ID, so a service that holds it takes the part as a repeat.
  - **FR-011:** on the last part the receiver looks in its own database whether or not its copy held the workspace, as a copy rebuilt after the erase doesn't; it blanks copy sources' `was` names in its own outbox (sent ones keep the name on the body-blind service, a known limit for `sync-service` phase 4); it checkpoints each database and the record names the copy whose checkpoint is owed; it ignores and logs a delete of a workspace the sender's copy doesn't hold; a pull again resumes after a failure, and a copy with parts from before the upgrade is rebuilt instead.
  - **FR-012:** `WORKSPACE_UNKNOWN` for a delete of a workspace no stored operation names; `SCRUBBED_REFUSED` for a scrubbed form naming another machine or workspace, itself a delete, too large, or with another `machine_seq`; an operation marked scrubbed past 256 KiB is taken only as a repeat of the stored one; the owed checkpoint is retried after every send.
  - **NFR-006:** the service's backup from before an upgrade, and off-site copies of its volume, keep a deleted workspace until the admin removes them.
- `plan.md` revision 11: T2.3 complete at `e514627`; the review's additions noted for T2.2 and T2.3.
- `learning.md`: the memory block moves to revisions 11 and 11, and a note records the round.
- `dependency-context.json`: revisions 11 and 11, still no dependencies.
- `state.json`: track revision 11.

## Affected work and provenance

- **Plan phases 1 and 3, T2.1, T2.2, and T2.3** keep their commits; the review's fixes are on PR #135 (`8139ab1`) and PR #136 (`2d0d9f0`).
- **M7** (#122's location keys) waits until `main` has #122 and is merged in.
- **The execution** `2026-12-04T14-11-45-675Z` runs on; this revision supersedes it.

## Review and verification impact

The re-review of #135 and #136 covers the fixes.

## Cascading dependency impact

No track depends on `workspace-delete`.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
