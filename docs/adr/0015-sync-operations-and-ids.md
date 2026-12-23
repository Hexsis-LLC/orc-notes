---
status: accepted
---

# Sync operations in an envelope, ordered by the service, with global IDs and short IDs by slot

> Amended on 2026-12-23: the service's order no longer decides anything between two machines' writes in a shared workspace ([decision](../product-decisions.md#rebuild-shared-workspaces-from-parts-each-written-by-one-machine), [ADR 0031](0031-shared-workspaces-from-parts.md)). Each machine writes only its own part, and its copies elsewhere apply that machine's operations in the order it made them. So no machine goes back to the last confirmed state and applies its own operations again, as "One order, from the service" below and the note of 2026-12-12 say, and that note's `sync.settle`, `workspace.merge`, and `workspace.unlink` go. No copy is folded into the main database either, so nothing stamps the rows from before a machine connected, which the second note of 2026-12-04 left to that fold: they go on belonging to the machine whose database or copy holds them. The envelope, the global IDs, and the short IDs by slot stand.

> Amended on 2026-12-12: from 0.7.0 the service's order decides each **Linked workspace** in the database of every machine that links it, not only in copies ([ADR 0028](0028-two-way-replay.md)). A machine applies its own write at once as an **Unconfirmed operation** and rewinds it when an earlier operation arrives. Four kinds join the catalogue, recorded only by a 0.7.0 machine: `workspace.link`, `sync.settle`, `workspace.merge`, and `workspace.unlink`; a 0.6.0 machine stops at the first one with `SYNC_UPDATE_REQUIRED` ([ADR 0027](0027-shared-workspaces.md)).

> Amended on 2026-12-04, for deleting a workspace ([ADR 0023](0023-let-only-a-person-delete-a-workspace.md), workspace-delete plan phase 2): two kinds join the catalogue. `workspace.delete`, recorded once, or as several numbered `part` of `parts` when its lists would pass the 256 KiB limit, never as `operation.part`, carries the deleted workspace in its envelope and three lists: `scrubbed_operations`, the scrubbed envelopes (named so because a body's own `scrubbed` marks a scrubbed operation, and the two share the flattened body), `erased`, and `parted`. `operation.erased` keeps an operation's `op`, `machine`, `machine_seq`, `workspace`, and times, and holds no body; every machine applies it as nothing. On the deleting machine, every outbox row of the workspace becomes one in place, its `seq` and `sent_at` kept, so no machine's sequence gains a gap. An operation sent in parts that the delete keeps scrubbed, a machine-level one naming one of the workspace's sessions, a friction settlement's global instruction, or a `machine.snapshot` whose instruction events named its sessions, is rewritten in place: its scrubbed whole is split again into parts that reuse the original parts' op IDs, `machine_seq`s, and `of`, at most as many as before, a part's slice growing up to the service's limit when it must, and a part left over is erased and listed, so it keeps its place in the stream. Parts left without the rest that name one of its sessions are erased. The delete splits the machine's unsent operations over the limit first, as a send would, so what it carries keeps its `machine_seq`. Each identity of a machine is recorded under its service in `sync_state`, as `identity:<machine id>`, on connecting, in a write transaction, and before sending, never on a read, and kept through a switch of service.

> Amended on 2026-12-04: global, harness, and machine instructions are numbered by slot too, ending in the slot followed by 0 ([ADR 0003](0003-references-and-ids.md)), since from schema 9 they apply on every machine the owner connects.

> Amended on 2026-12-04: a session names the machine it was started on (`sessions.machine_id`), and each history row the machine that wrote it (`written_on`), only once that machine connected; replay into a copy writes the sending machine, and a snapshot carries both as written. A session or history row from before its machine connected has neither, in its own database and in other machines' copies, and belongs to the machine whose database or copy holds it. Nothing rewrites those rows; the fold of the copies into the main database, in the `sync-service` track's phase 4, stamps them ([decision](../product-decisions.md#show-where-each-workspace-lives-on-every-machine)).

> Amended on 2026-12-04: an operation too large for the service, over 256 KiB of JSON in bytes as the service measures it, is sent in parts (review B H1 of PR #101; bytes, not characters, and no margin below the limit, after review round 2). At send time the machine replaces it in its outbox with `operation.part` operations, each carrying the whole's ID (`of`), its number and the count (`part`, `parts`), the workspace's name when the whole is a workspace's snapshot, and a slice of the whole envelope's JSON text under 192 KiB in bytes as an escaped string, so each part stays under 256 KiB in bytes. The parts take the whole's `machine_seq` and the next ones, and every later unsent operation and the machine's count move up past them; nothing sent ever moves. This covers the snapshot a 0.4.0 machine queued when it connected, which it never sent: the split reads it as plain JSON, so a body an earlier release wrote splits too. A receiver keeps each part in its copy of the sender and applies the reassembled whole, parsed as the envelope it was, when the last part arrives, with the last part's `seq`.

> Amended on 2026-12-01: phase 2 of the `sync-service` track built the catalogue. A machine records operations once it's connected: one per CLI write, in the write's own transaction, in `sync_outbox`, with `machine_seq` from `sync_state`. A write that changes only this machine records none: `workspace link`, the skill, update settings, and `sync`. The body is typed per kind, as below, and every row it names is given by global ID; [ADR 0019](0019-typed-sync-operations.md) records that format, and why it replaced a first build that recorded the command's words. Connecting also records one `workspace.snapshot` per workspace the machine already had ([decision](../product-decisions.md#share-every-workspace-when-a-machine-connects)).

> Amended on 2026-12-01: the claim under Short IDs by slot that two machines never take the same short ID didn't hold for instructions. They were numbered across the machine, and a machine's numbers from before it connected, and its global and harness instructions, use every last digit, so another machine's slot could take one. Instructions are now numbered within their workspace by slot, as entries and fog items are; global and harness instructions, which apply only on their own machine and which other machines see read-only, take numbers ending in 0, which no slot is; and connecting moves the instructions it must into those spaces ([ADR 0003](0003-references-and-ids.md)).

> Amended on 2026-12-03: a removed machine leaves rather than pauses ([decision](../product-decisions.md#treat-disconnecting-as-a-pause), [issue #83](https://github.com/Hexsis-LLC/orc-notes/issues/83)). Disconnecting a connection the service removed keeps no paused connection, so the machine numbers as one that never connected and never in the slot the service freed. A paused machine the admin removed and added again no longer renumbers its backlog as the new machine: that connect, and one after leaving, is a fresh first connect, which drops every unsent operation and forgets every `shared:` key in `sync_state`, so the new identity shares everything again; each `machine_seq:` count goes back to the last operation that identity sent, as the next note says, so the new identity counts from 1.

> Amended on 2026-12-03, again: connecting to another service is the same fresh first connect, `Backlog::Fresh`, and `Backlog::Drop` goes ([issue #84](https://github.com/Hexsis-LLC/orc-notes/issues/84)). A fresh connect forgets every service's `shared:` keys, not only the new one's, so a return to a service this machine left shares everything again. It sets each `machine_seq:<machine>` back to the highest `machine_seq` that machine has sent, and removes it for one that sent nothing, rather than forgetting it: a machine returning to a service as the same identity continues after what that service received, with no gap and no repeat, and a new identity counts from 1. A newer snapshot of a workspace replaces the copy a receiving machine holds of it.

> Amended on 2026-12-02: disconnecting is a pause ([decision](../product-decisions.md#treat-disconnecting-as-a-pause)). A disconnected machine keeps writing as the connection it paused, numbers in its slot, and records every write. `machine_seq` is counted per machine (`machine_seq:<machine>` in `sync_state`), so a new identity starts at 1. Connecting again settles the backlog first, in the share's transaction: the same machine on the same service keeps it; the same service with a new identity, after a removal, renumbers it as the new machine; another service drops it, since that connect's snapshots carry what it did.

> Amended on 2026-12-04: the kinds gain `workspace.rename`, at body version 1, an addition under the per-kind versions: its `args` hold `from`, `to`, and `reason`, the envelope's `workspace` names the workspace by global ID, and its `expect` records the workspace with the name it had (`Expect::WorkspaceRename`), which replay doesn't check yet. A workspace's snapshot carries schema 8's `workspace_renames`. Replay applies a rename through the rename's own command with no ownership check, since replay marks every workspace it applies as received ([decision](../product-decisions.md#let-agents-rename-a-workspace), [ADR 0024](0024-rename-a-workspace-with-former-names.md)).

> Amended on 2026-12-23: a machine whose database is restored from an earlier backup finds the sync service holding more of its operations than it counted, by `hello`'s `machine_seq` or a `SEQ_CONFLICT`. `orcnotes sync now` then counts on from what the service holds and shares the machine's own part again, whole: a `machine.snapshot`, then a `workspace.snapshot` of each of its own workspaces, both with version 1 bodies, as an ordinary first share has, so a 0.6.0 machine meets nothing it didn't already. The newest share wins, so the other machines' copies end as the restored machine is. It first compares the operations the service holds with its database, and says what the restored machine no longer has. A machine-level instruction it lost goes back in as removed, so the share takes it off the other machines and the sessions that acknowledged it still name a row. A workspace it no longer has stays in the others' copies. A machine added again under a new identity makes the same comparison when it connects. None of this runs while a workspace on the machine is linked ([#287](https://github.com/Hexsis-LLC/orc-notes/issues/287)).

On 2026-11-30 the owner decided that their own machines sync through a service they host, and approved the sync plan, version 4 ([decision](../product-decisions.md#build-sync-to-the-approved-plan)). Every machine must end in the same state from the same changes, while each keeps working offline and keeps its short IDs, such as `e71`. This records what a change looks like on the wire, what orders changes, and how rows are named across machines. The Cadre track `sync-service` builds it: the format and IDs in its phase 2, sending in phase 3 ([spec](../../.cadre/tracks/sync-service/spec.md)).

## The operation

Each CLI write records one **Operation**: what the write meant, such as "add entry e71 titled …", not which table rows it changed. Every operation travels in an envelope, which the service reads, around a body, which only Orc Notes on the machines reads:

```json
{"v": 1,
 "op": "0193f6c2-8a1e-7c3d-9b2f-4e5a6b7c8d9e",
 "machine": "0193a1…", "machine_seq": 412,
 "workspace": "0193b0…",
 "schema": 6, "written_by": "0.6.0",
 "written_at": "2026-11-30T13:58:04.112Z", "base_seq": 9030,
 "kind": "entry.add",
 "body": {"…": "…", "expect": {}, "effects": {}}}
```

- `v` is the envelope's version. A reader refuses one it doesn't know.
- `op` is the operation's global ID. Sending one twice is harmless: the service keeps the first.
- `machine` and `machine_seq` say who wrote it and that machine's own count, 1, 2, 3, with no gaps, so one machine's operations can't be reordered.
- `workspace` is the workspace's portable ID. Only a workspace's create and rename operations also carry its name, for the service's web UI.
- `schema` and `written_by` are the database schema and the Orc Notes version that wrote it. Each `kind`'s body has its own version. A machine stops at the first operation it can't read, with `SYNC_UPDATE_REQUIRED`, and readers for every earlier body version are kept.
- `written_at` is the writer's clock, and every row the operation writes carries it on every machine. `base_seq` is the newest `seq` the writer had applied, which tells a clash from a change made after seeing the other. Neither decides the order.
- `body` names every row by its global ID, never a local row number or a name. `expect` says what must still be true to apply it as written, such as the old value of a field it changes. `effects` carries the holds the write raised, such as a checkpoint it opened, which the writing machine judged and every machine records as written.

The service stores the envelope unchanged and adds `seq` and `received_at`.

## One order, from the service

The service gives each operation the next `seq` as it stores it: one series for every machine and workspace. Every machine applies operations in `seq` order through the core's rules, so every machine ends in the same state. A machine's own operations that the service hasn't confirmed are always its newest; when older ones arrive, it goes back to the last confirmed state, applies them, and applies its own again on top.

## Global IDs

Every machine, workspace, synced row, and operation gets a UUID version 7 beside today's local number. Local integer keys stay, so today's queries and the app's reads keep working; operations use only global IDs.

## Short IDs by slot

The service hands each connected machine a slot from 1 to 9 when the owner adds it, and frees it when the machine is removed. A machine numbers a new entry, fog item, or instruction with the next number above every number it has seen that ends in its slot. So two machines never take the same short ID, offline or not, and existing IDs keep their numbers. Instructions gain a `number` column for this, since today `i<N>` is the row ID. Checkpoints are per session and keep their numbering. The cost is gaps, and at most nine connected machines.

## Considered Options

- **Sending changed rows, or the SQLite session extension's changesets.** Rejected: a row change can't be checked against the rules on another machine, and it ties the format to the schema.
- **Ordering by the writers' clocks, as version 2 of the plan did with no referee.** Rejected: clocks drift, and with a service there is a referee that sees every operation.
- **A CRDT per table.** Rejected: the rules, such as a workflow's transitions and finishing an entry, aren't commutative merges; they need one order and a refusal.
- **Random UUIDs (version 4).** Rejected: version 7 sorts by creation time, which keeps indexes local and logs readable.
- **Short IDs from the service at write time.** Rejected: a write would need the network, and offline use must not change.
- **A machine prefix on short IDs, such as `m2-e71`.** Rejected: it changes every reference and every ID agents type. Slots keep the format.

Accepted on 2026-11-30 ([decision](../product-decisions.md#build-sync-to-the-approved-plan)).
