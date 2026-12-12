---
status: accepted
---

# Replay a linked workspace in the service's order, rewinding own writes through an undo log

> Amended on 2026-12-12: records how the undo log is kept, what it costs an own write, and the gap it leaves (sync-service T6.4), and the times received `--since` selects by (T6.5).
>
> Amended on 2026-12-12: a catch-up commits as it goes, an update's undo puts back only the columns it changed, and a rewind that can't be made is a conflict rather than a failed catch-up (review of PR #210).

A **Linked workspace** is written on several machines at once ([ADR 0027](0027-shared-workspaces.md)). The approved plan says every machine replays every operation in the sync service's order through the same rules, holds are judged once by the machine that wrote, history is rebuilt by replay, and a change that no longer fits holds its session until its agent settles it ([decision](../product-decisions.md#build-sync-to-the-approved-plan)). The owner decided on 2026-12-12 that agents settle those conflicts, except one over the owner's words ([decision](../product-decisions.md#let-agents-settle-sync-conflicts-except-over-the-owners-words)). The Cadre track `sync-service` builds it in phases 6 and 7.

## One order, and own writes applied at once

The service numbers every operation (`seq`, [ADR 0015](0015-sync-operations-and-ids.md)), and every machine applies a linked workspace's operations in its own database in that order. A command never waits for the network: a machine applies its own write at once, as an **Unconfirmed operation**, and sends it after.

When an operation arrives that the service ordered before own operations already applied, the machine rewinds those own operations, applies the arrival, and applies them again on top. Each own operation applied ahead of the service's order keeps an undo log of the rows it changed, local to the machine and never sent; a rewind, at most 50 arrivals, the reapplying, and the cursor move are one transaction, which ends early before an operation for a copy, so a failure leaves the database as that transaction found it, a catch-up that runs out of its command's network budget keeps what it applied, and a write waits on the database for one transaction at most. An own operation is confirmed once the service has numbered it and every operation before it is applied, and its undo log is then dropped.

## The undo log

SQLite's `TEMP` triggers keep the undo log. Each connection installs them once on every replayed table, and they record only while an own write or a reapplied operation runs: an insert logs the delete that takes it back, an update logs the columns it changed as they were, and a delete logs the insert that restores it with its `rowid`. An update's undo puts back only what it changed, so a rewind leaves alone a column that a write it doesn't rewind, such as one of a global instruction, changed on the same row since. The machine's local tables are left out, since they are never replayed: the outbox, the sync state, the applied and undo logs, the conflicts, skill acknowledgements, refusals and check prints. Operations that create, snapshot, locate, link or delete a workspace, the machine snapshot, and parts and erasures are never rewound, so they keep no undo log.

A catch-up commits as it goes. One SQLite transaction applies or confirms at most 50 operations, and commits before an operation applied into a copy, so an agent's write in another process waits on the database for one transaction at most, never a whole page of a catch-up. Each write inside a transaction is a savepoint, so a failed arrival or reapply leaves the database as that write found it. A workspace's unconfirmed operations are rewound once per transaction, before the first operation another machine wrote, and the ones still rewound are applied again on top, with fresh undo logs, before it commits. An operation already committed is passed by when it comes again, since each linked workspace keeps its own cursor and the applied log names every operation; the machine's cursor moves at the end.

Measured on 2026-12-12 with a release build on an Apple M1 Max, over a workspace of 729 entries: a write takes about 0.18 ms, and 0.35–0.41 ms with its undo log. Installing the triggers adds 5.1–5.7 ms the first time a command writes, so an own write costs about 5.5 ms more, well inside NFR-004's 50 ms.

A rewind takes back only own unconfirmed operations, so it can't be made when a later write it doesn't rewind depends on a row it takes back: an operation of no workspace held here, such as a global instruction, whose pending row names a session an unconfirmed operation started. Then, and when an undo log is missing or can't be read, the rewind takes nothing back, and the arrival it came before is a conflict on this machine, logged; the catch-up goes on and the cursor moves. Failing the catch-up instead would meet the same arrival first at every later catch-up, and the machine would never receive anything again.

## Holds are facts; the rules are checked again

Replay keeps the holds the writer recorded (`effects`) and never judges them again, so no write already made is refused on replay because of a pending instruction, an overdue entry, or a context check. It checks again only what keeps the data whole: names resolve, uniqueness, ownership, the workflow graph, finish checks and links, `HUMAN_NOTE_REQUIRED`, and the operation's `expect` ([ADR 0019](0019-typed-sync-operations.md)). A harness a session names is checked only to be well formed, since another machine may accept a harness this one doesn't. An operation whose effect is already so is a no-op, and one that clears a hold that's gone is moot.

## Sync conflicts

An operation that fails one of those checks becomes a **Sync conflict**, holding its session with `SYNC_CONFLICT_PENDING`, together with that session's later operations that depend on it. Every machine reaches the same verdict on the same order, its copies included, which record a conflict rather than stop, so each has the same short ID, `sc<N>`, everywhere. An agent settles it with `orcnotes sync settle <id> --redo … | --drop --reason <text>`, which records a `sync.settle` operation, so it ends on every machine; one over the owner's words needs fresh `--user-said`. The settling and sync commands run while a conflict holds the session, as ADR 0006's exemptions require.

## History

Versions are rebuilt by replay, with `written_on` and `applied_at`. Version numbers follow the service's order, so a version whose operation, or one before it, isn't confirmed is marked `final: false`: a reorder may still renumber it. `changes --since` and `log --since` select by the time this machine received a change: the history tables' `applied_at`, and, from schema 11, the time received of log lines, friction occurrences and settlements, checkpoints and their settled items, and retros, stamped by triggers from the write's time applied. An arrival is stamped with this machine's clock when it applies it, and always later than the arrival before it in the catch-up, by a millisecond if need be, so `--since` one never leaves out the next; an own operation applied again after a rewind keeps the time it was first applied here. The JSON gives `written_on` and `final` everywhere, but the text of `entry history` names the machine and marks `not final` only in a workspace another machine links, so elsewhere it reads as it did before machines synced.

## Considered Options

- **Wait for the service's number before applying an own write.** Rejected: every write would wait on the network, and an unreachable service would block work, against "an unreachable service never fails or refuses a command".
- **Last writer wins per field, or a CRDT.** Rejected: the rules span rows, such as a workflow's graph or an entry blocked by another, and no per-field merge keeps them; replaying through the CLI's own rules does.
- **Let the service run the rules and refuse what doesn't fit.** Rejected by [ADR 0017](0017-sync-service-stores-and-relays.md): the service stores and relays.
- **Keep the undo log with SQLite's session extension.** Rejected: it records changes at about 0.1 ms a write, but building it needs rusqlite's `session` feature, which generates SQLite's bindings at build time and so needs libclang in CI, the Linux release image and the service image.
- **Rewind by restoring a checkpoint of the whole workspace taken before the first unconfirmed operation.** Rejected: simpler, but it copies the workspace's rows on every own write while any is unconfirmed, against NFR-004's 50 ms. A rewind the undo log can't make is a conflict instead.
- **Keep a catch-up in one transaction.** Rejected: a failure would leave the database as the catch-up found it, but a page of 500 operations holds the database's write lock for seconds, so an agent's write in another process waits seconds for it, or fails once SQLite's busy timeout passes.
- **Rewind by rebuilding the workspace from its snapshot.** Rejected: a catch-up would cost a whole replay of the workspace's history.
- **Judge holds again on replay.** Rejected: a write a machine already made and reported would be refused later, elsewhere, for a reason its agent never saw.
