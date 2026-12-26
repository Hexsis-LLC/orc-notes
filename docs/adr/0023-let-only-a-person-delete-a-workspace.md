---
status: accepted
---

# Let only a person delete a workspace, and delete a shared one everywhere

> Amended on 2026-12-26: the first build of shared workspaces, which no release had, is deleted ([decision](../product-decisions.md#rebuild-shared-workspaces-from-parts-each-written-by-one-machine), [ADR 0031](0031-shared-workspaces-from-parts.md)), so the note of 2026-12-12 below doesn't hold. Linking no longer puts another machine's workspace in this machine's database; one that a development build put there stays. What that note says of deleting from any linking machine, merges, and forks was planned for that build and never built. Today a person's delete of a linked workspace, from the CLI or the app, is refused with `WORKSPACE_LINKED`, saying to unlink it first. After that it deletes this machine's own part, on the service and in the other machines' copies too, and the other machines keep their parts. The service takes a delete only from the machine that first sent the workspace's operations, as this record says. The owner's decision stands and isn't built yet: phase 12 of the `sync-service` track (FR-061) lets a person on any machine that shares a workspace delete it everywhere ([Let any linked machine rename and delete a shared workspace](../product-decisions.md#let-any-linked-machine-rename-and-delete-a-shared-workspace)).

> Amended on 2026-12-26 (`prune-old-work` phase 4, [ADR 0017](0017-sync-service-stores-and-relays.md)):
>
> - `WORKSPACE_COPY_SOURCE` no longer refuses the delete of a workspace another was made from once a full copy of the made one has replaced its creation, on the service and in this machine's outbox. Until then a machine that was away would make it from the source, so it needs the source's operations; after that it reads the made workspace's own copy. The refusal is judged from the outbox, so it ends by itself.
> - A delete also changes rows of other workspaces, which "What a delete removes" doesn't say. An entry's next step and a checkpoint each keep a log mark, the last log line there was when they were written, and that line may be another workspace's. Before the delete removes its lines, it moves each mark that names one to the last earlier line of the mark's own workspace, or to none. A mark only tells which of its own workspace's lines came later, so it tells the same as before. The same happens before a newer full copy replaces a workspace in a machine's read-only copy. Without it both failed on a foreign key ([#383](https://github.com/Hexsis-LLC/orc-notes/issues/383)).

> Amended on 2026-12-12: a person on any machine that links a shared workspace can delete it, not only on the machine that first shared it, and the delete erases it from every linking machine's database, the owning machine's included, and from every copy ([decision](../product-decisions.md#let-any-linked-machine-rename-and-delete-a-shared-workspace), [ADR 0027](0027-shared-workspaces.md)). The service takes the delete from any linking machine, and it erases the operations of every workspace merged into it too. A delete ordered before an unlink also removes the fork that unlink made. A machine that doesn't link the workspace is still refused with `WORKSPACE_ON_OTHER_MACHINE`.

No command deleted a workspace, so a leftover one was shared when a machine connected ([issue #96](https://github.com/Hexsis-LLC/orc-notes/issues/96)). The owner decided that only a person deletes a workspace, from the CLI or the app, that agents can still create one, and that deleting a shared one erases it from the sync service and every other machine ([decision](../product-decisions.md#let-only-a-person-delete-a-workspace)). The Cadre track `workspace-delete` builds it ([spec](../../.cadre/archive/workspace-delete/spec.md)).

## Telling a person from an agent

`orcnotes workspace delete <name>` is a `Person` command (`Command::kind()`), a kind for commands only a person completes. It runs after `NOT_INSTALLED_CLI` and the data-folder move, and skips the skill gate, the session protocol, and the context check, which concern agents.

It goes ahead only when standard input and standard output are both terminals and `--json` isn't given; otherwise it refuses with `HUMAN_ONLY` before it reads the workspace. At a terminal it shows what the delete removes and asks the person to type the workspace's name, refusing anything else with `DELETE_NOT_CONFIRMED`. A `Person` command logs its refusals with no locator. `sync connect --abandon-deletes` and `sync disconnect --abandon-deletes` follow the same rule.

This is a convention, not proof: an agent whose harness gives it a pseudo-terminal, or that drives `script`, `expect`, or tmux, could type the name. The skill tells agents never to try, and the refusal log shows an agent that did.

## What a delete removes

`workspace::delete` runs in one `BEGIN IMMEDIATE` transaction with foreign keys on and `PRAGMA secure_delete = ON`:

- it removes the workspace and every row that belongs to it, the refusal log's rows that name it included, since SQLite can give a later workspace the same `id`;
- it sets to NULL the session references that global rows hold (`instruction_events.session_id`, `instructions.removed_session_id`, and the global rows of `friction_policies` and `friction_policy_events`), keeping the machine's global history;
- it handles the sync bookkeeping below.

A test reads every table from `sqlite_master` and requires each, or each group of a mixed table's rows, to be placed in a map of four kinds: owned, global with a nulled reference, machine-local, or sync bookkeeping keyed by global ID. A table the map doesn't place fails it.

Orc Notes makes no backup first, and there is no undo; the typed name is the safeguard. After the commit a `TRUNCATE` checkpoint takes the deleted pages out of the files, retried until it succeeds while a reader holds the log. The **record of deletions**, `deleted-workspaces.json` in the data folder, written whole outside the database so the delete needs no migration, remembers each deleted workspace's name, repository path, and global ID, so a checkout of it gets `WORKSPACE_DELETED` instead of `WORKSPACE_NOT_INITIALISED` or `WORKSPACE_NOT_FOUND`. `orcnotes init` is unchanged.

## Deleting a shared workspace everywhere

- **Two operation kinds.** `workspace.delete` carries the workspace's global ID and the scrubbed envelopes below, split into numbered parts under the service's 256 KiB limit. `operation.erased` is an erased operation: an operation's `op`, `machine`, `machine_seq`, and `workspace`, with no body, applied as nothing.
- **The deleting machine** turns every outbox row of the workspace, sent or not, into an erased operation, keeping its sequence numbers, records `workspace.delete`, and deletes the workspace's `shared:` keys. It keeps erased operations rather than removing or renumbering rows because a send that timed out may already be stored.
- **Scrubbed operations.** An operation that changed the machine's global rows from one of the workspace's sessions (a global or harness instruction's change, a global friction policy's change, `machine add`, and a friction settlement's global instruction) is kept as the machine's global history. Its scrubbed form, at a new body version of its kind, keeps the change, its machine-level rows' IDs, and the acting session's ID and name, and drops `carry_out`, `effects`, and the rows made in the session. Replay applies it with no acting session and checks no holds. Only the deleting machine can compute it, since only it knows which rows were made in the session, so `workspace.delete` carries the scrubbed envelopes.
- **The sync service** erases only for the machine that first sent the workspace's operations. It turns every stored operation of the workspace into an erased operation, replaces stored copies with the scrubbed envelopes by op ID, and keeps the `workspace.delete` as a tombstone. It reads only envelope fields, never a body ([ADR 0017](0017-sync-service-stores-and-relays.md)). Its nightly backups age out.
- **Other machines** remove their read-only copy, replace their received operations the same way, and add the workspace to their record of deletions. A machine that missed the delete learns of it from the tombstone.

A machine refuses to delete another machine's read-only copy (`WORKSPACE_ON_OTHER_MACHINE`), a shared workspace on a machine the admin removed (`SYNC_MACHINE_REMOVED`), one it shared under an earlier identity, and a shared copy source (`WORKSPACE_COPY_SOURCE`). Only the machine's own outbox says what was copied from a workspace, so `orcnotes init --from` refuses a workspace linked here from another machine (`WORKSPACE_ON_OTHER_MACHINE`). It refuses switching services, leaving a removed connection, or reconnecting under a new identity while a delete waits unsent (`SYNC_DELETE_UNSENT`), until the person abandons the deletes.

## The release gate

The owner said "Wait for sync phase 3", so no release carries a local-only delete. The track's phases merge into an integration branch, `track/workspace-delete`, which reaches `main` only once deleting everywhere is built. A check in the release scripts' preflight also refuses a tree that has the command but not the `workspace.delete` operation, the service's `erase_workspace`, and the receiver's `apply_workspace_delete`. The track removes the check once it is merged.

The track merged into `main` with [#184](https://github.com/Hexsis-LLC/orc-notes/pull/184), with deleting everywhere built, so its plan's task T5.1 removed the check, its `release-tools release-gate` subcommand, and its tests, and release builds no longer run it.

## Considered Options

- **Telling a person from an agent:**
  - **A terminal and the typed name** (chosen by the owner, "Terminal + typed name"): works in every harness and on a machine with no app.
  - **The app only:** the strongest separation the stack offers, since agents reach Orc Notes only through the CLI, but it narrows "via CLI or App".
  - **A one-time code shown in the app and typed into the CLI:** as strong as the app only, but it needs the app running and two steps.
  - **The operating system's authentication** (Touch ID, polkit): the only check an agent can't pass, but platform code on both platforms. A later option.
  - **A flag such as `--i-am-the-user`, or detecting a harness from its environment:** rejected; agents would pass the flag, and an agent can unset the environment.
- **Undo:** a backup first was rejected by the owner ("No backup"); a soft delete would keep the data, the repository's claim, and a rule for sync.
- **A shared workspace:** deleting it only locally would leave it on the service and bring it back on replay; refusing it until sync could delete it everywhere was the owner's choice ("Wait for sync phase 3").
- **Removing or renumbering a deleted workspace's operations** rather than erasing them in place: rejected, since a stored operation's sequence number must keep its meaning.
- **The service computing scrubbed forms from bodies:** rejected, since the service never reads bodies and can't tell which rows were made in the session.
- **A schema migration for the record of deletions:** rejected for a file in the data folder, so the delete adds no schema version.

Accepted on 2026-12-03 ([decision](../product-decisions.md#let-only-a-person-delete-a-workspace)).
