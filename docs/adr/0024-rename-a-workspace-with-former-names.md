---
status: accepted
---

# Rename a workspace and answer its former names with a pointer

> Amended on 2026-12-26: the first build of shared workspaces, which no release had, is deleted ([decision](../product-decisions.md#rebuild-shared-workspaces-from-parts-each-written-by-one-machine), [ADR 0031](0031-shared-workspaces-from-parts.md)), so the note of 2026-12-12 below doesn't hold. What it says of renaming from any linking machine, merges, forks, and `WORKSPACE_MERGED` was planned for that build and never built. The service takes a name only from the machine that first sent the workspace's operations, as "Whose workspace it is" below says. Today a rename of a linked workspace is refused with `WORKSPACE_LINKED`, saying to unlink it first, and after that it renames only this machine's own part. Its former names apply in this machine's database and in the other machines' copies of it. The owner's decision stands and isn't built yet: phase 10 of the `sync-service` track (FR-058) lets an agent on any machine that shares a workspace rename it, by writing its own part ([Let any linked machine rename and delete a shared workspace](../product-decisions.md#let-any-linked-machine-rename-and-delete-a-shared-workspace)).

> Amended on 2026-12-12: an agent on any machine that links a shared workspace can rename it, and the service takes the name from any linking machine, not only the one that first sent the workspace's operations ([decision](../product-decisions.md#let-any-linked-machine-rename-and-delete-a-shared-workspace), [ADR 0027](0027-shared-workspaces.md)). Its former names apply on every machine that holds it, in its database or a copy. A merged workspace's name becomes a former name of the workspace it merged into, answering `WORKSPACE_MERGED`. A fork and the shared workspace it came from rename apart.

> Amended on 2026-12-07, for deleting a workspace ([ADR 0023](0023-let-only-a-person-delete-a-workspace.md), workspace-delete revision 16): a delete removes the workspace's renames with it, here and on every other machine, so its former names go too. A former name of a deleted workspace is then refused as `WORKSPACE_NOT_FOUND`, never `WORKSPACE_DELETED`, since keeping it would keep what the delete removes, and `init` or a rename can take it again.

The owner asked on 2026-12-04 for agents to be able to rename a workspace ([decision](../product-decisions.md#let-agents-rename-a-workspace)). A workspace's name is in references already handed out, in `--workspace`, in `workspace link` and `init --from`, in the desktop app's routes and stored views, and on the sync service and the owner's other machines. This records how a rename treats all of them. The Cadre track `workspace-rename` builds it ([spec](../../.cadre/archive/workspace-rename/spec.md)).

## Schema version 8

Version 8 adds one table. Like every migration, it runs forward only, backs the database up first inside the migration's write lock ([ADR 0002](0002-storage-location-and-schema-shape.md)), and changes no row.

| Table               | Holds                                                                                                                                                                                                                                                                             |
| ------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `workspace_renames` | One row per rename: `workspace_id`, `from_name`, `to_name`, `reason`, the acting `session_id`, and `renamed_at`, with `op`, `written_on`, and `applied_at`. It is a history table, like `workspace_setting_events`, with no global ID, and an index on `from_name` ignoring case. |

A workspace's **Former names** are its rows' `from_name`s, other than its current name. Replay rebuilds the rows, and a workspace's snapshot carries them.

## Former names

- **The CLI refuses a former name with a pointer.** Every lookup of a workspace by name refuses a former name with `WORKSPACE_RENAMED`. The refusal names the current name in `details.now`, and gives the exact command to use instead. A live workspace with the name wins first; then a former name; then the record of deletions.
- **The desktop app follows it.** The app's commands answer a former name with the same refusal, and its front end opens the same place under the current name, with a toast. The app treats a rename as a rename, never as a delete.
- **A former name is never reused on the machine.** `init` and another workspace's rename refuse it with `WORKSPACE_NAME_TAKEN`, so an old reference never names another workspace. The workspace itself can take one back.
- **Recorded operations keep the name their writer used** only for people to read; replay finds every workspace by global ID ([ADR 0019](0019-typed-sync-operations.md)).

## Whose workspace it is

The sync service takes a workspace's name only from the machine that first sent its operations. So the machine refuses locally, with `WORKSPACE_ON_OTHER_MACHINE`, a rename the service would refuse: another machine's workspace, and a workspace this machine first shared under an earlier identity on the current service. The rename's command handler makes these checks before the rename, and skips them when it runs in replay, which marks every workspace it applies as received.

## Sync

A rename records a `workspace.rename` operation, at body version 1, whose `expect` names the workspace. The service reads its new name, as it reads a name from a workspace's creation or snapshot, and sets it only for the workspace's first sender, from every source. Replay brings a snapshot from an older schema to the current one on arrival, one step per schema, so a schema 8 machine applies a schema 7 machine's snapshot.

## Considered Options

- **An alias that resolves a former name silently.** Rejected: the strict CLI never forgives silently, and an agent that kept the old name would never learn the new one.
- **A refusal with a pointer in the CLI, and following it in the app** (chosen). It is how `INSTRUCTION_RENUMBERED` and `REFERENCE_SCHEME_RENAMED` already work ([ADR 0003](0003-references-and-ids.md)).
- **Freeing former names for other workspaces.** Rejected: an old reference would then name another workspace, which ADR 0003 rules out for instruction numbers.
- **Keeping former names in a file outside the database**, as the record of deletions is. Rejected: they must sync, replay, and travel in a snapshot.
- **Checking a new name against the read-only copies of other machines.** Rejected: it couldn't see a copy not yet received or a race, and `init` doesn't check them either. The `sync-service` track's phase 4 settles duplicate names across machines.

Accepted on 2026-12-04, by the orchestrator under the owner's standing rules, after the owner's answer "Agents only (Recommended)". Numbered 0024 because 0023 is taken on the integration branch `track/workspace-delete`.
