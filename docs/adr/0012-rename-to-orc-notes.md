---
status: accepted
---

# Rename to Orc Notes: one source for names, the data-folder move, and old installs

On 2026-11-29 the owner renamed OR Notes to Orc Notes: the CLI `orcnotes`, references `orcnotes://`, the bundle identifier `com.hexsis.orcnotes`, and with it the data folder `com.hexsis.orcnotes/orcnotes.db`, the variable `ORCNOTES_DATA_DIR`, and the skill `orcnotes` ([decision](../product-decisions.md#rename-or-notes-to-orc-notes)). The owner also asked that the existing data folder move once, automatically, with a backup and a clear notice, and that old links, binaries, and skills be handled in strict style. Nothing had been released, so the rename ships in 0.3.0, the first release. These are the engineering choices that are hard to reverse.

## One source for names

`orcnotes_core::names` holds every name: the product, the CLI, the scheme, the identifier, the database file, the data-folder variable, the skill, and the repository. `names::legacy` holds the names from before the rename, which the code still recognises. Code states a name through these constants. The places that can't read them (the app's `tauri.conf.json`, the skill's frontmatter, the CLI's binary name in its manifest) are checked against them by tests (`crates/orcnotes-core/tests/names.rs` and a unit test in the CLI). Advice and help text keeps the CLI's name as literal text rather than formatting a constant into hundreds of strings; `scripts/check-names.sh` in `task check` fails on any old name outside an explained allowlist instead.

## The data-folder move

`orcnotes_core::data_move::resolve(base)` runs whenever the data folder is resolved without `ORCNOTES_DATA_DIR`, in the CLI and in the app. When `<base>/com.exaby73.ornotes` is a folder holding `ornotes.db` and the new folder holds no database, it:

1. takes an exclusive `File::try_lock` lock on a file inside the new folder, which the OS releases when the process ends, so a crash leaves no stale lock;
2. copies `ornotes.db` and its WAL as files into a scratch folder in the new folder, and runs `VACUUM INTO orcnotes.db` there, then sets WAL mode and checks the copy with `PRAGMA integrity_check`. The old database is never opened: SQLite writes read marks into a WAL database's `-shm` file even for a read-only connection, and the old folder must stay byte for byte as it was;
3. copies every other file, keeping any the new folder already holds;
4. writes `moved-from-ornotes.json`, which the app reads to say what moved;
5. renames the old folder to `com.exaby73.ornotes.backup-<stamp>`, untouched: that is the backup;
6. writes a plain file at the old path saying where the data went, so an old `ornotes` binary's `create_dir_all` fails and it stops, instead of starting a second, empty database there.

A failure at any step undoes what the move did; tests inject one after each step and check the old folder is byte-identical. When both folders hold a database, nothing moves and the CLI refuses with `DATA_FOLDERS_CONFLICT`, giving the command that keeps either one. Once the old path is a plain file or absent, resolving costs one `stat`.

The CLI resolves the move only after `NOT_INSTALLED_CLI`, so a branch build never moves the real folder; the track's spec had placed it before, which would have let any build do it. For the same reason the app moves it only from an installed release build (`state::may_move_data`: a release build running from an app bundle). A debug or development build, such as `task app:dev`, never moves it: while the old folder holds a database, the app shows a `blocked` state, `DATA_NOT_MOVED`, asking the person to run any `orcnotes` command. A refusal while the app resolves the folder is shown the same way, worded for people with the CLI's exact advice as its detail, and the app resolves again each time its status is read, so it recovers once the CLI has moved the data or the conflict is settled. The command that moved it prints one `notice:` line, and every JSON envelope carries `data_moved`, `null` unless that command moved it.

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
