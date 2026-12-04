---
status: accepted
---

# Type each sync operation in the core, naming every row by global ID

> Amended on 2026-12-04: the kinds gain `operation.part` at body version 1 (ADR 0015's note of the same day): a slice of an operation too large to send whole. A receiver that doesn't know the kind refuses it as any unknown kind; the service, upgraded first, knows it. A newer snapshot of a workspace a machine received now replaces it in one transaction with the apply, in replay itself, so a snapshot that can't apply leaves the old copy (review B M1). A whole sent in parts is the sending machine's own operation: a reassembled whole whose `machine` isn't the machine that sent its parts stops that copy rather than applying, so no machine writes into another's copy (review round 2 of PR #101). A copy stops recording the Orc Notes version that stopped it, and starts again, at the next Sync now, only under another version: it's cleared and rebuilt from the service's first operation with its own cursor, holding its `apply.lock` throughout, while the machine's own cursor stays where it is.

> Amended on 2026-12-03: phase 3 answers the question of where replay runs for the app: the app links the `orcnotes` library, so it replays other machines' operations through the same command code as the CLI, and replay stays out of the core. Phase 3 replays them only into a read-only copy of each other machine, in the data folder's `sync/machines/<machine>/` (`orcnotes::copies`), never into the main database. A copy mirrors that machine's own share as rows, so its later changes to its global and harness instructions replay there; a newer snapshot of a workspace a copy holds replaces it; each copy's cursor commits in the transaction of the operation it applies; and an operation a copy can't apply stops that copy and says why, in `sync_status` and Settings › Sync.

> Amended on 2026-12-02: the kinds gain `entry.checklist.add`, `entry.checklist.tick`, `entry.checklist.waive`, `entry.reopen`, `retro.record`, and `session.check`, whose answer is typed as `have-all`, `missing`, or `reload`; `entry.next`, `entry.touch`, `entry.status`, and `workspace.set` gain fields in body version 2, with the readers for version 1 kept. The refusal log and each session's record of its latest plain `session check` belong to the machine and are never in an operation or a snapshot ([ADR 0021](0021-schema-version-7-checklists-retros-and-refusal-log.md)).

[ADR 0015](0015-sync-operations-and-ids.md) fixed the envelope and said an operation's body names every row by its global ID. The first build of the catalogue, in phase 2 of the `sync-service` track, recorded the command's words instead, and replayed them through the CLI's parser. Review round 1 of [PR #77](https://github.com/Hexsis-LLC/orc-notes/pull/77) found three problems with that:

- **Renames became false conflicts.** A status renamed on one machine left another machine's words naming a status that no longer existed, which replay would refuse.
- **The service couldn't share the format.** [ADR 0017](0017-sync-service-stores-and-relays.md) has the service depend on the core for the envelope's types, but the envelope was built only in the CLI.
- **Replay ran any command.** Replay ran whatever the words parsed to, so a crafted operation could disconnect a machine, turn off its updates, or remove its skill.

The format is costly to change once machines send it in phase 3. This records the format that replaced the words.

## The format

- **`orcnotes_core::sync::operation`** defines `Envelope`: `v`, `op`, `machine`, `machine_seq`, `workspace`, `schema`, `written_by`, `written_at`, `base_seq`, `kind`, and `body`. It also defines `Operation`, an enum with one variant per write kind, whose serde tag is the envelope's `kind` and whose content is its `body`. The service reuses these types in phase 3.
- **A kind is one of the writes the CLI makes,** such as `entry.add`, `workflow.status.rename`, or `checkpoint.settle`, or `workspace.create`, or one of the shares connecting records, `workspace.snapshot` and `machine.snapshot`. Nothing else deserializes, so an operation can never ask a machine to disconnect, update, or change its skill; what a snapshot writes is checked separately, below.
- **Every row the write names is a `Ref`:** its global ID, and the name or short ID the writer used, for people reading it. That covers entries, fog items, instructions, sessions, workflows, statuses, machines, and workspaces. A `--move-to <workflow>:<status>` is a pair of them.
- **Values are what the write set:** titles, texts, reasons, next steps, groups, cadences, and modes. Text the command read from a file or standard input is carried inline, and human notes are carried by entry.
- **Beside its own fields, every body carries:**
  - its version, `v`;
  - the acting session, and the instructions `--for` carried out;
  - `new`, the global IDs and short-ID numbers its new rows took, in order;
  - `writer`, the writing machine's name and slot, and the machines it knew;
  - `expect`, what must still be true to apply it as written: an `Expect`, typed by the check it makes, such as an entry move's old status, a rename's old name, or an instruction's old text and cadence, naming each row by global ID;
  - `effects`, the holds the writer judged: `Effects`, the instructions it made pending, the checkpoints it opened, and the friction it made pending, naming each row by global ID. Replay compares them by global ID alone, so a rename since doesn't make them differ.
- **Each body has its own version.** All are 1 so far. Adding a field to a kind, or to its `expect`, bumps that kind's `v`. A reader refuses a version it doesn't know, and readers for earlier versions are kept. It also refuses an envelope that carries any field it doesn't know (`Envelope::from_json` reads it, writes it again, and refuses any difference), since applying it without that field would apply something other than what was written.

## Recording and replaying

- **Recording:** the CLI turns the command it parsed into its operation inside the write's own transaction, before the write runs, so every name resolves as it was then. The core's `sync::outbox::record` gives it its envelope.
- **Replaying:** each `Ref` is resolved to the row's name or short ID on this machine now, and only within the operation's workspace: the one its envelope names, or, for a machine-level write, its acting session's. A `Ref` to a row in another workspace, a status outside the workflow it's named with, or a global instruction whose number the workspace has too, is refused, so the short ID the command looks up is always the row the `Ref` names. The operation is then turned back into the CLI's command structure directly, never through the parser, and that command runs. So writing and replaying share one code path and the same core rules, and a rename elsewhere changes only the name the replay uses. A row this machine hasn't received fails the replay, which phase 4 turns into a sync conflict.
- **Snapshots:** a workspace's snapshot (`workspace.snapshot`) carries its rows table by table, and applies directly, not through a command. Since its table and column names and its ids come from the sender, it's checked against this machine's own schema before anything is written: only the tables a snapshot carries, only columns the receiving table has and no machine-local one, a positive `id` for every row, every reference naming a row of the snapshot, exactly one workspace, which every row names, and only workspace instructions. The snapshot must also be of the workspace its envelope names. Anything else is refused and writes nothing, so a snapshot can only add its own workspace's rows.
- **A machine's share:** `machine.snapshot` carries the writer's global and harness instructions and global friction policies, with their history, once per service. A receiving machine keeps it as sent, labelled with the writer, in `received_machine_shares`, and applies none of it, since those rows apply only on their own machine; phase 3 shows them read-only (FR-018).
- **Why a snapshot ships rows:** [ADR 0015](0015-sync-operations-and-ids.md) rejected sending rows for operations because it ties the format to the schema. A snapshot is different: it's sent once, as a starting point, and what follows is typed operations. Its rows are versioned by the envelope's `schema`. A reader at the same schema applies them as they are. A reader at a later schema migrates the snapshot's tables first, as it would migrate a database of that schema, from the schema's migrations; until that's built, it refuses a snapshot whose `schema` isn't its own, as it refuses any operation from a newer schema, and the sender's machine must update (`SYNC_UPDATE_REQUIRED`, phase 3).

## Considered Options

- **The command's words, replayed through the CLI's parser** (phase 2's first build). Rejected for the reasons above, and because it ties every recorded operation to the CLI's grammar for good.
- **Words, with names resolved through a table of global IDs.** Rejected: it keeps the grammar tie and the parser, and leaves the service without a typed format.
- **Typed bodies applied by new code in the core, apart from the CLI's commands.** Rejected for now: it would copy each command's checks, such as its human notes, follow-ups, and next steps, into a second path that could drift from the first. The typed format doesn't depend on where replay runs. When the app applies operations in phase 3, it can link the `orcnotes` library, or the replay can move into the core then.
- **Typed bodies turned back into the CLI's commands** (chosen). One code path, a closed set of kinds, rows by global ID, and the format in the core.

Accepted on 2026-12-01, by the orchestrator under the owner's approval of the sync plan ([decision](../product-decisions.md#build-sync-to-the-approved-plan)), after review round 1 of PR #77.
