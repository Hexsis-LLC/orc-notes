---
status: accepted
---

# Replay a linked workspace in the service's order, rewinding own writes through an undo log

> Amended on 2026-12-12: records how the undo log is kept, what it costs an own write, and the gap it leaves (sync-service T6.4), and the times received `--since` selects by (T6.5).

> Amended on 2026-12-12: records how sync conflicts are numbered, held, shown, and settled (sync-service T6.6).

A **Linked workspace** is written on several machines at once ([ADR 0027](0027-shared-workspaces.md)). The approved plan says every machine replays every operation in the sync service's order through the same rules, holds are judged once by the machine that wrote, history is rebuilt by replay, and a change that no longer fits holds its session until its agent settles it ([decision](../product-decisions.md#build-sync-to-the-approved-plan)). The owner decided on 2026-12-12 that agents settle those conflicts, except one over the owner's words ([decision](../product-decisions.md#let-agents-settle-sync-conflicts-except-over-the-owners-words)). The Cadre track `sync-service` builds it in phases 6 and 7.

## One order, and own writes applied at once

The service numbers every operation (`seq`, [ADR 0015](0015-sync-operations-and-ids.md)), and every machine applies a linked workspace's operations in its own database in that order. A command never waits for the network: a machine applies its own write at once, as an **Unconfirmed operation**, and sends it after.

When an operation arrives that the service ordered before own operations already applied, the machine rewinds those own operations, applies the arrival, and applies them again on top. Each own operation applied ahead of the service's order keeps an undo log of the rows it changed, local to the machine and never sent; the whole rewind, the arrivals, the reapplying, and the cursor move are one transaction per catch-up, so a failure leaves the database as it was. An own operation is confirmed once the service has numbered it and every operation before it is applied, and its undo log is then dropped.

## The undo log

SQLite's `TEMP` triggers keep the undo log. Each connection installs them once on every replayed table, and they record only while an own write or a reapplied operation runs: an insert logs the delete that takes it back, an update logs the full row as it was, and a delete logs the insert that restores it with its `rowid`. The machine's local tables are left out, since they are never replayed: the outbox, the sync state, the applied and undo logs, the conflicts, skill acknowledgements, refusals and check prints. Operations that create, snapshot, locate, link or delete a workspace, the machine snapshot, and parts and erasures are never rewound, so they keep no undo log.

A catch-up is one SQLite transaction, and each write inside it is a savepoint, so a failed rewind, arrival or reapply leaves the database as it was before the catch-up began. A workspace's unconfirmed operations are rewound once per catch-up, before the first operation another machine wrote, and the ones still rewound are applied again, with fresh undo logs, before the cursor moves.

Measured on 2026-12-12 with a release build on an Apple M1 Max, over a workspace of 729 entries: a write takes about 0.18 ms, and 0.35–0.41 ms with its undo log. Installing the triggers adds 5.1–5.7 ms the first time a command writes, so an own write costs about 5.5 ms more, well inside NFR-004's 50 ms.

A rewind takes back only own unconfirmed operations, so it fails, and the catch-up with it, when a later write it doesn't rewind depends on a row it takes back: an operation of a workspace not held here, such as a global instruction, that names a session an unconfirmed operation created. The interleaving tests of phase 6 decide whether that case falls back to the checkpoint below.

## Holds are facts; the rules are checked again

Replay keeps the holds the writer recorded (`effects`) and never judges them again, so no write already made is refused on replay because of a pending instruction, an overdue entry, or a context check. It checks again only what keeps the data whole: names resolve, uniqueness, ownership, the workflow graph, finish checks and links, `HUMAN_NOTE_REQUIRED`, and the operation's `expect` ([ADR 0019](0019-typed-sync-operations.md)). A harness a session names is checked only to be well formed, since another machine may accept a harness this one doesn't. An operation whose effect is already so is a no-op, and one that clears a hold that's gone is moot.

## Sync conflicts

An operation that fails one of those checks becomes a **Sync conflict**, holding its session with `SYNC_CONFLICT_PENDING`, together with that session's later operations that depend on it. Every machine reaches the same verdict on the same order, its copies included, which record a conflict rather than stop, so each has the same short ID, `sc<N>`, everywhere. An agent settles it with `orcnotes sync settle <id> --redo … | --drop --reason <text>`, which records a `sync.settle` operation, so it ends on every machine; one over the owner's words needs fresh `--user-said`. The settling and sync commands run while a conflict holds the session, as ADR 0006's exemptions require.

- **The ID.** `N` is the service's sequence number of the conflicting operation, so a machine needs no counter of its own to agree with the others, and a rewind never renumbers one. This machine's own operation that no longer fits when it's applied again after another machine's work, before the service has numbered it, is logged at once under a provisional number below zero, which holds the session as any conflict does; it takes its `sc<N>` when the service relays it back.
- **Held together.** Which later operation depends on the refused one isn't recorded, and the session's agent wrote every later one knowing what the refused one did, so every later operation of the session, by its global ID, counts as depending on it: none applies, each is logged `conflict` and kept with the conflict, the refused one first, with its envelope, so any machine can apply them again. A `sync.settle` is never held. An operation of no session, such as a workflow's change, isn't held.
- **Where.** This machine's own database, during a catch-up, and a read-only copy holding a workspace that has links, which records the conflict and goes on rather than stop. A copy of a workspace no machine links stops as before, as 0.6.0 does.
- **Settling.** `orcnotes sync show [<id>]` lists the unsettled conflicts of this machine's database and of every copy here, each with the refusal, the session, the operations held, and, on the machine whose session it holds, the exact settle commands. `orcnotes sync settle <id> --redo | --drop --reason <text>` runs only there, acting in the session the conflict holds, so it refuses `--session`, and it records a `sync.settle` operation, `{conflict, number, settlement, reason}`. `--drop` logs the held operations `dropped`. `--redo` applies them again, in order, in the settle's transaction, keeping what they change in the settle's undo log, so rewinding the settle takes them back too; a refusal of any refuses the settle, which then changes nothing. Elsewhere, a settle that applies its held operations again where one still doesn't fit applies as nothing, and the conflict stays, as it does on every machine replaying the same order. Rewinding a settle unsettles its conflict, since the conflicts' log is this machine's own and no undo log records it. In phase 6, `--redo` applies the operations as recorded, once what refused them is put right, such as a deleted entry restored or a taken entry handed back; phase 7 adds each command's own flags to `--redo` (FR-023).

## History

Versions are rebuilt by replay, with `written_on` and `applied_at`. Version numbers follow the service's order, so a version whose operation, or one before it, isn't confirmed is marked `final: false`: a reorder may still renumber it. `changes --since` and `log --since` select by the time this machine received a change: the history tables' `applied_at`, and, from schema 11, the time received of log lines, friction occurrences and settlements, checkpoints and their settled items, and retros, stamped by triggers from the write's time applied. An arrival is stamped with this machine's clock when it applies it, and an own operation applied again after a rewind keeps the time it was first applied here.

## Considered Options

- **Wait for the service's number before applying an own write.** Rejected: every write would wait on the network, and an unreachable service would block work, against "an unreachable service never fails or refuses a command".
- **Last writer wins per field, or a CRDT.** Rejected: the rules span rows, such as a workflow's graph or an entry blocked by another, and no per-field merge keeps them; replaying through the CLI's own rules does.
- **Let the service run the rules and refuse what doesn't fit.** Rejected by [ADR 0017](0017-sync-service-stores-and-relays.md): the service stores and relays.
- **Keep the undo log with SQLite's session extension.** Rejected: it records changes at about 0.1 ms a write, but building it needs rusqlite's `session` feature, which generates SQLite's bindings at build time and so needs libclang in CI, the Linux release image and the service image.
- **Rewind by restoring a checkpoint of the whole workspace taken before the first unconfirmed operation.** Kept as the fallback for the undo log: simpler, but it copies the workspace's rows on every own write while any is unconfirmed, against NFR-004's 50 ms.
- **Rewind by rebuilding the workspace from its snapshot.** Rejected: a catch-up would cost a whole replay of the workspace's history.
- **Number conflicts by a counter of each machine's own.** Rejected: machines that replay the same order would still count differently, and a rewind would renumber; the service's sequence number is the same everywhere.
- **Hold only the later operations that touch the refused one's rows.** Rejected: an operation records the rows it names, not what its agent read before writing it, so a later write that relied on the refused one could still apply and mislead; the session's agent decides with `--redo` or `--drop`.
- **Let a copy stop on a conflict, as it does on any refusal.** Rejected: every machine that links the workspace goes on past the conflict, and a copy that stopped would show less than they do, for good.
- **Judge holds again on replay.** Rejected: a write a machine already made and reported would be refused later, elsewhere, for a reason its agent never saw.
