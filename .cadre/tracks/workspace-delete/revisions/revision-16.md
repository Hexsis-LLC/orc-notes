# Revision 16: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: d8f1c373ce98c9bd5dda46fddb9a7c31e37301fc
- Previous track revision: 15
- New track revision: 16
- Previous spec revision: 15
- New spec revision: 16
- Previous plan revision: 15
- New plan revision: 16
- Revision commit: pending

## Requested change

On 2026-12-07 the orchestrator relayed the owner's go-ahead to resume the track:

- Deleting a workspace has to clear its `workspace_renames` rows, in the local delete and in `apply_workspace_delete`, under `secure_delete`. This changes FR-006 and FR-011.
- Then M7: delete the `folder:<gid>`, `located:<gid>`, and `location:<gid>` keys from `workspace-locations` (#122) in the local delete and in `apply_workspace_delete`, with tests.

Merging `main` into the track (`5b76cce`, then `52b6a9a`) brought both. FR-006's map test then failed on `workspace_renames` alone.

## Choices made

- **One revision for both.** FR-006 today calls every `sync_state` key other than `shared:` machine-local, so M7 changes FR-006 and FR-011 too. Both go in this revision, as two tasks and two pull requests: a new T2.4 for the renames, a new T2.5 for the keys. Cadre needs task numbers in order, so the round trip, the follow-up issue, and the manual verification become T2.6, T2.7, and T2.8, unchanged but for T2.6 depending on the new two and T2.7 on T2.6.
- **Renames are owned rows.** `workspace_renames` belongs to its workspace by `workspace_id`, and its `session_id` is the acting session of that same workspace, so removing the workspace's rows before its sessions leaves no other row pointing at a removed session. The shared `remove` list serves the local delete, the copy, and this machine's own database alike.
- **The location keys are owned, not sync bookkeeping.** They hold paths and describe the workspace on this machine; they are deleted with it, like the workspace's other rows, wherever the workspace is removed.
- **A former name finds nothing afterwards.** The record of deletions keeps the workspace's current name only, so a checkout naming a former name gets `WORKSPACE_NOT_FOUND`, not `WORKSPACE_DELETED`. This is unchanged from FR-008 and needs no new behaviour.

## Proposed artifact changes

- `spec.md` revision 16:
  - **FR-006:** `workspace_renames` is owned by its `workspace_id`; in `sync_state`, the workspace's `folder:<gid>`, `located:<gid>`, and `location:<gid>` keys are owned and deleted, beside the `shared:` keys.
  - **FR-011:** removing the workspace from the read-only copy includes its former names and those keys; on the last part, the workspace in this machine's own database goes with its former names and those keys.
- `plan.md` revision 16: new T2.4 (merge `main`, then the renames) and T2.5 (the location keys, M7); the former T2.4 to T2.6 become T2.6 to T2.8, and the round trip now depends on the new two.
- `learning.md` also renames phase 2's one reference to T2.4's AC-005 seeds.
- `learning.md`: the memory block moves to revisions 16 and 16; phase 2's learning records the merge.
- `dependency-context.json`: revisions 16 and 16, still no dependencies.
- `state.json`: track revision 16.

## Affected work and provenance

- T2.1 to T2.3 are merged into `track/workspace-delete` and keep their recorded commits.
- The merges of `main` are on `wd/merge-main` at `f0ae3cd`, unpushed; T2.4's pull request carries them.
- The former T2.4 to T2.6, now T2.6 to T2.8, have not started.

## Review and verification impact

Each new test fails with its fix undone:

- FR-006's test, with a rename and each location key seeded for both workspaces, finds `workspace_renames` and the keys in its map, none of the deleted workspace's left, and the other workspace's unchanged;
- the local delete, and `apply_workspace_delete` on the copy and on this machine's own database, each leave no rename and no `folder:`, `located:`, or `location:` key of the deleted workspace;
- the deleted workspace's former name finds no workspace.

## Cascading dependency impact

No track depends on `workspace-delete`.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
