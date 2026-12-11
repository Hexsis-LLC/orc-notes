# Revision 15: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: b52a2351b93667307f78c370cc63d1ad9f72cb37
- Previous track revision: 14
- New track revision: 15
- Previous spec revision: 14
- New spec revision: 15
- Previous plan revision: 14
- New plan revision: 15
- Revision commit: pending

## Requested change

On 2026-12-05 the orchestrator relayed the focused re-check of #136. The owner chose "Fix it, then merge".

- **Medium:** a copy whose own database can never be written loops forever. After five tries it stops under the rebuild version; the next Sync now deletes the copy, with its try count, rebuilds it from all of history, and tries again from one. Record the rebuild where it survives, and when the tries run out again for the same delete, stop for good with a reason saying a rebuild didn't help and this machine's database can't be written; only an update, or fixing the database and running Sync now, restarts it.
- **Low:** pin a `retrying` item's shape in `sync status`.

## Choices made

- **The mark lives in the fresh copy.** The rebuild writes the stopped delete's `seq` into the new copy before applying anything (`copy_rebuilt_for`), so it survives the rebuild and goes with the copy. A success at that delete clears it.
- **Stopping for good is its own version, `own-database`.** A stop under the current version would wait for an update, which can't fix a database. Sync now never rebuilds such a copy: it sets it to pull the delete again with one try left, so once the database is fixed the next Sync now applies it, and while it isn't, the copy stops again at once, at the cost of one delete's pull.

## Proposed artifact changes

- `spec.md` revision 15, **FR-011:** a copy is rebuilt once for a delete its own database refuses. If five more tries fail after that rebuild, it stops under `own-database`, saying why, is never rebuilt again, and each Sync now tries the delete once more. A success clears the retry and the mark.
- `plan.md` revision 15: T2.3 notes the change.
- `learning.md`: the memory block moves to revisions 15 and 15, and phase 2's learning records the re-check.
- `dependency-context.json`: revisions 15 and 15, still no dependencies.
- `state.json`: track revision 15.

ADR 0004's note on `retrying` gains the `own-database` stop, on #136.

## Affected work and provenance

- T2.2 is merged into `track/workspace-delete` (#135, at `67d58bb`).
- T2.3 is on PR #136 at `b52a235`, retargeted to `track/workspace-delete`.
- Completed tasks keep their recorded commits.

## Review and verification impact

The quick confirm covers #136. Every new test fails with its fix undone, including leaving out the rebuild version (the re-check's L1):

- syncing on after the copy stops, it is rebuilt exactly once;
- it then stops saying a rebuild didn't help;
- it stays stopped;
- it isn't rebuilt again;
- once the database is fixed, the next Sync now removes the workspace and leaves no copy stopped;
- the contract pins a `retrying` item.

## Cascading dependency impact

No track depends on `workspace-delete`.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
