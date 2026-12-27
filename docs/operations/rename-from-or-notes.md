# Move a machine from OR Notes to Orc Notes

Orc Notes was called OR Notes until 0.3.0: its CLI was `ornotes`, its references started `ornotes://`, and it kept its data in `~/Library/Application Support/com.exaby73.ornotes/ornotes.db` ([decision](../product-decisions.md#rename-or-notes-to-orc-notes), [ADR 0012](../adr/0012-rename-to-orc-notes.md)). This runbook moves a machine that ran OR Notes onto Orc Notes, and back if it must. Read it before you upgrade such a machine. An agent follows it on the owner's machine only when the owner asks.

Most of it happens by itself: the first `orcnotes` command, or the first start of the Orc Notes app, moves the data folder and keeps the old one as a backup, and the CLI then refuses, with the exact commands, anything old it finds. These steps say what to expect and what's left to you.

## Move

1. **Stop and remove OR Notes.** Quit any OR Notes app window, then delete `OR Notes.app` wherever it is installed, such as `/Applications`: it registers `ornotes://` too, so while it's there macOS may open an old link in it, and it can't read the moved data. Make sure no `ornotes` command is running, so nothing writes to the old database while it moves.
2. **Install Orc Notes.** Normally `brew install --cask hexsis-llc/tap/orc-notes` ([install.md](install.md)). From a checkout, `task install` installs `orcnotes` into `~/.local/bin`; it refuses while the old `~/.local/bin/ornotes` is there and gives the command that removes it, `cargo uninstall --root ~/.local ornotes`.
3. **Let it move the data.** Run any command, such as `orcnotes session list`, or open the app. Orc Notes:
   - copies the database, with every change still in its write-ahead log, into `~/Library/Application Support/com.hexsis.orcnotes/orcnotes.db`, and copies the settings file and the older migration backups beside it;
   - renames the old folder, untouched, to `com.exaby73.ornotes.backup-<time>`: that is your backup. Orc Notes never changes or deletes it, so everything you wrote before the move, work you delete later included, stays there until you delete the folder. The migration backups it copied go by themselves in time ([cli.md](../development/cli.md#delete-old-backups));
   - leaves a plain file named `com.exaby73.ornotes` where the folder was, saying where the data went, so the old `ornotes` stops instead of starting a new, empty database.

   The command prints one `notice:` line naming the new folder and the backup; the app says the same on the workspace list once, and in Settings, About, for good. It then migrates the database to the current schema, backing it up beside itself first, as every upgrade does. To check that old links now open in Orc Notes, run `open "ornotes://<workspace>"` with one of your workspaces.

   If it is refused:
   - `DATA_MOVE_FAILED`: nothing was lost; the message says whether anything changed. Before the database is copied into place, nothing has; after, the data is in the new folder and the next command finishes the move. Fix what the message names (usually free space, an `ornotes` command or OR Notes app still using the old database, or another Orc Notes process holding the move), then run the command again.
   - `DATA_FOLDERS_CONFLICT`: both folders hold a database, for example because an old `ornotes` ran after an earlier move. Nothing is merged. Decide which to keep, then run the command the message gives for it, and run the command again.

4. **Remove what OR Notes left.** While an `ornotes` binary is on your `PATH`, or an `ornotes` skill copy that OR Notes wrote is in `~/.claude/skills/` or a repository, every write is refused with `LEGACY_INSTALL_FOUND`, which names the command that removes each. Typically:
   - `cargo uninstall --root ~/.local ornotes`, for the CLI `task install` put there;
   - `asdf exec cargo uninstall --root <asdf Rust folder> ornotes`, then `asdf reshim rust`, for one installed under asdf's Rust before `task install` existed;
   - `rm -r ~/.claude/skills/ornotes`, for the old global skill;
   - `rm -r <repository>/.claude/skills/ornotes` for a repository's own copy, then commit the removal there.

   Reads and the `skills` commands keep working meanwhile.

5. **Install and acknowledge the skill.** If the skill isn't installed yet, writes are refused with `SKILL_MISSING`: run the install command the refusal gives, such as `orcnotes skills install --harness claude-code`, read the file it names, then run `orcnotes skills ack`.
6. **Rename your environment variables.** Orc Notes refuses every command while a variable starting `ORNOTES_` is set (`ENV_VAR_RENAMED`), giving the `export` and `unset` lines. Change them in shell profiles and harness settings too: `ORNOTES_DATA_DIR` is now `ORCNOTES_DATA_DIR`, and `ORNOTES_SESSION` has had no meaning since 0.2.0.
7. **Update the orchestrator's instructions.** What agents stored (entry bodies, log lines, reasons, and instructions) keeps the names it was written with; nothing rewrites it. Instructions are read and followed at every start, so update each that names an `ornotes` command or an `ornotes://` reference. List them with `orcnotes instructions list --layer global`, `--layer harness --harness <harness>`, and `--layer workspace`, then change each with `orcnotes instructions edit <id> --text <new text> --session <name>`. An `ornotes://` link pasted into `orcnotes show` is refused with the rewritten command; the app opens old links as they are.
8. **Update skills kept elsewhere.** Skills outside this repository that call `ornotes`, such as the owner's own orchestrator skills, need the same rename in their own repositories.
9. **Update Git remotes.** The repository is now `Hexsis-LLC/orc-notes`. GitHub redirects the old address, but point each checkout at the new one: `git remote set-url origin git@github.com:Hexsis-LLC/orc-notes.git`.

The desktop app's own preferences (the view each workspace opens in, each map's position, and the dismissed-fog and map-key toggles) live in its webview storage, which is named after the bundle identifier, so they start from their defaults once.

## Go back

To return a machine to OR Notes 0.2.x:

1. Quit the Orc Notes app and stop every `orcnotes` command.
2. In `~/Library/Application Support/`, remove the plain file `com.exaby73.ornotes`, then rename the backup folder back:

   ```sh
   cd "$HOME/Library/Application Support"
   rm com.exaby73.ornotes
   mv com.exaby73.ornotes.backup-<time> com.exaby73.ornotes
   ```

   The backup holds the database exactly as OR Notes left it; nothing written with Orc Notes since is in it.

3. Reinstall OR Notes 0.2.x from a checkout of that version with `task install`.
4. Keep or delete `com.hexsis.orcnotes`. If you move to Orc Notes again later while it still holds a database, the move is refused with `DATA_FOLDERS_CONFLICT` until you choose one.
