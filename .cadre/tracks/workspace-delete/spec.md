# Specification: Let a person delete a workspace

- Track: `workspace-delete`
- Type: `feature`
- Revision: 18
- Status: proposed

## Goal and scope

No command deletes a workspace. Connecting a machine to sync shares every workspace on it ([decision](../../../docs/product-decisions.md#share-every-workspace-when-a-machine-connects)), so a leftover one is shared along with the real work. On the owner's Omarchy laptop, a test workspace (`tmp-wojf2wtddr`, probably from an agent that ran `orcnotes init` in a `mktemp -d` repository against the real data folder) had to be shared, because sharing was all or nothing ([issue #96](https://github.com/Hexsis-LLC/orc-notes/issues/96)).

The owner decided on 2026-12-03, relayed by the orchestrator: "Connect, then work on deletion (human only via CLI or App; agent can still create". Asked this track's questions the same day, the owner chose:

1. How the CLI tells a person from an agent: "Terminal + typed name".
2. A workspace already on the sync service: "Wait for sync phase 3". Then, asked "should deleting a workspace also erase it from the sync service?": "Erase it there too".
3. Backup and undo: "No backup".
4. Where the app offers it: "Settings › Workspaces".
5. Connecting to another service while a delete waits unsent for the old one: "Refuse the switch".
6. The sync service's nightly backups after an erase: "Let them age out".

The orchestrator decided, under the owner's standing rules:

- **What a checkout of a deleted workspace sees:** a refusal that tells the agent to ask the user, with `orcnotes init` unchanged.
- **A queued delete on a machine the admin removes:** refused like the switch to another service (FR-015).
- **The dependency on `sync-service`:** gates in the plan rather than a Cadre dependency.
- **Machine-level operations written in a deleted workspace's sessions:** they keep the acting session's ID and name, as the source of the machine's global history (FR-010).
- **The check before the merge:** this Mac's app and a second CLI on the same Mac, against a service on loopback (AC-018).
- **Machine-level operations' effects:** scrubbed to the carve-out rather than erased whole, so the machine's global history stays (FR-010).
- **A copy source:** a shared workspace that a live workspace was copied from is refused, until `sync-service` phase 4 settles it (FR-010).
- **Ownership:** the service erases only for the machine that first sent the workspace's operations, and a machine refuses a workspace it first shared under an earlier identity (FR-012, FR-015).

So:

- Only a person deletes a workspace, from the CLI at a terminal by typing its name, or from the desktop app's Settings › Workspaces.
- Agents can't delete one. Agents can still create workspaces with `orcnotes init`, as now.
- Orc Notes makes no backup of a workspace before deleting it, and there is no undo. The typed name is the safeguard.
- Deleting a shared workspace deletes it everywhere:
  - the machine it belongs to removes it and records a `workspace.delete` operation;
  - the sync service erases every operation it stores for that workspace, an exception to decision 13 ("the service keeps every operation for now");
  - every other machine removes its read-only copy.
- Deleting everywhere builds on `sync-service` phase 3's operations, sending, stream, and read-only view, so plan phase 2 waits until that phase is merged on `main`. Plan phases 1 and 3 (the local delete, the CLI command, and the app's prototype) don't depend on it, and can start now.
- **The release gate.** The owner said "Wait for sync phase 3", so a local-only delete never ships. No release carries `orcnotes workspace delete` or the app's Delete until deleting everywhere is merged with them (FR-025).

In this spec, "plan phase N" means a phase of this track's plan, and "`sync-service` phase N" a phase of that track.

### In scope

- The CLI command, its terminal confirmation, its refusals, and the skill.
- The core's delete, the operation it records, and the record of deletions.
- The sync service erasing a deleted workspace, and every other machine removing its copy, including a machine that missed the delete.
- What a checkout or a `--workspace` name that pointed at a deleted workspace sees next.
- The app's Delete in Settings › Workspaces, its confirmation, and the change to ADR 0007's pinned lists.
- The release gate, and its removal once the track is merged.
- Register entries, a new ADR, and the amendments to ADRs 0004, 0007, 0015, 0017, and 0019, `GLOSSARY.md`, and the docs.

### Out of scope

- An undo, a restore, or a backup.
- Deleting from a machine that holds only another machine's read-only copy (FR-013). When `sync-service` phase 4 lets several machines write to one workspace, deciding which of them may delete it belongs to that phase (Dependent-track impact).
- Rewriting the sync service's nightly backups: the owner chose "Let them age out" (FR-012).
- Renaming or merging workspaces, and any change to `orcnotes init`.
- Deleting sessions, entries, or instructions in the app. The app still changes no work beyond this one action.

## Functional Requirements

### The CLI

- FR-001: **The command.** `orcnotes workspace delete <name>` deletes the named workspace, from any folder; it doesn't need to run in the workspace's checkout.
  - It takes no `--session`, because a person has no session.
  - It takes no `--reason`: the person's typed confirmation stands in for one.
  - `Command::kind()` gets a new kind, `Person`, for commands only a person completes. A `Person` command runs after `NOT_INSTALLED_CLI` and the data-folder move.
  - It skips the skill gate, the session protocol, and the context check, because none concerns a person and none may block the only way to remove a workspace.
  - `SYNC_MACHINE_REMOVED` still applies to a shared workspace (FR-015).
- FR-002: **Telling a person from an agent.** The command goes ahead only when standard input and standard output are both terminals (`std::io::IsTerminal`) and `--json` isn't given. Otherwise it refuses with `HUMAN_ONLY`, before it reads the named workspace or opens the database for writing, and exits 1.
  - It changes no work. Its only write is the refusal log's row, as for every refusal. A `Person` command logs its refusals with no locator, so that row names no session and no workspace.
  - Its message is pinned by exact text: "Only the user can delete a workspace. Don't look for another way to do it: ask the user to run `orcnotes workspace delete <name>` in their own terminal, or to delete it in the Orc Notes app under Settings › Workspaces."
  - `details` is `{"workspace": <name>, "needs": "terminal"}`, in the usual error envelope under `--json`.
- FR-003: **The confirmation.** At a terminal, the command looks up the workspace. It refuses an unknown name with `WORKSPACE_NOT_FOUND`, and another machine's read-only copy with `WORKSPACE_ON_OTHER_MACHINE` (FR-013). Otherwise it prints what deleting removes, then asks the person to type the workspace's name:
  - its name, and its repository path or "no repository";
  - how many sessions it has, naming the open ones; how many entries, and how many are unfinished; and how many fog items, log lines, and workspace instructions;
  - when the workspace is shared, the sync service's address, and that deleting erases it there and on the other machines (naming them), at once or, on a machine that is offline or paused, when this machine next reaches the service;
  - that a service this machine left, by switching services or by `--abandon-deletes`, keeps the workspace, and the other machines on it keep their copies, for good;
  - that this can't be undone, and that Orc Notes makes no backup of it.

  The prompt reads one line. When the line equals the name exactly (case-sensitive, with only the line ending removed), the delete runs. Anything else, or the end of input, refuses with `DELETE_NOT_CONFIRMED` ("Not deleted: you typed '<text>', not '<name>'.") and changes no work. Open sessions and unfinished entries don't refuse the delete: the person has seen them and decides.
- FR-004: **The output.** On success the command prints `Deleted the workspace '<name>'.` and that a checkout of its repository now finds no workspace until `orcnotes init` makes a new one. For a shared workspace it also prints `sync-service` phase 3's sync line: `Sync: sent.`, or `Sync: queued, …` saying the other machines and the service keep it until the delete reaches them. When this machine left the service it shared the workspace with, it says that service and the machines still on it keep the workspace for good. It exits 0. It prints no `Instructions due:`, checkpoint, or friction, since it runs in no session.

### The core

- FR-005: **What deletion removes.** `orcnotes_core::workspace::delete` works in one `BEGIN IMMEDIATE` transaction. Foreign keys stay on, and the store sets `PRAGMA secure_delete = ON` for this write, so SQLite overwrites the freed pages rather than keeping the deleted data in them. The transaction:
  - **Removes** the `workspaces` row and every row that belongs to it:
    - its sessions, with their events, check prints, and pending, acknowledged, and stored-close instructions;
    - its entries, with their versions, links, and checklist items;
    - its log lines, with their entry links and follow-ups;
    - its fog items and their events;
    - its workflows, with their statuses, transitions, and workflow changes;
    - its workspace instructions, with their events and renumber records;
    - its checkpoints and their items;
    - its friction keys, occurrences, settlements, policies, and policy events;
    - its setting events, and its retros and their links;
    - the refusal log's rows that name it, because SQLite can give a later workspace the deleted one's `id`.
  - **Clears the session references that global rows hold.** Some rows outside the workspace name one of its sessions: a global or harness instruction's events and its removal, and a global friction policy and its events. Each of these columns allows NULL, and is set to NULL before the sessions go, so the foreign keys hold and the global history stays, without the session:
    - `instruction_events.session_id`, for global and harness instructions;
    - `instructions.removed_session_id`;
    - `friction_policies.session_id` with scope `global`;
    - `friction_policy_events.session_id` with scope `global`.

    A global or harness instruction's `removed` event also lists, by name in `details` (`{"sessions": [...]}`), the sessions it was pending in when it was removed. The delete removes the names of the workspace's sessions from that list, but only a name no session of any other workspace has: `details` names no workspace, so a shared name stays, and the delete never changes what belongs to another workspace. Sessions of workspaces deleted earlier are gone, so they keep no name. New `details` should name sessions by global ID, so a later delete removes exactly its own; that's a change to how instructions are removed, recommended as a follow-up outside this track.
  - **Handles the sync bookkeeping** as FR-010 says.

  Global and harness instructions and global friction policies keep every other column. Machines, skill acknowledgements, `received_machine_shares`, and every other workspace's rows stay untouched.

  **The write-ahead log.** Until a checkpoint completes, the database file still holds the old pages, and the write-ahead log can hold earlier frames with the deleted data. So after the commit, the store runs `PRAGMA wal_checkpoint(TRUNCATE)`, retrying within the store's busy timeout while a reader holds the log.
  - If it succeeds, the database file and the log no longer hold the deleted data.
  - If a reader, such as the app, still holds the log open, the command says in one line that the deleted data leaves the files at the next checkpoint. The record of deletions marks the entry `checkpointed: false`.
  - Every later command that opens the read-write store retries the TRUNCATE checkpoint while any entry is unmarked, and marks each once it succeeds.

  Orc Notes makes no backup first, and there is no undo.
- FR-006: **Every table covered.** A test reads every table at the current schema from `sqlite_master`, leaving out SQLite's own `sqlite_%` tables, and requires each one to be in an explicit map. Each table, or each group of its rows where a table mixes them, takes one of four kinds:
  - **owned**, with the path by which a row belongs to a workspace (directly, or through a session, entry, fog item, instruction, workflow, checkpoint, friction key, log line, or retro), including `refusals` by its `workspace_id`, which has no foreign key, and `workspace_renames`, the workspace's former names, by its `workspace_id`;
  - **global with a nulled reference**, naming the columns FR-005 clears;
  - **machine-local**, untouched (such as `machines`, `skill_acks`, and `received_machine_shares`);
  - **sync bookkeeping keyed by global ID**: `sync_outbox` by its `workspace` column, and `sync_state` by its `shared:<service>:<gid>` keys.

  Eight tables mix kinds by row, so the map gives each group its own kind:
  - `instructions`: workspace rows owned; global and harness rows global with `removed_session_id` nulled;
  - `instruction_events`: a workspace instruction's rows owned; a global or harness instruction's rows global with `session_id` nulled;
  - `friction_policies` and `friction_policy_events`: scope `workspace` owned; scope `global` global with `session_id` nulled;
  - `instruction_renumbers`: rows with the workspace's `workspace_id` owned; rows with none, the global renumbers, machine-local.
  - `refusals`: rows with the workspace's `workspace_id` owned; rows with a NULL or another `workspace_id` machine-local, or another workspace's;
  - `sync_outbox`: rows with the workspace's global ID in `workspace` are sync bookkeeping, turned into erased operations; rows with a NULL `workspace` are machine-level operations, kept and scrubbed where they name the workspace's sessions (FR-010);
  - `sync_state`: `shared:<service>:<gid>` keys for the workspace are sync bookkeeping, deleted; its `folder:<gid>`, `located:<gid>`, and `location:<gid>` keys, which hold its folder here, the location this machine last sent for it, and the location its sending machine gave it, are owned, deleted; every other key is machine-local.

  `sync_outbox` and `sync_state` are placed in the map from plan phase 1, before plan phase 2 handles their rows. A table, or a row group, missing from the map fails the test, so a table added later, `sync-service` phase 3's included, must be placed in it. The test seeds two workspaces with rows in every table. After deleting one, it checks four things:
  - no owned row of the deleted workspace is left;
  - each nulled reference is NULL;
  - the global rows are otherwise unchanged;
  - the other workspace's rows, in every table, are the same as before.
- FR-007: **The record of deletions.** After the transaction commits, `delete` adds the deleted workspace's name, global ID, repository path, time, the machine that deleted it, and whether its checkpoint has completed (FR-005) to `deleted-workspaces.json` in the data folder. The record keeps the name and repository path on purpose, so a checkout learns what happened (FR-008); `docs/development/cli.md` lists it among what still holds them, and the person can remove it by hand.
  - The file is written whole through a temporary file renamed into place, is readable only by the user, is machine-local, and never syncs. Keeping it outside the database means no schema migration.
  - If writing it fails, the delete still stands and the output says so. The only effect is that a checkout then sees `WORKSPACE_NOT_INITIALISED` rather than `WORKSPACE_DELETED`.
  - A machine that applies another machine's delete (FR-011) adds to its own record the same way.
- FR-008: **A checkout of a deleted workspace.** `WORKSPACE_DELETED` takes over from today's codes only where the record names a deleted workspace:
  - from `WORKSPACE_NOT_INITIALISED`, when `workspace::find` finds no workspace for a repository whose path the record names;
  - from `WORKSPACE_NOT_FOUND`, when it finds none for a `--workspace` name the record names.

  Its message: "The user deleted the workspace '<name>' for <path> on <date>. Don't recreate it on your own: ask the user whether to start a new one, then run `orcnotes init` if they agree." `details` is `{workspace, repo_root, deleted_at, deleted_on}`, the last being the machine that deleted it. Precedence:
  - a live workspace always wins;
  - a synced workspace for the same Git remote still gives `WORKSPACE_NOT_LINKED` first;
  - once `orcnotes init` makes a new workspace there, the checkout finds it.

  Everywhere else, both codes are unchanged. `orcnotes init` is unchanged: an agent can run it, at a terminal or not.

### Sync

- FR-009: **The operations.** The core's `Operation` gains two kinds, with ADR 0019 amended:
  - `workspace.delete`: the workspace's global ID, and three lists:
    - `scrubbed`: the scrubbed envelopes of the operations FR-010 keeps in scrubbed form, each whole, except a machine-level operation sent in parts, which it carries as its rewritten parts, each its own envelope (FR-010);
    - `erased`: the op IDs of the sender's own `operation.part` operations left over when FR-010 rewrites a machine-level operation into fewer parts, which a body-blind service can't find by their `workspace`;
    - `parted`: the IDs (`of`) of every operation of the workspace, or scrubbed, that the sender split into parts, so a receiver drops the parts it holds unfinished (FR-011).

    The envelope's `workspace`, `machine`, and `written_at` say which workspace, which machine, and when. When the lists would take it past the service's 256 KiB limit for one operation, the delete is recorded as several `workspace.delete` operations in a row, each carrying a share of them, numbered `part` and `parts`. The service erases on the last part. It isn't sent as `operation.part`, whose slices the service, reading no body, couldn't read. In the JSON the list of scrubbed envelopes is `scrubbed_operations`, since a body's own `scrubbed` marks a scrubbed operation and the two share the flattened body.

    **One scrubbed envelope near or past the limit.** The `workspace.delete` around a scrubbed envelope adds its own envelope, so a share holding one within 16 KiB of the 256 KiB limit would pass it, and the `scrubbed` marker can take a row a few bytes past the limit itself. The delete never renumbers a row once scrubbed (FR-010), so such an envelope stays whole, at its own op ID and `machine_seq`, and goes in a share of its own. The service accepts a `workspace.delete` holding exactly one scrubbed envelope and nothing else up to 256 KiB plus 16 KiB, from the envelope's own machine only, which no other operation may pass. The orchestrator chose the share of its own in revision 9, and the rule against renumbering in revision 13; the other options are in `revisions/revision-9.md`.

    **Sending a carried operation.** A row kept whole within that margin of the limit can stay in the outbox a little over 256 KiB once scrubbed, and the `workspace.delete` carries it. When it is sent, unsent before the delete or again after a restored service asks for operations it lost (`resend_from`), it is never split into parts: it goes whole, under its own op ID. Splitting it would give its parts new op IDs, and the service would hold parts nothing could replace. The service accepts an operation whose body carries the `scrubbed` marker, from its own machine, up to the same 256 KiB plus 16 KiB, only as a repeat of the operation it stores under that op ID, or, when it stores none, at the `machine_seq` it expects next from that machine and with its marker naming a workspace that machine first sent; it refuses it otherwise with `OP_TOO_LARGE` (FR-012).
  - `operation.erased`: an **erased operation**, which keeps an operation's `op`, `machine`, `machine_seq`, and `workspace` and holds no body, so a sequence keeps no gap and repeats still match. Every machine applies it as a no-op.

  Both are additions under ADR 0015's per-kind versions. A machine too old to read them stops with `sync-service` phase 4's `SYNC_UPDATE_REQUIRED`, or with whatever check `sync-service` phase 3 has for an unknown kind.
- FR-010: **The deleting machine.** When the workspace was ever shared with a sync service, `delete` also does the following in the same transaction:
  - it turns **every** row of the workspace in `sync_outbox`, sent or unsent, into an erased operation (`operation.erased`), keeping its `op`, `machine`, `machine_seq`, `workspace`, `seq`, and `sent_at`. The outbox keeps sent rows for good, and a sent `workspace.snapshot` holds the whole workspace, so no row there may keep its body. After the delete, none of the workspace's work stays in the outbox or leaves the machine;
  - it records one `workspace.delete` operation;
  - it deletes the workspace's `shared:<service>:<gid>` keys.

  **Operations sent in parts.** `sync-service` phase 3 sends an operation over 256 KiB as `operation.part` operations, each carrying the whole's ID (`of`), its number, the count, and a slice of the whole envelope's text, and replaces the whole with them in the outbox ([ADR 0015](../../../docs/adr/0015-sync-operations-and-ids.md)'s note of 2026-12-04). So:
  - a part whose `workspace` is the deleted workspace is one of its outbox rows, and becomes an erased operation like any other;
  - a machine-level operation sent in parts names no workspace, so the delete reassembles its parts from the outbox to read it. When it names one of the workspace's sessions, the delete **rewrites it in place**, so it keeps its place in the stream:
    - **Why in place.** The service stores only the parts. The whole's ID (`of`) is never stored as an operation, so the service can't replace the whole by op ID, and an erased whole sent anew would land after operations written since, such as a later edit of the same instruction, which would then replay before its add. The scrubbed whole can also still be over 256 KiB.
    - **The rewrite.** The delete splits the scrubbed whole again into parts, each within the 256 KiB limit, that reuse the original parts' op IDs, `machine_seq`s, and `of`, in order, with the new count. Each is written at a new body version of `operation.part` (ADR 0019), which marks it as rewritten. The scrubbed whole holds no more than the original but the few bytes of the `scrubbed` marker; when those tip it past the original count at the usual slice size, each slice grows, up to the limit less the part's envelope, so it never needs more parts than the original had. Only an operation more than one marker larger than its parts could hold would be refused, rolling the delete back with `STORAGE`.
    - **Unsent rows.** The service may hold an unsent row after a send that timed out, so the delete never renumbers a row once it is scrubbed, as the orchestrator decided in revision 13. A scrubbed unsent row stays whole under its op ID and `machine_seq` and is carried, as a sent one is, and replaced by op ID if the service holds it; one the marker takes past the limit goes in a share of its own (FR-009). Only an unsent row already past the limit as written, which no send has split yet, is split before anything is scrubbed, as a send would split it: the service refuses such a row whole, so it can't hold it, and sends go in order, so nothing after it has been sent and renumbering moves nothing the service holds. Without that split it couldn't be carried at all.
    - **Leftovers.** Each original part the rewrite doesn't reuse becomes an erased operation, its op ID in `erased`.
    - **Carried.** The rewritten parts go in the `workspace.delete`'s `scrubbed`, so the service and every receiver replace the stored parts by op ID. The whole applies where its last rewritten part stands, before anything written after it;
  - a friction settlement whose global or harness instruction made it large enough to send in parts carries the workspace in each part. The delete rebuilds it from its parts and rewrites them in place, the same way, as its scrubbed `instructions.add` naming no workspace, so the instruction keeps its place in the stream;
  - parts left without the rest, as after a fresh connect dropped the unsent ones, can't be read whole. When their slices name one of the workspace's sessions, they become erased operations, their op IDs in `erased`;
  - a `machine.snapshot` whose instruction events name the workspace's sessions in `details` (FR-005) is kept scrubbed, at a new body version of its kind, without those names: in place when sent whole, or rewritten in parts the same way;
  - the `of` of every part erased or rewritten this way, of the workspace's own operations or of a machine-level one, goes in `parted`.

  **Operations kept in scrubbed form.** Two kinds of operation written in one of the workspace's sessions change rows outside the workspace. Erasing them whole would remove that change from every machine's stream while the rows stay, so the delete keeps them in a **scrubbed** form.
  - **Machine-level operations,** which name no workspace in their envelope:
    - a global or harness instruction's add, edit, or remove;
    - a global friction policy's set or clear;
    - `machine add`.

    Run with `--session`, such a change is a session write (`session_work::session_write`). It can open a checkpoint, make the workspace's instructions or friction pending, and carry out pending instructions with `--for`, which adds acknowledgement rows. `Before::effects` records the holds. A checkpoint's items name entries, fog items, and log lines, and a `blocker_finished` item's details carry entry titles.
  - **A global instruction a friction settlement added.** `orcnotes friction settle --add-instruction … --layer global`, in one of the workspace's sessions, records a workspace-scoped operation (`friction.settle`) that creates a global or harness instruction outside the workspace. Its scrubbed form is that instruction's add alone, as a machine-level `instructions.add`, with no `workspace` in its envelope. It keeps the instruction's layer, harness, cadence, text, global ID, and number. It drops the friction key, the note, the outcome, and the workspace.

  A scrubbed operation keeps:
  - its `op`, `machine`, and `machine_seq`, and its kind, except a friction settlement's, which becomes `instructions.add`;
  - its machine-level change: the instruction's or policy's arguments, or the machine added;
  - from `new`, only the global IDs and numbers of the machine-level rows it made;
  - the **carve-out**: its `session` Ref, the acting session's global ID and name, as history.

  It drops:
  - all of `carry_out`;
  - from `new`, the IDs of every row the session write made in the session, such as the acknowledgements `--for` adds;
  - all of `effects`: checkpoints, pending instructions of every layer, and pending friction.

  Only the deleting machine can work out which of an operation's `new` IDs belong to rows made in the session, because it holds those rows. So it computes each scrubbed form once, from its own database, and the service and every receiver take those envelopes as given.

  A scrubbed operation is written at a new body version of its kind (ADR 0019), which adds `scrubbed: {workspace: <gid>}`. Ordinary writes stay at the current body version, and `scrubbed` is left out of the JSON when absent, so `Envelope::from_json` still round-trips them and older machines still read them. Body versions are per kind, and readers for earlier versions are kept. So builds that know the new version read it, and older builds stop at it as at an unknown version, as they stop at `workspace.delete`.

  The delete rewrites every such operation in its outbox, sent or unsent, into its scrubbed form, and `workspace.delete` carries those scrubbed envelopes (FR-009).
  - **Only the current identity's.** The delete carries only the scrubbed rows that the machine's current identity wrote. Rows of an earlier identity, such as those left from before a switch of service, are scrubbed in the outbox the same way, but not carried: the current service never stored them under this identity and would refuse the whole delete for them, so the workspace would stay there (AC-010).
  - **An unsent operation** is sent already scrubbed.
  - **A sent one** isn't sent again: the service replaces its stored copy with the scrubbed envelope by op ID when the `workspace.delete` arrives. For one sent in parts, its stored copy is its parts, each replaced by its own op ID with the rewritten part.
  - **A send that timed out after the service stored the original** is covered too: the scrubbed resend matches the original by op ID and gets its `seq`, and the `workspace.delete` replaces the stored original.

  A `machine.snapshot` carries only global rows, which name a session by ID, so it falls within the carve-out. Plan phase 2 checks this, and scrubs anything more in it the same way.

  **Replaying a scrubbed operation.** Replay checks that a replayed write raises exactly the holds its operation recorded (`operations::reconcile`), and that it makes exactly the rows `new` recorded (`scope::replay`). A scrubbed operation's session no longer exists anywhere, so replay applies its machine-level change with no acting session:
  - it resolves no session, runs no session protocol, and carries out no instruction;
  - it raises no holds, and compares no `effects`, which are empty;
  - its `new` names only the machine-level rows it makes;
  - it treats the kept session Ref as history only.

  So a scrubbed operation replays in stream order into a fresh database. Where `sync-service` phase 3 applies another machine's machine-level operations to its read-only share, a scrubbed one applies the same way, showing the session as one that no longer exists.

  **A copy source is refused.** `orcnotes init --copy-from <name>` records the new workspace's `workspace.create` with `InitSource::CopyFrom` naming the source by global ID, and replay looks the source up by that ID. Erasing a shared source would leave every copy's creation unreplayable. So `delete` refuses a shared workspace that any live workspace was copied from, by any `workspace.create` in this machine's outbox or among its received operations, with `WORKSPACE_COPY_SOURCE`: "The workspace '<name>' is the copy source of <copies>; deleting it everywhere would break their history on other machines, so it can't be deleted yet." `details` is `{workspace, copies: [{workspace, machine}]}`, naming each copy and the machine that made it. The refusal stays until `sync-service` phase 4 settles copy sources (Dependent-track impact). An unshared source deletes as usual.
  - **The race.** A machine can make a copy before it receives the source's delete, so the check can't catch every copy. When any machine applies a `workspace.delete`, it blanks the `was` name of every `CopyFrom` reference to that global ID, in its outbox and its received operations, leaving the global ID for `sync-service` phase 4 to settle. Such a copy is the case phase 4 must settle.
  - **Read-only copies as sources.** `workspace::find_by_name` doesn't leave out read-only copies (`workspace.rs`), so `--copy-from` can name another machine's workspace. The check covers it like any other source, by global ID.

  A workspace counts as shared when it has a `shared:` key or any row in the outbox. Erased operations are used rather than removing or renumbering rows, because an operation sent without an answer may already be stored, so its `machine_seq` must keep its meaning. The CLI then sends as `sync-service` phase 3 sends after every write, and the app's worker sends anything queued. A workspace never shared with any service records nothing and sends nothing.

  Until plan phase 2 builds this requirement, `delete` refuses a shared workspace with the temporary code `WORKSPACE_SHARED`: "The workspace '<name>' is shared with a sync service, and deleting it everywhere isn't built yet on this branch; it can't be deleted here until it is." Plan phase 2 removes the refusal and the code. Neither reaches `main` or a release, because plan phase 1 never ships alone (FR-025). The code sits after `STALE_SESSIONS` in `ErrorCode::ALL`, outside the range the skill test reads, and the skill gets no row for it.
- FR-011: **Other machines.** A machine that receives `workspace.delete` from the workspace's own machine applies it in one transaction:
  - it removes that workspace's every row from the **read-only copy** where `sync-service` phase 3 keeps the sending machine's work, as FR-005 does locally, its former names in `workspace_renames` and its `folder:`, `located:`, and `location:` keys in the copy's `sync_state` included;
  - it turns every received operation of that workspace, in whatever store of received operations `sync-service` phase 3 adds, into an erased operation, as FR-010 does with the outbox;
  - it turns its own outbox rows for that workspace, if it has any, into erased operations the same way;
  - it removes every part it holds unfinished of an operation the `workspace.delete` names in `parted`: the `part:<of>:<n>` keys in the sender's copy's `sync_state`, which name no workspace, so only the `of` finds them; and it turns any `operation.part` it stored whose op ID is in `erased` into an erased operation;
  - it replaces each operation the `workspace.delete` carries in scrubbed form, among its received operations and in its read-only share, by op ID, taking only envelopes whose `machine` is the sender's. For a machine-level operation sent in parts, it replaces each stored part with the rewritten part of the same op ID, and wherever it keeps the reassembled whole under its `of`, it replaces that with the whole reassembled from the rewritten parts;
  - on the last part, whether or not the copy held the workspace, as a copy rebuilt after the service erased it doesn't: a received workspace with its global ID in this machine's own database goes too, under `secure_delete`, with its former names in `workspace_renames` and its `folder:`, `located:`, and `location:` keys, and is recorded under that name with its checkout's path, so a linked checkout gets `WORKSPACE_DELETED`. The service stores a delete only from the workspace's first sender, so a delete relayed here is the owner's;
  - it blanks the `was` name of every copy source in this machine's own outbox that names the workspace. Copies already sent keep the name on the service, which reads no body: a known limit, settled with copy sources in `sync-service` phase 4;
  - it checkpoints each database it removed from, and the record of deletions names the copy whose checkpoint is owed, so a later read-write open retries each;
  - a delete a machine sent of a workspace that neither its copy nor a workspace linked here holds is ignored and logged;
  - a failure to write this machine's own database on the last part doesn't stop the copy at once: the copy waits and pulls the delete again at the next sync, which retries it, and the rest of the sync goes on. A pull again that meets the same failure ends there and keeps its markers, since the marker it sets often names the point it began from. The copy keeps the name of the workspace it removed until the record of deletions names it, so a retry records the copy's workspace and the copy owing its checkpoint, and isn't judged ignored. While a delete waits, `sync status` and `sync now` say why in `retrying`, each `{machine, seq, tries, why}`, and the app logs it. After five tries the copy stops, saying why, and is rebuilt at the next Sync now, which tries the delete again. If five more tries fail after that rebuild, the copy stops under the version `own-database`, saying a rebuild didn't help and this machine's database can't be written, and isn't rebuilt again: each Sync now tries the delete once more, so the first after the database is fixed applies it. A success clears the retry and the rebuild's mark;
  - **a rewritten part that meets earlier parts of the same `of`.** A receiver part-way through such an operation when the service rewrites it would otherwise join old slices to new ones. So a receiver keeps, with each unfinished part, the `seq` it arrived at. When a part at the rewritten body version arrives for an `of` whose held parts are at the earlier version, it drops them and pulls again from the lowest of their `seq`s, applying nothing twice, as with any repeat. It gets the rewritten parts in order, and the whole applies where its last rewritten part stands, before any later operation. The copy keeps waiting until the pull finishes, so one that fails part way resumes from where its cursor stands, and the pull removes its marker only while the marker still names the point it began from, so a later point set during the pull stays. A part from before the upgrade, kept with no `seq`, can't be pulled from, so the copy is rebuilt from the start at the next Sync now instead;
  - it blanks the `was` name of every `CopyFrom` reference to the workspace (FR-010);
  - it sets `PRAGMA secure_delete = ON` for the transaction, and retries the TRUNCATE checkpoint as FR-005 does;
  - it removes the deleted workspace's session names from the copy's global instruction events' `details`, by FR-005's rule judged within that copy: only a name no session of another workspace in the copy has, as the owner's "Erase it there too" asks;
  - it records the deletion (FR-007), so a checkout this machine linked to that workspace with `orcnotes workspace link` gets `WORKSPACE_DELETED`.

  The app's views of the workspace return to the workspace list (FR-020). A `workspace.delete` for a workspace this machine never received is a no-op, and applying one twice changes nothing.

  The function that applies it is `orcnotes_core::sync::apply_workspace_delete`, a name the release check reads (FR-025).
- FR-012: **The service erases it.** The service erases a workspace only for the machine that first sent operations for it, the first machine its stored operations of that workspace name. A `workspace.delete` from any other machine is refused with `WORKSPACE_ON_OTHER_MACHINE`, as an error of the service's API, and erases nothing. That can't happen while the machine's own checks hold (FR-013, FR-015). If it does, the sending machine stops sending at that operation and reports it in `sync status` as a fault naming the workspace, for the person to settle. When the service stores a `workspace.delete` from the workspace's own machine, it erases the workspace in the same transaction, in a function named `erase_workspace` in `crates/orcnotes-sync-server` (FR-025):
  - every stored operation with that `workspace` becomes an erased operation (`operation.erased`), keeping its `seq`, `received_at`, `op`, `machine`, and `machine_seq`, so sequence checks, repeats, and cursors still work and no content remains. That includes every `operation.part` of the workspace's operations, which carries its `workspace`;
  - every stored operation the `workspace.delete` lists in `erased` becomes an erased operation the same way, after the service checks, on envelope fields only, that it is the sender's own `operation.part`: the parts left over from a machine-level operation's rewrite (FR-010), which a body-blind service can't tie to the workspace;
  - the `workspace.delete`, with every part, is kept as the workspace's **tombstone**: the global ID and the scrubbed envelopes, which hold nothing of the workspace but the carve-out. A machine that missed it still learns of it, and gets the scrubbed forms;
  - each operation the `workspace.delete` carries in scrubbed form replaces its stored copy, matched by op ID. The service checks only envelope fields: each envelope's `machine` is the sender's, its `op` is stored with that machine, and its stored `workspace` is none or the deleted workspace. A listed operation keeps its place, so a friction settlement's scrubbed `instructions.add` stays rather than being erased. A rewritten part replaces the stored part with the same op ID, so a machine-level operation sent in parts keeps its `seq`s and its place in the stream; the service never needs the whole's ID;
  - an operation that arrives later for a deleted workspace is stored as an erased operation at once and relayed as one;
  - a delete of a workspace no stored operation names is refused with `WORKSPACE_UNKNOWN`, and one carrying a scrubbed form that names another machine or workspace, is itself a delete, passes 256 KiB plus 16 KiB, or has another `machine_seq` than the stored operation's is refused with `SCRUBBED_REFUSED`; neither stores anything;
  - an operation marked scrubbed past 256 KiB, from its own machine and within 256 KiB plus 16 KiB, is taken as a repeat of the operation stored under its op ID, with the same `machine_seq` and the same or no workspace, which the delete then replaces; when no operation is stored under its op ID, it is stored only at the `machine_seq` the service expects next from that machine and only when its marker names a workspace that machine first sent, and refused with `OP_TOO_LARGE` otherwise, as is any other operation past 256 KiB but a `workspace.delete` holding one scrubbed envelope;
  - the transaction runs with `PRAGMA secure_delete = ON`, and the service retries a `PRAGMA wal_checkpoint(TRUNCATE)` after every send and at each start until one succeeds, keeping a flag in its own database while one is owed;
  - the web UI stops listing the workspace.

  The service doesn't rewrite its nightly backups, as the owner chose ("Let them age out"). The erased workspace leaves the last of them after `ORCNOTES_SYNC_BACKUP_KEEP` nights (7 by default). The service orders the backups it prunes by the time each was taken, counting a nightly backup as taken at 03:00 UTC on its date, and never prunes the one it has just written. `docs/operations/sync-service.md` says so, and that the admin can delete the backup files sooner by hand.

  The service still runs no rules and reads no body: it reads only envelope fields, `kind`, `op`, `machine`, and `workspace`, and stores the scrubbed envelopes the deleting machine computed. ADR 0017 is amended to say so. The alternative, the service computing scrubbed forms from bodies, was rejected: only the deleting machine knows which of an operation's `new` IDs were rows made in the session. It logs the erase as an event with the workspace's global ID and the operation count, never a name or any work. This is the register's exception to decision 13 (FR-022).
- FR-013: **A read-only copy can't be deleted here.** A workspace that came from another machine (`received_at` set), including one linked here with `workspace link`, belongs to the machine that made it. `delete` refuses it with `WORKSPACE_ON_OTHER_MACHINE`: "The workspace '<name>' belongs to <machine>; delete it there, and it goes from every machine." `details` is `{workspace, machine}`.
  - The app lists such a workspace labelled with its machine, and its Delete… is disabled with the same reason.
  - The machine receiving a delete takes the workspace's own machine from its copy, so a delete from any other machine is ignored and logged (FR-011).
- FR-014: **A deleting machine that is offline or paused.** The delete happens locally at once, as every write does: an unreachable service never refuses a write. Its erased operations and `workspace.delete` wait in the outbox, and the output says so (FR-004).
  - A connected machine sends them when it next reaches the service.
  - A paused machine sends them when it connects again to the same service ([decision](../../../docs/product-decisions.md#treat-disconnecting-as-a-pause)).
  - Until then, the service and the other machines keep the workspace and show it as before.

  Connecting to another service while a `workspace.delete` waits unsent for the old one is refused, as the owner chose ("Refuse the switch"). Connecting there is a fresh first connect that drops writes still unsent to the old service, so the workspace would stay on it.
  - `orcnotes sync connect` refuses with `SYNC_DELETE_UNSENT`, naming the workspaces and the old service, and advises connecting to the old service first so the deletes reach it.
  - `--abandon-deletes` connects anyway, for an old service that is gone for good. It is for a person at a terminal, as the delete is: off a terminal or with `--json` it refuses with `HUMAN_ONLY`. At a terminal it names each workspace that stays on the old service and its other machines **for good**, and the person types each one's name to go ahead, or the command refuses with `DELETE_NOT_CONFIRMED`. `docs/development/cli.md` says the same.
  - Settings › Sync shows the refusal to the person in the app's own words, never the CLI's message, which is written for agents: the same facts and actions, built from the refusal's details, which name the workspaces, the service, the step (`switch`, `new_identity`, or `leave`), the service the step connects to (`to`), and whether the deletes can still be sent (`can_send`). It offers the same choice, with the same typed names in its confirmation. The CLI keeps its wording.
  - Connecting again to the same service as the same machine is unaffected, and sends the deletes.
  - Nothing in Orc Notes can then erase an abandoned workspace from the old service. A follow-up issue asks for an admin erase in the service's web UI.
- FR-015: **A removed machine.** A machine the admin removed can't reach the service, so it couldn't erase a shared workspace there.
  - **Deleting after the removal.** It refuses deleting a shared workspace with `sync-service` phase 2's `SYNC_MACHINE_REMOVED`, whose advice to connect again stands. A workspace it never shared deletes as usual.
  - **A delete made before the removal**, while the machine was offline or paused, waits unsent. Two later steps would drop it:
    - `sync disconnect` of the removed connection, which `sync-service` T3.2 makes a leave;
    - a fresh connect to the same service under a new identity, after the admin re-adds the machine. The new identity isn't the workspace's own machine, so FR-011 would ignore its delete.

    Each would leave the workspace on the service and the other machines. As the orchestrator decided, consistent with "Refuse the switch", both refuse with `SYNC_DELETE_UNSENT`, naming the workspaces and the service. `--abandon-deletes` goes ahead, for a person at a terminal who types each workspace's name, as FR-014 says. `orcnotes sync disconnect` and Settings › Sync's Disconnect take the same flag; Settings shows the refusal in its own words, as FR-014 says.
  - **A workspace first shared under an earlier identity.** After the admin removes the machine and re-adds it, the machine connects under a new identity, while the service records the workspace's operations under the old one. The machine keeps, in a `sync_state` key per identity (`identity:<machine id>`, its value the service's ID), which service each of its identities belongs to, written when it connects and kept through a switch of service, unlike the `shared:` keys.
    - **The rule.** Among the workspace's outbox rows written by an identity of this machine that belongs to the current service, the check takes the earliest. When that row's identity isn't the current one, the workspace counts as shared under an earlier identity. Rows of identities on another service don't count, so a switch of service never trips the check, and an earlier row on another service never hides an earlier identity on this one: a workspace made on S2 as identity I2, sent to S1 first as I3 after a switch, and then held by I4 after the admin removes and re-adds the machine, is refused, because its earliest row on S1 is I3's. A workspace with no row from any identity of the current service doesn't trip it.
    - **Connections made before the keys existed.** A machine with a live or paused connection records its current identity under the connection's service, if it has no record yet, in its first write transaction: the CLI's, the delete's, and the one a send opens before sending. It never records on a read, and the app records only through its sends, since its worker must not write the database on every loop; the orchestrator decided this for both tracks, through the one function they share. An identity with no record counts as the current service's, as `workspace-rename`'s FR-004 says. That can refuse a delete the service would take, on a machine that switched services before the keys existed, with the refusal's advice, but never lets through one the service would refuse. This holds whichever of this track and `workspace-rename` reaches `main` first: the first adds the keys, the recording, and the rule, and the second reuses them.

    `delete` refuses such a workspace with `WORKSPACE_ON_OTHER_MACHINE`, explaining that it was shared under this machine's earlier identity, which the service still holds as its owner, so the service wouldn't erase it (FR-012). The refusal stays until `sync-service` phase 4 decides ownership.
- FR-016: **A machine that missed the delete.** A machine that was offline, paused, or not yet connected catches up as `sync-service` phase 3 does, from its cursor. The workspace's operations reach it only as erased operations, and the tombstone removes any copy it holds (FR-011). A machine that connects for the first time after the delete receives erased operations and a tombstone for a workspace it never had, which is a no-op, and never sees the workspace's work.

### The desktop app

- FR-017: **Two commands.** The app gains two commands:
  - `workspace_delete_preview(workspace)` reads, through the app's read-only store, what FR-003 shows, and whether the delete would be refused with `WORKSPACE_ON_OTHER_MACHINE` or `SYNC_MACHINE_REMOVED`.
  - `workspace_delete(workspace, confirm)` deletes the workspace through the same `orcnotes_core::workspace::delete` as the CLI, operations included. It refuses with `DELETE_NOT_CONFIRMED` unless `confirm` equals the workspace's name.

  Like `sync_connect`, `workspace_delete` opens the core's read-write store for this one write and closes it afterwards. It refuses on a database older than the app's schema, which the CLI migrates, and never migrates one itself. The sync worker sends the operation afterwards.

  Both commands join `AppManifest::commands` in `build.rs`, `capabilities/default.json`, and the pinned lists in `src-tauri/tests/boundary.rs`. `sync_connect` and `sync_disconnect` gain the `abandon_deletes` argument for FR-014 and FR-015, and no other command is added.
- FR-018: **Where it lives.** Settings gains a Workspaces group, after Sync and before Versions, with one row per workspace:
  - the name;
  - its location as the Workspaces page shows it, in the mono face: the repository's folder, or, for a workspace made outside one, the folder it was made in, or "Folder not recorded yet";
  - sessions and entries as counts;
  - "Shared" with the service when it is shared;
  - a Delete… button.

  Another machine's workspace shows its machine, and its Delete… is disabled with FR-013's reason. No workspace view (list, map, Kanban, activity, entry, session, or instructions) gains any action. The rule that no view offers an action on work still holds for every view, and the view test exempts exactly this one Settings button.
- FR-019: **The confirmation dialog.** Delete… opens a modal dialog that shows what FR-003 shows, then a text field labelled "Type <name> to confirm".
  - Its Delete workspace button is disabled until the field equals the name.
  - Cancel, Escape, and a click outside close it with nothing changed.
  - Focus starts in the field, is trapped in the dialog, and returns to Delete… on close.
  - A refusal shows in the dialog in the CLI's words.
  - On success the dialog closes, the row leaves the list, and a toast says "Deleted <name>", adding "Erasing it from the other machines…" while the operation waits to be sent.
  - The app removes the workspace's remembered view, the `orcnotes.view.<workspace>` key in the webview's storage (`src/lib/prefs/preferences.svelte.ts`), with the storage access wrapped so a failure doesn't stop the delete.

  The dialog follows `docs/design/desktop-app.md` and the `impeccable` craft floor. The destructive button doesn't use the accent, which is kept for what needs the human and for focus. It works from a 360 px window up.
- FR-020: **A view of a deleted workspace.** When the workspace a view shows disappears, the app goes to the workspace list within the watcher's interval, with a toast: "The workspace <name> was deleted". This holds whether the workspace was deleted in the app, by the CLI in another process, or by another machine's delete. A route or `orcnotes://` reference to a deleted workspace opens the workspace list with the same toast, never an error screen. Whichever way the workspace went, the app removes its `orcnotes.view.<workspace>` key, so a new workspace of the same name doesn't inherit its view.
- FR-021: **The prototype first.** Before the Settings group and the dialog are built, the owner reviews a prototype of both, in light and dark, at 360 px and at full width ([decision](../../../docs/product-decisions.md#design-the-desktop-app-functionally-with-strict-alignment)). Its screenshots come from a headless browser over the dev fixtures, never from a screen. The owner's comments go into the build.

### Decisions and docs

- FR-022: **The register.** `docs/product-decisions.md` gains a dated entry, "Let only a person delete a workspace". It quotes the owner's six answers exactly as given above, and records the orchestrator's decisions. Its dated Changed notes, each linking the new entry, go on:
  - "Build sync to the approved plan": decision 13 gains its exception for a deleted workspace, quoting "Erase it there too", with what erasing keeps (erased operations and a tombstone) and "Let them age out" for the nightly backups;
  - "Keep the desktop app read-only for work": the app may delete a workspace, its second exception after connecting;
  - "Make the CLI as strict as possible for agents": one command is for people only, and refuses agents;
  - "Require a reason for every consequential change": deleting a workspace takes no `--reason`, because the typed name is its confirmation;
  - "Share every workspace when a machine connects": a shared workspace can be deleted, everywhere;
  - "Treat disconnecting as a pause": "Refuse the switch" narrows it, because connecting to another service, leaving a removed connection, and connecting fresh under a new identity are refused while a `workspace.delete` waits unsent, unless `--abandon-deletes`;
  - every other decision the agreement search finds.

  The search covers every doc, ADR, the skill, `README.md`, `GLOSSARY.md`, and `.cadre/` file that says any of these:
  - workspaces can't be deleted;
  - the app changes no work;
  - the CLI is only for agents;
  - every consequential change takes a reason;
  - the service keeps every operation.

  It records each outcome in the phase learning. `.cadre/` files change only through a Cadre refresh, and the phase lists what that refresh must change.
- FR-023: **The ADRs.** A new ADR, numbered after checking `docs/adr/` on `main`, "Let only a person delete a workspace", records:
  - the terminal check and the options considered: a terminal and the typed name, the app only, a code from the app, and the operating system's authentication, with flags and harness detection rejected;
  - no backup, `secure_delete`, and the checkpoint;
  - what's removed, and the nulled references;
  - the record of deletions outside the database;
  - the operations, erased operations, scrubbed operations, and tombstone, and the copy-source refusal;
  - the service's erase;
  - the rules for a read-only copy, an offline or paused machine, a removed machine, and a missed delete;
  - the release gate.

  It is listed in `docs/adr/README.md`. Amendments:
  - ADR 0004: the command, the `Person` kind, the flag `--abandon-deletes` on `sync connect` and `sync disconnect`, and the six codes `HUMAN_ONLY`, `DELETE_NOT_CONFIRMED`, `WORKSPACE_DELETED`, `WORKSPACE_ON_OTHER_MACHINE`, `WORKSPACE_COPY_SOURCE`, and `SYNC_DELETE_UNSENT`, all listed between `NOT_INSTALLED_CLI` and `STALE_SESSIONS` so the skill test covers them. It also records where `WORKSPACE_DELETED` takes over from `WORKSPACE_NOT_INITIALISED` and `WORKSPACE_NOT_FOUND` (FR-008);
  - ADR 0007: the two commands, the `abandon_deletes` argument, the read-write store opened for the one write, and Settings › Workspaces as the one place the app changes work;
  - ADRs 0015 and 0019: the two operation kinds, the scrubbed body versions, and how replay applies a scrubbed operation;
  - ADR 0017: the erase, the ownership check, and the service replacing stored copies with the scrubbed envelopes by op ID, reading envelope fields only.
- FR-024: **The glossary, the skill, and the docs.**
  - `GLOSSARY.md`:
    - Workspace says only a person deletes one, from the CLI at a terminal or from the app, and that deleting a shared one deletes it everywhere;
    - new terms: **Erased operation** (`operation.erased`: an operation kept as its IDs and sequence numbers with its content erased), **Tombstone** (the `workspace.delete` the service keeps for good so every machine learns of a delete), **Record of deletions** (`deleted-workspaces.json`, this machine's list of deleted workspaces), and **Read-only copy** (another machine's work as this machine holds it);
    - Outbox is sharpened: it holds this machine's operations, sent and unsent, and keeps sent ones; a deleted workspace's rows in it become erased operations.
  - The skill gains a short rule: agents never delete a workspace. On `HUMAN_ONLY` an agent asks the user and tries nothing else. On `WORKSPACE_DELETED` it asks the user before it runs `orcnotes init`. On `SYNC_DELETE_UNSENT` it asks the user, who decides whether to abandon the deletes. Each of the six codes gets its row.
  - `docs/development/cli.md` gains "Delete a workspace": the command, its confirmation, and that it can't be undone. It covers what happens on the other machines, and what can still hold the deleted data: the migration backups (`orcnotes.db.backup-v<N>-*`) and the connect backups (`orcnotes.db.backup-<label>-*`) beside the database; on a machine moved from before the rename to Orc Notes, the old data folder the move kept, `<old identifier>.backup-<stamp>` beside the data folder (`data_move::backup_path`, [ADR 0012](../../../docs/adr/0012-rename-to-orc-notes.md)), and the record of deletions, `deleted-workspaces.json`, which keeps each deleted workspace's name and repository path; all of which the person removes by hand; and the service's nightly backups. It also says that a service this machine left, by switching services or by `--abandon-deletes`, keeps the workspace and its other machines their copies, for good.
  - `docs/operations/sync-service.md` says what an erase leaves in the database (erased operations and the tombstone) and that the nightly backups age out.
  - `docs/design/desktop-app.md` gains the commands, the Settings group, and the dialog.
  - `AGENTS.md` and `CLAUDE.md`, whose line 3 says "The app is a read-only view for people", gain the one exception: a person can delete a workspace in the app's Settings › Workspaces. Both change with the app's Delete, in plan phase 4, following the `writing-for-agents` skill.
  - `docs/development/desktop-app.md`'s "Run it" and `Taskfile.yml`'s `app:dev` stop calling a run against the real database safe, because from plan phase 4 the app can delete a workspace. `task app:dev` refuses to start unless `ORCNOTES_DATA_DIR` is set, naming the variable and the temporary-folder commands the doc gives, so a development build never reaches real data by default.

### The release gate

- FR-025: **No local-only delete ships.** The owner said "Wait for sync phase 3", so no release may carry the delete before deleting everywhere. Two things enforce it, and plan phase 5 removes the check once the track is on `main`.
  - **An integration branch.** Every plan phase up to the app's Delete merges into the integration branch `track/workspace-delete`, never into `main`. The branch reaches `main` as one pull request, opened in plan phase 4. Its final review round runs after that phase's manual verification (the owner's last check before the merge) and its completion commit, so the reviewed head is the head that merges. Because the change deletes data, the final round is a full round over the whole track, not only the latest changes. Releases are cut from `main`.
  - **A release check**, in the preflight of `scripts/release/build-macos.sh` and `build-linux.sh`, which their dry runs reach. It reads the tree for four exact markers:
    - the command: a line `Delete` or `Delete {` as a variant inside the `pub enum WorkspaceCommand {` block of `crates/orcnotes/src/cli.rs`, the block read from that line to its closing `}` at the same indentation, so a `Delete` in another enum doesn't count;
    - the operation: `#[serde(rename = "workspace.delete")]` in `crates/orcnotes-core/src/sync/operation.rs`;
    - the service's erase: `fn erase_workspace` in `crates/orcnotes-sync-server/src/`;
    - the receiver: `fn apply_workspace_delete` in `crates/orcnotes-core/src/sync/`.

    When the command is present, the check requires the other three. If any is missing, it names it, says this track's release gate holds, and builds nothing. It reads the tree, not a Cadre file. It is tested with stand-in trees and stand-in programs, as the release scripts' tests are, and `docs/operations/release.md`'s "What the scripts refuse" lists it.
  - **Its removal.** Once the integration branch's pull request has merged into `main`, plan phase 5 removes the check, its tests, and its line in `release.md` in one pull request to `main`. The markers then need no guard.
- FR-026: **Cadre on the integration branch.** Cadre's runtime bases an execution on the `HEAD` of the checkout `implement` runs in, and integrates into that checkout's branch (`targetIdentity`: the checkout's `symbolic-ref HEAD`). It has no hard-coded `main`. So:
  - **Before plan phase 1:** a Cadre wisp confirms this in practice. It works in a throwaway `git clone` of the repository in a temporary folder, with a dummy track on a throwaway branch: an execution starts, a worktree is made from it, a node integrates back into it, and the dummy track continues from a checkout of `main` after a merge. The clone is deleted afterwards, and only the result is recorded. If Cadre refuses a base other than `main`, the work stops and that is reported before anything else; the plan isn't adapted around it silently.
  - **The branch:** `track/workspace-delete` is made from `main` once this spec and plan are on `main`. `implement` runs in a checkout of that branch, so its phase and task worktrees branch from it and integrate back into it. Its execution journals and this track's `state.json` live and change only on that branch. On `main`, the track stays `planned` until the merge, and no one runs `implement` for it from a checkout of `main`.
  - **Merging `main` in:** `main` comes into the branch by merge, never rebase, so every recorded commit stays reachable. A conflict in `.cadre/tracks.md` is resolved by rendering it again with Cadre (`tracks_render`), never by hand. A conflict in this track's own `.cadre/` files, such as a refresh on `main` reseeding its learning, stops the merge for an approved Cadre repair.
  - **The merge to `main`:** the integration branch's pull request brings this track's state, journals, and receipts to `main` with the product. Plan phase 5 then runs from a checkout of `main`, continuing from that state. If Cadre won't continue an execution recorded on another branch, plan phase 5 starts a new execution through `implement`, or, if Cadre refuses that too, the work stops for a `revise`. The wisp checks this case as well.

## Non-Functional Requirements

- NFR-001: **No real data.** No test, build, or try-out touches the real data folder (`~/Library/Application Support/com.hexsis.orcnotes`, `~/.local/share/com.hexsis.orcnotes`), `~/.claude`, or `~/.codex`.
  - CLI tests run with temporary `HOME`, `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and `PATH`.
  - App tests run through `scripts/test-desktop.sh`.
  - Sync tests start the service in process on port 0 with a temporary database and never reach a real deployment.
  - Nothing opens anything on the owner's desktop, and no screenshot or screen capture is taken of it.
- NFR-002: **Atomic.** A delete removes everything FR-005 lists, clears its references, and writes its erased operations and operation, or does none of it. A refused or failed delete changes no work: its only write is the refusal log's row. The service's erase and a receiving machine's removal are each one transaction.
- NFR-003: **Terminal checks tested for real.** The terminal path is tested by driving the built CLI through a pseudo-terminal, with a test-only crate whose licence is checked as MIT-compatible and recorded in the learning. The non-terminal refusal is tested with piped and closed standard input and with `--json`.
- NFR-004: **Contract.** The CLI's contract grows by one command, one flag (`--abandon-deletes` on `sync connect` and `sync disconnect`), and six codes (ADR 0004). One existing output changes: where the record of deletions names the repository or name, `WORKSPACE_DELETED` replaces `WORKSPACE_NOT_INITIALISED` or `WORKSPACE_NOT_FOUND` (FR-008). That situation can't arise before this track, so no output an agent sees today changes. `orcnotes init` behaves exactly as before. The skill test's range covers the new codes. The operation kinds are additions under ADR 0015, and recorded streams from before the track still replay.
- NFR-005: **Speed.** Deleting a workspace the size of `task bench`'s reference (1,000 entries, 10,000 versions, 20 sessions) takes under 2 seconds after the confirmation, `secure_delete` included, and the service's erase of its operations takes under 2 seconds. Both are measured once in tests and recorded in the learning.
- NFR-006: **Nothing left in Orc Notes' databases.** After a delete reaches the service, no row in the service's database, and no row on any machine, outbox and received operations included, holds the workspace's name or any of its work. Tests check this over every table, and over every copy's `sync_state`, whose `part:<of>:<n>` keys hold slices of operations. Only global IDs, sequence numbers, and times remain, in erased operations and the tombstone. Two carve-outs, and nothing more:
  - the acting session's global ID and name in the `session` field of operations kept in scrubbed form, which belong to the machine's global history (FR-010);
  - the record of deletions, which keeps the workspace's name and repository path so a checkout can be told what happened (FR-007, FR-008);
  - the session references FR-005 sets to NULL, which hold nothing.

  What can still hold the data outside those databases is named in the docs (FR-024): backups beside the database, the old data folder a rename kept, the record of deletions, the service's nightly backups, which age out (FR-012), with the backup the service takes before an upgrade, which it keeps among them in `backups/` so it ages out the same way, and any copy of its volume kept elsewhere, which keeps it until the admin removes it.
- NFR-007: **Checks.** `task check` passes at the end of every plan phase and before every push. Every test is Given/When/Then with `gwt-tester` and follows `docs/development/writing-tests.md`. Every Svelte change uses the `svelte` MCP server and passes `svelte-autofixer`. The layout tests cover Settings › Workspaces and the dialog at every width.

## Acceptance Criteria

- AC-001: `orcnotes workspace delete <name>` refuses with `HUMAN_ONLY`, exit 1, and FR-002's exact message in each of these cases: standard input piped, standard input closed, standard output piped, or `--json` given. No work changes, and the refusal log holds one row for it, with no session and no workspace.
- AC-002: Driven through a pseudo-terminal, the command prints FR-003's summary for a seeded workspace, saying it makes no backup, and typing the name deletes it. Typing anything else, or ending input, refuses with `DELETE_NOT_CONFIRMED` and changes no work.
- AC-003: The FR-006 test, with two seeded workspaces across every table, passes after a delete of one. It finds every table in its map, no owned row of the deleted workspace, and the four nulled references NULL. The global and harness instructions and global friction policies are otherwise unchanged. The other workspace's rows, machines, and skill acknowledgements are the same as before. No backup file is written.
- AC-004: A checkout of the deleted workspace's repository, and `--workspace <name>` for a named one, refuse every command that needs the workspace with `WORKSPACE_DELETED` and FR-008's message and details. `orcnotes init` there, without a terminal, makes a new workspace, after which commands work. Without the record file, the checkout gets `WORKSPACE_NOT_INITIALISED` and the name `WORKSPACE_NOT_FOUND`, as before.
- AC-005: With two machines and the service in process, machine A deletes a shared workspace that it shared on connecting, with some of its operations sent and some not:
  - every outbox row of the workspace on A, the sent snapshot included, becomes an erased operation, keeping its `machine_seq`, `seq`, and `sent_at`;
  - A records and sends `workspace.delete`;
  - the service turns every stored operation of the workspace into an erased operation and keeps the tombstone;
  - B removes its copy, turns its received operations of the workspace into erased operations, and records the deletion.

  Afterwards no row on the service, A, or B holds the workspace's name or work (NFR-006). The one exception is the acting session's ID and name in scrubbed machine-level operations, which belong to the machine's global history. A test seeds, in the workspace's sessions:
  - one of each kind of machine-level operation;
  - a global instruction change made with `--session` that opens a checkpoint with a `blocker_finished` item;
  - one made with `--for`, carrying out a pending instruction;
  - a `friction settle --add-instruction … --layer global`;
  - an operation of the workspace over 256 KiB, sent in parts, and a global instruction add of about 300 KiB made with `--session` in one of its sessions, sent in parts, followed by a small edit of the same instruction, each large one with some parts sent and some not, and B holding some parts of each unfinished.

  It checks five things:
  - the carve-out is exactly those operations' `session` field, and nothing more;
  - their `carry_out`, `effects`, and the `new` IDs of rows made in the session are gone, with the checkpoint, its items, and the entry titles;
  - the friction settlement is kept as a scrubbed `instructions.add` with the instruction's ID and number and no key, note, or workspace;
  - every part of the workspace's large operation is an erased operation on A and on the service. The instruction add's parts keep their op IDs, `machine_seq`s, and `seq`s on A, the service, and B, rewritten to its scrubbed form, with any part left over erased. B's parts from before the rewrite and its `part:<of>:<n>` keys for both operations are gone, and B holds the scrubbed add;
  - the service and B hold the same scrubbed envelopes;
  - the whole stream, scrubbed operations included, replays in stream order into a fresh database, the instruction's add before its edit. Both machines' sends and catch-ups go on with no `SEQ_GAP`.
- AC-006: A deletes while the service doesn't answer, and again while paused. The delete is local at once, and the output says it's queued. B keeps the workspace until A next reaches the service (connected) or connects again to the same service (paused), after which AC-005's end state holds.
- AC-007: B, offline during the delete, catches up afterwards and removes the workspace. C, connecting for the first time after it, never receives the workspace's work. A `workspace.delete` applied twice, or for a workspace never received, changes nothing. A shared workspace that a live workspace was copied from with `init --copy-from` is refused with `WORKSPACE_COPY_SOURCE`, naming each copy and its machine, and an unshared one deletes. A copy made on another machine before its delete arrives keeps its `CopyFrom` global ID with the `was` name blanked there.
- AC-008: On B, deleting A's workspace from the CLI or the app refuses with `WORKSPACE_ON_OTHER_MACHINE`. A `workspace.delete` for A's workspace from B is ignored, tested by applying it directly on a receiving machine, as T2.3 does. A removed machine refuses deleting a shared workspace with `SYNC_MACHINE_REMOVED`, and deletes an unshared one. The service, sent a `workspace.delete` by a machine other than the one that first sent the workspace's operations, refuses it with `WORKSPACE_ON_OTHER_MACHINE` and erases nothing.
- AC-009: A paused machine with a `workspace.delete` unsent refuses `sync connect` to another service with `SYNC_DELETE_UNSENT`, naming the workspaces and the old service, and Settings › Sync shows it in the app's own words. `--abandon-deletes`, off a terminal or with `--json`, refuses with `HUMAN_ONLY`; at a terminal it connects once the person types each workspace's name, and a wrong name refuses with `DELETE_NOT_CONFIRMED`. Connecting again to the old service sends the delete.
- AC-010: A deletes while offline, then the admin removes A:
  - `sync disconnect` of the removed connection refuses with `SYNC_DELETE_UNSENT`, as does a fresh connect to the same service under a new identity after the admin re-adds A;
  - each goes ahead with `--abandon-deletes`, only at a terminal with each workspace's name typed, after naming what stays on the service for good;
  - Settings › Sync shows the refusal for Disconnect and Connect in the app's own words;
  - once re-added under a new identity, A refuses deleting a workspace it shared under the old one with `WORKSPACE_ON_OTHER_MACHINE`, explaining the earlier identity;
  - after a switch to another service, a workspace whose earliest outbox row came from A's identity on the old service doesn't trip that check;
  - after such a switch, A's delete carries only the rows its current identity wrote, and the new service erases the workspace;
  - a workspace made on S2 as I2, sent first to S1 as I3 after a switch, is refused once A is re-added to S1 as I4;
  - a connection made before the `identity:` keys existed gets its current identity recorded in its first write, or before it sends, never on a read, and an identity with no record counts as the current service's.
- AC-011: `workspace_delete_preview` and `workspace_delete` are the only commands added to the pinned command and capability lists, and `abandon_deletes` the only argument added to `sync_connect` and `sync_disconnect`. `workspace_delete` deletes through the core, records the operation, refuses a wrong `confirm` and an older schema, and leaves the views reading through the read-only store.
- AC-012: Settings › Workspaces lists the workspaces, labelling another machine's with its machine and disabling its Delete…. In the dialog:
  - Delete workspace is enabled only while the field matches;
  - Cancel and Escape change nothing;
  - a delete removes the row, shows FR-019's toast, and removes the workspace's `orcnotes.view.<workspace>` key;
  - axe-core reports no violations, and the dialog traps and restores focus.

  The layout tests pass at every width from 360 px.
- AC-013: With a workspace view open, deleting the workspace from the CLI, or by another machine's delete, takes the app to the workspace list with FR-020's toast, and a reference to it does the same.
- AC-014: The release check:
  - refuses a stand-in tree with the command and without any one of the operation, the erase, or the receiver, naming what's missing;
  - passes on a tree with all four markers, and on one without the command;
  - on the integration branch before plan phase 2, makes `scripts/release/dry-run.sh` (or `dry-run-linux.sh`) refuse.

  After plan phase 5, the check, its tests, and its `release.md` line are gone from `main`.
- AC-015: These exist:
  - the register entry, the six Changed notes FR-022 names, plus any the agreement search finds, and the new ADR;
  - the amendments to ADRs 0004, 0007, 0015, 0017, and 0019;
  - `GLOSSARY.md`'s Workspace, Outbox, and four new terms;
  - the skill, with the skill test passing on the six codes;
  - `docs/development/desktop-app.md` and `Taskfile.yml` no longer calling `task app:dev` safe on real data, and `app:dev` refusing without `ORCNOTES_DATA_DIR`;
  - `docs/development/cli.md`, `docs/operations/sync-service.md`, and `docs/design/desktop-app.md`.
- AC-016: The wisp's result, that Cadre bases and integrates an execution on the integration branch and continues on `main` after the merge (or the stop it reported), is recorded in the phase learning at the start of plan phase 1.
- AC-017 (manual, the owner): the prototype of FR-021 is approved, with any comments recorded.
- AC-018 (manual, the owner, before the merge): on this Mac, with builds from the integration branch:
  1. **The service.** Start `orcnotes-sync serve` with `ORCNOTES_SYNC_BIND=127.0.0.1` (it binds `0.0.0.0` by default), a free `ORCNOTES_SYNC_PORT`, a temporary `ORCNOTES_SYNC_DATA_DIR`, `ORCNOTES_SYNC_PUBLIC_URL=http://localhost:<port>`, and an admin secret made with `openssl rand -hex 32`. Use `localhost`, not `127.0.0.1`, because the web UI's `__Host-` cookie is `Secure`, which browsers accept over plain HTTP only on `localhost`; the client also allows plain HTTP only there. Sign in to its web UI at that address and add two machines, A and B.
  2. **Machine A** is the app and its CLI, with temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, run with `task app:dev`. Only one app runs on the Mac, because `task app:dev`'s Vite dev server takes a fixed port; the app's single-instance lock is Linux-only.
  3. **Machine B** is a second CLI on the same Mac, with its own temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`.
  4. For each of A's and B's fresh `CLAUDE_CONFIG_DIR`, run `orcnotes skills install` and then `orcnotes skills ack` with that machine's variables, before its first write.
  5. Connect A from Settings › Sync and B with `orcnotes sync connect`.
  6. In a temporary Git repository, make a workspace on A with `orcnotes init`, a session, and an entry. Make another workspace on B the same way.
  7. Check that A's workspace shows on B in `orcnotes workspace list`, and B's in A's app, read-only.
  8. Run `orcnotes workspace delete <A's workspace>` on A from a pipe (`< /dev/null`) or an agent, and see `HUMAN_ONLY`.
  9. Delete it on A from a terminal by typing its name. Check that:
     - it leaves B's `orcnotes workspace list`;
     - B's `deleted-workspaces.json` names it;
     - the local service's web UI no longer lists it.
  10. Delete B's workspace on B from a terminal while A's app shows it. Check that A's app returns to the workspace list with FR-020's toast.
  11. Make a third workspace on A and delete it from A's app. Check B's list and record of deletions again.
  12. Stop the service, and remove every temporary folder.
- AC-019 (manual, the owner, after the merge and a release): with two of the owner's machines on the release and connected to the deployed service, the owner deletes a leftover workspace from a terminal on the machine that made it, and another from the app. Each leaves the other machine's app and the service's web UI.

## Dependencies

None declared in Cadre. The orchestrator decided not to declare `sync-service`, because Cadre would hold this whole track until that track completes, `sync-service` phases 4 and 5 included. The plan gates on it instead:

- Plan phases 1 and 3 (the local delete, the CLI, and the app's prototype) start now, after the wisp (FR-026).
- Plan phase 2 (deleting everywhere) starts only once `sync-service` phase 3 is merged on `main`, with its relayed operations (`POST /v1/ops`, `GET /v1/ops?after=`, the stream), its sending after each write, and its read-only view of other machines. A builder is implementing it now in `feat/sync-service-phase-3`.
- Plan phase 4 (the app's Delete, and the pull request to `main`) follows plan phases 2 and 3.
- Plan phase 5 (removing the release check) follows the merge.
- The release gate (FR-025) keeps all of it off `main` until plan phase 4's manual verification.

The `sync-service` constraints this track designs against, 13 in all, are kept as reference material in the learning's Pattern Seed, with the hashes of the spec and learning they came from. The track designs only for `sync-service` phase 3's operations and stream. `sync-service` phase 4's two-way sync inherits the two operation kinds (Dependent-track impact).

## Additional Information

### Settled with the owner and the orchestrator

All questions are settled.
- **The owner's first four answers (2026-12-03):**
  - "Terminal + typed name";
  - "Wait for sync phase 3", and then "Erase it there too";
  - "No backup";
  - "Settings › Workspaces".
- **The orchestrator's decisions:**
  - `WORKSPACE_DELETED`, with `init` unchanged;
  - the gates in place of a Cadre dependency;
  - after review round 1, refusing to drop a queued delete on a removed machine (FR-015);
  - after review round 2:
    - machine-level operations keeping the acting session's ID and name (FR-010);
    - `--abandon-deletes` as a person-only, typed-name confirmation (FR-014);
    - the check before the merge on this Mac with a second CLI and a loopback service (AC-018);
  - after review round 3, which the owner chose to fix before one more review ("Fix, then one more review"):
    - scrubbing machine-level operations' effects to the carve-out, listed in `workspace.delete` (FR-010);
    - refusing a shared copy source with `WORKSPACE_COPY_SOURCE` (FR-010);
    - the service's ownership check, and refusing a workspace shared under an earlier identity (FR-012, FR-015);
  - after review round 4, which the owner chose to fix and then merge after the orchestrator's light check ("Fix, light check, merge"):
    - scrubbed forms dropping all of `carry_out`, `effects`, and the session's rows in `new` (FR-010);
    - the deleting machine computing scrubbed envelopes and `workspace.delete` carrying them, so the service stays body-blind (FR-009, FR-012);
    - a friction settlement's global instruction kept as a scrubbed `instructions.add` (FR-010);
    - identities recorded per service for the earlier-identity check, including the record made on the first read of `sync.json` (FR-015).
- **The owner's two later answers, both the recommendations:**
  - **Connecting to another service while a delete waits for the old one:** "Refuse the switch". This is `SYNC_DELETE_UNSENT`, with `--abandon-deletes` for an old service that is gone for good (FR-014). The rejected options were connecting and warning, then dropping the deletes, and keeping them queued beside a second connection.
  - **The service's nightly backups:** "Let them age out", with a line in the deploy guide (FR-012). The rejected option was rewriting every backup on each erase.

### Settled here, with the reasons

- **Another machine's workspace (FR-013):** refused on the machine that holds the read-only copy, naming the machine to delete it on. The rejected options:
  - deleting it on its own machine by a request from here, which gives one machine authority over another's work;
  - hiding it locally, which brings it back with the next operation and hides the other machine's work from the owner.
- **Offline or paused (FR-014):** deleted locally at once and sent when the machine next reaches the service, like every write, rather than refused until the service answers. The cost: until it's sent, the other machines still show the workspace.
- **Missed deletes (FR-016):** the tombstone stays on the service for good, so a late or new machine learns of every delete without any machine having to remember it.
- **Erased operations rather than removing rows (FR-009 to FR-012):** they keep `machine_seq` and `seq` meaningful for gap checks, repeats, and cursors. They hold IDs and times only, never work. Every outbox row of the workspace becomes one, sent rows included, because the outbox keeps sent rows and a sent snapshot holds the whole workspace.
- **Operations kept in scrubbed form (FR-010):** as the orchestrator decided, a global or harness instruction's change, a global friction policy's change, `machine add`, and a friction settlement's global instruction, written in one of the workspace's sessions, keep their machine-level change and that session's ID and name. They lose `carry_out`, `effects`, and the rows made in the session. They are the source of the machine's global history, as the global rows are. Erasing them whole was rejected, because it would remove global changes from the history. Keeping them unscrubbed was rejected, because their checkpoints carry entry IDs and titles. The owner can choose later to record only the session's ID in them. That would change the operation format, so it would need a new body version under ADR 0015.
- **Nulling global rows' session references (FR-005):** the global history stays, without the session it came from. Deleting that history would remove another layer's record, and keeping the reference would break the foreign key.
- **The merge order:** the integration branch merges after plan phase 4's manual check (AC-018), on branch builds with temporary data. The real-data check (AC-019) needs the deployed service, which deploys from `main`, and installed apps, which come from a release. So it follows the merge and a release, which the release gate allows by then.

### Constraints, risks, and assumptions

- **Terminal detection is a convention, not proof.** An agent whose harness gives it a pseudo-terminal, as Codex can, or that drives `script`, `expect`, or tmux, could pass the prompt. The skill's rule and the refusal log carry the rest, and the operating system's authentication remains a later option.
- **No undo.** A mistyped delete is permanent everywhere once it is sent. The typed name is the only safeguard, as the owner chose.
- **Built on code in progress.** Plan phase 2 waits for `sync-service` phase 3 on `main`. That phase's operation storage, cursor, read-only copy, and sending are being built now. Each task here reads the merged `sync-service` phase 3 first, and a design difference that changes behaviour goes to `revise`.
- **ID reuse:** SQLite may give a new workspace a deleted one's `id`, so nothing machine-local may keep the old `id` (FR-005). The record of deletions keys on name, path, and global ID.
- **A long-lived branch** drifts from `main`. It takes `main` by merge at every plan phase's start and before the pull request (FR-026).
- **ADR numbering** runs in parallel with other tracks. Plan phase 1 checks `docs/adr/` on `main` before numbering.
- **References:**
  - issue #96;
  - ADRs 0004, 0007, 0015, 0016, 0017, 0019, and 0021;
  - the `sync-service` spec and learning: its phase 3, the notes for phase 3, and issues #82 to #84;
  - `crates/orcnotes-core/src/`: `store.rs` (foreign keys), `workspace.rs` (`find`, `link`), `retro.rs`, `friction.rs`, and `sync/outbox.rs`, `snapshot.rs`, `operation.rs`;
  - `crates/orcnotes/src/cli.rs` (`Kind`), `crates/orcnotes-sync-server`, and `apps/desktop/src-tauri/src/commands.rs`;
  - `docs/design/desktop-app.md` (Settings, Toasts);
  - Cadre's runtime (`targetIdentity`, `previewWorktreeCreate`).

## Dependent-track impact

- `sync-service`:
  - This track's plan phase 2 waits for `sync-service` phase 3 on `main`.
  - `sync-service` phase 3's read-only view must hold each copy, and its received operations, so that FR-011 can remove one workspace whole and turn its operations into erased operations. FR-006's table map must place whatever tables it adds.
  - `sync-service` T3.2 (leaving a removed connection) and T3.3 (another service) meet FR-014's and FR-015's refusals. Whichever track lands second wires them in.
  - `sync-service` phase 4's replay must:
    - apply `workspace.delete` and `operation.erased` into the main database as this track does into the read-only copy;
    - treat a session's operations on a deleted workspace as moot, not as conflicts;
    - decide whether a machine with the workspace linked, rather than only the machine that made it, may delete it, and who owns a workspace after a machine is re-added under a new identity. If that changes FR-013 or FR-015, it goes through `revise` on this track or a successor;
    - settle copy sources: how a copy's `workspace.create` replays once its source is erased, so `WORKSPACE_COPY_SOURCE` can go;
    - replay scrubbed machine-level operations with no acting session, as FR-010 says.
- `desktop-layout-linux`: Settings gains a group, which the layout tests cover. Whichever track lands second merges and adjusts.
- `retro-findings`: the refusal log gains rows for `HUMAN_ONLY`, with no session or workspace. No change to its behaviour.

## Approval

Pending. The orchestrator approves the track under the owner's standing rules, sending the digest. Every question is settled (see Settled with the owner and the orchestrator), and FR-022 records the answers in the register.

- Revision 2, 2026-12-03: review round 1 of PR #97 at `03aef89`, from the orchestrator, found 2 High, 4 Medium, and 8 Low issues. See `revisions/revision-2.md`.
- Revision 3, 2026-12-03: review round 2 of PR #97 at `a2d4adb` found 2 Medium and 8 Low issues. See `revisions/revision-3.md`.
- Revision 4, 2026-12-03: review round 3 of PR #97 at `016bf17`, a full round, found 2 High, 1 Medium, and 9 Low issues. See `revisions/revision-4.md`.
- Revision 5, 2026-12-04: review round 4 of PR #97 at `951bbe1`, a full round, found 4 Medium and 10 Low issues. See `revisions/revision-5.md`.
- Revision 6, 2026-12-04: `sync-service` phase 3's re-review (PR #101) found that `operation.part` holds a deleted workspace's text in two places this spec didn't cover. See `revisions/revision-6.md`.
- Revision 7, 2026-12-04: the re-review of PR #105 found that a machine-level operation sent in parts would lose its place in the stream. See `revisions/revision-7.md`.
- Revision 8, 2026-12-04: the `workspace-rename` track's review found two gaps in FR-015's earlier-identity check. See `revisions/revision-8.md`.
- Revision 9, 2026-12-04: review round 1 of PR #110 (T2.1). See `revisions/revision-9.md`.
- Revision 10, 2026-12-04: FR-005's same-name rule, receivers stripping names, and resending a carried operation. See `revisions/revision-10.md`.
- Revision 11, 2026-12-04: the review of PRs #135 and #136. See `revisions/revision-11.md`.
- Revision 12, 2026-12-04: the service's pre-upgrade backup ages out with the nightly ones. See `revisions/revision-12.md`.
- Revision 13, 2026-12-04: round 2 of the review of PRs #135 and #136: no renumbering after scrubbing, only the current identity's rows carried, pruning by time taken, and a failed own-database write retried. See `revisions/revision-13.md`.
- Revision 14, 2026-12-04: round 3 of the review of PRs #135 and #136: a retried delete says why and stops after five tries, the copy keeps the removed name for the retry, and the service checks the marker's workspace at the next `machine_seq`. See `revisions/revision-14.md`.
- Revision 15, 2026-12-05: the re-check of PR #136: a copy whose own database can't be written stops after one rebuild, and each Sync now tries the delete once more. See `revisions/revision-15.md`.
- Revision 16, 2026-12-07: merging `main` brought schema 8's `workspace_renames` and the location keys in `sync_state`: a delete removes the workspace's former names and its `folder:`, `located:`, and `location:` keys, locally and on every other machine (FR-006, FR-011). See `revisions/revision-16.md`.
- Revision 17, 2026-12-08: no change to the specification; the plan records phase 2 complete. See `revisions/revision-17.md`.
- Revision 18, 2026-12-08: the owner's two wording decisions after T4.2's screenshots: Settings › Sync says `SYNC_DELETE_UNSENT` in the app's own words, from the refusal's details, which gain `step`, `to`, and `can_send` (FR-014, FR-015, AC-009, AC-010); and Settings › Workspaces shows each workspace's location as the Workspaces page does, never "No repository" (FR-018). See `revisions/revision-18.md`.
