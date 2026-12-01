---
status: accepted
---

# Sync operations in an envelope, ordered by the service, with global IDs and short IDs by slot

> Amended on 2026-12-01: phase 2 of the `sync-service` track built the catalogue. A machine records operations only once it's connected: one per CLI write, in the write's own transaction, in `sync_outbox`, with `machine_seq` from `sync_state`; a write that changes only this machine (`workspace link`, the skill, update settings, `sync`) records none. The `kind` is the command's name, such as `entry.add`. The body (`v` 1) is the command as it was given, `words`, without `--json`, `--verbose`, or `--workspace`, and the text it read from files or standard input, `inputs`, so it means what the write meant; beside them, `new` holds the global IDs and short-ID numbers its new rows took, in order, `refs` the global ID of each entry, fog item, instruction, and session its words name, `writer` the machine's name, slot, and the machines it knew, `expect` what the approved plan says each kind expects, and `effects` the instructions it made pending, the checkpoints it opened with their items, and the friction it made pending. A workspace's create also carries its name and Git remote. Replaying an operation parses its words and runs the same command code inside the operation's write scope (its time, machine, and recorded IDs), with its inputs instead of files; it fails when the replay makes other rows or raises other holds than the operation recorded, and gives each checkpoint it opened the writer's global ID. A recorded stream replayed into an empty database reproduces the writer's rows, versions, and events, apart from its checkout's path and when each row was applied here (`crates/orcnotes/tests/replay.rs`). Phases 3 and 4 send operations and replay other machines'; phase 4 replaces re-judging holds on replay with applying `effects`.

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
