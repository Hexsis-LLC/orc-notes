---
status: accepted
---

# Share a workspace as a group of parts, each written by one machine

> Amended on 2026-12-25: a smaller first version ships in 0.8.0 ([decision](../product-decisions.md#ship-linking-first-in-a-smaller-form-in-080)), before the first build's code is deleted. "What a group is" below records how the machines agree on one.

> Amended on 2026-12-23: "Evidence, and its limits" below says a machine restored from an old backup needs its own fix. The owner chose one that names the way back instead of recovering by itself ([decision](../product-decisions.md#name-the-way-back-for-a-machine-restored-from-a-backup)): the sync service still refuses the machine's next write, and `orcnotes sync now` and the app then say to remove the machine there, add it again, and connect it.

The first build of shared workspaces ([ADR 0027](0027-shared-workspaces.md), [ADR 0028](0028-two-way-replay.md)) put a linked workspace in every linking machine's own database and had each of them write it. It reached `main`, never a release, with 19 open bugs. Nearly all had one of four causes:

- **Writes get undone.** A write wasn't final until the service ordered it, so an earlier write from elsewhere meant undo, apply, redo, and whatever pointed at an undone row broke.
- **One machine's writes land in two databases.** Shared work went into everyone's own database and the rest into copies, so a global change could name a session that wasn't there.
- **The true state exists only in one service's order,** so leaving, returning, or changing service merged two histories.
- **A takeover changes who writes old rows.**

Fixing the bugs one by one leaves the causes, so the owner had it rebuilt ([decision](../product-decisions.md#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)). A shared workspace is now a **Group** of **Parts**, one per machine. Each part is an ordinary workspace in its own machine's database, and every other machine holds it as a **Read-only copy**, as 0.6.0 does. The Cadre track `sync-service` deletes the first build in its phase 6 and builds this from phase 7 ([spec](../../.cadre/tracks/sync-service/spec.md)).

## Rules that always hold

1. Each row has one writing machine, for life. Nothing is undone or renumbered.
2. A copy equals what its writer had after one of its own writes.
3. Anything shared is worked out from the parts, and comes out the same in whatever order they arrive.
4. A reference to another machine's row, or from a global change to its session, is a label. When the row isn't here it shows "not here yet", and never fails.
5. Connecting afresh sends the machine's own parts whole, and the newest send of a part wins.
6. Only a person's delete reaches into another machine's database, and it always wins.

## What follows from them

- **A write** commits in its machine's own database, final, and is then queued and relayed to the copies. There is no undo log and no conflict table.
- **Reads** join the parts into one list, Waiting on you included. Short IDs are per machine, so another machine's entry always shows its machine, and its part shows how old it is.
- **Name and thresholds** are the only values that can clash. Each carries a counter and which other values its writer had seen. The later one applies. When its writer hadn't seen the other, every session is told, and one set in the owner's words also reaches Waiting on you, where it stays until someone sets the value again having seen both. A rename is such a change, a write to the member's own part, so the service needs nothing new for it.
- **Workflows, the idle-after rule, and workspace friction policies** are copied when a machine links, and are each part's own from then on. Another machine's change is a notice, with a command to adopt it. An adopted friction policy keeps the owner's words it was set with.
- **Leaving, returning, or changing service** never merges anything: the part keeps working alone and is then sent whole, and the others' parts reappear as they join.
- **A takeover** makes a new session here, with the unfinished entries as new entries that continue the old ones. When two machines take over the same session, both show. A line that arrives late for the old session stays in the old part, marked.
- **Workspace instructions** work for the group as global ones do for every machine: each applies to every member's sessions, is read from its writer's copy, and changes only on the machine that made it. A machine that unlinks stops applying the others', and they stop applying its own.
- **Global, harness, and machine instructions** are outside every part, as in 0.6.0. A global change that arrives late from a deleted part still applies.

How workspace instructions, the idle-after rule, and workspace friction policies behave in a group is the orchestrator's engineering choice of 2026-12-23: the plan the owner approved doesn't cover them.

The costs, which the owner accepted: new entry IDs on a takeover, workflows that can drift apart, and an entry that can be finished while its blocker has just been reopened on another machine.

## What a group is

A group has no ID, so machines never have to agree on one. Each part keeps its own **membership**: the workspaces it linked to, by global ID, and the links from other parts that it ended by unlinking. A group is every part connected by a link that stands, worked out whenever it's read (`orcnotes_core::sync::group`, `orcnotes::group`).

- Only a part's own machine writes its membership, so rule 1 holds, and the result is the same in whatever order the parts arrive (rule 3).
- A machine that links names every member it knows, so the others stay together when one leaves.
- Each link has its part's count of changes, never a clock's time. Unlinking ends each link it has seen up to that count, and a later link stands again.
- `workspace link` refuses to give one machine two parts of a group, as a second clone of the repository would. A Git worktree uses its main checkout's workspace, so it needs none.
- A workspace this machine recorded as deleted is no member. What it ended by unlinking went with it, so a link another part made to it would otherwise stand again.
- A membership is one value in `sync_state`, so linking needs no schema step. A new schema version would make a 0.7.0 machine refuse every snapshot from an updated one, whether or not it's linked.

The alternative was an ID that the first link makes and the others take. It was rejected because two machines that link at the same time make two IDs, which then need a rule that merges them.

In a joined list, an entry or session is its machine and its short ID. It's written as its machine-qualified reference, such as `orcnotes://mac@repo/entry/e1` ([ADR 0003](0003-references-and-ids.md)), which opens it on every machine, so no new syntax is needed.

## How a link travels, and how joined reads work

A machine sends its membership whole, with its workspace's Git remote, as the operation `workspace.group`. It records one whenever what it holds differs from what it last recorded, so no path that writes has to remember to, and a later one replaces an earlier one. A machine older than 0.8.0 stops its catch-up at the first one, as at any operation it can't read, and goes on from there once it's updated; what it writes still goes out. The service stores and relays it like any other, once it has the new release itself.

A joined read runs the ordinary read in this machine's own database and then in each other member's read-only copy, and puts the results together: there's no joined database to keep up to date. Each result keeps its part, so it's shown with its machine, its reference, and how old the part is. A part that can't be read is left out with a notice, so one bad copy never hides the rest. No speed was set for it: a read costs one more read-only open per machine.

## How duplicates are merged

Two linked projects can hold the same work twice. An agent, never Orc Notes, says which entries are the same (sync-service FR-065).

- **A merge is a mark** in the membership of the part whose machine made it: the duplicate and the kept entry by global ID, the version the duplicate had, why, and when. The membership already travels whole as `workspace.group`, so a merge and its undoing need no new kind of operation, and rule 1 holds. A mark that's undone stays, with why.
- **What a list shows is worked out from every part's marks** whenever it's read (`orcnotes::merged`), and comes out the same in whatever order they arrive. A mark counts while both entries are in linked parts and neither is deleted. When several parts mark one duplicate, the mark that saw its latest version counts, then the earliest written. A duplicate that has changed since and isn't finished shows again. Chains lead to the last entry; entries merged into each other in a circle all show. So no order of merges, and no machine being offline, can hide work.
- **Adopting is one operation**, `entry.adopt`, for every entry the command names. Built from the operations that exist, one adopted entry would be several: an add, its checklist, its links, its deadline. A machine that received only some of them would show half an entry, and adopting a whole project would count as hundreds of writes against the checkpoint cadence. As one operation it's applied whole or not at all. The marks on the originals go with the membership.

Finding duplicates by their titles was rejected: the owner doesn't want the platform to decide ([decision](../product-decisions.md#ship-linking-first-in-a-smaller-form-in-080)). Moving the original was rejected because it would give a row a second writer.

## Left open for the builders

It is settled in the pull request that builds it, and recorded here:

- how the service takes a delete from any member while it still answers a 0.6.0 machine and runs no rule ([ADR 0017](0017-sync-service-stores-and-relays.md)).

## Considered Options

- **Keep the first build and fix its bugs one by one.** Rejected: the four causes stay, and each fix in review found new orderings.
- **Trim the first build,** with no change of service or takeover while a workspace is linked. Rejected: it still undoes and redoes writes, and 11 of the 19 bugs stay.
- **The service holds the only true copy and runs the rules.** Rejected: a write made offline waits, or shows and may be undone later. The service would have to upgrade in step with every rule change (ADR 0017), and end-to-end encryption would be ruled out for good.
- **One machine owns the workspace and applies everyone's writes.** Rejected: the others wait whenever that machine sleeps.
- **Parts joined when read** (chosen). ADR 0027 rejected this because a rule that spans sessions, such as finishing an entry blocked by another machine's entry, would read two databases with no single transaction or order. That is still true, and is the third cost above. Building the other way showed that it costs far less than undoing writes.

## Evidence, and its limits

A throwaway model of three machines and two services kept every rule over 34,261 random histories of writes, partial syncs, pauses, removals, returns, service moves, takeovers, and deletes, and caught all eight versions with one rule broken on purpose. It has no SQLite, short IDs, operations sent in parts, crashes, restored backups, real checkpoint rules, or workflow changes, so the track tests those through the real CLI and service.

A machine whose database is restored from an old backup still can't sync its next write ([#287](https://github.com/Hexsis-LLC/orc-notes/issues/287)). 0.6.0 has that fault too, and it needs its own fix.
