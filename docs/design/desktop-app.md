# The Desktop App

How the Orc Notes desktop app is built: its structure, its routes, and the contract between its Rust backend and its Svelte front end. Read this before you change `apps/desktop`. The product side is in [overview.md](../product/overview.md#the-desktop-app); the boundary, live updates, and routing are in ADRs [0007](../adr/0007-desktop-app-read-only-boundary.md), [0008](../adr/0008-desktop-app-live-updates.md), and [0009](../adr/0009-desktop-app-deep-links-and-routes.md).

The app is a read-only view for people ([decision](../product-decisions.md#keep-the-desktop-app-read-only-for-work)). It reads everything through `orcnotes-core` over a read-only connection, and writes only the skill copy, the update-check switch in the data folder's `settings.json` (`set_update_check`), its log, and its view preferences.

## Structure

```text
apps/desktop/
  src/                  SvelteKit front end (Svelte 5, TypeScript), a single-page app
    lib/api/            the typed client: one function per command, the events, the error
                        type, and the dev-only fixture backend (fixtures/)
    lib/nav/            references, filters, the journey (back, forward, places), the
                        lineage, toasts, refresh, shortcuts, and the app menu's events
    lib/markdown/       Markdown rendered from its syntax tree (NFR-003)
    lib/components/     shared components, grouped by screen
    lib/testing/        test helpers, including every view as the router reaches it
    routes/             one folder per route below
  tests/layout/         the layout tests: every view at every width, in headless Chromium
  src-tauri/            the Rust shell, the `orcnotes-desktop` crate in the Cargo workspace
    src/commands.rs     the commands as plain functions over the app state
    src/ipc.rs          their Tauri wrappers, taking the contract's named arguments
    src/state.rs        the read-only store, reopened when the database appears or changes schema
    src/watcher.rs      the `data_version` and sync settings poller (ADR 0008)
    src/deep_link.rs    the `orcnotes` scheme (ADR 0009)
    src/menu.rs         the app menu
    src/macos.rs        the window chrome, through AppKit
    src/versions.rs     the versions Settings shows; src/updater.rs, the switched-off updater
    src/lib.rs          the app's setup: plugins, hide on close, reopen from the Dock
    examples/           `bench_reads`, which `task bench` runs (AC-027)
    capabilities/       the granted commands and plugin permissions (ADR 0007)
```

- SvelteKit runs with `@sveltejs/adapter-static` in SPA mode: `fallback: 'index.html'`, `ssr = false`, and no prerendering. Tauri serves the built front end from `apps/desktop/build`, so the Rust crate builds after the front end.
- The app's identifier is `com.hexsis.orcnotes`, its product name is "Orc Notes", and its version is the Cargo workspace's.
- The front end never touches the database or the file system. It calls the commands below through `@tauri-apps/api`'s `invoke`, and listens for the events below.

## Routes

Every route is a SvelteKit path. Filtered views carry [ADR 0003](../adr/0003-references-and-ids.md)'s filters as search parameters, with the same names and order, so a view's URL and its reference convert one to one.

| Path | Shows |
| --- | --- |
| `/` | The workspace list, or the screen for a missing, older, or newer database. |
| `/waiting` | Waiting on you, across every workspace. |
| `/instructions` | The machine's instructions, then each other machine's, read-only; `?focus=<instruction>` brings one of this machine's into view, and `?focus=<machine-id>:<instruction>` another machine's. |
| `/machines` | Other machines (sync-service FR-018, FR-030): each other machine as this machine's read-only copy of it holds it, with no action on it: whether its copy stopped, links to its workspaces, which open in the main views, and its own global and harness instructions and global friction policies, which apply only on it. The sidebar offers it only while this machine holds another machine's work. |
| `/m/<machine-id>/w/<workspace>/…` | Another machine's workspace, read from its read-only copy (sync-service FR-030): each `/w/<workspace>/…` route below, through the `reroute` hook, which serves it as `/w/<workspace>@<machine-id>/…`, the workspace's key. Its views show a bar naming the machine, Read-only, how current the copy is, and why it stopped, and offer nothing that acts on this machine. |
| `/about` | Settings: updates, versions with their update actions, and About. The sidebar names it Settings. |
| `/add-project` | Add a project: the setup prompt to copy to an agent, tailored by harness, repository, session, and the repository rule. Its install step follows the platform: the Homebrew cask on macOS, the `orc-notes-bin` package's commands on Linux. |
| `/w/<workspace>` | Redirects to the workspace's remembered view. |
| `/w/<workspace>/list` | The grouped list, with filters as search parameters. |
| `/w/<workspace>/kanban` | The Kanban view, with filters as search parameters. |
| `/w/<workspace>/map` | The workspace map, with filters as search parameters; `?focus=<entry>` opens it centred on that entry's card. |
| `/w/<workspace>/map/session/<session>` | A session's map; `?focus=<entry>` as above. |
| `/w/<workspace>/map/entry/<entry>` | An entry's own map, with a breadcrumb back whose links open each map up the chain centred on the card it came from; `?focus=<entry>` as above. |
| `/w/<workspace>/activity` | The activity feed; `?session=<session>` filters it. |
| `/w/<workspace>/session/<session>/log` | A session's Log tab: its session log, newest first. |
| `/w/<workspace>/instructions` | The workspace's Instructions tab; `?focus=<instruction>` brings one into view. |
| `/w/<workspace>/entry/<entry>` | Entry detail. |
| `/w/<workspace>/entry/<entry>/human-note` | Entry detail with its human note in view and focused. |
| `/w/<workspace>/entry/<entry>/version/<n>` | The entry as it was at version `n`. |
| `/w/<workspace>/entry/<entry>/compare/<from>..<to>` | A comparison of two versions. |

The remembered view (list, map, or Kanban), the "Show dismissed fog" toggle, and each map's pan and zoom are view preferences in the webview's storage. None is part of any reference, `?focus=` included, and a storage failure falls back to the list, to dismissed fog hidden, and to each map fitted.

### The map canvas

Each map is a canvas that pans and zooms like Figma's ([decision](../product-decisions.md#make-the-map-a-canvas-that-pans-and-zooms)), on the workspace map, a session's map, and an entry's own map.

- **The camera:** a pan and a zoom, `{ x, y, zoom }`, where a map point `(mx, my)` is drawn at `(x + mx × zoom, y + my × zoom)` (`src/lib/components/map/camera.ts`). The map is laid out once at 100% and moved by one CSS `transform` on its layer, so a gesture never lays out a card again. The layer takes `will-change: transform` only during a gesture, so at rest WebKit draws text sharp at the new zoom.
- **Pan:** two-finger scrolling and the wheel pan in both directions, through a non-passive `wheel` listener that stops the page scrolling. A drag on empty canvas, or with Space held, or with the middle button, pans; a drag that starts on a card, link, or button doesn't. Arrow keys pan 64 px, or 256 px with Shift, while the canvas itself has focus.
- **Zoom:** WebKit's `gesturestart` and `gesturechange` (a trackpad pinch) and the wheel with Cmd or Ctrl zoom about the pointer, at most 1.25× an event. Cmd +, Cmd −, and Cmd 0 step through 10, 25, 50, 75, 100, 125, 150, 200, 300, and 400% about the canvas's centre, or go to 100%; Shift 1 fits. Zoom stays between 10% and 400%. None of these keys acts while a text field has focus.
- **Zoom control and key:** bottom left, on the gutter: zoom out, the zoom as a percentage, zoom in, Fit, and 100%, each with its shortcut in its tooltip, then a Key button. The key is closed by default ([decision](../product-decisions.md#hide-the-maps-key-ring-the-canvas-only-for-the-keyboard-and-dot-its-background)); the button opens it as a panel above, and the button, Esc, or a click outside closes it. Whether it's open is remembered on this machine (`orcnotes.showMapKey`).
- **Focus ring:** the canvas takes focus so arrow keys can pan it, and shows a 2 px ring inside its edge only after keyboard input. WebKit keeps `:focus-visible` on a container a click focuses, so the app follows the input modality itself (`src/lib/nav/modality.svelte.ts`): a key sets it, a pointer press clears it, and pressing the canvas after Tab hides the ring while focus stays. Every container that takes focus (`tabindex`, not a control) follows the same rule through `<html data-input>`.
- **Dot grid:** a dot every 24 px of the map, one `radial-gradient` background on the canvas whose size and position follow the camera, in `--line-2` so it never competes with the cards. Below 50% every 4th dot shows, and below 20% they fade out, gone at 10%. It eases only with the zoom control's and keys' zooms, never with reduced motion.
- **Opening:** a map opens centred on the card in `?focus=` at the zoom that shows it whole (never above 100%), or else where it was left on this machine (`orcnotes.camera.<workspace>[/session/<s> | /entry/<e>]`), or else fitted to its cards from the canvas's top left, never above 100%, with the map's own padding as the margin, so a map that fits at 100% opens with its cards on the gutter, as before the canvas. Fit (Shift 1) does the same. A card that takes focus while it's off screen, such as the card you come back to, is centred at the zoom the map has; one in view stays where it is. The map remembers its view when it closes, too, so Back returns to it as it was.
- **Motion:** the zoom control's and the keys' zooms ease for 150 ms; gestures follow the fingers. With reduced motion, every zoom is an instant jump.
- **Kept:** chain highlighting, drill-down, filter dimming, the dismissed-fog toggle, the cards' focus order, and the list below 640 px work as before; the list has no canvas.

### Getting back to a place

Every card, row, and item that opens an entry is a place, `data-place="<workspace>/<entry>"`, and the map card, the list row, and the Waiting on you item for one entry share that key ([decision](../product-decisions.md#open-an-entry-over-its-place-and-come-back-to-it); `src/lib/nav/places.ts`, `journey.svelte.ts`, `morph.ts`).

- **Waiting on you:** each item, on its page and on the workspace list, is a link to the entry with its own copy link. Following it goes through the map the entry's card is on, `?focus=<entry>` (a child's card is on its parent's own map), and then to the entry, so the history is the item, the map, and the entry.
- **Show on map:** entry detail links to the same map, centred on the card, and highlights it.
- **Back and forward** ([decision](../product-decisions.md#go-back-and-forward-like-a-mac-app-and-show-where-you-are-as-a-lineage)): ⌘[ and ⌘], the toolbar's back and forward controls, the trackpad's two-finger swipe (WebKit's own gesture, turned on in `macos.rs`; the map's canvas keeps the wheel for panning), or Esc on an entry's page when no menu is open. The two controls lead the toolbar as one fixed-width group, always shown and dimmed when there's nowhere to go, so the breadcrumb starts on the same line on every page; the first control's icon starts on the gutter. Each control's tooltip names where it goes, "Back to e4 · Desktop app track", from the breadcrumb that page had when it was left. On Linux, Alt+Left and Alt+Right go back and forward, as do Ctrl+[ and Ctrl+]; there's no swipe.
- **Where you were:** Back and Forward restore the page as it was left: each scrolled box's position (saved per history entry, restored once the page draws far enough), the filters in the address, and a map's pan and zoom, which wins over the address's `?focus=` when the map is reached by Back or Forward.
- **The lineage:** the breadcrumb is the workspace, the view (Map, List, Kanban, or the tab), each entry in the "part of" chain, and the current entry or map, with each entry's ID before its title. It follows the entry's real chain, so a link straight to a deep entry still shows every level. Every crumb but the last goes up to its level: the view opens with the level below's card or row highlighted, and a parent opens its own map centred on the child you came from, highlighted. Going up is a new page in the history. Entry detail's view is the workspace's remembered view. Past four crumbs, the middle ones fold into a "…" menu, as a macOS path control does, keeping the first and the last two (`src/lib/nav/lineage.ts`, `Crumbs.svelte`).
- **Nested maps:** an entry's own map names its entry in its header with the map glyph, and a card that opens a map shows a bordered mark with the map glyph, how many entries are inside, and its fog, with a tooltip saying it opens that map.
- **The app menu:** Settings… (⌘,) opens Settings, and About Orc Notes opens Settings at its About section. Linux has no app menu, since GTK would draw it as a bar in the window, so every menu action is a key the front end handles, with Ctrl in ⌘'s place (`src/lib/nav/shortcuts.ts`): Ctrl+, opens Settings, Ctrl+L opens a reference (while the sidebar is a drawer, it opens the drawer on Open reference), Ctrl+Shift+C copies a link, Ctrl+R refreshes and never reloads the webview, Ctrl+W closes the window as its close button does, and Ctrl+Q quits through `quit_app`. The front end reads the platform once from `platform`, never from the user agent.
- **The list and the map** ([decision](../product-decisions.md#apply-the-maps-feedback-to-the-list-too-where-it-fits)):

  | Behaviour | Map | List | Kanban |
  | --- | --- | --- | --- |
  | Waiting on you and roll-up links land on the entry's place | Card on the map it's in (`?focus=`) | Row | Card |
  | Back and forward restore the view | Pan, zoom, scroll | Scroll, filters | Scroll, filters |
  | A level you step into | An entry's own map | Its children (`?parent=`), from a row's "in e4" or its roll-up's done of total | Its children (`?parent=`) |
  | Lineage breadcrumb | Parents open their maps | Parents open their children's list | Parents open their children's Kanban |
  | Grow and shrink, return highlight | Card | Row | Card |
  | Roll-up | On the card and its map mark | On the row | On the card, without a list |
  | Pan, zoom, zoom control, Fit, key, dot grid | Yes | No: the list scrolls | No |

  Where a link lands follows the view the workspace opens in (`placeHref`), so the owner's own view is where Back returns.
- **What's inside, rolled up** ([decision](../product-decisions.md#surface-what-waits-on-you-inside-a-nested-map)): a card or row with entries inside keeps its own status and shows, beside it, what's inside at any depth. Waiting on you is the accent mark with the "needs you" glyph and a count; pressing it lists each, and each opens over its place on the map it's in, with the transition and the highlight. Then, quietly: done of total inside (in the card's map mark), open fog inside, and the blocked glyph when some are blocked. Map cards and list rows have the list; a Kanban card is one link, so its count names them in a tooltip. Every crumb of a lineage shows how many wait on you inside it, and the "…" shows the largest of the levels it folds, so a branch beside the one you're in never hides what waits on you.
- **The trail:** opening a place records the page it was opened from. Going back to that page finds the same place in the live screen, gives its link focus (an off-screen map card centres itself at the zoom it had), highlights it, and announces "Back to <id>, <title>" politely.
- **The transition:** opening grows the new screen out of the place's rectangle into the whole screen by `clip-path`, over a frozen copy of the page left behind; going back shrinks a frozen copy of the page into the place, fading at the end. 220 ms, eased, no bounce. It clips a copy with the Web Animations API rather than using the View Transitions API, which needs Safari 18's WebKit and so isn't on every Mac at the app's macOS 13 floor. With reduced motion, nothing animates and pages switch at once.
- **The highlight:** `data-returned` draws an accent ring and a soft accent tint inside the place for 1.5 s, fading after the first 40%. With reduced motion it shows still and goes when the time is up, so it never depends on motion.

### The workspace card

Each card on the workspace list shows where its workspace lives ([decision](../product-decisions.md#show-where-each-workspace-lives-on-every-machine), `src/lib/components/WorkspaceCard.svelte`).

- **Its location:** the line under the name is the location's path in the mono face, a repository's root or a folder alike, named "Repository at" or "Folder at" for assistive technology. A workspace outside any repository whose folder no agent has recorded yet reads "Folder not recorded yet", with a tooltip saying it's recorded the next time an agent starts or resumes a session in it.
- **Whose it is:** another machine's card says "Read-only" and whose workspace it is; while the list holds other machines' cards, this machine's says "This machine", and so does its sidebar row (sync-service FR-030).
- **Its machines:** on a connected machine, a third line names them. With one, "On <machine> only", in the meta style. With more, a native button, "On N machines · <names>" and a chevron, the names truncated with an ellipsis, collapsed by default and not remembered; it and the list sit above the layer that makes the whole card open the workspace, and Tab reaches them after the card's link and before Copy link.
- **The list:** under the metrics, across the card, after a hairline rule, its left edge on the name's. Each row is the machine's name (this machine's followed by "This machine"), a link that opens that machine's workspace, under `/m/<machine-id>` for another machine's, except the card's own machine's row (sync-service FR-030), its status (Live, Seen and when, or Never connected), and the location's path, or "Not received yet", followed by "as <name>" when that machine's workspace has another name. The three columns line up down the list in a cards column 640 px wide or more; below, each row puts the name and status on one line and the path under them.

### Toasts

A toast confirms an action that has no result of its own on screen ([decision](../product-decisions.md#confirm-actions-that-show-nothing-with-a-small-toast); `src/lib/nav/toasts.svelte.ts`, `Toaster.svelte`).

- **Where and how:** in the window's bottom right corner, on the gutter, clear of the map's zoom control and Key on the left. One line on the raised surface with a hairline border, a glyph before it, and a dismiss button. At most two without an action show, a newer one pushing out the oldest; a toast with an action stays until it's used or dismissed, and at most two of those show, a newer one pushing out the oldest. The same toast again replaces the one showing, and the toasts scroll when a short window can't hold them all. Each goes after 2 s, waiting while the pointer rests on the toasts. An error has the accent's border, tint, and alert glyph, gives the reason, and stays until it's dismissed.
- **Heard too:** every toast is announced through the app's one polite live region. With reduced motion it appears and goes with no fade.
- **What gets one:**
  - copy link from any button (the toolbar's, a card's, a row's, a workspace card's, a Waiting on you item's, a human note's, an instruction's), ⌘⇧C, and the app menu: "Link copied";
  - refresh by its button, ⌘R, or the app menu: "Up to date", in place of the spoken-only "Refreshed";
  - in Settings: installing, updating, or removing the skill; turning the update check on or off; and Check now, which says why updates aren't available;
  - following a workspace's rename: "The workspace <old> is now <new>.", once per rename in a run ([Following a rename](#following-a-rename));
  - a reference without a machine that opened this machine's workspace when other machines have one of the same name: one toast giving every such machine's reference, with an Open <machine>'s action for each (sync-service FR-027, FR-030);
  - every failure with nothing else to show it: a link that can't be copied, a refresh that fails, a reference that can't open (from Open reference, which also shows it inline, a link in a note, or macOS), a skill action the core refuses (also inline), the update switch, Check now, Reveal in Finder, and a web link the browser can't open.
- **What doesn't:** navigating, opening a map, a filter or toggle, the key, zooming, Reveal in Finder and web links that work (Finder and the browser show them), and Back's return, which has its own highlight and announcement.

### Following a rename

An agent can rename a workspace; the app follows and makes none ([decision](../product-decisions.md#let-agents-rename-a-workspace), [ADR 0024](../adr/0024-rename-a-workspace-with-former-names.md)). Routes and references name a workspace, so a former name can still arrive: a view open when the rename happens, a stop in back and forward, or an `orcnotes://` reference from outside.

- **One handler.** Every command that takes a workspace's name answers a former name with `WORKSPACE_RENAMED` and `details.now`. The typed client hands each such refusal to one follower (`setRenameFollower` in `src/lib/api/commands.ts`, set by the root layout to `followRename` in `src/lib/nav/renamed.ts`).
- **The same place, under the new name.** When the current route opens the former name, the follower goes to the same path, query, and fragment under the new name, replacing that history entry and keeping focus and scroll. Until it does, a read refused with `WORKSPACE_RENAMED` is still loading: the view shows no error line, and the toolbar counts no failure. A reference to the former name opens again with the new name (`src/lib/nav/open.ts`), and the follower leaves the route to it, so the two never race. An old OR Notes link to a renamed workspace is still explained, its Copy new link giving the link with the new name.
- **The toast** says "The workspace <old> is now <new>." once per rename, by its time, so a rename back and forth again says each one. It is information, never an error: a rename is never treated as a delete, and a name gone from the list removes no remembered view.
- **The remembered view** (`orcnotes.view.<workspace>`) moves to the new name, unless the new name has its own, and the former name's key goes. It moves when a refusal names the rename, and when the workspace list's cards give `former_names`, so a rename the app never met as a refusal moves it too. A storage failure changes nothing else.
- **Everywhere else** the new name shows within the watcher's interval, as every live read reads it.

### Leaving a deleted workspace

A person can delete a workspace, in Settings › Workspaces, with the CLI, or on the machine it belongs to ([ADR 0023](../adr/0023-let-only-a-person-delete-a-workspace.md), workspace-delete FR-020).

- **One handler.** Every command that takes a workspace's name answers one the record of deletions names with `WORKSPACE_DELETED`, this machine's and a copy's alike, as the core's lookup explains a name it can't find. The typed client hands each such refusal to one follower, which the root layout sets (`src/lib/nav/deleted.ts`), with the machine the read named.
- **Back to the workspace list.** When the current route opens the deleted workspace, the follower goes to the workspace list in place of that history entry, and says so: the client marks the refusal, and a live read refused that way stays loading, so no error screen shows, whether the view was open when the workspace went or a route opened it after. A refusal the follower didn't leave a route for shows as an error, never loading for good.
- **References.** An `orcnotes://` reference to a deleted workspace, this machine's or another machine's (`orcnotes://<machine>@<name>`, whose copy's record of deletions explains the missing name), opens the workspace list with the toast, shown each time the person opens it, since the list may already show, never the "Couldn't open" error. The router follows it, recording the toast under the machine the reference names, since the refusal doesn't name it.
- **The toast** says "The workspace <name> was deleted" once per delete, by its time.
- **What the app remembered** for it in the webview's storage is forgotten, by its workspace key: its view (`orcnotes.view.<workspace>`) and every map's pan and zoom (`orcnotes.camera.<workspace>`, and `/entry/<id>` and `/session/<name>` under it), so a new workspace of the same name starts fresh. Nothing else in that storage is kept by workspace, but for the marker below.
- **A delete the app never read**, from the CLI while the app showed other views, or while it was closed: `workspaces` returns the record of deletions' names, each with the machine whose copy held it and when it was last deleted, and the client forgets what it remembered for each one the list doesn't hold now, as it moves a renamed workspace's view. Names are unique within a machine's database and within a copy, so a workspace the list holds under a deleted name arrived after the delete, made anew or renamed into the name, maybe while the app didn't run: it has it forgotten once, the first time the list shows it, before a renamed workspace's own view moves over. `orcnotes.forgot.<workspace>` records that delete's time, so the new workspace's own choices stick and a later delete forgets again; it goes with the workspace's other keys. No clocks are compared, since another machine's delete is recorded when this machine applied it.
- **Within the watcher's interval:** a delete in another process or on another machine changes the data folder, the views read again, and the refusal follows.

### Settings

Settings lays out like a macOS settings pane: a heading over each group, a bordered box of rows, the label on the left in one 200 px column, the value in the next, and the control on the right ([decision](../product-decisions.md#show-every-update-setting-built-and-switched-off)). The whole width scrolls, so the scroll bar is at the window's edge, with the 760 px column inside. In a group narrower than 560 px each row puts its label above its value, with a lone control beside the label; two controls or more go under the value, so the label keeps its line.

- **Updates on Linux** ([ADR 0014](../adr/0014-linux-release.md#the-app-on-linux)): the system package manager updates the app, so the group has one row, "System package", in place of the rows below: "Orc Notes <version> updates with your system.", the commands that update the package from `update_status`'s `package_update_commands`, in the mono face, in order, and Copy commands, which confirms with a toast. The commands sit in a bordered block under the value and the control both, each on one line that never breaks inside a word, URL, or flag; a line longer than the block scrolls sideways inside it. No switch, Check now, or Update app, and nothing reaches the network.
- **Updates:** "Check for updates automatically", the switch the CLI shares, written to the data folder's `settings.json`; the status: whether a newer release is available, or, while update checks are off, the reason; when the last check ran; Check now, disabled with that reason while checks are off; and Update, whose Update app downloads, verifies, and installs a newer release with a progress bar, says Installing… once the download is done, then offers Restart Orc Notes and never restarts by itself.
- **Sync** ([ADR 0016](../adr/0016-sync-transport.md)): on a machine that isn't connected, the service's address, the connect token its web UI shows when the person adds this machine, the workspaces connecting will share (Shared on connect), this machine's own global and harness instructions and global friction policies it will share for other machines to show read-only (Shown read-only), and the instructions it will renumber, old number to new (Renumbered on connect); then Connect, or Connect and share when there's any of those, after the lists it agrees to and described by them, which says why when the connect is refused; and when and why it last disconnected, and that the machine is paused, still recording its writes to send when it connects again. On a connected machine: the service's address; this machine's name, slot, and whether the app's live connection holds (Live, Connecting…, trying again in a few seconds, removed, or its token replaced); every other machine with its slot, status (Live, Seen and when, or Never connected), and version; the instructions connecting renumbered, old number to new, when there were any; and Disconnect, which records "Disconnected in the app's Settings." as the reason. Both "Renumbered on connect" lists start collapsed behind their count, such as "17 instructions get new numbers", or "got new numbers" once connected, with the row's note still showing. Opened, a list shows its first 20 lines in a box about ten lines tall that scrolls and takes focus, so the keyboard can scroll it, and adds the next 20 as its end scrolls into view. Show N more at the end does the same from the keyboard, and moves focus to the first new line. However much of the list has been shown, Connect and share sends the whole list it was given, and the Connect row says so. It reads the worker's state and the connection's files, and re-reads on `sync-changed`. The worker follows the connection's files through the data-folder watcher, so a connect or a disconnect made with the CLI shows here too.
  Once connected, Sync also has **Sync now** (FR-024), which sends what's queued and fetches the other machines' work at once, says Syncing… while it runs with Disconnect disabled, then what it did in plain words (sent and received, what the service had lost that it sent again, whether it fetched the other machines' work again after a restore, and any other machine whose copy is stopped, by name) or why it couldn't, reading the sync status again either way; **Clock**, shown only when this machine's clock is more than a minute off the service's; and **Copies stopped**, shown only when another machine's copy stopped at an operation it couldn't apply: one plain line per copy, naming the machine and the service's operation it stopped at, and saying what kind of stop it is: one this version can't read ("MacBook Pro's copy stopped at the service's operation 12: this version of Orc Notes can't read it. Updating Orc Notes usually fixes it."), one an earlier version made over an operation's recorded holds, which starts again on its own, or any other, which points at the details, with the reason itself, which may be a long technical message, collapsed under Details in a block that wraps and scrolls inside itself (issue #114); the note says the copy starts again once this machine runs another version of Orc Notes, at the next Sync now. Other machines shows a stopped copy the same way.
  When a Connect or Disconnect would drop a workspace's delete that hasn't reached the service this machine was on (`SYNC_DELETE_UNSENT`, [workspace-delete](../../.cadre/tracks/workspace-delete/spec.md) FR-014, FR-015), the refusal shows under the group in the app's own words, built from its details, never the CLI's message, which is written for agents: "You deleted <name> here, but its delete hasn't reached <service> yet.", what the step would leave on that service for good, and, while the service would still take the delete, to connect to it again first; otherwise that the service removed this machine, so the delete can't be sent. It offers Cancel and Abandon the delete…. Abandoning opens a dialog that says the old service and its other machines keep each workspace for good, needs each one's name typed, and, when the refused connect used up its connect token (`token_used`), a new connect token, then retries the same step with `abandon_deletes`. Focus then goes to the Sync heading; Keep the delete returns it to Abandon the delete….
- **Workspaces** ([ADR 0023](../adr/0023-let-only-a-person-delete-a-workspace.md), workspace-delete FR-018, FR-019): one row per workspace, this machine's and the other machines': its name; its location as the Workspaces page shows it, in the mono face: the repository's folder, or the folder it was made in outside one, or "Folder not recorded yet"; its sessions and entries, and "Shared" when it's shared, from `workspace_delete_preview`, another machine's counted from its copy; and Delete…, named "Delete <name>…" for assistive technology. Another machine's workspace says "On <machine>", and its Delete… is disabled, described by "Belongs to <machine>. Delete it there, and it goes from every machine." A workspace the delete would refuse here, such as a copy source, has its Delete… disabled and described by the refusal in the CLI's words. A footer says only the person can delete a workspace, here or with `orcnotes workspace delete` in a terminal, and agents can't. It's the one place the app changes work, and no workspace view gains an action. Delete… opens a modal dialog, "Delete <name>?": what goes (repository, sessions with the open ones named, entries with the unfinished, fog, log lines, workspace instructions, and where it's shared), that it can't be undone and makes no backup, then "Type <name> to confirm". Focus starts in the field. Delete workspace, the `danger` style, never the accent, stays disabled until the field equals the name; Cancel, Escape, and a click on the backdrop close it with nothing changed, while a click inside, its padding included, never does; focus returns to Delete…. A refusal shows in the dialog in the CLI's words. A delete closes the dialog, puts focus on the Workspaces heading, takes the row out, says "Deleted <name>", adding "Erasing it from the other machines…" while its delete waits for the sync worker, and forgets what the app remembered for the workspace, its view and its maps' pan and zoom, as [Leaving a deleted workspace](#leaving-a-deleted-workspace) says, a storage failure stopping nothing. Its layout follows the approved prototype in [prototypes/workspace-delete](prototypes/workspace-delete/README.md).
- **Versions:** the desktop app's version; the `orcnotes` CLI on the login shell's `PATH`, its path, and whether it matches the app, which updates with the app; the Claude Code skill's version, content hash, whether an agent has acknowledged it, and its path, with Install, Update, and Remove, which work today from the bundled copy; and each workspace repository's per-project copy that's out of date. Update app is enabled while a newer release is available and update checks are on. `orcnotes://app/update`, which `orcnotes update` opens, brings Settings to Updates and starts Update app.
- **About:** the version, the MIT licence, the repository (opened in the browser), and the data folder, with Reveal in Finder, which reads Show in Files on Linux.
- Updates are switched on ([ADR 0011](../adr/0011-desktop-app-updater.md)): only Check now, the automatic daily check, and Update app reach the network, in Rust, besides sync on a connected machine: the sync worker's live stream and its sends, Connect, and Sync now, also in Rust.

## The command contract

The backend and the front end build to this contract, so they can be built in parallel. A Rust test and a TypeScript test pin the same list of command names. Each command takes one object of named arguments and returns one object; field names are snake_case, times are RFC 3339 in UTC, and IDs are strings such as `"e12"`, `"f3"`, and `"i4"`, as in the CLI's JSON ([ADR 0004](../adr/0004-cli-output-contract.md)).

The contract matches the core at schema version 5: track `strict-cli`'s human notes, fog resolutions, soft-removed instructions, and skill gate ([#26](https://github.com/Hexsis-LLC/orc-notes/issues/26)), and the next steps, checkpoints, and friction schema 5 adds ([ADR 0010](../adr/0010-tracking-health-schema-version-5.md)). Where the app needs more than the CLI's JSON carries, the core's app reads add it:

- `FogItem`'s `resolved_at` and `promoted_entry`, which the CLI's fog JSON leaves out;
- `compare`'s `human_note_diff`, since the core's comparison only says whether the note changed (`human_note_changed`) and never shows its text to the CLI;
- a session's log newest first with a cursor, where the CLI lists the most recent lines oldest first;
- the instruction reference.

### Shared shapes

```ts
type Group = 'todo' | 'in_progress' | 'waiting' | 'done';

type Workspace = { name: string; repo_root: string | null; created_at: string; last_activity_at: string | null };
// Where a workspace lives on a machine: its repository's root, or the folder
// a workspace outside any repository was made in (workspace-locations FR-001).
type Location = { path: string; kind: 'repository' | 'folder' };
// One machine a workspace is on (FR-005).
type MachinePlace = {
	machine: { id: string | null; name: string | null; slot: number | null }; // all null on a machine that isn't connected
	this: boolean; home: boolean; // home: the machine whose database holds the card's workspace
	relation: 'home' | 'same_repository';
	status: 'live' | 'seen' | 'never_connected' | null; last_seen: string | null; // null for this machine
	workspace: string; // that machine's workspace's name
	location: Location | null; // null while that machine hasn't sent it
};
type Session = {
	name: string; harness: string; state: 'open' | 'closed';
	created_at: string; last_activity_at: string | null; closed_at: string | null;
	unfinished_count: number; fog_count: number; // open fog only
};
type Workflow = {
	name: string;
	statuses: { name: string; group: Group; needs_human: boolean }[];
	transitions: { from: string | null; to: string }[]; // from null: from any status
};

// One row in a list, a card, or a Waiting on you item. Never carries a body or a human note's text.
type EntrySummary = {
	id: string; title: string; workflow: string; status: string; status_group: Group;
	needs_human: boolean; session: string; parent: string | null;
	version: number; updated_at: string; deleted: boolean;
	has_human_note: boolean;
};

type FogItem = {
	id: string; title: string; session: string; entry: string | null;
	created_at: string; updated_at: string;
	resolution: null | 'promoted' | 'dismissed'; // null while open
	resolved_at: string | null; reason: string | null; // reason: a dismissal's
	promoted_entry: string | null;
};

type Instruction = {
	id: string; layer: 'global' | 'harness' | 'workspace'; harness: string | null;
	cadence: string; // as the core prints it: "start", "close", or "every:<N>"
	text: string;
	reference: string; // the ADR 0009 instruction reference
};
```

### Commands

| Command | Arguments | Returns |
| --- | --- | --- |
| `database_status` | none | `{ state: 'ready' \| 'missing' \| 'older' \| 'newer', path: string, schema_version: number \| null, app_schema_version: number }`; the app's schema version is the core's, 5, and it also reads schemas 3 and 4 as `ready`, through a copy in memory migrated to 5, never changing the file (ADR 0007) |
| `workspaces` | none | `{ deleted: { workspace, machine, deleted_at }[]; workspaces: (Workspace & { open_sessions: number; waiting_on_human: number; reference: string; former_names: string[]; location: Location \| null; machines: MachinePlace[]; sessions: { name; harness; machine }[]; machine: { id, name } \| null; read_only: boolean; as_of: string \| null; stopped: { machine, seq, why } \| null })[] }`: this machine's and every other machine's, from their read-only copies, most recently active first, then by creation; `former_names` are the names each had before a rename, oldest first. `deleted` names each workspace the record of deletions holds, with the machine whose read-only copy held it, or null for this machine's, and the time of its last delete; a record that can't be read gives none. `machine` is null for this machine's work when it isn't connected, and `reference` names the machine when FR-027 of `sync-service` says to. `location` is the workspace's on its own machine. A card whose machine's places can't be read, such as another machine's while the connection is paused, has `location: null` and `machines: []`. `machines` starts with the card's own machine, then, while this machine is connected, each other machine whose read-only copy holds a workspace with the same global ID or the same non-null Git remote, by machine name, with its status from the sync worker; a copy being rebuilt is left out until it's whole. `src-tauri/src/places.rs` builds it for a card of any machine's workspace. |
| `waiting_on_you` | none | `{ total: number, workspaces: { workspace: string; entries: EntrySummary[]; machine: { id, name } \| null; read_only: boolean }[] }`, this machine's groups first, each most recently changed first, then every other machine's |
| `workspace` | `{ workspace }` | `{ workspace: Workspace, sessions: Session[], workflows: Workflow[], reference: string }`, sessions including closed ones |
| `entries` | `{ workspace, filter }` | `{ entries: EntrySummary[], fog: FogItem[] }`; `filter` holds ADR 0003's filters: `session`, `workflow`, `status`, `group`, `needs_human`, `parent`, `text`, `all`, `deleted`. Each entry also carries `rollup`, what's inside it (below). |
| `map` | `{ workspace, scope: { session?: string; entry?: string } }` | The CLI's `map` shape: `{ scope, entry, sessions }`, each node `{ id, title, session, status, status_group, needs_human, has_human_note, blocked_by, children, fog: FogItem[] }`, with blockers outside the map named by ID; every fog item is included with its `resolution`, and the front end hides dismissed ones unless asked. Each node also carries `rollup`, what's inside it (below). |
| `entry` | `{ workspace, entry }` | `{ entry: EntrySummary & { body: string; blocked_by: string[]; related_to: string[]; created_at: string }, children: EntrySummary[], blocks: EntrySummary[], fog: FogItem[], deleted_links: string[] }` |
| `human_note` | `{ workspace, entry, version?: number }` | `{ entry: string, version: number, human_note: string \| null }`: the note now, or as of a version |
| `history` | `{ workspace, entry }` | `{ entry: string, versions: { version: number; written_at: string; session: string; changed: string[]; reason: string \| null }[] }` |
| `version` | `{ workspace, entry, version }` | `{ version: { entry, version, written_at, session, changed, snapshot } }`, the snapshot as `entry show --version` returns it, with `has_human_note` |
| `compare` | `{ workspace, entry, from, to }` | `{ diff: { entry, from, to, fields: { field: string; before: unknown; after: unknown }[], body_diff: string \| null, human_note_diff: string \| null } }`, both line diffs computed by the core |
| `activity` | `{ workspace, session?: string, before?: number }` | `{ items: { version_id: number; entry: string; title: string; version: number; session: string; written_at: string; changed: string[] }[], next_before: number \| null }`, newest first, 100 per page, `before` a version ID |
| `session_log` | `{ workspace, session, before?: number }` | `{ lines: { row: number; text: string; written_at: string; entries: string[] }[], next_before: number \| null }`, the session's log, newest first, 100 per page, `before` a line's `row` |
| `machine_instructions` | none | `{ global: Instruction[], harness: { harness: string; instructions: Instruction[] }[] }`, removed instructions left out |
| `workspace_instructions` | `{ workspace }` | `{ instructions: Instruction[], workflows: Workflow[] }`, the workflows as the generated reference shows them |
| `build_reference` | `{ target, machine? }` | `{ reference: string }`, naming the owning machine when the workspace is another machine's (with `machine`) or another machine holds one with the same name; `target` names a workspace, session, entry, human note, version, comparison, filtered view, or instruction |
| `resolve_reference` | `{ reference }` | `{ route: string, notice: string \| null, elsewhere: { machine: { id, name }, reference: string }[] }`, the app path from the table above, after checking that what it names exists, through the resolver the CLI shares: another machine's under `/m/<machine-id>`, and its global or harness instruction at `/instructions?focus=<machine-id>:<instruction>`; `notice` names the other machines' references when this machine's name is also theirs, and `elsewhere` gives each, so the notice offers to open it |
| `setup_prompt` | `{ options: { harness, repository: string \| null, session: string \| null, repository_rule: boolean } }` | `{ prompt: string }`, the core's setup prompt (`orcnotes_core::setup_prompt`); it reads and writes nothing, and refuses an unknown harness with `HARNESS_UNKNOWN` and an invalid session name with `INVALID_NAME` |
| `app_versions` | none | `{ app: { version }, cli: { found: boolean; version: string \| null; path: string \| null; matches: boolean }, skills: { harness; path; installed: boolean; version: string \| null; content: string \| null; copy: 'missing' \| 'current' \| 'newer' \| 'outdated' \| 'unreadable' }[], skill: { version; content; acknowledged: boolean \| null }, project_copies: { workspace; path; copy }[], about: { license; repository; data_dir }, mismatch: boolean }`. `project_copies` lists each workspace repository's `.claude/skills/orcnotes/SKILL.md` that isn't the app's; `acknowledged` is null when the database can't be read. |
| `skill_install` | `{ harness }` | The `skills` entry for that harness after the install. |
| `skill_update` | `{ harness }` | The `skills` entry after the update. |
| `skill_remove` | `{ harness }` | The `skills` entry after the removal. |
| `update_status` | none | `{ enabled: boolean, delivery: 'app_updater' \| 'package_manager', package_update_commands: string[], reason: string \| null, settings: { check_for_updates: boolean; last_checked_at; last_attempted_at; latest_release; acknowledged_releases: string[] }, settings_path, availability: { state: 'unknown' \| 'up_to_date' } \| { state: 'newer'; version }, repository, install: { state: 'idle' } \| { state: 'installing'; downloaded; total } \| { state: 'installed'; version } }` from `orcnotes_core::updates`, with `install` from the app, which keeps the one install's state so a Settings opened again shows its progress or the restart |
| `set_update_check` | `{ enabled: boolean }` | The `update_status` result after writing the switch to `settings.json`. |
| `check_for_updates` | none | `{ check: { outcome: 'disabled'; reason } \| { outcome: 'off' } \| { outcome: 'not_due' } \| { outcome: 'checked'; availability }, status }`. While update checks are off it's `off`, and nothing is asked. On Linux it's refused with `UPDATES_FROM_PACKAGE_MANAGER`, whose `details.commands` update the package, and nothing is asked. |
| `install_update` | none | `{ installed: string \| null }`: the version installed, or null when this is the newest. Refused with `UPDATES_FROM_PACKAGE_MANAGER` on Linux, `UPDATES_OFF` while update checks are off, `UPDATE_IN_PROGRESS` while an install runs, and `UPDATE_INSTALLED` while one waits for a restart. Emits `update-progress` (`{ downloaded, total }`) while it downloads. |
| `restart_app` | none | Restarts the app; the person asks for it after an install. |
| `reveal_data_folder` | none | `null`, after Finder shows the data folder. |
| `platform` | none | `{ platform: 'macos' \| 'linux' \| 'other' }`, which the front end reads once before the first page renders, to pick its shortcuts and its Settings rows. |
| `quit_app` | none | Quits the app, for Ctrl+Q where there's no app menu, as on Linux. |
| `sync_status` | none | `{ connected: boolean, connection: { service: { url, id }, machine: { id, name, slot }, machines, connected_at, removed_at } \| null, last_disconnect: { at, reason, service_url, machine_name, paused: { service, machine, machines, connected_at, removed_at } \| null } \| null, stream: { state: 'off' \| 'connecting' \| 'removed' \| 'token_replaced' } \| { state: 'live'; since } \| { state: 'retrying'; why; retry_in_seconds }, machines: { id, name, slot, version, status: 'live' \| 'seen' \| 'never_connected', last_seen, this }[], service_version, skew_seconds: number \| null, stopped: { machine, seq, why }[], to_share: string[], to_share_machine: { instructions: string[], friction_policies: string[] }, to_renumber: { from, to }[], renumbered: { from, to }[] }`, from the connection's files, the sync worker, and the read-only store: what connecting would share and renumber before it, and what it renumbered after. A failed read of the database is an error, not an empty list. It makes no request. |
| `sync_connect` | `{ url, token, workspaces, machine, renumber, abandon_deletes? }` | The `sync_status` result after connecting through the same code as `orcnotes sync connect`, sharing and renumbering exactly the `workspaces`, `machine`, and `renumber` Settings showed, with its refusals: `SYNC_URL_NOT_HTTPS`, `SYNC_TOKEN_INVALID`, `SYNC_SERVICE_UNREACHABLE`, `SYNC_ALREADY_CONNECTED`, `SYNC_SHARE_UNCONFIRMED` when connecting would now do anything else, and `SYNC_DELETE_UNSENT` (`details.workspaces`, `details.service`, `details.step`, `details.to`, `details.can_send`, `details.token_used`) when connecting to another service, or again as a machine the service removed, would drop a workspace's unsent delete. `abandon_deletes` names the workspaces whose unsent deletes the person typed to abandon; a delete not named is still refused. |
| `sync_disconnect` | `{ reason, abandon_deletes? }` | The `sync_status` result after disconnecting, as `orcnotes sync disconnect` does; `NO_CHANGE` when not connected, and `SYNC_DELETE_UNSENT` when disconnecting a connection the service removed would drop a workspace's unsent delete, unless `abandon_deletes` names it, as for `sync_connect`. |
| `sync_now` | none | `{ sent, received, applied, waiting, seq, stopped: { machine, seq, why, version }[], retrying: { machine, seq, tries, why }[], rebuilt, resent, summary }` after sending what's queued, and what the service had lost (`resent`), and fetching the other machines' operations at once, through the same code as `orcnotes sync now`, then `sync-changed`; `stopped` holds every copy still stopped, `retrying` every copy waiting to apply its machine's delete again because writing this machine's own database failed, and `rebuilt` says it fetched the other machines' work again because the service no longer held what this machine had seen. Refused with `SYNC_NOT_CONNECTED`, `SYNC_SERVICE_UNREACHABLE`, `SYNC_MACHINE_REMOVED`, `SYNC_TOKEN_INVALID`, or `SYNC_OPERATION_REFUSED` (its `details.service_code` says why), keeping what's queued. |
| `workspace_delete_preview` | `{ workspace, machine? }` | What deleting the workspace would remove, as `orcnotes workspace delete` shows before the name is typed, read through the read-only store: `{ workspace, repo_root, sessions, open_sessions, entries, unfinished_entries, fog_items, log_lines, workspace_instructions, shared }`, where `shared` is `{ service, machines }` for a shared workspace, the service it's erased from (null when this machine is on none) and the other machines, or null. Refused as the delete would be: `WORKSPACE_NOT_FOUND`, `WORKSPACE_ON_OTHER_MACHINE` (another machine's workspace, or one first shared under this machine's earlier identity), `SYNC_MACHINE_REMOVED` (a shared workspace on a machine the service removed), and `WORKSPACE_COPY_SOURCE`. With `machine`, it counts another machine's workspace from that machine's read-only copy, for its row in Settings › Workspaces, with `shared` null and no refusal. |
| `workspace_delete` | `{ workspace, confirm }` | `{ deleted: { workspace, repo_root, record_written, record_failure, checkpointed, checkpoint_failure, left_service }, erasing }` after deleting the workspace through `orcnotes_core::workspace::delete`, the CLI's code, operations included, in a read-write store opened for that one write; `erasing` says its delete waits for the sync worker to send it. Refused with `DELETE_NOT_CONFIRMED` unless `confirm` is the workspace's name, with `DATABASE_TOO_OLD` or `DATABASE_TOO_NEW` rather than migrating, and with the preview's refusals. |
| `other_machines` | none | `{ machines: { id, name, slot, status, stopped: { machine, seq, why, cause } \| null, instructions: { global, harness }, friction_policies }[] }`: each other machine's own instructions and policies from this machine's read-only copy of it, each instruction's reference naming the machine; its workspaces come with `workspaces` (sync-service FR-030). |

Every read command that names a workspace, `workspace`, `entries`, `map`, `entry`, `human_note`, `history`, `version`, `compare`, `activity`, `session_log`, and `workspace_instructions`, also takes `machine?`, another machine's global ID, and then reads that machine's read-only copy and returns `held_on: { machine, as_of, stopped }` beside its result (`sync-service` FR-030). Entries and entry summaries carry `owner: { session, harness, machine }`, and sessions `machine`; a machine the session doesn't record is the one whose work is read.

The app shows no overdue or stale state. One that's added comes from `orcnotes_core::staleness`, which measures overdue from `entries.checked_at`, never from `updated_at`.

`rollup` is what's inside an entry at any depth, from `orcnotes_core::rollup` (FR-040): `{ waiting: { id, title, parent }[], done, total, open_fog, blocked }`, or `null` for an entry with nothing inside. It counts descendants through "part of" links, leaving out deleted entries and entries of deleted sessions, as every view does. `waiting` lists the descendants whose status needs the human, by number; `blocked` counts the ones still to do whose blockers aren't all done; `open_fog` counts open fog on the descendants.

Only Orc Notes' own management writes anything (ADR 0007): the three skill commands write only the skill's file, `set_update_check` writes only the update-check switch in the data folder's `settings.json`, which the CLI shares, `sync_connect` and `sync_disconnect` write `sync.json` and `sync-token` in the data folder, and `sync_now`, like the sync worker, marks this machine's sent operations sent in its outbox and applies other machines' operations into their read-only copies in `sync/machines/`, never changing work in this machine's own database. The database takes two writes: `sync_connect`'s, once, each workspace's snapshot and the renumbering Settings showed, after a backup ([decision](../product-decisions.md#let-the-app-renumber-instructions-when-it-connects)); and `workspace_delete`, a person's delete in Settings › Workspaces, the one place the app changes work ([ADR 0023](../adr/0023-let-only-a-person-delete-a-workspace.md)). The skill gate from [ADR 0006](../adr/0006-acknowledgement-model.md) applies to a copy the app installs or updates as to one the CLI writes: the CLI holds writes until an agent rereads it and runs `orcnotes skills ack`, which Settings says after an install or update. `machine_instructions` and `workspace_instructions` leave out instructions removed with `orcnotes instructions remove`. The human note's text appears only in `human_note` and in `compare`'s `human_note_diff`; every other command carries `has_human_note` alone, as the CLI's reads do.

### Errors

A failed command rejects with `{ code: string, message: string, details: object | null }`, the core's error code, message, and details, as in the CLI's JSON envelope. `WORKSPACE_RENAMED` goes to the one follower of [Following a rename](#following-a-rename) as well. Besides the core's codes, a command on a database that isn't ready rejects with `DATABASE_MISSING`, `DATABASE_TOO_OLD`, or `DATABASE_TOO_NEW`, and the front end shows the matching screen.

### Events

| Event | Payload | Meaning |
| --- | --- | --- |
| `data-changed` | none | Another process committed to the database, or it appeared, changed schema, or was replaced: deleted, or another file renamed over it, which the app notices by the file's device and inode (ADR 0008). The visible view fetches its data again, keeping filters, scroll, and focus. |
| `refresh` | none | The person asked for a manual refresh from the app menu (`Cmd+R`). The front end treats the toolbar button the same way. |
| `menu` | `{ item: 'about' \| 'settings' \| 'open-reference' \| 'copy-link' }` | The person chose About Orc Notes, Settings… (`Cmd+,`), Open Reference (`Cmd+L`), or Copy Link (`Cmd+Shift+C`) from the app menu. A menu shortcut takes its key before the webview sees it, so the front end does here what the shortcut does in the window. |
| `open-reference` | `{ reference: string }` | macOS opened an `orcnotes://` reference (ADR 0009). The front end routes it as the Open reference field does, except `orcnotes://app/update`, which opens Settings at Updates and starts Update app. The reference that launched the app arrives before the front end listens, so the front end also reads it once with the deep-link plugin's `getCurrent`. |
| `update-started` | none | `install_update` started an install. Every open Settings clears a failure it shows from an earlier install and reloads `update_status`, so a window that didn't ask shows the new install, not the old failure. |
| `update-progress` | `{ downloaded: number, total: number \| null }` | `install_update` downloaded more of the update; Settings shows the percentage. |
| `update-finished` | `{ installed: string \| null, error: string \| null }` | An install ended, installed or failed. Every open Settings reloads `update_status`, so one reopened during the install leaves Installing… for Restart or Update app. |
| `sync-changed` | none | The sync worker's stream or the machines it reports changed, or it applied another machine's operations. Settings › Sync reloads `sync_status`, and Other machines reloads `other_machines`. |

## Visual design

The app follows treatment A, "quiet neutral", which the owner picked on 2026-11-29 ([decision](../product-decisions.md#design-the-desktop-app-with-treatment-a-quiet-neutral)), within [Design the desktop app functionally, with strict alignment](../product-decisions.md#design-the-desktop-app-functionally-with-strict-alignment). Its prototypes, in light and dark, are the reference for every screen: [prototypes/quiet-neutral](prototypes/quiet-neutral/README.md). The `impeccable` skill's design rules and craft floor apply to every UI change.

The owner approved the built look on 2026-11-29, in a review of screenshots of the workspace list, the workspace shell, the Sessions menu, a session's Log tab, and the design system, in light and dark. The approval covers two departures from the prototypes: the sessions in a menu at the header's right, and 16/24 card padding on the spacing scale. It first covered a third, macOS's standard title bar, which the owner reversed the same day, asking to "get rid of the title bar and have the traffic lights in the app itself" ([decision](../product-decisions.md#hide-the-desktop-apps-title-bar-and-put-the-traffic-lights-in-the-app)).

The tokens live in `apps/desktop/src/lib/styles/tokens.css`. Change a value there, never in a component, and keep this section in step.

### Colour

Warm greys with one accent. The accent marks only "needs you" (an entry whose status needs the human), the Waiting on you badge, and focus. The current view and the selection use the text colour, never the accent. The app follows the system's appearance.

| Token | Light | Dark | Use |
| --- | --- | --- | --- |
| `--bg` | `#ffffff` | `#151514` | The main column. |
| `--side` | `#f6f6f4` | `#1b1b1a` | The sidebar and side panels. |
| `--canvas` | `#f6f6f4` | `#111110` | The map's canvas. |
| `--raise` | `#ffffff` | `#1c1c1b` | Cards on the canvas. |
| `--hover` / `--sel` | `#f4f4f1` / `#ecece8` | `#1f1f1e` / `#272725` | Hover, and the current item. |
| `--line` / `--line-2` | `#e8e8e4` / `#d5d5cf` | `#2a2a28` / `#3a3a37` | Hairline rules, and control borders. |
| `--text` / `--text-2` / `--text-3` | `#1b1b19` / `#55554f` / `#63635d` | `#ededea` / `#b0b0aa` / `#9a9a94` | Primary, secondary, and tertiary text. |
| `--accent` | `#c83c0c` | `#ff7a4a` | Needs you, the badge, and focus. |
| `--scrim` | 24% of `--text` | 48% black | Behind the sidebar's drawer. |
| `--accent-soft` / `--accent-line` | `#fdf1ec` / `#efb9a4` | 9% / 24% of the accent | The Waiting on you band and its rules. |

A unit test checks that every text colour reaches 4.5:1 on every surface it's set on, in both themes. A status always shows as a glyph and a word, never by colour alone.

### Type

- **Faces:** Hanken Grotesk (variable, 100 to 900) for the interface, and Fragment Mono for IDs, paths, and references. Both are bundled in `apps/desktop/static/fonts` under the SIL Open Font License, and a test fails if a stylesheet loads a font or anything else from a remote origin.
- **Sizes:** 13/20 base, 12/16 meta, 15/20 card names, 20/28 titles. A human note is 14/22, with a 16/24 lead: the text under its "What I need from you" section, or an older note's first paragraph. Its six `##` sections are 13/20 semibold labels in the secondary text colour, one heading level under "Note for you", so the text under them leads.
- **Numbers:** every number uses tabular numerals, set on `body`.
- **Shortcut hints:** every hint is written as on macOS, such as `Cmd+Shift+C`, and `src/lib/components/shortcut.ts` turns it into each platform's form. On Linux it reads as text, as Linux apps show shortcuts: words in Linux's order, Ctrl in Command's place, then Alt, Shift, and the key, joined with +, such as Ctrl+Shift+C, and spoken "Control Shift C". On macOS, ⌘L and ⇧⌘C are one `Shortcut` component drawn as a macOS menu draws one: the system font (`-apple-system`), since Hanken Grotesk and Fragment Mono have no ⌃ ⌥ ⇧ ⌘ glyphs; macOS's order (⌃ ⌥ ⇧ ⌘, then the key); the key in uppercase; each glyph its own element, tightly spaced; meta size and the hint's colour.

### Spacing and alignment

- **One scale:** 4, 8, 12, 16, 24, 32, and 48 px (`--space-1` to `--space-7`). No other spacing value.
- **One gutter:** every main-column element (breadcrumb, title, view tabs, filters, the ID column, and map cards) starts on the gutter, `--gutter`: 24 px, or 16 px in a window narrower than 480 px.
- **Fixed heights:** the window's top band (the toolbar and the sidebar's top) is 52 px, other bars 44 px, list rows 40 px, and controls 28 px, so rows and controls share edges. The band's 52 px is off the scale on purpose: it's macOS's own unified title bar and toolbar height, in which the system centres the traffic lights (`--titlebar`). The toolbar has 1 px of top padding to balance its bottom rule, so its controls centre on the band's line, as the lights do.
- **One column template per view:** the column header and every row of a view share one `grid-template-columns`, so ID, Status, Workflow, Session, and Changed line up down the whole list, and Changed is right-aligned.
- **Surfaces:** hairline rules and no shadows. Corners are 6 px on controls and 8 px on cards.

- **Narrow windows** ([decision](../product-decisions.md#make-the-desktop-app-responsive-down-to-phone-width)): every view works from 360 px up. The shell has one window breakpoint: below 720 px the sidebar is a drawer ([The window](#the-window)). Everything else follows the room its own box has, through container queries, so a view lays out the same with the sidebar beside it or away:
  - the toolbar gives up the live time below 720 px, the shortcut hints below 600 px, Copy link's label below 480 px, and a quiet Live status below 400 px, where Back and Forward close up at 24 px each, Refresh is a square, and the gaps are 4 px. Every control stays, for the keyboard. What goes from sight stays in its control's name, through the one `.visually-hidden` helper, which the controls apply from the width the toolbar shares (`toolbar-room.ts`), since a container query can't apply a class. The breadcrumb shows four crumbs, then the first and current ones, then the current one alone, always with the "…" menu for the levels it folds; below 160 px the crumbs and the menu give up their waiting marks to the eye, keeping the counts in their names;
  - a workspace's header drops its tabs' icons below 680 px and folds the tabs into a View menu below 500 px; the sessions menu truncates a long name;
  - home keeps the cards and Waiting on you side by side from 880 px, and stacks them below; a card puts its metrics under its name below 680 px, and stacks them as label and value rows below 400 px; a card's list of machines keeps its three columns from 640 px and stacks each row below;
  - the list stacks each row below 480 px (ID, title, and copy link, then status and when), Activity drops Session below 720 px and stacks below 520 px, instructions put their cadence under their text below 560 px, and the workflow reference fits as many 280 px columns as have room;
  - an entry puts its details under its note below 760 px, and the page scrolls as one column;
  - Open reference drops its shortcut hint in a field narrower than 200 px, so its placeholder reads whole.

  A container query's rules come after the rules they override in each stylesheet, since a query adds no specificity.
- **No scroll bars of our own:** the filter row never scrolls sideways. At normal widths it's one 48 px row; when it doesn't fit, the text filter gives way to 140 px, then the row wraps onto a second line, as a Mac toolbar does, with its toggles kept at the right. The list drops its Workflow and Session columns when it's narrower than 760 px, so titles keep their room. Scroll bars are macOS's own thin overlay bars, following `color-scheme`: the app doesn't style `::-webkit-scrollbar`, which would make them thick, always-visible classic bars. Kanban's columns still scroll sideways, with those overlay bars, and so do code blocks, Settings' update commands, Markdown tables, and line diffs, when a line is longer than their box. The window itself never scrolls: `.visually-hidden` text sits in its containing block's corner and takes no room, so neither a live region after the app nor a hidden label in a scrolling box can lengthen the page.

### Accessible names

- A control's name contains the text it shows (WCAG's Label in Name): the refresh button is "Refresh ⌘R", a version link is "v2", and a roll-up's done of total is "1/4 inside done: show what's inside e4".
- What only a glyph or a number shows is named in visually hidden text (`.visually-hidden`), not `aria-label` on a `span`, which assistive technology ignores: "2 waiting on you inside", "1 open fog", "3 blocked inside".
- Each human note is a region named for its entry, "Note for you on orc-notes e30", so Waiting on you's notes are told apart. A note's `##` sections are headings one level under "Note for you".

### Icons and glyphs

The icons are one set on a 24-unit grid, drawn at 16 px with a 1.6 stroke (`src/lib/components/icons.ts`). The seven status glyphs (to do, in progress, waiting, needs you, done, blocked, ready) are on a 16-unit grid (`StatusGlyph.svelte`). Neither uses emoji or text glyphs as icons.

### Motion

Motion shows state only, in 150 ms with an ease-out curve, such as the "Agent notes" chevron turning, the map easing to a new zoom, or the sidebar's drawer sliding in. Reduced motion turns it off.

After a view switch nothing moves once the 220 ms open or back transition ends, apart from the 1.5 s highlight on the place Back returns to (`tests/layout/settle.spec.ts`). The system's overlay scroll bar still shows for about a second when a view's scrolling box appears, as macOS and GTK show it whenever there's something new to scroll. In 0.3.1 the window itself could scroll by 1 px, so its scroll bar showed after every switch too; that's fixed.

### The bundle

The name people see is `productName` and the copyright is `bundle.copyright`, both in `tauri.conf.json`, so a rename or a new holder changes one place (and `LICENSE`). Tauri writes the bundle's `Info.plist` from `tauri.conf.json` ([decision](../product-decisions.md#give-the-app-bundle-real-metadata-and-an-icon-the-owner-picks)); `src-tauri/tests/config.rs` pins each value.

| Key | Value | From |
| --- | --- | --- |
| `CFBundleName`, `CFBundleDisplayName` | Orc Notes | `productName` |
| `CFBundleIdentifier` | `com.hexsis.orcnotes` | `identifier` (ADR 0002) |
| `CFBundleShortVersionString`, `CFBundleVersion` | The workspace's version, such as 0.3.0 | The crate's `version.workspace = true`; the config sets no `version` or `bundleVersion` |
| `NSHumanReadableCopyright` | © 2026 Hexsis Limited. MIT License. | `bundle.copyright`, which a test keeps equal to `LICENSE`'s holder and year |
| `LSApplicationCategoryType` | `public.app-category.developer-tools` | `bundle.category`, `DeveloperTool` |
| `LSMinimumSystemVersion` | 13.0 | `bundle.macOS.minimumSystemVersion` |
| `CFBundleURLTypes` | The `orcnotes` scheme | The deep-link plugin's `schemes` (ADR 0009) |
| `CFBundleIconFile`, `CFBundleIconName` | `icon.icns`, and on macOS 26 and later the Icon Composer icon in `Assets.car` | `bundle.icon`, made from the masters in [brand/](brand/README.md) |

The app has no system About panel: About Orc Notes opens Settings at its About section, which names the version, the licence, and the repository.

### The window

The window has no title bar, as the prototypes show ([decision](../product-decisions.md#hide-the-desktop-apps-title-bar-and-put-the-traffic-lights-in-the-app)). It has a unified title bar and toolbar, as Finder, Notes, and Mail do, so macOS itself places the traffic lights.

- `tauri.conf.json` sets `titleBarStyle: "Overlay"` and `hiddenTitle: true`. At launch, `src-tauri/src/macos.rs` gives the window an empty, icon-only `NSToolbar` with the unified style, a transparent title bar, and a full-size content view. The system then sizes the band at 52 pt and centres the lights in it, with the close button 19 pt in. No offset is hand-picked.
- The app's toolbar and the sidebar's top band are 52 px too, so the toolbar's contents and the lights share one centre line, and the sidebar's first row starts below the band.
- **Narrow windows:** the window narrows to 360 px (`minWidth`; its height stays at least 480 px). Below 720 px the sidebar leaves the layout and becomes a drawer, 240 px wide, or the window's width less 48 px, over a scrim, sliding in from the left. A Menu button, with the sidebar's icon and its Waiting on you badge or "?", leads the toolbar and opens it onto Open reference; a copy of it in the drawer's band, in the same place, closes it. While it's open it's a modal dialog named Sidebar, the main column is inert, and Tab and Shift+Tab move through the drawer's own controls, since macOS WebKit's Tab otherwise skips links and buttons; it's visible at once when it opens, so Open reference takes focus while it slides in, and hides only once its slide out ends; Esc, a click on the scrim, and the drawer's Menu button close it and give the toolbar's Menu button focus; following a link closes it, and so does widening the window. Its breakpoint is in `AppShell.svelte`'s CSS and `DRAWER_QUERY` in `src/lib/nav/drawer.svelte.ts`; keep them equal.
- With the sidebar away, the toolbar starts past the traffic lights, at `--lights`, 84 px: the lights' right edge, 73 pt, and the toolbar's 12 px gap, on the 4 px grid, as Finder's toolbar does with its sidebar hidden.
- Clicks in the band reach the webview, not the empty system toolbar, so the toolbar's links and buttons work. For the same reason the system doesn't drag or zoom from the band; the app's drag regions do. The band and the toolbar drag the window, and a double click on either zooms it, as a Mac title bar does. The toolbar's drag region is `deep`, so its text drags while its links and buttons still click.
- In full screen, macOS hides the lights and the band stays as the toolbar, as Finder's does.
- Debug builds measure the chrome after launch and log, to stderr and the app's log, the band's height, each button's left edge and vertical centre, whether the centres match the band's within 1 pt, and which view a click in the band lands on.
- Calling AppKit needs the window's raw handle, so `macos.rs` is the one module that allows `unsafe`. The crate denies `unsafe_code` instead of forbidding it, so that module can allow it; every other crate keeps the workspace's `forbid`.
- Dragging and zooming use [ADR 0007](../adr/0007-desktop-app-read-only-boundary.md)'s two window permissions, which move or zoom the window and nothing else.

#### On Linux

The window keeps the system's decorations ([ADR 0014](../adr/0014-linux-release.md#the-app-on-linux)): `titleBarStyle` and `hiddenTitle` apply only on macOS, so the window manager or GTK draws the title bar, outside the webview, and on a tiling compositor such as Hyprland there may be none. The toolbar keeps its 52 px band, and the sidebar has no empty band for traffic lights: Open reference sits in its top band, centred on the toolbar's line. The front end reads the platform from `<html data-platform>`, which `setPlatform` sets from the `platform` command.

- **No app menu:** the keys in [Getting back to a place](#getting-back-to-a-place) do what its items do.
- **The app ID:** `main` sets GTK's program name to `com.hexsis.orcnotes`, so the window's Wayland app ID matches the desktop file and the compositor and the launcher find its name and icon.
- **The tray icon and closing:** the app shows a StatusNotifierItem tray icon, titled "Orc Notes", so bars name it, with the app's 256 px image, which bars scale down sharp; whose click shows the window and whose menu has Show Orc Notes and Quit Orc Notes. Closing the window hides it to the icon while a bar hosts it, which the app asks the session bus each time the window closes, and quits otherwise (`src-tauri/src/tray.rs`).
- **One window:** a second launch, from the launcher or an `orcnotes://` link, shows the running window and opens the link there, through the single-instance plugin.
- **WebKit:** the window's webview keeps its data in `webview/` inside the data folder, and `main` turns WebKitGTK's DMABUF renderer off unless the person set `WEBKIT_DISABLE_DMABUF_RENDERER` themselves.
