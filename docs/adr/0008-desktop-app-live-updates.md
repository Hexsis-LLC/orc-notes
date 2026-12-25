---
status: accepted
---

# Detect changes by polling `PRAGMA data_version`, with a manual refresh as a fallback

> Amended on 2026-12-25: while the app catches up it applies the other machines' operations a page at a time, so it emits `sync-changed` once a page ([ADR 0016](0016-sync-transport.md)).

> Amended on 2026-12-04: the watcher also polls every other machine's read-only copy in `sync/machines/` the same way, one read-only connection per copy, and emits the same change when one commits, so a view of another machine's work follows as the sync worker applies its operations (`sync-service` FR-030).

> Amended on 2026-11-30: the app is now Orc Notes; nothing here changed but the names ([decision](../product-decisions.md#rename-or-notes-to-orc-notes), [ADR 0012](0012-rename-to-orc-notes.md)).

> Amended on 2026-12-01: the same poller also reads the sync settings, `sync.json` and `sync-token`, on each tick, and tells the sync worker when what they hold changed, so a connect or a disconnect made with the CLI opens or drops the app's live stream too. They're a few hundred bytes, read whole, so a change can't hide behind an unchanged size or time (sync-service FR-013, [ADR 0016](0016-sync-transport.md)).

> Amended on 2026-12-03: other machines' work doesn't come through this poller. Phase 3 of the `sync-service` track applies it into read-only copies in `sync/machines/` in the data folder, which the main database's `data_version` doesn't see, so the sync worker emits `sync-changed` after it applies any, and the Other machines page reloads on that event. A day of another machine's work, over 40 kinds of write, catches up into its copy in seconds (`orcnotes::copies::catch_up`, tested in `crates/orcnotes/tests/replay.rs`), and nothing machine-local reaches an operation (`crates/orcnotes/tests/sync_local.rs`).

The desktop app shows every new entry and every change within a second, without the person refreshing ([decision](../product-decisions.md#keep-the-desktop-app-live-with-a-manual-refresh)). The CLI writes from other processes and keeps no state between calls, so the app has to notice another process's commits on its own.

## Decision

- A background thread holds a dedicated read-only connection and reads `PRAGMA data_version` every 250 ms. SQLite changes that value whenever another connection commits to the database, and reading it costs no table access.
- When the value changes, the app emits one `data-changed` event. The view on screen fetches its data again through the same commands it already uses, keeping its filters, scroll position, and focus.
- While the database doesn't exist, the thread checks for the file on the same schedule. When it appears, or its schema changes, the app reopens its read-only store and emits `data-changed`.
- A **manual refresh** backs this up: the toolbar's refresh button, and `Cmd+R` through the app menu, emit a `refresh` event that makes the view fetch everything again, with a brief, quiet confirmation. It never stops, restarts, or replaces the watcher. `Cmd+R` never reloads the webview.

At most one cheap query every 250 ms meets the 1-second target with room to spare, and the event carries no data, so a burst of commits costs one re-fetch per view per tick.

## Considered Options

- **Watching the database files with FSEvents.** Rejected: WAL writes, checkpoints, and backups touch the files in ways that don't map to commits, events can arrive coalesced or late, and it would add a native watcher dependency for no gain over a cheap query.
- **Polling the newest version ID.** Rejected: it misses changes that write no entry version, such as session changes, fog, instructions, and workflow edits, and it needs a table scan or an index the CLI doesn't otherwise need.
- **A notification from the CLI to the app.** Rejected: the CLI never needs the app running ([decision](../product-decisions.md#give-agents-a-cli-and-nothing-else)), and a local socket or IPC channel would be a second interface to keep stable.
- **No manual refresh.** Rejected: the owner wants a visible fallback for the rare case where a view looks stale, even though live updates stay the norm.

Accepted on 2026-11-29 ([decision](../product-decisions.md#keep-the-desktop-app-live-with-a-manual-refresh), [track](https://github.com/exaby73/or-notes/issues/17)).
