# Revision 13: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: a49fa8f693437e8d1c5c48eb0ccd532f3237737e
- Previous track revision: 12
- New track revision: 13
- Previous spec revision: 12
- New spec revision: 13
- Previous plan revision: 12
- New plan revision: 13
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed round 2 of the review of #135 and #136, with these decisions:

- **High:** a delete made after a switch of service carried rows of the machine's earlier identity, so the new service refused it and kept the workspace. Carry only rows whose machine is the current identity, and keep scrubbing the others locally. The orchestrator named AC-011, but the case is AC-010's: AC-011 is the app's command lists. AC-010 gains a bullet for it.
- **Medium:** the delete never renumbers a row, so it no longer splits after scrubbing. A carried row whose scrubbed form passes 256 KiB goes in a share of its own, at its own op ID and `machine_seq`, within 256 KiB plus 16 KiB, from its own machine only. The service replaces the operation if it holds it; if not, it stores it only at the machine's next expected `machine_seq`, and refuses it otherwise. FR-010 and FR-012 are updated here.
- **Medium:** pruning backups orders them by when each was taken, counting a nightly as `<date>T030000Z`, and never prunes the file just written.
- **Lows on #136:** `REPULL` goes only if it still equals the point the pull began from; "ignored" is judged on the copy and the linked workspace together; and a failed write to this machine's own database on a delete's last part is retried at the next sync rather than stopping the copy.

## A narrowing of "remove split_oversized from the delete"

The delete still splits before scrubbing, but only an unsent row already past 256 KiB as written: a row a paused machine's send hasn't split yet. The service refuses such a row whole, so it can't hold it. Sends go in order, so no row after it has been sent either, and renumbering moves nothing the service holds. Without that split, such a row couldn't be carried, since it is past even the larger bound. Nothing is ever split after scrubbing.

## Proposed artifact changes

- `spec.md` revision 13:
  - **FR-009:** a scrubbed envelope near or past the limit stays whole and goes in a share of its own; a carried row is never split when sent; the service takes a marked operation past the limit only as a repeat or at the machine's next `machine_seq`.
  - **FR-010:** no renumbering once scrubbed; the split before scrubbing only for unsent rows already past the limit as written, with the reason; only the current identity's rows are carried.
  - **FR-011:** an ignored delete is judged on the copy and the linked workspace together; a failed own-database write is retried through a pull again, which ends there and keeps its markers; a pull removes its marker only while it is unchanged.
  - **AC-010:** after a switch of service, the delete carries only the current identity's rows, and the new service erases the workspace.
  - **FR-012:** a marked operation past 256 KiB is taken as a repeat, or stored only at the next `machine_seq`, and otherwise refused with `OP_TOO_LARGE`; backups are pruned by the time each was taken, never the one just written.
- `plan.md` revision 13: T2.2 and T2.3 note the changes.
- `learning.md`: the memory block moves to revisions 13 and 13, and a note records the decisions.
- `dependency-context.json`: revisions 13 and 13, still no dependencies.
- `state.json`: track revision 13.

## Affected work and provenance

- T2.2 is on PR #135 at `1519cb2`: `e6d7116`, its format fix, and the test's criterion corrected to AC-010.
- T2.3 is on PR #136 at `a49fa8f`: #135 merged in at `fd5dd49`, then `ea1aa3f`, the learning (`d47b9df`), and #135 merged in again.
- Completed tasks keep their recorded commits.

## Review and verification impact

The round-3 re-review covers both PRs. Every new test fails with its fix undone. The tests are:

- a switch of service;
- a send that timed out after storing X, not Y;
- a row never sent;
- a row that isn't the next one;
- the pruning order, and the file just written;
- the own database's owed checkpoint;
- a failed own-database write, directly and during a pull again;
- a resumed pull;
- a marker changed during a pull;
- the store's check for a stored operation of another workspace.

## Cascading dependency impact

No track depends on `workspace-delete`.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
