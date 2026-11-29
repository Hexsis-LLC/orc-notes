# Work on the CLI

How to build, check, and try the `ornotes` CLI and its skill. Read this before you change `crates/` or `skills/ornotes/`. To get the tools that build it, follow [setup.md](setup.md).

## Layout

- `crates/ornotes-core`: the domain and storage. Every rule lives here, so the CLI and the future desktop app share it.
- `crates/ornotes`: the `ornotes` binary, a thin adapter that parses commands, runs each one in one database transaction, and prints text or JSON ([ADR 0004](../adr/0004-cli-output-contract.md)).
- `skills/ornotes/SKILL.md`: the skill, embedded in the binary. When the CLI changes, change the skill in the same change.

## Check your work

- `task check` checks and builds the desktop app's front end first, which needs pnpm, as [desktop-app.md](desktop-app.md#check-and-format) says; then it runs `cargo fmt --check`, clippy with warnings denied, and every test. Run it before you push.
- `task bench` builds a release binary and times reads and writes against a workspace of 1,000 entries and 5,000 log lines: `entry list` and `entry show`, `entry add` and `entry status`, a `log add` with two follow-ups, and a `log add` that opens a checkpoint. It seeds about 100,000 settled checkpoint items first, so a write's cost with a long checkpoint history shows. It fails when any read averages 50 ms or more, any write 100 ms or more, or a timed write didn't take effect. At 0.3.0, on an Apple silicon Mac, reads averaged about 9 ms and writes about 13 ms; the slowest, the write that opens a checkpoint, averaged about 22 ms. It then benchmarks the desktop app's read commands, as [desktop-app.md](desktop-app.md#measure-performance) says.

## Try it without touching real data

A build that isn't the installed CLI, the first `ornotes` on PATH, refuses every command with `NOT_INSTALLED_CLI` unless both `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` are set and non-empty. Point both at temporary folders, then install and acknowledge that build's skill there before its first write:

```sh
export ORNOTES_DATA_DIR="$(mktemp -d)"   # the database
export CLAUDE_CONFIG_DIR="$(mktemp -d)"  # where the skill copy lives
cargo run -p ornotes -- skills install
cargo run -p ornotes -- skills ack
cargo run -p ornotes -- init
```

With both set, the build acts like the installed CLI against those folders: it refreshes the skill copy in `CLAUDE_CONFIG_DIR` when its version or skill text differs from the copy's marker. The skill gate refuses every write while the copy isn't in order (`SKILL_MISSING`, `SKILL_REFRESH_FAILED`, `SKILL_NEWER_THAN_CLI`, `SKILL_PROJECT_COPY_OUTDATED`), and after each install or refresh until `skills ack` runs (`SKILL_ACK_REQUIRED`); reads, `skills install`, and `skills status` always pass the skill gate, and `skills ack` needs a current copy. So after you change `skills/ornotes/SKILL.md` and rebuild, run `skills ack` again. A per-project copy at `<repository>/.claude/skills/ornotes/SKILL.md` must also be current, or writes in that repository are refused. The CLI's integration tests set both folders through `crates/ornotes/tests/support/mod.rs`, and their `Env::new` installs and acknowledges the skill.

A notice, such as the one after a refresh, prints on standard output as a `notice: <text>` line before the command's output, never on standard error, and in the JSON `notices` array.

Without `ORNOTES_DATA_DIR`, the database lives in the app-data folder ([ADR 0002](../adr/0002-storage-location-and-schema-shape.md)). `task install` installs the binary for real use into `~/.local/bin`, which must come before any other `ornotes` on your PATH ([setup.md](setup.md#install-the-cli)), so it is the installed CLI whether you run it as `ornotes` or by that path.

## Upgrade an existing install to 0.3.0

0.3.0 adds next steps, drift, follow-ups, checkpoints, and friction. It migrates the database to schema version 5 and refuses what 0.2.x let through: `entry add`, `fog promote`, and every move into an unfinished status need `--next-step` and `--next-by`, and checkpoints and friction keys hold a session's writes until they are settled. To move a machine from 0.2.x:

1. Quit the desktop app and stop every `ornotes` command, so nothing holds the database open. Then back it up with SQLite's `.backup` command, which copies the changes still in the write-ahead log (`ornotes.db-wal`) too; a plain `cp` of `ornotes.db` can miss them. On macOS:

   ```sh
   sqlite3 "$HOME/Library/Application Support/com.exaby73.ornotes/ornotes.db" ".backup '$HOME/ornotes.db.before-0.3.0'"
   ```

2. From this checkout, run `task install`.
3. Run any command, such as `ornotes session list`. It backs the database up beside itself as `ornotes.db.backup-v4-<time>`, migrates it to version 5 (`sqlite3 <that folder>/ornotes.db 'PRAGMA user_version;'` prints `5`), and refreshes the skill. The migration keeps every row and invents nothing: no next step, checkpoint, or friction.
4. Reread the skill, then run `ornotes skills ack`. Until then every write is refused with `SKILL_ACK_REQUIRED`. Replace or remove any per-project copy in a repository's `.claude/skills/ornotes/`.
5. Resume each open session with `ornotes session resume <name>`. Every pending start or write instruction holds the session's writes, not only the start instructions the resume makes pending: an `every:<N>` one left pending holds them too. In each open session where any is pending, do what it says, then acknowledge it with `ornotes instructions ack <id>... --session <name>`, taking the IDs from `ornotes instructions pending --session <name>`.
6. Settle the first checkpoint. The session's first write after the upgrade opens it, or open it at once with `ornotes checkpoint run --session <name>`. It raises a `next_step_missing` item for each unfinished entry of the session with no next step, or an `overdue` item when that entry is also overdue: give each a next step with `ornotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`, or finish it, then settle the rest of its items as the skill's [Checkpoints](../../skills/ornotes/SKILL.md#checkpoints) describes. Until an entry has a next step, every write whose subject it is is refused with `NEXT_STEP_REQUIRED`.
7. In each workspace created before 0.3.0, remove the baseline's every-10 instruction ("List the unfinished entries and the open fog, and pick up anything that has slipped."), which the checkpoint replaces: find its ID with `ornotes instructions list --layer workspace`, acknowledge it first if it is pending, then run `ornotes instructions remove <id> --reason "Replaced by the checkpoint in 0.3.0" --session <name>`, as the skill's [Workspaces from before 0.3.0](../../skills/ornotes/SKILL.md#workspaces-from-before-030) says. CLI updates never change an existing workspace's workflows or instructions, so nothing removes it for you.

From 0.1.x, one install migrates straight to version 5: follow the 0.2.0 steps below as well.

A 0.2.x CLI refuses the migrated database with `DATABASE_TOO_NEW`, and so does a desktop app that doesn't yet accept schema version 5.

To go back:

1. Quit the desktop app and stop every `ornotes` command.
2. Reinstall 0.2.x.
3. Delete `ornotes.db-wal` and `ornotes.db-shm` beside the database, then copy the backup over `ornotes.db`. The write-ahead log can hold changes made after the upgrade, and SQLite would replay them onto the restored file at its next open, mixing the two. On macOS:

   ```sh
   cd "$HOME/Library/Application Support/com.exaby73.ornotes"
   rm -f ornotes.db-wal ornotes.db-shm
   cp "$HOME/ornotes.db.before-0.3.0" ornotes.db
   ```

   The backup the migration made beside the database, `ornotes.db.backup-v4-<time>`, restores the same way.

## Run the 0.3.0 dogfood check

Track `tracking-health` ends with a manual check on the orchestrator's real database (its AC-050). The orchestrator runs it, not the agent that builds the track, and records each step in its session log with `ornotes log add <text> --session <name>`.

1. Upgrade the machine as [Upgrade an existing install to 0.3.0](#upgrade-an-existing-install-to-030) says, backing up `ornotes.db` with its step 1 before `task install`, so the installed 0.3.0 migrates the real database. Remove the every-10 instruction in each workspace from before 0.3.0, as its step 7 says.
2. Work one ordinary session until each of these has happened at least once, and log each as it happens:
   - **A drift refusal.** A write to an entry is refused with `ENTRY_DRIFTING` after the log named it as many times as the drift threshold (3 by default) since its next step changed. Clear it with the advised `ornotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`, then log the refusal and the fix, naming the entry with `--entry`. A refusal changes nothing, so this line and the next-step change in `ornotes entry history <entry>` are its only record.
   - **A follow-up.** A line that defers or promises something creates its entry with `ornotes log add <text> --follow-up <title> --follow-up-next <text> --follow-up-by <owner> --follow-up-workflow <workflow> --follow-up-status <status> --session <name>`.
   - **A fully settled checkpoint.** A checkpoint opens on the cadence or with `ornotes checkpoint run --session <name>`, and every item is settled, by the write that resolves it or with `ornotes checkpoint settle <item>... --outcome <outcome> --session <name>`.
   - **A friction settlement.** A key reaches its threshold through `ornotes friction add <kind> --key <key> --session <name>`, and is settled with the outcome its policy allows: `ornotes friction settle <key> --outcome <outcome> --session <name>`.
3. Show from the database that each happened, and log what you found:

   | Mechanism | Read |
   | --- | --- |
   | Drift refusal | `ornotes log --session <name>` for the logged refusal, and `ornotes entry history <entry>` for the next-step change after it |
   | Follow-up | `ornotes log --session <name>`, where the line shows `→ follow-ups: <entries>` |
   | Settled checkpoint | `ornotes checkpoint list --session <name>`, where it shows `settled`, and `ornotes checkpoint show <checkpoint> --session <name>` for each item's outcome |
   | Friction settlement | `ornotes friction list` for the key's last outcome, and `ornotes friction show <key>` for the settlement |

   `ornotes changes --since <point>` lists checkpoint openings, settled items, and friction occurrences and settlements for the whole session in one place.
4. Retire the interim instructions (the D6 decision, FR-047 of the track's spec). The orchestrator holds four that stand in for this track: global i12, i13, and i15, and workspace i16. Read each with `ornotes instructions list --layer global` and `ornotes instructions list --layer workspace`, then for each:
   1. Name the mechanism of 0.3.0 that replaces it: next steps and drift for keeping entries current, follow-ups for promises left in the log, the checkpoint for checking that nothing slipped, or friction for repeated errors and workarounds.
   2. Point to that mechanism's evidence from step 3. A mechanism that hasn't fired yet doesn't replace anything yet.
   3. Show the user the instruction, the mechanism, and the evidence, and ask whether to remove it. Remove it only when the user agrees.
   4. If it is pending in an open session, acknowledge it there first with `ornotes instructions ack <id> --session <name>`. Then run `ornotes instructions remove <id> --reason "Replaced by <mechanism> in OR Notes 0.3.0" --session <name>`.
   5. Log the outcome. An instruction with no replacing mechanism, or one the user wants to keep, stays, and the line says why.
5. Log the result of the whole check: which of the four instructions were removed and which stayed, with the reason for each.

## Upgrade an existing install to 0.2.0

0.2.0 is the strict CLI. It migrates the database to schema version 4 and refuses what 0.1.x let through. To move a machine from 0.1.x:

1. Quit the desktop app and stop every `ornotes` command, so nothing holds the database open. Then back it up with SQLite's `.backup` command, which copies the changes still in the write-ahead log (`ornotes.db-wal`) too; a plain `cp` of `ornotes.db` can miss them. On macOS:

   ```sh
   sqlite3 "$HOME/Library/Application Support/com.exaby73.ornotes/ornotes.db" ".backup '$HOME/ornotes.db.before-0.2.0'"
   ```

2. From this checkout, run `task install`.
3. Run any command, such as `ornotes session list`. It backs the database up beside itself as `ornotes.db.backup-v2-<time>`, migrates it to version 4 (`sqlite3 <that folder>/ornotes.db 'PRAGMA user_version;'` prints `4`), and refreshes the skill.
4. Reread the skill, then run `ornotes skills ack`. Until then every write is refused with `SKILL_ACK_REQUIRED`. Replace or remove any per-project copy in a repository's `.claude/skills/ornotes/`, or writes there are refused with `SKILL_PROJECT_COPY_OUTDATED`.
5. Resume each open session with `ornotes session resume <name>`, then acknowledge each start instruction it lists with `ornotes instructions ack <id> --session <name>`. A session whose harness isn't `claude-code`, `codex`, or `t3-code` resumes only with `--harness` naming one of them.
6. Pass `--session <name>` on every write. `ORNOTES_SESSION` is removed and never read, so take it out of shell profiles and harness settings.
7. Optionally, add the baseline's reason marks and your staleness rules to each workspace created before 0.2.0, as the skill's [Workspaces from before 0.2.0](../../skills/ornotes/SKILL.md#workspaces-from-before-020) describes.

0.1.x let a new session take a deleted session's name, so a migrated database can hold several deleted sessions of one name, and a live session can hold a deleted one's name. `ornotes session restore <name> --reason <text>` refuses the first case with `INVALID_INPUT`, listing each deletion time in `details.deleted`; pick one with `--deleted-at <time>`. `ornotes session start <name>` under that name, matching ignoring case, lists each deleted session with its stored spelling and quotes one `session restore <stored name> --deleted-at <time>` per session that time picks out; sessions of one spelling deleted at the same time get a sentence saying they need the user instead. A `--deleted-at` that matches several deleted sessions of the name, deleted in the same millisecond, is refused with `INVALID_INPUT` listing them in `details.tied_sessions`, and needs the user. In the second case it says to close and delete the live session, then restore with `--deleted-at`.

A 0.1.x CLI refuses the migrated database.

To go back:

1. Quit the desktop app and stop every `ornotes` command.
2. Reinstall 0.1.x.
3. Delete `ornotes.db-wal` and `ornotes.db-shm` beside the database, then copy the backup over `ornotes.db`. The write-ahead log can hold changes made after the upgrade, and SQLite would replay them onto the restored file at its next open, mixing the two. On macOS:

   ```sh
   cd "$HOME/Library/Application Support/com.exaby73.ornotes"
   rm -f ornotes.db-wal ornotes.db-shm
   cp "$HOME/ornotes.db.before-0.2.0" ornotes.db
   ```

   The backup the migration made beside the database, `ornotes.db.backup-v2-<time>`, restores the same way.

A database that an earlier build of 0.2.0 already moved to version 3 migrates to version 4 the same way on the first command, with an `ornotes.db.backup-v3-<time>` file beside it; each entry's staleness clock starts from when it last changed. That earlier build then refuses the database with `DATABASE_TOO_NEW`, so replace it too.

## Change the contract

The commands, flags, JSON fields, and error codes are pinned by `crates/ornotes/src/contract.rs` and `crates/ornotes/tests/contract.rs`. A failing contract test means the change alters what agents depend on: update the pinned list only when that's intended, update the skill, and get the owner's approval for a breaking change. `crates/ornotes/tests/skill_text.rs` checks that the skill names every top-level command, the subcommands 0.3.0 added, no fixed instruction ID, every error code from `NOT_INSTALLED_CLI` to `STALE_SESSIONS` in `ErrorCode::ALL` (the strict CLI's and 0.3.0's), `ornotes checkpoint run` for checking that nothing slipped, and the command that removes the every-10 instruction.

## References

`ornotes link` builds `ornotes://` references and `ornotes show` opens them, both through `ornotes-core`'s `reference` module, which every adapter shares ([ADR 0003](../adr/0003-references-and-ids.md)). An instruction's reference takes the form of its layer ([ADR 0009](../adr/0009-desktop-app-deep-links-and-routes.md)): a workspace instruction names its workspace, `ornotes://<workspace>/instruction/i6`, and a global or harness instruction has an empty host, `ornotes:///instruction/i3`. So `ornotes link instruction <instruction>` and `ornotes show` of an instruction reference don't need a current workspace, and `show` refuses a reference whose form doesn't match the instruction's layer with `INSTRUCTION_NOT_FOUND`.

## The skill

The skill's rules live in `ornotes-core`'s `skill` module, which the CLI and the desktop app share: the embedded `skills/ornotes/SKILL.md`, its path, the marker with the version and content hash, the status of a copy, and installing, refreshing, and removing it. Install refuses to downgrade a newer copy, and install and remove refuse when the `skills` folder, the skill's folder, or the file is a symbolic link, the same way in both adapters. The CLI keeps its own write gate (`skills ack`, per-project copies, and the installed-CLI check). `ornotes skills remove` deletes the global copy and refuses with `NO_CHANGE` when there's none; after it, writes are refused until the skill is installed again.
