---
status: accepted
---

# Enforce the desktop app's read-only boundary in three layers

> Amended on 2026-11-30: the owner decided that their machines may sync through a service they host, opt-in ([decision](../product-decisions.md#sync-only-between-the-owners-own-machines-opt-in), [decision](../product-decisions.md#sync-from-the-app-and-the-cli)). From phase 2 of the `sync-service` track, a connected app holds a live connection to that service and applies other machines' operations through a sync worker with its own read-write connection, used for nothing else; the webview gains only `sync_status`, `sync_connect`, and `sync_disconnect`, added to the pinned lists; the views keep their read-only connection; and the content security policy and the front end's ban on network APIs stay, because every request is made in Rust ([ADR 0016](0016-sync-transport.md)). Until then, nothing here changes.

> Amended on 2026-12-01: at schema 6 the app reads a schema 6 database directly and schemas 3 to 5 through the copy migrated in memory, whose connection registers the functions schema 6's triggers call; the readable range is pinned at 3 to 6.

> Amended on 2026-12-01: phase 2 of the `sync-service` track built the note above. The app registers 34 commands: `sync_status`, which reads the connection's files and the sync worker's state and makes no request; `sync_connect`, which connects through `orcnotes-sync-client`, the same code as `orcnotes sync connect`, on a blocking thread; and `sync_disconnect`. They write only `sync.json` and `sync-token` in the data folder, Orc Notes' own management like the skill copy. The sync worker (`src-tauri/src/sync.rs`) holds the live stream on a thread of its own and emits `sync-changed`; in phase 2 it applies nothing, so the views still read only. The capability and command tests pin the three with the rest, and the content security policy and the front end's ban on network APIs are unchanged ([ADR 0016](0016-sync-transport.md)).

> Amended on 2026-11-29: at schema 4 the app also reads a schema 3 database, one version behind, as ready, still read-only and never migrated or backed up: schema 4 only adds `entries.checked_at`, which no app read uses. A database older than that is still reported older, asking the person to run the CLI. `ornotes_core::read_only::OLDEST_READABLE` names the oldest schema read, a test runs every read command against a schema 3 database, and another pins the two versions so a later schema revisits them.

> Amended on 2026-11-29: at schema 5, which adds next steps, checkpoints, and friction ([ADR 0010](0010-tracking-health-schema-version-5.md)), the core's reads use schema 5's columns, so the app reads a schema 3 or 4 database through a copy in memory: SQLite's backup API reads the file into memory, the core's migrations bring the copy to schema 5, and reads run on the copy, copied again whenever another connection commits. The file is still opened read-only and never migrated, and nothing is written to it. A schema 5 database is read directly. Tests run every read command against databases at schemas 3, 4, and 5, check that the file's bytes are unchanged and that its folder holds only the database and SQLite's `-wal` and `-shm` index files, and pin the readable range at 3 to 5.

> Amended on 2026-11-29: the main window also gets `core:window:allow-start-dragging` and `core:window:allow-internal-toggle-maximize`, so that once the window has no title bar its toolbar and the sidebar's top band drag it and a double click zooms it, as a Mac title bar does. Both move or zoom the window and nothing else: no network, no data access, and no write. The capability test pins them with the rest ([decision](../product-decisions.md#hide-the-desktop-apps-title-bar-and-put-the-traffic-lights-in-the-app)).

> Amended on 2026-11-29: the app gains four commands for Settings: `update_status` reads the update settings; `set_update_check` writes the update-check switch the CLI shares, in the data folder's `settings.json`, which is OR Notes' own management like the skill copy; `check_for_updates`; and `reveal_data_folder`, which shows the data folder in Finder. Updates are the only path to the network OR Notes has, and they're switched off (`ornotes_core::updates::ENABLED` is false) until the release track turns them on ([ADR 0011](0011-desktop-app-updater.md)): while off, no check asks for a release, the updater plugin isn't registered, and the webview has no updater permission. The capability and command tests pin the four with the rest ([decision](../product-decisions.md#show-every-update-setting-built-and-switched-off)).

> Amended on 2026-11-30: updates are switched on ([ADR 0011](0011-desktop-app-updater.md)). The updater plugin is registered, and its requests run in Rust; the webview still has no updater permission and no remote origin. Two commands join the four: `install_update`, which downloads, verifies, and installs the newest release while update checks are on, and `restart_app`, which restarts the app when the person asks after an install. Both manage Orc Notes itself and touch no session or entry; `check_for_updates` and the automatic check write only `settings.json` ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

> Amended on 2026-11-29: the app gains a 26th command, `setup_prompt`, for the Add a project page ([decision](../product-decisions.md#add-a-project-by-copying-a-setup-prompt-to-an-agent)). It returns the core's setup prompt for the options it's given and touches nothing: no database read, no file, no process. Copying the prompt is the page's one action besides choosing its options; the agent, not the app, sets the project up. The pinned command lists and the capability test include it.

> Amended on 2026-11-29: the read-only open doesn't leave the database's folder untouched. SQLite creates its WAL index files, `ornotes.db-shm` and `ornotes.db-wal`, when they're missing, as after the CLI exits, even on a read-only connection; they're SQLite's shared state for every connection, not data the app writes. The app's log and the shared `settings.json` sit in the same folder. The boundary test lists exactly what the reads may leave there, the database and its two index files, rather than ignoring files by name.

> Amended on 2026-11-29: a navigation guard keeps the webview on the app's own pages, since the CSP doesn't restrict top-level navigation and WebKit's context menu on a link ("Open Link", "Download Linked File") would load a remote page in place. `src-tauri/src/navigation.rs` registers an `on_navigation` plugin that loads only the app's own origin on this platform, matched exactly with no other port (`tauri://localhost` on macOS, `http://tauri.localhost` on Windows), plus the dev server's origin in a debug build; it hands any other http, https, or mailto address to the opener, as the app's own link handler does, and refuses everything else. The front end also turns off the context menu on links (`src/lib/nav/links.ts`). `tests/navigation.rs` pins the rule.

> Amended on 2026-11-29: to show the CLI's version, Settings (`app_versions`) starts two processes. First the login shell, `$SHELL -l -c "command -v ornotes"` (`/bin/zsh` when `SHELL` is unset), because an app opened from the Finder doesn't inherit the shell's `PATH`; then the absolute path it prints, with `--version`. Each gets no input, its errors are discarded, and it's stopped after 3 seconds. `--version` returns before the CLI's installed-CLI check and skill gate (`crates/ornotes/src/main.rs`), so it opens no database and writes nothing. Tests give the app's state a fixed host instead, so no test starts either process (`tests/isolation.rs`).

> Amended on 2026-11-30: the app is Orc Notes, `com.hexsis.orcnotes`, and its core crate `orcnotes_core`. A 27th command, `data_move_record`, reads the record the move from OR Notes left in the data folder, and only reads. Resolving the data folder at start may run that one-time move, which is Orc Notes managing its own folder, not a change to work, but only in an installed release build marked by `scripts/release/build-macos.sh`, running from an app bundle; a debug or development build, or a bundle from a plain `tauri build`, never moves it and shows a `blocked` database state, `DATA_NOT_MOVED`, asking the person to run any `orcnotes` command. A refusal while resolving the folder (`ENV_VAR_RENAMED`, `DATA_MOVE_FAILED`, `DATA_FOLDERS_CONFLICT`) is the same `blocked` state, with the CLI's exact advice, and the app resolves again each time its status is read ([decision](../product-decisions.md#rename-or-notes-to-orc-notes), [ADR 0012](0012-rename-to-orc-notes.md)).

> Amended on 2026-11-30: the Linux release adds two commands, 31 in all. `platform` reads which platform the app runs on, and `quit_app` quits the app for Ctrl+Q where there's no app menu. Neither reads or changes work. On Linux the app has no updater plugin, and `check_for_updates` and `install_update` refuse with `UPDATES_FROM_PACKAGE_MANAGER` ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur), [ADR 0014](0014-linux-release.md)).

> Amended on 2026-11-30: the main window may also close itself (`core:window:allow-close`), for Ctrl+W on Linux, which has no app menu. Closing goes through the same close handler as the window's own close button: it hides the window to the tray, or quits the app ([ADR 0014](0014-linux-release.md)).

The desktop app is a read-only view for people: it changes no workspace, session, entry, fog item, workflow, or instruction ([decision](../product-decisions.md#keep-the-desktop-app-read-only-for-work)), and it makes no network connection ([decision](../product-decisions.md#keep-or-notes-offline-only-and-open-source)). A rule that only the views keep would break the first time a view gains a careless control, so the app enforces it in three layers, each of which holds on its own.

## The connection

The app opens the database through `ornotes-core` with `SQLITE_OPEN_READ_ONLY` and sets `PRAGMA query_only = ON`, so SQLite itself refuses any write, whatever command issues it.

- The app never creates, migrates, or backs up the database. A missing database is reported as missing; an older schema asks the person to run any `ornotes` command, which upgrades it; a newer schema asks the person to update the app.
- The read-only open lives in the core, beside the CLI's read-write open, so the rule holds below every command rather than in the app's command list alone.

## The commands and capabilities

- `tauri_build`'s app manifest (`AppManifest::commands` in `build.rs`) lists every command the app registers, and `capabilities/default.json` grants exactly those commands to the main window.
- The only plugin permissions are event listening, the deep-link plugin's `get-current`, the clipboard plugin's `write-text`, and the opener plugin's URL opening for `http`, `https`, and `mailto` links.
- Tests pin both lists exactly. An addition fails them, so a person reviews it against this ADR before it lands.

## The content security policy

`tauri.conf.json`'s CSP allows only the app's own assets and Tauri's IPC: `default-src 'self'`, scripts and fonts from `'self'`, images from `'self'` and `data:`, and `connect-src` limited to `ipc:` and `http://ipc.localhost`. Fonts are bundled with the app, so nothing loads from a font service. A test fails on any remote origin. ESLint bans `fetch`, `XMLHttpRequest`, `WebSocket`, and `EventSource` in the front end, and `{@html}` in every component.

## The writes the app does make

The app writes four things only: the skill copy, when the person installs, updates, or removes it from Settings; the update-check switch in the data folder's `settings.json`, which the CLI shares; its log file in the app-data folder; and its own view preferences in the webview's storage. The skill commands and `set_update_check` are the only commands that write, because managing OR Notes itself is part of the read-only decision; the skill commands call the same `ornotes_core::skill` rules as the CLI, which refuse to write through a symbolic link, inside a repository, or anywhere except by an install. Instructions stay read-only like all other work: a person asks an agent to change one.

## Considered Options

- **A read-write connection with only reads issued.** Rejected: one stray `UPDATE` in a command would change real data, and nothing would refuse it.
- **Only the capability allow-list.** Rejected: it stops the front end calling an unknown command, but not a registered command that writes.
- **No pinned lists.** Rejected: an added command or permission would land without anyone checking it against the read-only and offline decisions.

Accepted on 2026-11-29 ([decision](../product-decisions.md#keep-the-desktop-app-read-only-for-work), [track](https://github.com/exaby73/or-notes/issues/17)).
