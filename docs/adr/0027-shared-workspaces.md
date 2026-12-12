---
status: accepted
---

# Share a workspace by linking a checkout, and apply its operations on every machine that links it

Until 0.7.0 a workspace is written on one machine, its **Owning machine**, and every other machine reads it in that machine's **Read-only copy** ([ADR 0025](0025-read-other-machines-work-and-qualify-references.md)). The owner decided on 2026-12-12 that sharing is per checkout, through `orcnotes workspace link`, that a checkout can leave again ("Build unlink now."), that any linked machine can rename a shared workspace and, a person only, delete it, and that unlinked workspaces stay exactly as they are ([decision](../product-decisions.md#share-a-workspace-per-checkout-with-workspace-link), [decision](../product-decisions.md#let-any-linked-machine-rename-and-delete-a-shared-workspace)). The Cadre track `sync-service` builds it in phases 6 and 7; [ADR 0028](0028-two-way-replay.md) records how the machines replay a linked workspace's operations.

## Linking a checkout

`orcnotes workspace link <workspace> [--machine <name>] --reason <text>`, in a checkout on a connected machine, joins the checkout to another machine's workspace for the same Git remote. The workspace moves from that machine's copy into this machine's own database by global ID, with every row and its history, and other machines' sessions keep their machine. The link records a `workspace.link` operation, `{workspace, reason}`, sent as every write is, so every machine learns that this machine links it.

The workspace is then a **Linked workspace**: written on its owning machine and on each machine that links it, each session on its own machine, and moved between machines only by `session resume … --reason --harness`.

## Where a workspace's operations apply

Every machine keeps, from the `workspace.link`, `workspace.merge`, and `workspace.unlink` operations in the service's order, which machines link each workspace: a link, or a merge into it, adds its machine, and an unlink drops it. The machine that first shared it counts as linked, and a machine the sync service no longer lists drops out of every workspace's links, as its kept instructions stop applying (the `sync-service` spec's FR-034).

| The workspace, on this machine     | Its operations, whichever linked machine wrote them, apply into                                                         |
| ---------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| This machine's own, or linked here | This machine's own database, replayed in the service's order.                                                           |
| Linked by other machines, not here | The read-only copy of its owning machine, so each copy holds a shared workspace once, with every linked machine's work. |
| Linked by nobody                   | Its owning machine's copy, exactly as in 0.6.0.                                                                         |

A linked workspace keeps its owning machine, the machine that first shared it, until a move to another service gives it a new one (below): references to it are qualified with that machine, as ADR 0025 says, and resolve here on every machine that links it. The holdings list it once, as this machine's, with its owning machine and the machines that link it.

## A fresh connect

A machine that connects afresh, removed and added again or moving to another service, refuses while a write to a linked workspace waits unsent (`SYNC_LINKED_UNSENT`), unless a person gives `--abandon-unsent` at a terminal. On the same service it sends no snapshot of a linked workspace, even one it first shared, and records its link again under its new identity; the workspace keeps its owning machine, so every machine keeps holding it where it did, and a snapshot of a workspace linked on the machine it reaches applies there as nothing. On another service only the owning machine shares a linked workspace as a snapshot, so no two machines claim to own it; a machine that links it waits for that snapshot, refusing writes to it with `WORKSPACE_NOT_LINKED`, then records its link there. When the old service no longer listed the owning machine, removed or retired, as each machine last read the old service's machines, the linking machine whose link comes first in the old service's order among the machines it still listed shares the workspace instead, keeping its global ID, and becomes its owning machine; the other linking machines wait for its snapshot the same way, their refusal naming it. Otherwise no machine would ever share it, and every machine that links it would refuse writes to it for good. `workspace link` and `workspace merge` refuse with `MACHINE_UPDATE_REQUIRED` while an owning or linking machine the service lists last reported a version before 0.7.0, since a 0.6.0 machine keeps no undo log and couldn't rewind its own writes after it upgrades; a machine the service no longer lists isn't counted, since it writes nothing more, so an owning identity removed and added back under a new one never blocks a link. Every machine that owns or links the workspace is then on 0.7.0 or later (the `sync-service` spec's FR-041, FR-050).

## Unlinking into a fork

`orcnotes workspace unlink --reason <text> [--name <new-name>]` takes a linked checkout back to a workspace of its own, a fork: a new workspace in this machine's database, with new global IDs, holding the shared workspace as this machine has applied it, whose short IDs keep their numbers. It refuses while any of this machine's operations in the workspace isn't confirmed, so nothing it wrote is left to become a conflict nobody settles. The other machines apply `workspace.unlink`: they drop the machine from the links and close its sessions there as a fact. The machine that first shared a workspace can't unlink it; it can only be deleted.

## Rename and delete from any linked machine

An agent on any machine that links a workspace renames it, and a person on any of them deletes it, erasing it everywhere ([ADR 0023](0023-let-only-a-person-delete-a-workspace.md), [ADR 0024](0024-rename-a-workspace-with-former-names.md)). The sync service learns the links from the `workspace.link`, `workspace.merge`, and `workspace.unlink` operations it stores, by their envelope's kind, machine, and workspace, and from the bodies of merges and unlinks only the global IDs it needs; it still runs no rule ([ADR 0017](0017-sync-service-stores-and-relays.md)). A machine that doesn't link a workspace is refused with `WORKSPACE_ON_OTHER_MACHINE`, by the CLI and by the service.

## Considered Options

- **Let a 0.6.0 machine own or link a linked workspace, and rebuild each one by replay when it upgrades.** Rejected: the rebuild needs every operation since the workspace's snapshot and a whole replay at upgrade, and the 0.6.0 machine's writes diverge from the others' until then; refusing the link until every machine involved is on 0.7.0 comes before anything is written.
- **Let every machine that holds a linked workspace share it as a snapshot on another service.** Rejected: two machines would each have first shared it, each would own it, and a third machine would hold it twice.
- **Share every workspace for the same Git remote on every machine automatically.** Rejected: the owner chose per checkout, and two machines' workspaces for one repository may hold unrelated work that only the owner can decide to combine, which is a merge.
- **Keep each machine's own sessions in its own database and the rest in copies, joining them at read time.** Rejected: every rule that spans sessions, such as finishing an entry blocked by another machine's entry, would read two databases with no single transaction or order.
- **Move the workspace's ownership to the linking machine.** Rejected: references already handed out name the owning machine, and two machines would each claim to own it. The one exception is a move to another service when the old service no longer listed the owning machine (above): that identity is gone, so nothing it named can resolve, and only the first linking machine in the old service's order takes it over.
- **Refuse a move to another service while a linked workspace's owning machine is gone.** Rejected: no command makes a new owning machine, so the refusal would have no advice an agent could run.
- **Let any connected machine rename or delete any shared workspace.** Rejected: a machine that only reads a workspace in a copy has no say over it, as before.
- **Unlink by removing the workspace from this machine.** Rejected: this machine's agents would lose their own sessions' history and every reference they hold; a fork keeps both.
