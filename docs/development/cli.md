# Work on the CLI

How to build, check, and try the `orcnotes` CLI and its skill. Read this before you change `crates/` or `skills/orcnotes/`. To get the tools that build it, follow [setup.md](setup.md).

## Layout

- `crates/orcnotes-core`: the domain and storage. Every rule lives here, so the CLI and the future desktop app share it.
- `crates/orcnotes`: the `orcnotes` binary, a thin adapter that parses commands, runs each one in one database transaction, and prints text or JSON ([ADR 0004](../adr/0004-cli-output-contract.md)).
- `skills/orcnotes/SKILL.md`: the skill, embedded in the binary. When the CLI changes, change the skill in the same change.

## Check your work

- `task check` checks and builds the desktop app's front end first, which needs pnpm, as [desktop-app.md](desktop-app.md#check-and-format) says; then it runs `cargo fmt --check`, clippy with warnings denied, and every test. CI runs it on every push; before you push, run the tests your change affects, such as `cargo test --locked -p orcnotes`, as `AGENTS.md` says.
- `task bench` builds a release binary and times reads and writes against a workspace of 1,000 entries and 5,000 log lines: `entry list`, `entry list --text` (which reads every log line naming an entry), and `entry show`, `entry add` and `entry status`, a `log add` with two follow-ups, and a `log add` that opens a checkpoint. It seeds about 100,000 settled checkpoint items first, so a write's cost with a long checkpoint history shows. It fails when any read averages 50 ms or more, any write 100 ms or more, or a timed write didn't take effect. At 0.3.0, on an Apple silicon Mac, reads averaged about 9 ms and writes about 13 ms; the slowest, the write that opens a checkpoint, averaged about 22 ms. It then benchmarks the desktop app's read commands, as [desktop-app.md](desktop-app.md#measure-performance) says.

## Try it without touching real data

A build that isn't the installed CLI, the first `orcnotes` on PATH, refuses every command but `--version` and `--help` with `NOT_INSTALLED_CLI` unless it runs with a temporary home folder that holds every harness's folder, so it can't reach your real skill copies ([ADR 0033](../adr/0033-skill-folders-per-managed-harness.md#builds-that-arent-the-installed-cli)):

- `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and `HOME` are set, and on Windows `USERPROFILE` too. Where `ORCNOTES_DATA_DIR` points isn't checked: if your shell profile sets it to your real data, the build opens that data.
- `HOME`, and `USERPROFILE` on Windows, names an existing folder that neither is your account's home nor holds it.
- `CLAUDE_CONFIG_DIR`, and `CODEX_HOME` and `GROK_HOME` when they are set, names an existing folder inside that home.

The refusal says which one isn't so, and gives the commands that make and set them all. In a shell of its own, since `HOME` moves with them, run them, then install and acknowledge that build's skill there before its first write:

```sh
cargo build -p orcnotes   # before HOME moves, since Cargo keeps its files there
export HOME="$(mktemp -d)"
export CLAUDE_CONFIG_DIR="$HOME/claude"   # where the skill copy lives
export ORCNOTES_DATA_DIR="$HOME/data"     # the database
mkdir "$CLAUDE_CONFIG_DIR"
unset CODEX_HOME GROK_HOME
target/debug/orcnotes skills install --all
target/debug/orcnotes skills ack
target/debug/orcnotes init
```

With them set, the build acts like the installed CLI against those folders: it refreshes the skill copies in `CLAUDE_CONFIG_DIR` and `$HOME/.agents` when the version or skill text differs from a copy's marker. The skill gate refuses every write while a copy isn't in order (`SKILL_FOREIGN_COPY`, `SKILL_MISSING`, `SKILL_REFRESH_FAILED`, `SKILL_NEWER_THAN_CLI`, `SKILL_OTHER_COPY_OUTDATED`, `SKILL_PROJECT_COPY_OUTDATED`), or the session's harness loads none (`SKILL_MISSING_FOR_HARNESS`), and after each install or refresh until `skills ack` runs (`SKILL_ACK_REQUIRED`); reads, `skills install`, `skills remove`, and `skills status` always pass the skill gate, and `skills ack` needs a current copy. So after you change `skills/orcnotes/SKILL.md` and rebuild, run `skills ack` again. A per-project copy, `orcnotes/SKILL.md` in a folder a managed harness reads such as `.claude/skills` or `.agents/skills`, must also be current, or writes in that repository are refused. The CLI's integration tests set these folders through `crates/orcnotes/tests/support/mod.rs`, and their `Env::new` installs and acknowledges the skill.

A notice, such as the one after a refresh, prints on standard output as a `notice: <text>` line before the command's output, never on standard error, and in the JSON `notices` array.

Without `ORCNOTES_DATA_DIR`, the database lives in the app-data folder ([ADR 0002](../adr/0002-storage-location-and-schema-shape.md)). `task install` installs the binary for real use into `~/.local/bin`, which must come before any other `orcnotes` on your PATH ([setup.md](setup.md#install-the-cli)), so it is the installed CLI whether you run it as `orcnotes` or by that path.

## End a refusal

`output::RefusalText` builds every refusal's text, and its `print` writes the last line, `REFUSED <CODE>: nothing was changed.` or `REFUSED <CODE>.`, after both streams have everything else ([ADR 0004](../adr/0004-cli-output-contract.md)). `output::usage_error` ends a usage error the same way. Never print after them.

The line says that nothing was changed only when `Context::changed` says so: no write through `Context::store_write` committed. When you add a command that writes any other way, call `Context::writes_elsewhere` before it does, so its refusal claims nothing.

The `sync`, `skills`, and `update` commands work in several steps, so each refusal says itself when it came before any of them: mark it with `Error::as_unchanged`, which also ends the message with the claim, and the last line follows. Put the checks before the first step in a function of their own and mark what it returns, as `connection::ready` and `to_install` do. Leave out the mark, and any such words, once a step may have changed something. `tests/multi_step_refusals.rs` compares the two for each command.

`orcnotes-core`'s `refused_write` module counts the refused writes of a session in the `sync_state` row `refused_write:<global ID>`, for the notice its next command that succeeds prints. A usage error counts too, unless `only_reads` knows that its command only reads. A word or option that a command with subcommands doesn't know leaves that open, since a subcommand may be misspelt or left out, so `retro --bogus` counts. `only_reads` asks `Command::kind` about lines it makes from the command tree, so there's no list of reads to keep; when `tests/only_reads.rs` fails for an argument you added, add a value that parses to `VALUES`. A `sync_state` key that belongs to a session, as this one does, is listed in `removal.rs` and `deletion.rs`, so it goes with the session or its workspace ([ADR 0021](../adr/0021-schema-version-7-checklists-retros-and-refusal-log.md)).

## Clear old finished entries

`entry delete` with several entries runs in one transaction and records one `entry.delete` operation for each, a child before its parent, so a machine on an earlier release applies them. `Context::delete_entries` does it, starting each operation with `scope::next_operation`.

`FINISHED_ENTRIES_PENDING` holds a session's writes over its old finished entries. Its rule and its limits (200 entries, 7 days, 100 more) are in `orcnotes-core`'s `finished` module; only the owner changes them. `checkpoint::open` raises it, `session_work::session_write` judges it after every other hold, and the `sync_state` keys `finished_hold:` and `finished_kept:` keep it on this machine ([ADR 0006](../adr/0006-acknowledgement-model.md)).

## Remove deleted work for good

`orcnotes-core`'s `removal` module turns entries and sessions deleted at least `removal::AFTER_DAYS` days ago into removed ones; only the owner changes the 14 days. What stays of each is in [ADR 0002](../adr/0002-storage-location-and-schema-shape.md), and how it reaches the service and the other machines in [ADR 0017](../adr/0017-sync-service-stores-and-relays.md).

- **Old log lines and settled checkpoints** of an open session go in the same removal, `removal::LOG_AFTER_DAYS` days on, which only the owner changes too ([decision](../product-decisions.md#drop-old-log-lines-and-settled-checkpoints-after-30-days)). `OLD_WORK` in the module is the one query that says which. Something new that reads an old line or checkpoint item needs its place there.
- **When it runs:** `sync::full_copy::record_due` calls `removal::remove_due` in the round's transaction. A round that only a removal starts begins a week or more after the last one, `full_copy::REMOVAL_STARTS_A_ROUND_EVERY`. `removal::remove_daily` runs after a write on a machine on no sync service: never connected, or disconnected after it was removed from its service. A paused one waits.
- **Clearing its space:** `removal::removing` owes it through `orcnotes-core`'s `space` module, and `copies::clear_space` does it at the end of a sync.
- **Reading removed work:** `entry::find_row` refuses it with `ENTRY_REMOVED`, and `session::find` as a session that never existed. A query that lists entries or sessions itself leaves them out with `removal::entry_removed!()` or `session_removed!()`.
- **Reading an old log:** `removal::log_removed_before` gives the time up to which lines and checkpoints may be gone. A read that lists either says so when it reaches back that far, which `removal::reached` decides, and gives the time as `removed_before`. In a linked project, decide it once the parts are one list, cut to its limit.
- **A new column or table** that holds an entry's or a session's words needs its place in the removal. `crates/orcnotes-core/tests/removal.rs` fails on a new column of `entries` or `entry_versions` until it has one. It searches every table for the words it wrote, so give a new table a row there.

## Delete old backups

Orc Notes backs a database up beside itself before a migration (`orcnotes.db.backup-v<N>-<time>`, at schema N) and before a connect renumbers instructions (`-renumber-`, `-slot-numbers-`). `orcnotes-core`'s `backups` module deletes the old ones, in the data folder and in each copy's folder, and `copies::prune_backups` runs it.

- **Which stay:** two at most, by the time in the name. The first is the newest `v<N>`, which an older release can open. The second is the newest with another label or version, or else the next newest. One over 30 days old by both its name and its file's own time goes too, even if it's one of the two. Only the owner changes the 30 days, `backups::KEPT_DAYS` ([decision](../product-decisions.md#keep-two-local-backups-none-over-30-days-old)).
- **When:** once a day, after a write has committed and at the end of `sync now` and of the app's round, never right after making a backup: making one of the database in the data folder, before a migration or a renumbering, counts as that day's look. A machine's first look only marks the day, in the `sync_state` key `backups_looked_at`. A copy being applied or rebuilt waits for the next day.
- **What it never touches:** a file whose whole name isn't one Orc Notes gives, a link, a folder and what's in it, a file that isn't an SQLite database, and a `v<N>` file at another schema. A new label needs a place in `backups::LABELS`, or its backups stay for good.
- **An unfinished backup**, whose process ended partway, is never one of the two, and goes after 30 days with its journal.
- **Backups of a database that was replaced** stay until the person deletes them, and aren't among the two. A new database holds when it was made, in the `sync_state` key `database_made_at`, which `schema::migrate` writes. One an older release made has no such key, so `backups::database_made_at` takes the earliest time in its own rows: the first acknowledged skill, workspace, or session. With none of those, every whole backup in the data folder stays. A whole backup in the data folder from before that time is of an earlier database, which was deleted or moved aside, and may be all that's left of it. Copies' folders have no such rule, since a copy is made again from the service.
- **A damaged database** keeps its last backups: when all that's left is over 30 days old, they go only if the database passes `PRAGMA quick_check`.
- **Before you put a backup back,** move the other backups out of the data folder. The next looks take them for the restored database's own, and may delete a newer one with work the restored database lacks.
- **A backup that can't be deleted** fails no command. `--verbose` and the app's log say why, and the next day tries again.

A debug build deletes backups only in a temporary folder, so no test or development run can delete a person's.

## Go back to an older release

A database only migrates forward, and an older release refuses a newer one. To go back, the older release needs the backup the update made, `orcnotes.db.backup-v<N>-<time>`: 0.8.0 and 0.9.0 read `v15`. Everything written since that update is left behind, in the folder step 3 makes.

Look for that backup in the data folder first. Orc Notes may delete it once it's 30 days old ([above](#delete-old-backups)), and without it these steps can't work. The data folder is:

- macOS: `~/Library/Application Support/com.hexsis.orcnotes`
- Linux: `~/.local/share/com.hexsis.orcnotes`
- Windows: `%APPDATA%\com.hexsis.orcnotes`

1. Quit the app and stop every `orcnotes` command, agents' included.
2. Install the older release first. A newer one would migrate the backup again at its next command.
3. In the data folder, move the database and everything beside it aside, then copy the backup into its place:

   ```sh
   aside="before-going-back-$(date +%Y%m%d-%H%M%S)" &&
     mkdir "$aside" &&
     mv orcnotes.db* "$aside"/ &&
     cp "$aside"/orcnotes.db.backup-v<N>-<time> orcnotes.db
   ```

   On Windows, in PowerShell:

   ```powershell
   & {
     $ErrorActionPreference = "Stop"
     $aside = "before-going-back-$(Get-Date -Format yyyyMMdd-HHmmss)"
     New-Item -ItemType Directory $aside | Out-Null
     Move-Item orcnotes.db* $aside
     Copy-Item "$aside\orcnotes.db.backup-v<N>-<time>" orcnotes.db
   }
   ```

   Move all of `orcnotes.db*`: a write-ahead log left behind belongs to the other database. The folder's name holds the time, so going back again later replaces nothing in it, and a step that fails stops the rest. Orc Notes deletes nothing in that folder.

4. On a machine connected to a sync service, do step 3 in each folder in `sync/machines` too. These hold the other machines' work, each with its own backup, and the older release can't read them as they are. One with no such backup was made since the update, or its backup was deleted since: leave it, and that machine's work can't be read here until you update again.
5. Run `orcnotes session list`, which shows the sessions as they were before the update.
6. A connected machine that wrote since the update has to be added to its service again, as [When a machine's own database is restored](../operations/sync-service.md#when-a-machines-own-database-is-restored) says.

Tried on 2026-12-26 on macOS with the released 0.8.0 and made-up data, alone, twice in a row, and with a second machine on a service. On Windows only step 3's file commands were tried, on made-up files, not the whole way back.

## Settle stale sessions

`orcnotes-core`'s `staleness` module judges stale sessions, open and closed, and writes the `STALE_SESSIONS` refusal; `StalenessRule::DEFAULT_IDLE_AFTER` is the default, 14 days, which only the owner changes. `Context::keep_sessions` runs `session keep`, all the sessions named or none, `session::ensure_each_named_once` refuses one named twice, and `staleness::keep_stays_here` decides which keeps are recorded:

- **An open session in a workspace with an idle-after rule** is recorded as its own `session.keep`, with a `kept` event.
- **A closed session, or an open one in a workspace with no rule,** is kept only in this machine's `sync_state`, with no operation and no event, so a copy built from a snapshot and one built from operations hold the same. Releases up to 0.9.0 judge a keep again as they replay it, by rules that have no default and no stale closed sessions. They would find nothing to keep: 0.6.0 stops its copy there, and 0.7.0 to 0.9.0 drop the keep.

A keep of an open session that stayed here counts only until the workspace gets a rule. 0.6.0 also judges each start and resume again, by the rule, so one that relied on such a keep would stop its copy: the session is stale again until a keep is recorded. No other machine knows of the keeps that stay here, so `session list` marks none of the sessions they could cover as stale in another machine's copy.

`session delete` keeps the user's words in the event's reason (`session::deleted_reason`), so its operation has no new field.

## Delete a workspace

Only a person deletes a workspace ([decision](../product-decisions.md#let-only-a-person-delete-a-workspace), [ADR 0023](../adr/0023-let-only-a-person-delete-a-workspace.md)): with `orcnotes workspace delete <name>`, from any folder, or in the desktop app under Settings › Workspaces.

- **Who:** the command goes ahead only when its standard input and standard output are both terminals and `--json` isn't given. Otherwise it refuses with `HUMAN_ONLY`, telling an agent to ask the user, and changes no work; its one write is the refusal log's row, which names no session or workspace. It takes no `--session` and no `--reason`, and the skill gate doesn't hold it. A harness that gives its agent a pseudo-terminal could get past the check, so the skill also tells agents never to try.
- **The confirmation:** it shows the workspace's repository, its sessions (naming the open ones), its entries and how many are unfinished, its fog items, log lines, and workspace instructions, and, for a shared workspace, the sync service it is erased from. Then the person types the workspace's name. Anything else, or the end of input, refuses with `DELETE_NOT_CONFIRMED` and changes nothing.
- **What goes:** the workspace and every row it owns, in one transaction, its former names included, which are then free for another workspace, and the locations recorded for it. Global and harness instructions and global friction policies stay, without the deleted session they name. It can't be undone, and Orc Notes makes no backup of it first.
- **Afterwards:** a checkout of its repository, or `--workspace <name>`, is refused with `WORKSPACE_DELETED`, which tells an agent to ask the user before `orcnotes init` makes a new one. `orcnotes init` itself is unchanged.
- **Other machines:** deleting a shared workspace on the machine it belongs to erases it from the sync service and every other machine, once the delete reaches the service; a machine that is offline or paused sends it when it next reaches the service. Another machine's workspace is refused with `WORKSPACE_ON_OTHER_MACHINE`, which names the machine: delete it there. The refusal gives no command that deletes, for an agent that got past `HUMAN_ONLY` with a pseudo-terminal. A service this machine left, by switching to another service or with `--abandon-deletes`, keeps the workspace, and the other machines on it keep their copies, for good: nothing in Orc Notes can erase it there, and [issue #161](https://github.com/Hexsis-LLC/orc-notes/issues/161) asks for an admin erase in the service's web UI.

What can still hold a deleted workspace's data:

- the migration backups beside the database, `orcnotes.db.backup-v<N>-*`, and the connect backups, `orcnotes.db.backup-<label>-*`, which go by themselves after a while ([above](#delete-old-backups)) or by hand, and only by hand when they're of a database that was replaced;
- on a machine moved from before the rename to Orc Notes, the old data folder the move kept beside the data folder, `<old identifier>.backup-<stamp>` (`data_move::backup_path`, [ADR 0012](../adr/0012-rename-to-orc-notes.md)). Orc Notes never touches it, so text from before the rename stays there until the person deletes the folder;
- the record of deletions, `deleted-workspaces.json` in the data folder, which keeps each deleted workspace's name and repository path so a checkout can be told what happened;
- the sync service's nightly backups, which age out ([sync-service.md](../operations/sync-service.md)).

The desktop app's webview storage also keeps, by the workspace's name, the view it last opened in and each of its maps' pan and zoom, by entry ID and session name. The app clears them itself the next time it reads the workspace list or the workspace, so they last only while the app hasn't run since the delete. A workspace that takes the name since, made anew or renamed into it, has them cleared once, the first time the app lists it. Then only `orcnotes.forgot.<workspace>` stays, holding the delete's time so the new workspace keeps its own choices, and it goes when that workspace is deleted in turn ([desktop-app.md](../design/desktop-app.md#leaving-a-deleted-workspace)).

While another program, such as the app, is reading the database, the deleted data stays in the database's files until the next checkpoint; the command says so, and the next command that opens the database finishes it.

A record of deletions Orc Notes can't read stops no command: a checkout of a deleted workspace is then refused as `WORKSPACE_NOT_INITIALISED`, an owed checkpoint stays owed, and a delete leaves the record as it is and says so, naming the file's full path and that the deletions it holds are no longer reported either. When a checkpoint fails for a reason other than a reader, the delete names the error and says the deleted data stays in the database's files until a later checkpoint finishes. Changes to the record hold `deleted-workspaces.json.lock`, so two deletes at once keep both entries.

## Upgrade an existing install to schema version 7

0.4.0, a minor version because the change is breaking ([ADR 0004](../adr/0004-cli-output-contract.md)), migrates the database to schema version 7 ([ADR 0021](../adr/0021-schema-version-7-checklists-retros-and-refusal-log.md)) and adds checklists, `entry reopen`, revisit times, retros, the refusal log, the context check, and `orcnotes session check`. It refuses what 0.3.x let through:

- `--next-by human` outside a status that needs the human: `HUMAN_STEP_NEEDS_HUMAN_STATUS`. Move the entry to `needs-human` or `asked` with a human note, or give the step to `agent` or `subagent`. Since `agent-friction`, the `entry status` command the refusal gives quotes the step you gave. An entry already breaking the rule comes back at the next checkpoint as a `human_step_misplaced` item, settled the same way.
- Finishing an entry with an open checklist item: `CHECKLIST_OPEN`. Tick each item with `orcnotes entry checklist tick <entry> <n> --evidence <text> --session <name>`, or waive it with `orcnotes entry checklist waive <entry> <n>... --reason <text> --session <name>`.
- A link that closes a loop over "part of" and "blocked by" together, such as a child blocked by its own parent: `LINK_LOOP`, naming the chain. A loop already in the database is left as it is.
- A session write once the session has made 25 session writes or written for 60 minutes of active time since its latest start, resume, reopen, or context check: `CONTEXT_CHECK`. Since `agent-friction`, the refusal prints what `orcnotes session check --session <name>` prints, each standing instruction by its ID and first five words, and counts as that print; before it, the refusal was one line and you ran `session check` first. Answer with `--have-all`, `--missing <ids>` to print those in full, or `--reload` to print them all, and write again. Since `agent-paper-cuts`, `--have-all` needs the last five words of each instruction the list names to prove, up to two: `--last-words '<id>=<words>'`, in single quotes and without apostrophes. A wait of more than 5 minutes between two writes counts as 5 minutes of active time. Only the user's words change the defaults: `orcnotes workspace set --context-check-every <n> --context-check-after <duration> --user-said <words> --session <name>`.

Other changes an agent meets:

- `every:<N>` instructions count from their acknowledgement in the session, not the session's write count, so one acknowledged late no longer comes due again at once.
- A hold that refuses again in the same session prints one line, with `details.repeated: true` in JSON. Since `agent-paper-cuts`, the line starts with `REFUSED <CODE>: nothing was changed.`
- The migration adds the baseline's reopen transitions (`done` and `dropped` back to the first unfinished status) to each `work`, `question`, and `check` workflow that still matches the 0.3.x baseline, recording each as a workflow change; a workflow you changed is left alone, and `entry reopen` then says which transition to add.
- Answering `session check` counts as no write and makes no instruction pending; `session resume` still clears the check too. `--have-all` needs a print since your last write: the plain `session check`, or, since `agent-friction`, a `CONTEXT_CHECK` refusal.
- Every refusal leaves one row in the machine-local refusal log, which `orcnotes retro` reads; it never syncs.

After upgrading, resume each open session, reread the skill and run `orcnotes skills ack`, and settle the first checkpoint, which may raise `human_step_misplaced` items.

## Upgrade an existing install to 0.3.0

0.3.0 is the first Orc Notes; 0.2.x was OR Notes. 0.3.0 adds next steps, drift, follow-ups, checkpoints, and friction. It migrates the database to schema version 5 and refuses what 0.2.x let through: `entry add`, `fog promote`, and every move into an unfinished status need `--next-step` and `--next-by`, and checkpoints and friction keys hold a session's writes until they are settled. To move a machine from 0.2.x:

1. Move it from OR Notes as [operations/rename-from-or-notes.md](../operations/rename-from-or-notes.md) says. That installs `orcnotes`, moves the data folder into Orc Notes' folder once, keeping the old one, untouched, as a backup, migrates the database to version 5 (backing it up beside itself as `orcnotes.db.backup-v4-<time>` first), refreshes the skill, and removes what 0.2.x left on the machine. Reread the skill, then run `orcnotes skills ack`; until then every write is refused with `SKILL_ACK_REQUIRED`.
2. Resume each open session with `orcnotes session resume <name> --harness <harness>`, naming the harness you run in. Every pending start or write instruction holds the session's writes, not only the start instructions the resume makes pending: an `every:<N>` one left pending holds them too. In each open session where any is pending, do what it says, then acknowledge it with `orcnotes instructions ack <id>... --session <name>`, taking the IDs from `orcnotes instructions pending --session <name>`.
3. Settle the first checkpoint. The session's first write after the upgrade opens it, or open it at once with `orcnotes checkpoint run --session <name>`. It raises a `next_step_missing` item for each unfinished entry of the session with no next step, or an `overdue` item when that entry is also overdue: give each a next step with `orcnotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`, or finish it, then settle the rest of its items as the skill's [Checkpoints](../../skills/orcnotes/SKILL.md#checkpoints) describes. Until an entry has a next step, every write whose subject it is is refused with `NEXT_STEP_REQUIRED`.
4. In each workspace created before 0.3.0, remove the baseline's every-10 instruction ("List the unfinished entries and the open fog, and pick up anything that has slipped."), which the checkpoint replaces: find its ID with `orcnotes instructions list --layer workspace`, acknowledge it first if it is pending, then run `orcnotes instructions remove <id> --reason "Replaced by the checkpoint in 0.3.0" --session <name>`, as the skill's [Workspaces from before 0.3.0](../../skills/orcnotes/SKILL.md#workspaces-from-before-030) says. CLI updates never change an existing workspace's workflows or instructions, so nothing removes it for you.

From 0.1.x, one install migrates straight to version 5: follow the 0.2.0 steps below as well.

A 0.2.x CLI can't reach the moved database: the data folder's old path is a plain file, so it stops. To go back to 0.2.x, follow the runbook's [Go back](../operations/rename-from-or-notes.md#go-back).

## Run the 0.3.0 dogfood check

Track `tracking-health` ends with a manual check on the orchestrator's real database (its AC-050). The orchestrator runs it, not the agent that builds the track, and records each step in its session log with `orcnotes log add <text> --session <name>`.

1. Upgrade the machine as [Upgrade an existing install to 0.3.0](#upgrade-an-existing-install-to-030) says, so the installed 0.3.0 moves and migrates the real database, keeping its backups. Remove the every-10 instruction in each workspace from before 0.3.0, as its step 4 says.
2. Work one ordinary session until each of these has happened at least once, and log each as it happens:
   - **A drift refusal.** A write to an entry is refused with `ENTRY_DRIFTING` after the log named it as many times as the drift threshold (3 by default) since its next step last changed or was confirmed. Clear it with the advised `orcnotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`, or, since `agent-friction`, confirm a step that is still right with `orcnotes entry next <entry> --still-current --note <why> --session <name>`, then log the refusal and the fix, naming the entry with `--entry`. A refusal changes nothing, so this line and the next-step change in `orcnotes entry history <entry>` are its only record.
   - **A follow-up.** A line that defers or promises something creates its entry with `orcnotes log add <text> --follow-up <title> --follow-up-next <text> --follow-up-by <owner> --follow-up-workflow <workflow> --follow-up-status <status> --session <name>`.
   - **A fully settled checkpoint.** A checkpoint opens on the cadence or with `orcnotes checkpoint run --session <name>`, and every item is settled, by the write that resolves it or with `orcnotes checkpoint settle <item>... --outcome <outcome> --session <name>`.
   - **A friction settlement.** A key reaches its threshold through `orcnotes friction add <kind> --key <key> --session <name>`, and is settled with the outcome its policy allows: `orcnotes friction settle <key> --outcome <outcome> --session <name>`.
3. Show from the database that each happened, and log what you found:

   | Mechanism           | Read                                                                                                                                                        |
   | ------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
   | Drift refusal       | `orcnotes log --session <name>` for the logged refusal, and `orcnotes entry history <entry>` for the next-step change after it                              |
   | Follow-up           | `orcnotes log --session <name>`, where the line shows `→ follow-ups: <entries>`                                                                             |
   | Settled checkpoint  | `orcnotes checkpoint list --session <name>`, where it shows `settled`, and `orcnotes checkpoint show <checkpoint> --session <name>` for each item's outcome |
   | Friction settlement | `orcnotes friction list` for the key's last outcome, and `orcnotes friction show <key>` for the settlement                                                  |

   `orcnotes changes --since <point>` lists checkpoint openings, settled items, and friction occurrences and settlements for the whole session in one place.

4. Retire the interim instructions (the D6 decision, FR-047 of the track's spec). The orchestrator holds four that stand in for this track: global i12, i13, and i15, and workspace i16. Read each with `orcnotes instructions list --layer global` and `orcnotes instructions list --layer workspace`, then for each:
   1. Name the mechanism of 0.3.0 that replaces it: next steps and drift for keeping entries current, follow-ups for promises left in the log, the checkpoint for checking that nothing slipped, or friction for repeated errors and workarounds.
   2. Point to that mechanism's evidence from step 3. A mechanism that hasn't fired yet doesn't replace anything yet.
   3. Show the user the instruction, the mechanism, and the evidence, and ask whether to remove it. Remove it only when the user agrees.
   4. If it is pending in an open session, acknowledge it there first with `orcnotes instructions ack <id> --session <name>`. Then run `orcnotes instructions remove <id> --reason "Replaced by <mechanism> in Orc Notes 0.3.0" --session <name>`.
   5. Log the outcome. An instruction with no replacing mechanism, or one the user wants to keep, stays, and the line says why.
5. Log the result of the whole check: which of the four instructions were removed and which stayed, with the reason for each.

## Upgrade an existing install to 0.2.0

0.2.0 is the strict CLI. It migrated the database to schema version 4 and refuses what 0.1.x let through. A machine still on 0.1.x moves straight to Orc Notes 0.3.0, which migrates the database to version 5 in one install:

1. Move it as [Upgrade an existing install to 0.3.0](#upgrade-an-existing-install-to-030) says, then come back here.
2. Resume each open session with `orcnotes session resume <name> --harness <harness>`, naming the harness you run in, then acknowledge each start instruction it lists with `orcnotes instructions ack <id> --session <name>`. A harness that isn't built in must be registered first with `orcnotes harness add <id> --name <display name>`.
3. Pass `--session <name>` on every write. 0.2.0 removed `ORNOTES_SESSION`; since the rename, Orc Notes refuses every command while it is set (`ENV_VAR_RENAMED`), so take it out of shell profiles and harness settings.
4. Optionally, add the baseline's reason marks and your staleness rules to each workspace created before 0.2.0, as the skill's [Workspaces from before 0.2.0](../../skills/orcnotes/SKILL.md#workspaces-from-before-020) describes.

0.1.x let a new session take a deleted session's name, so a migrated database can hold several deleted sessions of one name, and a live session can hold a deleted one's name. `orcnotes session restore <name> --reason <text>` refuses the first case with `INVALID_INPUT`, listing each deletion time in `details.deleted`; pick one with `--deleted-at <time>`. `orcnotes session start <name>` under that name, matching ignoring case, lists each deleted session with its stored spelling and quotes one `session restore <stored name> --deleted-at <time>` per session that time picks out; sessions of one spelling deleted at the same time get a sentence saying they need the user instead. A `--deleted-at` that matches several deleted sessions of the name, deleted in the same millisecond, is refused with `INVALID_INPUT` listing them in `details.tied_sessions`, and needs the user. In the second case it says to close and delete the live session, then restore with `--deleted-at`.

A database that an earlier build of 0.2.0 already moved to version 3 migrates to version 4 the same way on the first command, with an `orcnotes.db.backup-v3-<time>` file beside it; each entry's staleness clock starts from when it last changed. That earlier build then refuses the database with `DATABASE_TOO_NEW`, so replace it too.

## Updates

The CLI makes no update request of its own. `orcnotes update` reads what the app's last update check wrote to `settings.json` in the data folder and, when the CLI is inside `Orc Notes.app`, or on Windows beside the installed app, opens `orcnotes://app/update` with that app, which looks for the newest release and installs it; while a check that found nothing newer is less than five minutes old (`updates::RECENT_CHECK`), it refuses with `NO_CHANGE` instead. A build from a checkout refuses with `NOT_BUNDLED_CLI` and updates with `git pull` and `task install`. `orcnotes update checks on|off` sets the switch the app's Settings shares. Its tests (`crates/orcnotes/tests/update.rs`) copy the built CLI into a temporary `Orc Notes.app` and put a stand-in `open` first on `PATH`, so no app launches. On Windows, `tests/update_windows.rs` puts a stand-in app beside a copy of the CLI and checks that the command returns, with its output captured, while that app still runs.

## Sync

`orcnotes sync connect`, `sync status`, `sync disconnect`, and `sync now` reach the connected sync service through `crates/orcnotes-sync-client`, the client the app shares, and from phase 3 every write on a connected machine sends what's queued after it commits, within the command's one network budget of 1.5 seconds (`orcnotes_sync_client::Budget`, `orcnotes_sync_client::send`; `tests/budget.rs` in the client pins it against a listener that never answers); until a machine connects there's no address, so nothing reaches the network. A connection lives in the data folder: `sync.json` and the machine token in `sync-token`, readable only by its user. The tests (`crates/orcnotes/tests/sync_connect.rs`, `sync_send.rs`, `sync_now.rs`, `sync_limits.rs`, `sync_local.rs`, and `copies.rs`) start the sync service in process on a random loopback port with a temporary data folder (`tests/support/sync_service.rs`), never a real deployment; plain `http://` is accepted only on loopback.

A `workspace.delete` still unsent is lost by a step that leaves the service it waits for, since the step drops what's unsent: connecting to another service, connecting again as a machine the service removed, which it takes as a new machine, and disconnecting a removed connection, which leaves sync ([workspace-delete](../../.cadre/archive/workspace-delete/spec.md) FR-014, FR-015). `crates/orcnotes-sync-client`'s `connection::connect` and `connection::disconnect` refuse each with `SYNC_DELETE_UNSENT`, naming the workspaces and the service, unless they're given `UnsentDeletes::Abandon` with each waiting workspace's global ID; a delete recorded after the person confirmed is still refused. A removed connection's connect is refused before it takes the connect token: to its own service's address as connecting again as a new machine, to another address as a switch. A paused connection's is judged after, by the service's ID, so the same service at another address goes ahead and sends the deletes, while another service, or one that takes this machine back as a new one, is refused and the token is used up. `--abandon-deletes`, on `sync connect` and `sync disconnect`, passes `Abandon` with the workspaces confirmed, only for a person: off a terminal or with `--json` it refuses with `HUMAN_ONLY`, naming them in `details.workspaces`, and at a terminal it names each workspace that stays on the service and asks for each one's name, refusing a wrong one with `DELETE_NOT_CONFIRMED`. Settings › Sync offers the same choice, in the app's own words built from the refusal's details, and passes `Abandon` with the names the person typed; when the refused connect used up its connect token (`details.token_used`), it asks for a new one. The service the machine leaves then keeps each workspace, and its other machines their copies, for good; nothing in Orc Notes can erase them there ([issue #161](https://github.com/Hexsis-LLC/orc-notes/issues/161)). `tests/workspace_delete_round_trip.rs` covers this, and the whole delete across two machines and the service in process.

### Linked workspaces

`orcnotes workspace link` and `workspace unlink` join the workspaces that several machines have for one repository into a **Group**, whose **Parts** every machine reads as one list and only their own machines write ([ADR 0031](../adr/0031-shared-workspaces-from-parts.md)). The code:

- `orcnotes_core::sync::group` holds a part's membership, a value in `sync_state`, and works out who is linked. `record_unsent` records a `workspace.group` operation whenever the membership or the workspace's Git remote differs from what was last recorded, in every write's transaction, in the snapshot of a fresh connect, and in `sync now`, so a link made while offline or disconnected goes out later.
- `src/group.rs` reads the groups this machine holds parts of; the app uses it too. `src/linking.rs` is the two commands. `src/joined.rs` runs a list's read in every part (`Context::each_part`), points a read of one entry or session at the part that has it (`redirect`), and turns the refusal of a write to another machine's into `ENTRY_ON_OTHER_MACHINE` or `SESSION_ON_OTHER_MACHINE` (`elsewhere`).
- `src/consolidate.rs` is `entry merge`, `entry unmerge`, and `entry adopt`, and the notice a machine gets once for its own entry that another machine merged. `src/merged.rs` works out from every part's marks which entries are merged into others (`Group::merges`); the app uses it too. A list that shows entries leaves out each one `Joined::merged_away` names.
- Only `entry list`, `session list`, `log`, `changes`, and `waiting` join the parts. A new list that should join them calls `each_part` and marks its items with `joined::marked`.
- The `machine`, `read_only`, and `reference` of an item, and `data.linked`, are there only when the workspace is linked, so nothing changes for one that isn't.

`crates/orcnotes/tests/linking.rs`, `joined.rs`, and `consolidate.rs` cover them with several machines and a service in process (`tests/support/linked.rs`).

### Operations

On a connected machine, every write records its typed operation in the database's outbox (`sync_outbox`), in the write's own transaction, through `Context::store_write`, which every write wrapper uses ([ADR 0015](../adr/0015-sync-operations-and-ids.md), [ADR 0019](../adr/0019-typed-sync-operations.md)). The operation types live in the core, `orcnotes_core::sync::operation`: an `Envelope` and an `Operation` enum with one variant per write kind, naming every row by global ID. The CLI's `src/operations/map.rs` turns a parsed command into its operation (`operation_of`) and back (`command_of`), so replay runs the same command code without the parser; `src/expect.rs` reads what a write expects. A new write command needs a variant in `Operation`, an arm in each of `operation_of` and `command_of`, and nothing more, unless it writes through `ctx.store()?.write` directly, which records nothing: use `ctx.store_write`. A write that only changes this machine, such as `workspace link`, is left out in `map::records`; one that acts outside any workspace, such as `machine add`, in `map::in_workspace`. `operations::prepare` reads every file or standard-input argument once, before the write, so the operation carries the text inline. A field that adds to a kind bumps its body version in `Operation::body_version`, with the readers of earlier versions kept; when a write may leave the field out, `Operation::set_body_version` writes the new version only when it's given, so machines on an older release go on replaying the rest, as for `checkpoint.settle` with friction, `log.add` with a next step or `no_promise`, `entry.next` with `still_current`, and `entry.edit` with `human_note_unchanged` ([ADR 0019](../adr/0019-typed-sync-operations.md)). `tests/copies_replay.rs` replays each of the last three into a second machine's read-only copy through the in-process sync service, and the bodies written without them too. The CLI is also a library (`src/lib.rs`), so `tests/replay.rs` replays a recorded stream into an empty database in process and compares every table; add a new write to its scenario, and a `records!` line to `tests/operations.rs`.

## Rename a workspace

`orcnotes workspace rename <new-name> --reason <text> --session <name>` renames the workspace the command runs in, a session write ([decision](../product-decisions.md#let-agents-rename-a-workspace), [ADR 0024](../adr/0024-rename-a-workspace-with-former-names.md)). The core's `workspace::rename` checks the name on every path, replay's included: `INVALID_NAME`, `NO_CHANGE`, `WORKSPACE_NAME_TAKEN` for another workspace's name or **former name** (ignoring case), and a reason of at most 2,000 characters (`INVALID_INPUT`). Before it, the command's handler calls `workspace::check_rename_owner`, unless its `Context` is replaying: another machine's workspace, and one this machine first shared under an earlier identity on the current service, are refused with `WORKSPACE_ON_OTHER_MACHINE`. Replay never makes that check, because it marks every workspace it applies as received.

Each rename is a row of schema 8's `workspace_renames`, and its `from_name`s are the workspace's former names. Every lookup by name (`workspace::find_by_name`, `workspace::find`) refuses a former name with `WORKSPACE_RENAMED`, naming the current name in `details.now`; `src/main.rs` replaces the core's advice with the exact command for the input that named it (`--workspace`, `--from`, `workspace link`'s name, or a reference's host), or, inside the repository, the command without `--workspace`, and records the refusal against the renamed workspace. When the workspace is another machine's, a reference in that command names the machine, since this machine's own workspace may have the new name. `init` keeps a former name reserved for its workspace with `WORKSPACE_NAME_TAKEN`.

On a connected machine, the rename records `workspace.rename`, and other machines' copies take the new name when it replays. A rename leaves as they were the text that names the workspace, such as entry bodies, log lines, and instructions, and the `was` names in recorded operations, which are for people to read: replay finds every workspace by global ID. `tests/workspace_rename.rs` and `tests/rename_operation.rs` cover the command and its operation.

## Change the contract

The commands, flags, JSON fields, and error codes are pinned by `crates/orcnotes/src/contract.rs` and `crates/orcnotes/tests/contract.rs`. A failing contract test means the change alters what agents depend on: update the pinned list only when that's intended, update the skill, and get the owner's approval for a breaking change. `crates/orcnotes/tests/skill_text.rs` checks that the skill names every top-level command, the subcommands 0.3.0 added, no fixed instruction ID, every error code from `NOT_INSTALLED_CLI` to `STALE_SESSIONS` in `ErrorCode::ALL` (the strict CLI's and 0.3.0's), `orcnotes checkpoint run` for checking that nothing slipped, and the command that removes the every-10 instruction.

## Advise a command

A refusal that repeats the command the agent ran, with a change such as a workspace's new name, prints it through `src/advice.rs`. It gives each word through the core's `renamed::shell_word`, so a shell reads each word back as it was. The quoting is for a POSIX shell, such as zsh, bash, or Git Bash, which reads any name back whole; a `'` in it is written as `'\''`. PowerShell reads text in single quotes as it is too, unless the name holds a `'` or a smart one (`‘`, `’`, `‚`, or `‛`). Each of those ends the text there, so the command breaks and PowerShell can run the rest of the name as code. Don't paste a command with such a name into PowerShell. `cmd.exe` keeps single quotes as part of the word, so `shell_word` leaves a word of letters and digits of any script and `._/-:=@` bare, unless it starts with `=` or `@`, and such a command runs there too. A flag it adds goes before the first `--`.

Build every other command, in a refusal, a notice, a checkpoint item, or JSON, from a template with the core's `renamed::advised`, or `renamed::advised_span` for one in backticks:

```rust
advised_span("orcnotes session close {} --session {}", &[&name, &acting])
```

- **`{}`** is a name or another value, given as one shell word, with any text around it (`{}:{}`). A flag's value that starts with `-` becomes `--flag=<value>`, and when another value starts with `-`, the flags come first and the rest after `--`. A value that needs none of that prints bare.
- **`{+}`** is text given as it is: a placeholder such as `<entry>`, which `{}` would quote, or flags already built with `renamed::flag`. Leave the space before it in the template; an empty one leaves none.
- Give `{}` the name itself. One already through `shell_word` is quoted twice.
- A line that names only a flag, such as `Pass --session demo on every write.`, gets the flag and its value from `renamed::flag`.
- A JSON field that is a command holds it without backticks. Give `renamed::code_span` only the copy that goes in a message.
- Where a placeholder stands for names the same message lists, as `<name>` does in `STALE_SESSIONS`, use `renamed::advised_for_listed`. When any of them starts with `-`, it puts the placeholder where that name would go: after `--`, or as `--flag=<placeholder>`. `renamed::flag_for_listed` does the same for a flag alone.

The builder also adds the `--workspace` and `--machine` the running command was given, before the first `--`, to every command that takes them, so what is printed outside a repository, or about another machine's copy, runs where it was printed. A template never needs them:

- `src/place.rs` sets the place once, in `main`, and its `takes` says which commands take which flag. A command you add belongs in it: `tests/advice_place.rs` checks it against the parser, and against what each command does outside a repository.
- A template that has `--workspace`, `--machine`, or `--all-machines` already keeps its own.
- Build a command for another machine, or about this one whatever the running command reads, inside `place::elsewhere`, which adds nothing.
- A refusal of the place itself, such as `WORKSPACE_NOT_FOUND`, must not give back the flag it refused: name the right one in the template, or build it inside `place::elsewhere`.
- Another machine's copy is read-only, so the commands that write take no `--machine`: where a read of a copy would advise a write, give a read or nothing.
- The place is printed, never kept: what the database or an operation holds is built without it, and so is everything in a replay.
- A command written out with no `advised` around it has no place. `advice_is_built` fails on one that takes a workspace, unless `NO_PLACE_IN` names it and says why.

Two tests keep it so. `tests/advice_is_built.rs` reads the source of the core, the CLI, the sync client, and the desktop app, and fails on a command, a flag's value, or a code span with a bare gap in it, then fills every template with names a shell would misread and parses the result with the CLI's own definition. Its lists name the few gaps no name can reach, by path and the text around each: add to one only for such a gap, and say why. It leaves out the sync server and the release tools. It reads one string at a time, so it can't see a command without backticks in the middle of a sentence, one whose own name is a gap other than `{CLI}`, one joined from several strings, or a flag that was left out. `tests/advised_commands.rs` meets the refusals, notices, and reads in a session named `-Release 0.9`, runs what each one advises through `sh`, and fails on a JSON field that wraps a command in backticks.

A flag given to a command that doesn't take it gets no command to run: `src/misplaced.rs` names the commands of the closest group that take the flag, and gives each one's shape, such as `orcnotes entry edit <ENTRY> --human-note-file <PATH>`. The flag doesn't say which command was meant, and agents follow advice literally, so a finished command could delete or change what the agent only meant to read. The shapes hold no value from the refused command line, and above six commands it gives only their names. A shape with no placeholder would be a finished command, such as `orcnotes session check --have-all`, so it gives that command's name instead. It reads the commands from clap's definition, so a new command or flag needs no change there. A flag that only another group takes keeps clap's message without the tip to pass it after `--`, and an unknown flag keeps clap's message whole. A refusal says that the flag goes after the command's name only when the flag came before it; for a flag the command takes, given after `--`, clap's message stays.

## References

`orcnotes link` builds `orcnotes://` references and `orcnotes show` opens them, both through `orcnotes-core`'s `reference` module, which every adapter shares ([ADR 0003](../adr/0003-references-and-ids.md)). An instruction's reference takes the form of its layer ([ADR 0009](../adr/0009-desktop-app-deep-links-and-routes.md)): a workspace instruction names its workspace, `orcnotes://<workspace>/instruction/i6`, and a global or harness instruction has an empty host, `orcnotes:///instruction/i3`. So `orcnotes link instruction <instruction>` and `orcnotes show` of an instruction reference don't need a current workspace, and `show` refuses a reference whose form doesn't match the instruction's layer with `INSTRUCTION_NOT_FOUND`.

## The skill

The skill's rules live in `orcnotes-core`'s `skill` module, which the CLI and the desktop app share: the embedded `skills/orcnotes/SKILL.md`, the folders each harness reads (`skill/folders.rs`, [ADR 0033](../adr/0033-skill-folders-per-managed-harness.md)), the marker with the version and content hash, the status of a copy, and installing, refreshing, and removing it. Install refuses to downgrade a newer copy, and install and remove refuse when the `skills` folder, the skill's folder, or the file is a symbolic link, the same way in both adapters. The CLI keeps its own write gate (`skills ack`, the copies in folders Orc Notes only reads, the session's harness, and the installed-CLI check). `orcnotes skills remove --all` deletes both copies and refuses with `NO_CHANGE` when there's none; after it, writes are refused until the skill is installed again.
