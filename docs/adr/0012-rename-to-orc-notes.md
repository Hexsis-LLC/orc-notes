---
status: accepted
---

# Rename to Orc Notes: one source for names, the data-folder move, and old installs

> Amended on 2026-11-30: on Linux the app moves the data folder only from a build `scripts/release/build-linux.sh` marked, not a debug build, running as `/usr/bin/orc-notes`, in place of macOS's `.app/Contents/MacOS/`; the data folder is `$XDG_DATA_HOME/com.hexsis.orcnotes`, by default `~/.local/share/com.hexsis.orcnotes`, which is Tauri's `app_data_dir()` there ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur), [ADR 0014](0014-linux-release.md)).

On 2026-11-29 the owner renamed OR Notes to Orc Notes: the CLI `orcnotes`, references `orcnotes://`, the bundle identifier `com.hexsis.orcnotes`, and with it the data folder `com.hexsis.orcnotes/orcnotes.db`, the variable `ORCNOTES_DATA_DIR`, and the skill `orcnotes` ([decision](../product-decisions.md#rename-or-notes-to-orc-notes)). The owner also asked that the existing data folder move once, automatically, with a backup and a clear notice, and that old links, binaries, and skills be handled in strict style. Nothing had been released, so the rename ships in 0.3.0, the first release. These are the engineering choices that are hard to reverse.

## One source for names

`orcnotes_core::names` holds every name: the product, the CLI, the scheme, the identifier, the database file, the data-folder variable, the skill, and the repository. `names::legacy` holds the names from before the rename, which the code still recognises. Code states a name through these constants. The places that can't read them (the app's `tauri.conf.json`, the skill's frontmatter, the CLI's binary name in its manifest) are checked against them by tests (`crates/orcnotes-core/tests/names.rs` and a unit test in the CLI). Advice and help text keeps the CLI's name as literal text rather than formatting a constant into hundreds of strings; `scripts/check-names.sh` in `task check` fails on any old name outside an explained allowlist instead.

## The data-folder move

`orcnotes_core::data_move::resolve(base)` runs whenever the data folder is resolved without `ORCNOTES_DATA_DIR`, in the CLI and in the app. It is a state machine: a run killed at any point leaves a state the next run reads from the file system alone, from what is at the old path, whether the new folder holds the journal `.move-from-ornotes.in-progress`, and whether it holds `orcnotes.db`. It has one commit point. Before it, the move writes only temporary names, which a failed or interrupted run's successor deletes. After it, the new database is the data: nothing is deleted, every step is safe to repeat, and the only outcomes are finishing or `DATA_FOLDERS_CONFLICT`. When `<base>/com.exaby73.ornotes` is a folder holding `ornotes.db`, or a journal says a move is unfinished, it:

1. takes an exclusive `File::try_lock` lock on `.com.hexsis.orcnotes.move.lock` in `<base>`, beside both data folders, waiting up to 10 s for another run's move, and decides what to do only under the lock. The OS releases the lock when the process ends, so a crash leaves no stale lock; the file is never deleted, so every run locks the same file. A run that gives up waiting has made nothing;
2. claims the new folder with `create_dir`; a run removes it again only if it made it and it's empty. A database already there with no journal is `DATA_FOLDERS_CONFLICT`;
3. refuses with `DATA_MOVE_FAILED` while any process holds SQLite's locks on the old database or its WAL index, found with `fcntl(F_GETLK)` on SQLite's lock bytes without opening it. It then writes the journal whole (a temporary file renamed in): the backup's name, and the size and modification time of the old database and its WAL;
4. copies `ornotes.db` and its WAL as files into a scratch folder in the new folder, runs `VACUUM INTO` a temporary name, `.move-from-ornotes.copy.db`, sets WAL mode, checks the copy with `PRAGMA integrity_check`, fsyncs it, and removes the scratch folder. The old database is never opened: SQLite writes read marks into a WAL database's `-shm` file even for a read-only connection, and the old folder must stay byte for byte as it was;
5. checks the old database's size and modification time against the journal;
6. **commits**: renames the copy to `orcnotes.db`, and fsyncs the folder;
7. copies every other file to a temporary name beside its target, fsyncs it, and renames it in, recursing into folders whether they exist yet or not, and keeping any file already at its name: the new folder's own, or one an earlier run renamed in whole;
8. writes `moved-from-ornotes.json` whole, which the app reads to say what moved;
9. checks the old database against the journal again, renames the old folder to the journal's backup name, untouched, and checks the backup once more;
10. writes a plain file at the old path whole, saying where the data went, so an old `ornotes` binary's `create_dir_all` fails and it stops, instead of starting a second, empty database there;
11. removes the journal.

Whichever run completes the move reports it: the `notice:` line and `data_moved`, from the journal. A run killed at each point leaves this, and the next run does this:

| Killed after         | The file system shows                                                               | The next run                                                                              |
| -------------------- | ----------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| 2, the claim         | the old folder; the new folder, perhaps empty; no journal                           | moves from the start                                                                      |
| 3, the journal       | the journal; no `orcnotes.db`                                                       | deletes the temporary names, then moves from the start                                    |
| part of 4            | the journal, the scratch folder or a partial copy; no `orcnotes.db`                 | the same                                                                                  |
| 5, before the commit | the journal and a whole copy under its temporary name; no `orcnotes.db`             | the same                                                                                  |
| 6, the commit        | the journal and `orcnotes.db`; the old folder unchanged                             | finishes from step 7                                                                      |
| part of 7            | as above, some files at their names, perhaps one cut short under its temporary name | finishes: copies the rest, overwriting the temporary name and filling part-copied folders |
| 7                    | as above, every file                                                                | finishes from step 8                                                                      |
| 8                    | as above, the record                                                                | finishes from step 9                                                                      |
| 9, the rename        | no old folder; the backup, the journal, `orcnotes.db`, the record                   | copies from the backup any file not yet in place, writes the marker, removes the journal  |
| 10, the marker       | the marker and the journal                                                          | removes the journal                                                                       |
| 11                   | the marker; no journal                                                              | nothing: the move is done                                                                 |

Between runs, an old binary or process can change things. If the old database changed after the commit, or the old path holds a database again while a journal or the backup exists, the move refuses with `DATA_FOLDERS_CONFLICT`. Keeping the new database moves the old folder to the journal's backup name when that's free, so the next run finishes there, copying from the backup the other files an interrupted run hadn't copied. If the backup changed in the moment between step 9's check and its rename, the move puts it back at the old path and refuses with the conflict. If that rename back fails, it says where each folder is and how to set the stranger aside, never that nothing changed. A failure before the commit is refused as `DATA_MOVE_FAILED` saying nothing changed. A failure after it, such as a full disk, is refused as `DATA_MOVE_FAILED` saying the data is in place and nothing was lost, and the next command finishes the move. `crates/orcnotes-core/tests/data_move.rs` kills a move at each point and runs it again, and injects each of these failures and changes.

An old folder that is a symbolic link to a folder holding the database is refused with `DATA_MOVE_FAILED` and the commands that put the folder in the link's place; skipping it would leave the old CLI using the data through the link while Orc Notes started empty. When both folders hold a database and no journal says ours committed, nothing moves and the CLI refuses with `DATA_FOLDERS_CONFLICT`, giving the command that keeps either one. Once the old path is a plain file or absent, resolving costs two `stat` calls: the old path, then the journal.

The CLI resolves the move only after `NOT_INSTALLED_CLI`, so a branch build never moves the real folder; the track's spec had placed it before, which would have let any build do it. For the same reason the app moves it only from an installed release build marked by `scripts/release/build-macos.sh` (`state::may_move_data`): the script sets `ORCNOTES_RELEASE_BUILD=1` at build time, wherever it runs, and the build must run from an app bundle. The mark comes from the script alone, never from a CI variable. A debug or development build, such as `task app:dev`, or a bundle from a plain `tauri build` copied into `/Applications` to test deep links, never moves it: while the old folder holds a database, the app shows a `blocked` state, `DATA_NOT_MOVED`, asking the person to run any `orcnotes` command. A refusal while the app resolves the folder is shown the same way, worded for people with the CLI's exact advice as its detail, and the app resolves again each time its status is read, so it recovers once the CLI has moved the data or the conflict is settled. The command that moved it prints one `notice:` line, and every JSON envelope carries `data_moved`, `null` unless that command moved it.

## Old inputs and old installs

The CLI is for agents and refuses; the app is for people and is gentle ([decision](../product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)):

- **`ENV_VAR_RENAMED`:** any `ORNOTES_*` variable refuses every command, before any folder is read, in the CLI and in `store::data_dir`, with `export ORCNOTES_…='<value>'` and `unset ORNOTES_…` advice. A variable meant to isolate a run can't fall through to the real data folder.
- **`REFERENCE_SCHEME_RENAMED`:** the core's reference parser refuses `ornotes://`; the CLI rebuilds the agent's own command with the reference rewritten as the advice. The app instead opens an old link at the same place, through the one router every reference takes, and shows a toast with Copy new link. The app registers both schemes.
- **`LEGACY_INSTALL_FOUND`:** a write is refused while an `ornotes` that OR Notes built is on `PATH` (it embeds the old skill's marker, so someone else's program of that name is left alone), or an `ornotes` skill copy carrying that marker is in Claude Code's skill folder or the repository. Each is named with the command that removes it: `cargo uninstall --root ~/.local ornotes` only when cargo's records list it, `asdf exec cargo uninstall` and `asdf reshim rust` for one behind an asdf shim, `rm` for any other file or a symbolic link, `sudo rm` where the folder isn't the user's to change, and `rm -r` for a skill copy. Reads and the `skills` commands are exempt.

The refusal order is: `ENV_VAR_RENAMED`, `NOT_INSTALLED_CLI`, the data folder (`DATA_MOVE_FAILED`, `DATA_FOLDERS_CONFLICT`), then for writes `LEGACY_INSTALL_FOUND` and the skill gate, then the session holds ([ADR 0006](0006-acknowledgement-model.md)). Each refusal's advice is proved by a test that runs it.

## Considered Options

- **Keep the old identifier and data folder.** Rejected: the owner decided the identifier, and the folder is named after it, as Tauri's app-data folder is.
- **Copy the data and keep both folders.** Rejected: one database is the product's rule ([ADR 0001](0001-sqlite-for-workspace-data-and-history.md)), and two copies would drift.
- **Move the folder with a plain rename.** Rejected: it leaves no backup, and fails across volumes; a copy then a rename of the old folder keeps an untouched backup.
- **Open the old database read-only to copy it.** Rejected: SQLite still writes the WAL's shared-memory file, so the backup wouldn't be byte-identical.
- **Leave the old folder empty, or remove it.** Rejected: an old `ornotes` binary would start a fresh, empty database there and the orchestrator's work would split.
- **Accept old references and variables silently in the CLI.** Rejected: the CLI is strict, and an agent that keeps using old names would keep writing them into what it stores and passes on.
- **Remove old skill copies automatically.** Rejected: the owner asked for refusals with advice; the CLI removes nothing it wasn't asked to.

Accepted on 2026-11-30 ([decision](../product-decisions.md#rename-or-notes-to-orc-notes)).
