# Specification: Desktop app (read-only)

- Track: `desktop-app`
- Type: `feature`
- Revision: 14
- Status: approved

## Goal and scope

Deliver the first release of the OR Notes desktop app: a live, read-only view of everything orchestrators track, for the people who run them. It delivers GitHub issue [#17](https://github.com/exaby73/or-notes/issues/17), "Desktop app (read-only)".

This spec builds on decisions it doesn't reopen: `docs/product-decisions.md`, especially "Keep the desktop app read-only for work", "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite" with its Svelte 5 and SvelteKit change, "Ship one bundle from GitHub Releases, macOS first", "Keep OR Notes offline-only and open source" with its changes, "Install and update the skill from the CLI", and "Manage all project tooling with asdf". It follows `docs/product/overview.md#the-desktop-app`, `GLOSSARY.md`, ADRs 0001 to 0004, and `.cadre/product.md`, `.cadre/tech-stack.md`, and `.cadre/guidelines.md`. Code, screens, and docs use the glossary's terms.

Revision 2 folds in the owner's decisions of 2026-11-29 made after the plan was approved:

- **Human notes** are the main content people read (FR-023 to FR-025); the CLI side lands in track `strict-cli` (#26, PR #27).
- **Dismissed fog** is hidden by default behind a toggle, because the app is for people while the CLI shows agents everything (FR-026).
- **A manual refresh** backs up the live updates, which stay required (FR-027).
- **Instructions** get a read-only machine-level screen and a workspace tab, which the original view list left out by oversight (FR-028 to FR-030).
- **One local run command,** `task app:dev`, opens the owner's real database read-only (NFR-013).
- **The design brief:** the visual design follows the owner's pick among three prototype treatments, with the `impeccable` skill's rules, pedantic alignment, and bundled fonts (NFR-012).
- **The session log** stays out of scope until the owner answers whether the app shows it, at the design pause (Out of scope).

Revision 3 folds in the owner's decision of 2026-11-29 on the offline check: an HTTP library may be among the dependencies, and what's forbidden is a network request (NFR-001, AC-026).

Revision 4 folds in the owner's decision of 2026-11-29 to show each session's log in the app: a read-only Log tab on each session, newest first, with entry IDs linked, updating live (FR-031, AC-042, AC-043).

Revision 5 folds in the owner's decision of 2026-11-29 to make the map a canvas that pans and zooms like Figma and Glass Page (FR-032, AC-044 to AC-046), and three more from the owner's hands-on pass that day: open a Waiting on you item over its place on the map, grow each page out of the place that opened it and shrink it back on return, and highlight the place you come back to (FR-033 to FR-035, AC-047 to AC-049).

Revision 6 folds in two more owner decisions of 2026-11-29 from the hands-on pass: the sidebar's "About and settings" becomes Settings, and Settings shows every update setting the decisions name (the update-check switch shared with the CLI, the app's, the CLI's, and the skill's versions with their update actions, and About), with the update code built in the core and the app and switched off until the release track (FR-036, FR-037, AC-051, AC-052). It also lays the toolbar's back and forward controls on one fixed line (FR-033, AC-050).

Revision 7 folds in three more owner decisions of 2026-11-29 from the live app: back and forward and a lineage breadcrumb, the way a Mac app does it, with Settings… in the app menu (FR-038, AC-053, AC-054); and the map's key hidden by default, its focus ring for the keyboard only, and a dot grid on its canvas (FR-039, AC-055).

Revision 8 folds in one more owner decision of 2026-11-29: roll up what's inside a nested map onto its parent's card, row, and crumb, above all what waits on the owner (FR-040, AC-056, AC-057).

Revision 9 folds in two more owner decisions of 2026-11-29: apply the map's getting around to the list, and to Kanban where it fits (FR-041, AC-058), and confirm actions that show nothing with a toast (FR-042, AC-059).

Revision 10 folds in a fix the owner asked for on 2026-11-29: no thick scroll bar under the filter row (FR-043, AC-060).

Revision 13 moves the track-level check, AC-030, to the first Homebrew release: the owner said on 2026-11-29 that all testing will be done through a release in Brew, not local builds.

Revision 12 folds in the owner's request of 2026-11-29 for an Add a project page with a setup prompt to copy to an agent (FR-046, AC-063).

Revision 14 corrects what NFR-005's hand check showed and moves what it didn't measure to the first Homebrew release, with AC-030 ([#46](https://github.com/Hexsis-LLC/or-notes/issues/46)). The check timed only a debug build at launch. The filter change, the chain highlight, and opening the workspace on a release build are checked on that release. It also brings this header, which still read revision 4, up to date.

Revision 11 folds in the owner's request of 2026-11-29 to configure the bundle's metadata and its icon (FR-044, FR-045, AC-061, AC-062), and points FR-037 at the updater's ADR, renumbered 0011 when tracking-health's ADR took 0010.

In scope:

- **Scaffolding:** a Tauri 2 app with a SvelteKit front end under `apps/desktop`, the front end's checks in `task check`, Svelte's official agent skills in `skills-lock.json`, and `task app:dev` to run it locally.
- **Views:** workspace cards; inside a workspace, a list grouped by status group (the default), the map, and an optional Kanban view, with the last view remembered, and an Instructions tab; a Log tab on each session; an activity feed; entry detail with the human note first, versions, and comparisons; a Waiting on you section; and a machine-level Instructions screen.
- **Navigation:** filters that live in references, copy-link everywhere, and opening `ornotes://` references, including an entry's human note and an instruction.
- **Behaviour:** live updates when the CLI writes, a manual refresh as a fallback, and closing the window leaves the app running.
- **Management:** a Settings screen showing updates, the app, CLI, and skill versions, where a person installs, updates, or removes the skill, and About.
- **Updates, built and switched off:** the core's updates module and the app's updater, behind one release switch that's off, so nothing reaches the network.

The release itself (turning updates on, PATH install, signing, and Releases CI) is a later track; see Out of scope.

The acceptance bar has two parts. First, agents can test the app without a person: component tests, plus Tauri-command tests against a temporary `ORNOTES_DATA_DIR`. Second, the orchestrator opens the app on its own real dogfood workspace and uses every view.

The app reads data that track `strict-cli` adds: human notes, fog resolutions, and schema version 3. Phases 2 and 3 start only after `strict-cli` merges into `main` (see Dependencies).

## Functional Requirements

### App and boundary

- FR-001: The app lives in `apps/desktop`, a SvelteKit project with its Tauri 2 shell in `apps/desktop/src-tauri`. The shell is a crate in the Cargo workspace, named `ornotes-desktop`. SvelteKit uses `@sveltejs/adapter-static` in SPA mode: `fallback: 'index.html'`, `ssr = false` in the root layout, and no prerendering. Its Tauri identifier is `com.exaby73.ornotes` ([ADR 0002](../../../docs/adr/0002-storage-location-and-schema-shape.md)) and its product name is "OR Notes". Its version is the Cargo workspace's, so the app, the CLI, and the skill share one number.
- FR-002: The front end gets data only by calling the app's Tauri commands, and those commands read through `ornotes-core`. The front end never opens the database. The app opens the database read-only: it never creates, migrates, or backs it up. When the database doesn't exist, the app says so and tells the person to run `ornotes init` in a repository. When it's at an older schema, the app asks the person to run any `ornotes` command to upgrade it. When it's at a newer schema, the app asks the person to update the app. When the database appears or is upgraded later, the app picks it up without a restart.
- FR-003: No command, control, or shortcut in the app changes a workspace, session, entry, fog item, workflow, or instruction. The app writes three things only: the skill copy, when the person installs, updates, or removes it (FR-020); its log file in the app-data folder; and its own per-machine view preferences (FR-008).

### Workspace list

- FR-004: The app opens on the workspace list, with one card per workspace. Cards are ordered most recently active first; a workspace with no activity sorts by when it was created. Each card shows the workspace's name, its repository path (or that it has none), its last activity (relative, with the exact time on hover), its number of open sessions, and its number of entries waiting on the human. Activating a card opens the workspace.

### Inside a workspace

- FR-005: A workspace's default view is its entries in a list grouped by status group: to do, in progress, waiting, then done, each group with its count. Each row shows the entry's ID, title, workflow and status, session, a needing-the-human mark, and its last change. As in `ornotes entry list`, done entries appear only with the `all` filter, and deleted entries only with the `deleted` filter.
- FR-006: The map view follows wayfinder-pane's layout. Fog on the map follows FR-026. Each entry is a card. Its column is its depth: 0 with no "blocked by" link inside the map, otherwise 1 plus its deepest blocker's depth. Each lane is a row: the workspace map has one lane per session, and a session's or an entry's map has one. Arrows draw each "blocked by" link between two cards on the map. A blocker outside the shown map is named on the card instead.
  - A card's state comes from its status, first match wins: in the done group, done; needing the human, waiting on you; in progress; waiting; to do with every blocker done, ready; otherwise blocked. The state shows as text as well as colour.
  - Pointing at or focusing a card highlights its whole chain, upstream and downstream.
  - Fog items show at the end of their session's lane, or beside the card of the entry they attach to.
  - The workspace and session maps show top-level entries. A card for an entry with children or fog shows how many and opens that entry's own map. A breadcrumb leads back to the map it came from.
  - Activating any card also offers its entry detail.
- FR-007: The Kanban view has one column per status group, across workflows. When the workflow filter names one workflow, the columns are that workflow's statuses, in order. Cards are read-only: nothing can be dragged.
- FR-008: The app remembers on this machine the last view used in each workspace (list, map, or Kanban) and opens the workspace in it.
- FR-009: Filters: session, workflow, status group, status, needing the human, and text (title and body). The other filters that [ADR 0003](../../../docs/adr/0003-references-and-ids.md) defines, `parent`, `all`, and `deleted`, also work. Filters narrow the list and the Kanban view. On the map, entries that don't match are dimmed and keep their place. A workspace's filters are one-to-one with the ADR 0003 filtered-view reference, so copying the view's link and opening it later restores exactly those filters.
- FR-010: The workspace shows its sessions: by default the open ones, and the closed ones too when asked. Each shows its harness, last activity, unfinished-entry count, and open fog count. Selecting a session sets the session filter, and each session offers its Log tab (FR-031).
- FR-011: The activity feed lists every version written in the workspace, newest first. Each item shows the entry's ID and title, the version number, the acting session, the time, and the fields that changed. The feed filters by session and loads more as the person scrolls, in pages of 100. Activating an item opens that version compared with the one before it.
- FR-012: Entry detail shows the entry's ID, title, workflow, status (with its group and any needing-the-human mark), session, parent, children, "blocked by" links, the entries it blocks, "related to" links, attached fog items (following FR-026), and when it was created and last changed. Its human note and its body follow FR-023, both rendered as Markdown. A deleted entry is marked deleted.
- FR-013: Markdown is CommonMark plus GitHub-flavoured tables, task lists, strikethrough, and autolinks. Task-list checkboxes can't be ticked.
  - Raw HTML in a body shows as literal text, never interpreted.
  - Images are never loaded: each shows as a link with its alt text.
  - An `ornotes://` link opens in the app. An `http`, `https`, or `mailto` link opens in the person's default browser or mail app. Any other link shows as text.
- FR-014: Entry detail lists the entry's versions, with each one's number, time, acting session, and changed fields. Any version can be shown as the entry was then, with its human note as of that version. Any two can be compared, the previous one by default, showing the changed fields and a line diff of the body, both computed by the core's `entry::diff`, and a line diff of the human note when it changed, computed by the core.
- FR-015: The Waiting on you section lists, across every workspace, the entries whose status needs the human, grouped by workspace and most recently changed first. Each item shows its human note as the main content, following FR-023. Its count shows in the navigation.

### Links and references

- FR-016: Copy link is on every workspace card, session, entry, human note, version, comparison, filtered view, and instruction. It copies the ADR 0003 reference, which the core builds. `Cmd+Shift+C` copies the reference of the current view. A visible and announced confirmation follows each copy.
- FR-017: The app registers the `ornotes` URL scheme. Opening a reference anywhere in macOS, for example with `open ornotes://…` or by clicking it in a terminal, launches the app or brings it forward, and shows what the reference names:
  - a workspace opens it in its remembered view;
  - a session opens its workspace filtered to that session;
  - an entry, a version, or a comparison opens that page;
  - an entry's human note (`ornotes://<workspace>/entry/<entry>/human-note`) opens the entry's detail showing its human note (FR-025);
  - an instruction opens it on the Instructions screen or the workspace's Instructions tab (FR-030);
  - a filtered view opens its workspace with those filters.
- FR-018: An "Open reference" field (`Cmd+L`) accepts a pasted reference and routes it the same way. A malformed reference, or one that names something that doesn't exist, shows a clear message and leaves the current view as it was.

### Behaviour

- FR-019: When any process commits a change to the database, the view on screen updates without the person doing anything. This covers cards, lists, the map, Kanban, the feed, entry detail and its human note, Waiting on you and its counts, the Instructions screen and tab, and a session's Log tab. Every new entry and every change shows with no refresh. Scroll position, focus, and filters stay as they were. An entry that's deleted while it's on screen shows as deleted.
- FR-020: Closing the window hides it and leaves the app running, and live updates continue. Clicking the Dock icon, or opening a reference, shows the window again. Quitting (`Cmd+Q` or the app menu) exits.

### Management

- FR-021: The Settings screen shows the app's version, the `ornotes` CLI's version and path, and the skill's status. When no CLI is found, it says so. The CLI is found with the person's login shell, which GUI apps on macOS otherwise lack, and its version is read with `ornotes --version`, which touches neither the database nor the skill. The skill's status covers Claude Code's global skill folder: its path, whether it's installed, and its installed version. The screen points out when any of the three versions differ.
- FR-022: The same screen installs the skill when it's absent, updates it when its version differs from the app's, and removes it, after a confirmation. The app and the CLI share one implementation of these rules in `ornotes-core`: a copy is never written through a symbolic link, never inside a repository, and never created except by an install. The CLI gains `ornotes skills remove`, so the two can do the same things. Because the strict CLI refuses agents' writes while the skill is missing, the remove confirmation says so.

### Human notes

- FR-023: An entry's **human note** (track `strict-cli`, FR-045) is the main content people read. In entry detail and in each Waiting on you item, the human note renders first, as Markdown. The entry's body, the agent's notes, sits in a section labelled "Agent notes", collapsed when the entry has a human note. When an entry has no human note, the app says so in place of the note and the "Agent notes" section starts expanded, so nothing is hidden behind an empty note. Expanding or collapsing the section changes nothing in the database.
- FR-024: The app reads human notes through its own read commands: one returns an entry's human note now or as of a version, and the comparison returns the note's line diff. The app's other commands carry only whether an entry has a human note, as the CLI's do, never its text.
- FR-025: Opening an entry's human-note reference, `ornotes://<workspace>/entry/<entry>/human-note`, shows that entry's detail with its human note in view and focused. When the entry has no human note, the detail says that a person asked for one and that an agent writes it with `ornotes entry human-note set`. Entry detail has a copy link for this reference, so a person can hand it to an agent to ask for a note.

### Fog

- FR-026: Wherever the app shows fog items (the map and entry detail), it shows open fog. Dismissed fog is hidden by default, behind one "Show dismissed fog" toggle on the map and in entry detail. With the toggle on, each dismissed fog item shows, marked dismissed as text, with its dismissal reason. Promoted fog shows as the entry it became. Fog counts on cards and in the sessions panel count open fog only. The toggle is a view preference remembered on this machine, like the last view (FR-008), and isn't part of any reference. The CLI keeps showing agents every fog item; this hiding is the app's alone.

### Manual refresh

- FR-027: A refresh button in the top toolbar, and `Cmd+R`, re-read everything the current view shows, through the same commands the view already uses. Filters, scroll position, and focus stay as they were. A brief, quiet confirmation shows that it ran and is announced politely. `Cmd+R` never reloads the webview. The refresh is a fallback: live updates (FR-019) keep running before, during, and after it.

### Instructions

- FR-028: The navigation gains an **Instructions** screen for the machine's instructions: the global instructions, then the harness instructions grouped by harness. Each instruction shows its text, its cadence, and its ID, with copy link. Removed instructions don't show.
- FR-029: Each workspace gains an **Instructions** tab beside its views. It shows the workspace's instructions, with the same fields and copy link as FR-028, and the reference generated from the workspace's live workflows: each workflow's statuses in order with their status groups and needing-the-human marks, and its transitions. The tab isn't one of the remembered views of FR-008.
- FR-030: An instruction has an ADR 0003 reference, which the core builds and parses and the CLI's `ornotes link` and `ornotes show` support, so a person can hand it to an agent. The form can't be mistaken for a workspace reference; ADR 0009 records it with an Amended note on ADR 0003. Instructions are read-only in the app: no control changes one, and a person asks an agent to change it (FR-003).

### Session log

- FR-031: Each session has a **Log** tab showing its **Session log**: every line, newest first, with its text and its time (relative, with the exact time on hover). Each entry a line names shows as its ID, linked to that entry's detail; an entry deleted since still links, and its detail shows it deleted. The tab loads more as the person scrolls, in pages of 100. It's read-only: nothing in it adds, changes, or removes a line (FR-003). New lines appear as they're written (FR-019). The tab is reached from the sessions panel and from the workspace while it's filtered to one session; it isn't one of the remembered views of FR-008, and it adds no reference form: its copy link copies the session's reference.
- FR-032: The map is a canvas, like Figma's and Glass Page's, on the workspace map, a session's map, and an entry's own map.
  - Two-finger scrolling pans in both directions and never scrolls the page. Dragging empty canvas pans, and so does a drag with Space held. Arrow keys pan while the canvas has focus and no card does.
  - A trackpad pinch, and the wheel with Cmd or Ctrl, zoom about the pointer. Cmd +, Cmd −, and Cmd 0 zoom in, zoom out, and back to 100%, and Shift 1 fits the whole map. Zoom stays between 10% and 400%.
  - A zoom control in the map's corner shows the zoom as a percentage, with zoom in, zoom out, Fit, and 100%.
  - A map opens fitted to its cards. A map opened with an entry in view (`?focus=<entry>`) centres and fits that entry's card. The pan and zoom are remembered per map on this machine, as a view preference like the last view (FR-008), and aren't part of any reference.
  - Focusing a card brings it into view. Chain highlighting, drill-down, filter dimming, the dismissed-fog toggle, and the list layout for narrow windows work as FR-006, FR-009, and FR-026 say. With reduced motion, every zoom is an instant jump.
  - The canvas moves by CSS transform, not by laying the map out again, so it pans and zooms smoothly with a few hundred cards.
- FR-033: An entry opens over its place on the map, and Back returns to that place.
  - Every Waiting on you item, on its page and in the workspace list's column, is a link to its entry with keyboard focus and its own copy link. Following one opens the map the entry's card is on (its parent's own map for a child), centred on that card, and then the entry's detail, human note first, so the history is the item, the map, and the entry.
  - Back is Cmd+[, a back control in the toolbar, or Esc on an entry's page when no menu is open. Cmd+] and a forward control go forward. The two controls lead the toolbar as one fixed-width group, always shown and dimmed when there's nowhere to go, so the breadcrumb starts on one line on every page. Back from the entry returns to the map at that card; Back again returns to the Waiting on you item.
  - Entry detail has "Show on map", which opens that map centred on the card, for an entry opened any other way.
- FR-034: Opening a map card, a list row, or a Waiting on you item grows the new page out of that place's position and size into the whole view, and going back shrinks the page into the same place, which ends in view; a map pans to centre the card first when it's off screen. It's short and calm, about 220 ms, eased, with no bounce, and shows where you are. With reduced motion, pages switch instantly.
- FR-036: The sidebar's item is Settings, with the same route and icon. Settings lays out like a macOS settings pane: grouped sections, labels on the left, values in one shared column, controls on the right.
  - **Updates:** "Check for updates automatically", the switch the CLI shares, read and written in the data folder's settings file; Check now; when the last check ran; and the status, which today says plainly that updates aren't available because OR Notes isn't published. Check now and every action needing a release are disabled, with that reason as their description.
  - **Versions:** the desktop app, with Update app; the CLI on `PATH`, with its version, path, and whether it matches the app's, with Install or Update CLI; the skill, with its installed version and content hash, whether an agent has acknowledged the app's skill, and each workspace repository's per-project copy that's out of date, with Install, Update, and Remove, which work locally from the bundled copy today.
  - **About:** the version, the MIT licence, the repository (opened in the browser), and the data folder, with Reveal in Finder.
- FR-037: Updates are built and switched off. `ornotes-core` gains an updates module the CLI reuses later: the shared settings file in the data folder, the release source (GitHub Releases for `exaby73/or-notes`), version comparison, the once-a-day check, and the one acknowledgement per newer version. The app depends on Tauri's updater plugin and registers it only while the release switch, `ornotes_core::updates::ENABLED`, is on. It's off: while it's off no check asks for a release and nothing reaches the network, in the app or the core. No signing key or endpoint is invented; named placeholders wait for the release track. Writing the update-check switch is OR Notes' own management, like the skill copy, and the read-only boundary for work is unchanged (ADR 0007, ADR 0011).
- FR-035: Coming back to a place highlights the card, row, or item you came from with an accent ring and tint that fade over about 1.5 seconds, gives its link focus, and announces "Back to <id>, <title>" politely. With reduced motion the highlight still shows, still, and goes without animation; it never depends on motion.
- FR-038: Back, forward, and where you are, the way a Mac app does it.
  - Back and forward lead the toolbar, as in Finder, Notes, and Safari, with Cmd+[ and Cmd+], and the trackpad's two-finger swipe through WebKit's own gesture. Each is dimmed when there's nowhere to go, and its tooltip names where it goes ("Back to e4 · Desktop app track").
  - Going back restores the page as it was left: the map's pan and zoom, even when its address centres a card, and the scroll of each scrolled box, with the filters in the address. It plays the shrink into the item you left and highlights it (FR-034, FR-035).
  - The breadcrumb is a lineage: the workspace, the view, each parent in the entry's real "part of" chain, and the current entry or map, so a link straight to a deep entry still shows every level. Every crumb but the last goes up to its level, as a new page in the history, and the level below is highlighted there. Past four crumbs, the middle ones fold into a "…" menu, keeping the first and the last two.
  - An entry's own map names its entry in its header with the map glyph, and a card that opens a map shows a mark with the glyph, how many entries are inside, and its fog.
  - The app menu has Settings… (Cmd+,), and About OR Notes opens Settings at its About section.
- FR-039: The map's key, focus ring, and background.
  - The key is closed by default, behind a Key button beside the zoom control on the bottom gutter line; the button, Esc, or a click outside closes it, and whether it's open is remembered on this machine.
  - The canvas's focus ring shows only after keyboard input, as a 2 px ring inside its edge, never after a click or a tap, and pressing the canvas after Tab hides it while focus stays. Every container that takes focus follows the same rule.
  - The canvas has a dot grid every 24 px of the map, moving and scaling with pan and zoom, low contrast in both themes, every 4th dot below 50%, and fading out below 20%, drawn as one background.
- FR-040: What's inside an entry is rolled up onto it, wherever its card, row, or crumb shows: the workspace map, entry maps, the list, Kanban, and the breadcrumb.
  - Waiting on you: how many descendants, at any depth, have a status that needs the human, in the accent with the "needs you" glyph, listing each with a link that opens it over its place on the map it's in, with the transition and the highlight. A parent never hides that something inside it waits on the owner.
  - Quietly: done of total descendants, open fog inside, and a mark when some descendants still to do are blocked by an unfinished entry.
  - Descendants are counted through "part of" links at any depth, leaving out deleted entries and entries of deleted sessions, so the counts match what the views show. The same roll-up applies at every level, and each crumb of a lineage shows its waiting count, the "…" showing the largest of the levels it folds.
  - The core computes it (`ornotes_core::rollup`) for the map and entries reads the app already makes, as each entry's `rollup` field. The card keeps its own status beside it, on the card's grid.
- FR-041: What the map has for getting around applies to the list, and to Kanban where it fits. Waiting on you and roll-up links go through the view the workspace opens in, landing on the entry's card or row; Back and Forward restore the list's scroll and filters; a parent's children are a level of the list or Kanban (`?parent=`) you step into from a row's parent label or its roll-up and back out of, with a lineage breadcrumb whose parents open their children's list; rows and Kanban cards grow into what they open and take the return highlight; and parent rows carry the roll-up. Pan and zoom, the zoom control, Fit, the key, and the dot grid stay on the map: the list scrolls.
- FR-042: A toast confirms every action with no result of its own on screen. It's one line in the window's bottom right corner, clear of the map's controls, with a glyph and a dismiss button; at most two show, a newer one pushing out the oldest; each goes after about 2 seconds, waiting while the pointer rests on it; each is announced through the polite live region; and with reduced motion it appears and goes without a fade. Copy link from any button, Cmd+Shift+C, or the menu says "Link copied"; refresh by button, Cmd+R, or the menu says "Up to date"; Settings' skill actions, update switch, and Check now say what they did; and a failure with nothing else to show it, such as a link that can't be copied, a reference that can't open (inline too where there's a field), or a skill action refused, shows in the error style with its reason and stays until dismissed. Navigation, filters, toggles, and zooming get none.
- FR-043: The filter row never scrolls sideways. At normal widths it fits one row; when it doesn't, the text filter gives way first, then the row wraps onto a second line, as a Mac toolbar does, keeping its toggles at the right. The list drops its Workflow and Session columns below 760 px so titles keep their room. Scroll bars are macOS's own thin overlay bars, following the theme, never custom always-visible ones.
- FR-044: The app bundle carries its metadata, which Tauri writes into `Info.plist` from `tauri.conf.json`: the name people see (`productName`, also the window's title), the identifier, version strings taken from the Cargo workspace's version so they can't drift, the copyright (`bundle.copyright`, equal to `LICENSE`'s holder and year), the developer-tools category, macOS 13.0 as the minimum, and the `ornotes://` scheme. The name and the copyright each live in one place, so the rename track and a new copyright holder change one value. About OR Notes keeps opening Settings at its About section, which names the repository.
- FR-045: The app icon is built from a mark the owner picks among three branding concepts, each a mark, a macOS app icon in Apple's rounded-square grid with depth from layers, light and dark, and a wordmark, in the quiet neutral palette with the vermilion accent used sparingly, presented as prototypes before anything is built. After the pick, a 1024 px master (SVG) is kept in the repository, `pnpm tauri icon` generates the `.icns` and PNG set from it, and an Icon Composer file gives macOS 26 and later its light and dark icons, which Tauri's bundler compiles into `Assets.car` while macOS 13 to 25 use the `.icns`.
- FR-046: An Add a project page, reached from a `+` beside the sidebar's Workspaces heading, a button on the Workspaces page, and the empty state, shows a setup prompt in a read-only code block with a Copy prompt button and a "Prompt copied" toast. The prompt tells any agent, step by step with each command and what success looks like, how to set OR Notes up in a repository on this machine: what OR Notes is; checking the CLI is this app's version, or installing it (today `task install` from a checkout, one value the release track swaps); installing, reading, and acknowledging the skill, and removing an outdated project copy; `init` (or `init --workspace <name>` outside Git) and `workspace show`; starting the session, acknowledging its start instructions, giving entries next steps, and reading its instructions; optionally adding a short rule to the repository's `AGENTS.md` or `CLAUDE.md`; and verifying it in the app. The harness (Claude Code, Codex, or T3 Code), an optional repository path, an optional session name (default `orchestrator`), and the optional rule only tailor the text, which updates as they change. `ornotes-core` writes the text from one place for the product's names and version, through a `setup_prompt` command that reads and writes nothing, so the CLI can print the same prompt later. The app writes nothing and runs nothing.

## Non-Functional Requirements

- NFR-001 (offline): the app makes no network connection.
  - Its content security policy allows only the app's own assets and Tauri's IPC. Fonts are bundled with the app (NFR-012); nothing loads from a font service.
  - Its capabilities grant no plugin that reaches the network.
  - The front end's code calls no `fetch`, `XMLHttpRequest`, `WebSocket`, or `EventSource`, which ESLint enforces.
  - A test pins the CSP's origins and fails on any remote origin, per `docs/development/writing-tests.md`.
  - An HTTP library may be among the dependencies, as Tauri's mobile targets bring one into `Cargo.lock`; what's forbidden is a network request. The CLI's test that `Cargo.lock` names no HTTP client crate is removed (owner decision of 2026-11-29).
- NFR-002 (read-only, enforced in three layers):
  1. The app's connection opens SQLite with `SQLITE_OPEN_READ_ONLY` and `PRAGMA query_only`.
  2. `tauri_build`'s app manifest limits the app's commands to an allow-list, and the capability file grants exactly those commands. The only plugin permissions are event listening, deep links' `get-current`, the clipboard's `write-text`, and the opener's URL opening for `http`, `https`, and `mailto`. A test pins both lists exactly, so any addition needs review.
  3. No view offers a control that changes a session, an entry, a fog item, or an instruction, which a component test checks.
- NFR-003 (no raw HTML): Markdown, in bodies and human notes alike, renders from a syntax tree into Svelte components. No component uses `{@html}`, which ESLint's `svelte/no-at-html-tags` rule enforces as an error. Tests cover bodies and human notes holding `<script>`, `<img onerror>`, an `<iframe>`, and a `javascript:` link.
- NFR-004 (live-update latency): a change committed by the CLI shows on screen within 1 second. While the app runs, change detection costs at most one `PRAGMA data_version` query every 250 ms, on a background thread.
- NFR-005 (rendering size): this proposes the target `.cadre/product.md` leaves open. The reference workspace has 1,000 entries, 10,000 versions, and 20 sessions, and one session holds 200 top-level entries.
  - With a release build, each read command averages under 50 ms, which `task bench` measures.
  - Opening the workspace shows its list within 1 second.
  - A filter change updates the list within 200 ms.
  - That session's map renders and highlights chains without visible lag, checked by hand against a seeded workspace.
  - The three targets above that a person sees, opening the workspace, a filter change, and the map, are checked by hand on the first Homebrew release's build, with AC-030 ([#46](https://github.com/Hexsis-LLC/or-notes/issues/46)). Each records its start and end points and every run.
- NFR-006 (accessibility): WCAG 2.2 AA, which means:
  - every control, card, and map card can be reached and used by keyboard, and map cards take focus in column order;
  - focus is always visible;
  - landmarks and headings structure every screen;
  - icon-only buttons have accessible names;
  - state never shows by colour alone;
  - text contrast meets AA in both the light and the dark theme, and the app follows the system's appearance;
  - `prefers-reduced-motion` is honoured;
  - copy confirmations and live-update changes to counts are announced politely.

  Automated checks: axe-core runs on every view in component tests, keyboard paths have tests, and a unit test checks the contrast ratio of every declared text and background token pair. Contrast as rendered is checked by hand.
- NFR-007 (privacy and files): the app writes nothing into any repository and sends no telemetry. Its files are its log in the app-data folder, the webview's own storage for view preferences, and the skill copy, which it writes only on request.
- NFR-008 (quality gates): `task check` runs the front end's checks: Prettier's check, ESLint, `svelte-check`, Vitest, and the front-end build. It runs them before the existing `cargo fmt --check`, clippy with warnings denied, and `cargo test --workspace`, which now cover `ornotes-desktop`, and it passes. `task fmt` also formats the front end. Every test is Given/When/Then and asserts only what its name says. Every Svelte component passes the Svelte MCP server's `svelte-autofixer` with no issues or suggestions.
- NFR-009 (testable without a person): every functional requirement has automated tests, except what only the operating system or a human eye can show: launching from a deep link, hiding and reopening the window, and visual quality.
  - Front-end tests use Vitest and `@testing-library/svelte`, with Tauri's IPC mocked.
  - Backend tests call the Tauri commands through `tauri::test`'s mock runtime, against a temporary `ORNOTES_DATA_DIR` that the core seeds, and a temporary `CLAUDE_CONFIG_DIR`.

  Tauri's WebDriver doesn't support macOS, so the track has no end-to-end browser tests.
- NFR-010 (platform): the app builds and runs on macOS on Apple silicon. The track adds no Linux or Windows configuration.
- NFR-011 (tooling through asdf): Node.js and pnpm come from the root `.tool-versions` through asdf. Every other front-end tool, including Tauri's CLI (`@tauri-apps/cli`, run as `pnpm tauri`), comes from the app's pnpm devDependencies or from `.tool-versions`. Nothing is installed globally, and no script or doc tells anyone to. `pnpm-lock.yaml` is committed, and `task check` installs from it with `--frozen-lockfile`.
- NFR-012 (visual design): the visual design follows the owner's pick among the three prototype treatments the owner reviews at https://glasspage.ai/p/rdvg2g5pc5kd5zexfek4, with the owner's comments; the orchestrator sends the pick, and Phase 4 doesn't start before it arrives.
  - Every UI task loads the `impeccable` skill and follows its design rules and craft floor, but not its direction interview: the owner's pick is the direction.
  - Alignment is exact: one spacing scale used everywhere, shared edges and baselines, columns that line up across rows, and tabular numerals for every number shown in a column or beside another number (counts, IDs, versions, and times).
  - Fonts are bundled with the app as local assets under a licence that allows it, because the app is offline. No font loads from a remote origin.

  `docs/design/desktop-app.md` records the pick, the tokens, and the alignment rules. The owner checks alignment by eye at the design pause (T4.7) and in AC-030.
- NFR-013 (local run command): `task app:dev` is one documented command that runs the app from the checkout on a machine set up with `scripts/bootstrap.sh` and `task setup`, using only asdf's tools and the app's pnpm devDependencies. It installs the front end from the frozen lockfile and starts `pnpm tauri dev` without setting `ORNOTES_DATA_DIR`, so it opens the person's real database, read-only as NFR-002 enforces. It exists from Phase 1, opens the real database once Phase 3's commands exist, and is available on the real database by the end of Phase 4 at the latest. `docs/development/desktop-app.md` documents it.

## Acceptance Criteria

Each criterion names the requirements it covers. Rust tests set `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` to temporary folders and seed data through `ornotes-core`. Front-end tests mock Tauri's IPC.

- AC-001 (FR-001, NFR-008, NFR-011): Given a fresh checkout, when `task check` runs, then it installs the front end from the frozen lockfile and passes Prettier's check, ESLint, `svelte-check`, Vitest, the front-end build, `cargo fmt --check`, clippy, and every Rust test, including those of `ornotes-desktop`.
- AC-002 (FR-002): Given no database in the data folder, when the app's workspace command runs, then it reports that there's no database and the folder still holds no database file. Given a database at an older schema, when the app opens it, then it reports the schema mismatch, and the file's schema version and bytes are unchanged with no backup written.
- AC-003 (FR-002, FR-019): Given the app started with no database, when the core creates one and adds a workspace, then a data-changed event fires and the workspace list command returns that workspace.
- AC-004 (FR-003, NFR-002): Given a seeded database, when every registered app command runs with valid arguments, except the skill commands, then the database's `data_version`, row counts, and newest version ID are unchanged. And when the app's connection tries to write, then SQLite refuses with a read-only error.
- AC-005 (NFR-002): Given the app's build manifest and capability files, then the registered commands and the granted permissions each equal a pinned list. The test says that an addition needs review, because the list enforces the read-only decision.
- AC-006 (NFR-002, FR-030): Given each view rendered with seeded data, including the Instructions screen and tab and a session's Log tab, then it holds no control whose action would change a session, an entry, a fog item, or an instruction. Its only actions are navigating, filtering, switching views, expanding or collapsing sections, toggling dismissed fog, refreshing, copying links, opening references, and, on Add a project, choosing the prompt's options and copying the prompt.
- AC-007 (FR-004): Given three workspaces with different last activity, open sessions, and needing-the-human entries, when the workspace list renders, then the cards appear most recently active first, and each shows its name, repository path, last activity, open-session count, and waiting-on-you count.
- AC-008 (FR-005): Given entries in each status group, including a done and a deleted one, when a workspace opens in the list view, then the entries are grouped as to do, in progress, then waiting, each with its count. The done and deleted entries are absent. With the `all` filter, the done group appears.
- AC-009 (FR-006): Given a session where `e2` is blocked by `e1`, `e3` is blocked by `e2`, `e4` has children and a fog item, and a top-level fog item exists, when the map layout is computed, then `e1`, `e2`, and `e3` are in columns 0, 1, and 2. `e4`'s card shows its child and fog counts, and the top-level fog item sits at the end of the lane.
- AC-010 (FR-006): Given that map, when `e2`'s card takes focus, then `e1`, `e2`, and `e3` are highlighted and `e4` isn't. When `e4`'s card is activated, then `e4`'s own map shows, with a breadcrumb back to the session's map.
- AC-011 (FR-006): Given entries in each status group, one needing the human, and a to-do entry whose blockers are all done, when card states are derived, then each card has the state FR-006 names, shown as text.
- AC-012 (FR-007): Given entries in two workflows, when the Kanban view renders without a workflow filter, then it shows one column per status group. With the workflow filter set to `work`, it shows `work`'s statuses in order. No card can be dragged.
- AC-013 (FR-008): Given a workspace last viewed as a map, when it's opened again, then it opens in the map view. A second workspace still opens in the list view.
- AC-014 (FR-009, FR-016): Given the filters session `s1`, group `waiting`, needing the human, and text "deploy", when copy link runs on the view, then the clipboard holds `ornotes://<workspace>/entries?session=s1&group=waiting&needs-human=true&text=deploy`. When that reference is opened, then the same four filters are set and the list shows only matching entries.
- AC-015 (FR-009): Given a filter that matches one of three cards on a map, when the map renders, then the two other cards are dimmed and every card keeps its column.
- AC-016 (FR-010): Given an open session and a closed one, when the workspace shows its sessions, then only the open one is listed with its harness, last activity, and counts. When closed sessions are asked for, both are listed. Selecting a session sets the session filter.
- AC-017 (FR-011): Given 150 versions in a workspace, when the activity feed opens, then it lists the newest 100, newest first, each with its entry, version, session, time, and changed fields. Scrolling to the end loads the remaining 50. Filtering by a session lists only that session's versions.
- AC-018 (FR-012, FR-013, NFR-003): Given an entry whose body holds a heading, a table, a task list, `<script>alert(1)</script>`, `<img src=x onerror=alert(1)>`, an image, an `ornotes://` link, an `https` link, and a `javascript:` link, when entry detail renders, then:
  - the heading, table, and task list render as elements;
  - the HTML shows as literal text and creates no `script`, `img`, or `iframe` element;
  - the image shows as a link and isn't loaded;
  - the `ornotes://` link routes in the app;
  - the `https` link calls the opener;
  - the `javascript:` link shows as text.
- AC-019 (FR-014): Given an entry edited twice, when entry detail lists its versions, then versions 1 to 3 appear with their sessions and changed fields. Showing version 1 shows its original body. Comparing 1 with 3 shows the changed fields and the body's changed lines.
- AC-020 (FR-015): Given entries needing the human in two workspaces, when Waiting on you opens, then it lists each under its workspace, most recently changed first, and the navigation shows the total.
- AC-021 (FR-016): Given a workspace card, a session, an entry, a version, and a comparison, when copy link runs on each, then the clipboard holds the reference `ornotes link` prints for the same thing, and a confirmation is announced.
- AC-022 (FR-017, FR-018): Given each ADR 0003 reference form, when it's routed, then the app shows the view FR-017 names for it. Given a malformed reference, or one naming a missing entry, when it's pasted into Open reference, then a clear message shows and the current view stays.
- AC-023 (FR-019, NFR-004): Given the watcher running against a temporary database, when another connection commits an entry, then the data-changed event fires within 1 second. Given a view on screen, when that event arrives, then the view fetches its data again and keeps its filters and scroll position.
- AC-024 (FR-021): Given `CLAUDE_CONFIG_DIR` naming a folder with the skill installed at an older version, and an `ornotes` executable that reports a version, when the versions command (`app_versions`) runs, then it reports the app's version, the CLI's version and path, and the skill's path and installed version, and it marks the versions as different. Given no CLI, it reports none found.
- AC-025 (FR-022): Given no installed skill, when install runs, then the copy holds the embedded skill with the app's version marker. When update runs on an older copy, then the marker shows the app's version. When remove runs, then the copy is gone. When the skill folder is a symbolic link, then install and remove refuse and leave the link alone. `ornotes skills remove` behaves the same, and the CLI's pinned contract lists it.
- AC-026 (NFR-001): Given `tauri.conf.json` and the capability files, then the CSP names no remote origin and no granted permission reaches the network. ESLint fails on a `fetch` call, a `WebSocket`, and `{@html}` in the front end.
- AC-027 (NFR-005): Given a release build and the reference workspace of NFR-005, when `task bench` times the app's read commands, then each averages under 50 ms.
- AC-028 (NFR-006): Given each view rendered with seeded data, when axe-core runs, then it reports no violations. Every interactive element can be reached with Tab and used with Enter or Space. Every declared text and background token pair has a contrast ratio of at least 4.5:1 in both themes.
- AC-029 (NFR-011, fresh machine): Given a fresh clone on a Mac with only asdf, Git, and Xcode's command line tools, when the person runs `scripts/bootstrap.sh`, `task setup`, and `task check`, then every step succeeds and `task check` runs the app's checks. No tool is installed globally outside asdf and pnpm.
- AC-030 (all, final, manual): Given the first Homebrew release of OR Notes, which the owner installs with Brew and track `release-homebrew`'s clean-install test covers, when it's opened on the owner's real dogfood workspace, then it uses every view:
  - the workspace cards;
  - the list, map (with a drill-down and a chain highlight), and Kanban views;
  - every filter, and a copied filtered-view link opened again;
  - the activity feed;
  - an entry's detail with its human note first and its collapsed "Agent notes", a past version, and a comparison;
  - Waiting on you, with human notes as the main content;
  - the map and entry detail with dismissed fog hidden, then shown with the toggle;
  - the Instructions screen and a workspace's Instructions tab;
  - a session's Log tab, following an entry ID to its detail;
  - the refresh button and `Cmd+R`.

  It also checks that:
  - `open ornotes://<workspace>/entry/<entry>` lands on the entry, and `open ornotes://<workspace>/entry/<entry>/human-note` lands on its human note;
  - an `ornotes` write appears within a second, with no refresh;
  - spacing, edges, baselines, and numeric columns line up as NFR-012 says;
  - closing the window keeps the app running and the Dock icon brings it back;
  - Settings reports the real versions. Install and remove are exercised by launching the app's binary with `CLAUDE_CONFIG_DIR` set to a temporary folder, so the real skill copy isn't touched.

  Nothing in the real database changes.
- AC-031 (FR-023): Given an entry with a human note and a body, when its detail renders, then the human note renders first as Markdown, and the body is inside a collapsed section labelled "Agent notes". When that section is expanded, then the body shows. Given an entry with no human note, when its detail renders, then it says the entry has no human note and the "Agent notes" section is expanded.
- AC-032 (FR-015, FR-023): Given two entries needing the human, one with a human note and one without, when Waiting on you renders, then the first item shows its human note with its "Agent notes" collapsed, and the second says it has no human note with its "Agent notes" expanded.
- AC-033 (FR-024): Given an entry whose human note was "first" at version 2 and "second" at version 3, when the app's human-note command runs for now, then it returns "second"; for version 2, then it returns "first". When the entry, entry-list, map, history, and activity commands run, then none of their results contains either text, and the entry's results carry `has_human_note: true`. When versions 2 and 3 are compared, then the comparison holds the human note's line diff.
- AC-034 (FR-025, FR-017): Given e1 with a human note and e2 without, when `ornotes://<workspace>/entry/e1/human-note` is routed, then e1's detail shows with its human note focused. When e2's is routed, then e2's detail says a person asked for a human note and names `ornotes entry human-note set`. When copy link runs on e2's human-note link, then the clipboard holds the reference `ornotes link entry e2 --human-note` prints.
- AC-035 (FR-026): Given a session with open fog f1 and dismissed fog f2 with the reason "answered", when its map renders, then f1 shows and f2 doesn't, and the session's fog count is 1. When "Show dismissed fog" is turned on, then f2 shows marked dismissed with "answered". When the app opens the map again, then the toggle is still on. Given an entry holding open f3 and dismissed f4, when its detail renders with the toggle off, then f3 is listed and f4 isn't.
- AC-036 (FR-027): Given a view showing seeded data with filters set and the page scrolled, when the refresh button is activated or `Cmd+R` is pressed, then every read command the view uses is called again, the filters, scroll position, and focus are unchanged, a confirmation is announced politely, and the webview doesn't reload. When a data-changed event arrives afterwards, then the view still fetches again.
- AC-037 (FR-028): Given global instructions i1 and i2, a `claude-code` instruction i3, a `codex` instruction i4, and a removed global instruction i5, when the Instructions screen renders, then it lists i1 and i2 under global, i3 under Claude Code, and i4 under Codex, each with its text, cadence, ID, and copy link, and doesn't list i5.
- AC-038 (FR-029): Given a workspace with instruction i6 and the baseline workflows, when its Instructions tab opens, then it lists i6 with its text, cadence, ID, and copy link, and the generated reference lists each workflow's statuses in order with their groups and needing-the-human marks, and its transitions, as `ornotes-core`'s workflow reference produces them.
- AC-039 (FR-030): Given instruction i3, when `ornotes link instruction i3` runs, then it prints the ADR 0003 instruction reference; when `ornotes show` opens it, then it prints i3; when the app routes it, then the Instructions screen shows i3 in view; and when copy link runs on i3 in the app, then the clipboard holds the same reference. Given a reference naming a missing instruction, when it's routed, then a clear message shows and the current view stays.
- AC-040 (NFR-012, NFR-001): Given the front end's stylesheets and assets, then every `@font-face` source is a relative URL to a font file bundled in the app, each such file exists, and no stylesheet names a remote origin.
- AC-041 (NFR-013, manual): Given a checkout set up with `scripts/bootstrap.sh` and `task setup` and Phase 3's commands in place, when the owner runs `task app:dev`, then the app opens on the owner's real data folder and shows their workspaces, and after browsing every view the database's bytes and `data_version` are unchanged.
- AC-042 (FR-031, FR-019): Given session s1 with three log lines, the second naming e2, when s1's Log tab renders, then the lines show newest first, each with its text and time, and e2 shows as a link that routes to e2's detail; the tab holds no control that adds, changes, or removes a line. When another connection adds a fourth line and the data-changed event arrives, then the new line shows first without a refresh.
- AC-043 (FR-031): Given session s1 with 150 log lines and session s2 with one, when the app's session-log command runs for s1, then it returns the newest 100, newest first, each with its text, time, and the entries it names, and a cursor; when it runs again with that cursor, then it returns the remaining 50 and no cursor; and no line from s2 appears.
- AC-044 (FR-032): Given the map's camera at 100%, when it zooms in about a point, then that point stays where it was on screen; zoom never goes below 10% or above 400%; fitting puts every card in view with a margin; and fitting one card centres it.
- AC-045 (FR-032): Given a map on screen, when a wheel event without a modifier arrives, then the map pans by its deltas and the page doesn't scroll; with Cmd or Ctrl, or a WebKit pinch gesture, it zooms about the pointer; a drag on empty canvas, or with Space held, pans, while a drag that starts on a card doesn't; arrow keys pan only while no card has focus; Cmd +, Cmd −, Cmd 0, and Shift 1 zoom in, zoom out, reset to 100%, and fit; and the zoom control shows the percentage and does the same.
- AC-046 (FR-032): Given a map opened for the first time, then it's fitted. When it's panned and zoomed, then opened again, then it shows the same view. When it opens with `?focus=e3`, then e3's card is centred. When a card off screen takes focus, then it comes into view. With reduced motion, zoom changes have no transition.
- AC-047 (FR-033): Given e2 waiting on you in workspace or-notes, when Waiting on you renders, then e2's item links to `/w/or-notes/entry/e2` by way of `/w/or-notes/map?focus=e2` and has a copy link; a child's item goes by way of its parent's own map; following the item opens the map and then the entry; and entry detail's "Show on map" links to the map centred on its card. Cmd+[ and Esc on an entry's page go back, Esc doesn't while a menu is open, and nothing goes back from the first page.
- AC-048 (FR-034, FR-035): Given e12 opened from its item, when Back returns to the item's page, then the item is highlighted, its link has focus, "Back to e12, <title>" is announced, and the page shrinks into the item; with reduced motion, nothing animates and the item is still highlighted and focused.
- AC-049 (FR-035): Given a highlighted place, when 1.5 seconds pass, then the highlight is gone; and a place is found only in the live page, never in the copy of the page left behind.
- AC-050 (FR-033): Given two pages visited and Back to the first, then Forward is available; when a filter replaces the page, then it still is; when a link opens another page, then Forward is gone and Back is available. Both controls always render, disabled when unavailable.
- AC-051 (FR-036): Given this build, when Settings opens, then Check now, Update app, and Update CLI are disabled and described by the reason updates aren't available; the automatic-check switch shows the shared setting, and switching it off writes it off in the data folder's settings file without touching the database; the skill's content hash and acknowledgement show; an out-of-date per-project copy is listed with its workspace; About names the MIT licence, the repository, and the data folder; and Reveal in Finder asks the app to show the data folder.
- AC-053 (FR-038): Given pages visited, then Back and Forward go through them, are dimmed when there's nowhere to go, and name where they go in their tooltips; Cmd+[ and Cmd+] do the same; a new page after Back drops what was ahead. Given a list scrolled down and a map panned and zoomed, when Back returns to each, then the list's scroll and the map's pan and zoom are as they were, even when the map's address centres a card. The app menu's Settings… opens Settings, and About OR Notes opens it scrolled to About.
- AC-054 (FR-038): Given e50 inside e4 inside e1, when e50's map or detail opens, including from a link straight to it, then the breadcrumb is the workspace, Map, e1, e4, and e50; Map opens the workspace map centred on e1 with e1 highlighted, and e4 opens e4's map with e50's card highlighted. A breadcrumb of more than four crumbs shows the first and the last two, with the rest in a "…" menu that lists them as links and closes with Esc. An entry's own map shows the map glyph and its entry in its header.
- AC-055 (FR-039): Given a map on a fresh machine, then its key is closed; the Key button opens it and remembers that, and Esc or a click on the canvas closes it. When the canvas takes focus by Shift-Tab, then its ring shows, and a pointer press inside hides it while focus stays; focused by a click, it shows none. The dot grid is 24 px apart at 100% and at 25%, where every 4th dot shows, is gone at 10%, and moves with a pan.
- AC-056 (FR-040): Given e3 waiting on the human two levels inside e1, with a done descendant, open fog on a descendant, a descendant blocked by e3, a deleted descendant waiting on the human, and a descendant in a deleted session waiting on the human, when the core's roll-ups are read, then e1's names e3 alone as waiting, counts its four live descendants with one done, one open fog, and one blocked, and an entry with nothing inside has none. The app's map and entries commands carry each entry's roll-up, null when it has none.
- AC-057 (FR-040): Given an in-progress card with one entry waiting on you inside, then it keeps "In progress" and shows the waiting count in the accent beside it, and its map mark shows done of total inside; pressing the count lists each waiting entry, linking to it through the map it's in and marked as its place, and Esc closes the list. A Kanban card shows the count without a list, naming each in its tooltip. Each lineage crumb shows its waiting count, and the "…" shows the folded levels'.
- AC-058 (FR-041): Given a workspace last shown as the list, when Waiting on you or a roll-up's waiting list opens an entry, then it goes through the list, so Back lands on the entry's row; when the list shows e7's children (`?parent=e7`), then the breadcrumb is the workspace, List, e7's parents, and e7, each parent opening its children's list; a row's parent label and a parent row's done of total open those levels; and Kanban cards are places.
- AC-059 (FR-042): Given an action with nothing else on screen, when it happens, then a toast says it and the polite live region announces it; it's gone after 2 seconds, stays while the pointer rests on it, and goes when dismissed; a third toast pushes out the oldest, leaving two; a failure shows in the error style and stays; with reduced motion it shows at once. Copy link says "Link copied", refresh says "Up to date", installing the skill and turning the update check off say so, and a reference that can't open, or a link that can't be copied, gives the reason.
- AC-060 (FR-043): Given the map, the list, and Kanban at 1440, 1100, and 900 px, then no filter row scrolls sideways or shows a scroll bar; at 1100 and 900 it wraps onto a second line with its toggles at the right; at 900 the list's titles stay readable without Workflow and Session; and the app defines no custom scroll bar styles.
- AC-061 (FR-044): Given the built bundle, then its `Info.plist` holds the product name as `CFBundleName` and `CFBundleDisplayName`, the identifier, the workspace's version as `CFBundleShortVersionString` and `CFBundleVersion`, `NSHumanReadableCopyright` equal to `LICENSE`'s holder and year, `public.app-category.developer-tools`, `LSMinimumSystemVersion` 13.0, and the `ornotes` URL scheme; and a test fails if the config sets its own version, a copyright other than `LICENSE`'s, a window title other than the product name, another category, another minimum macOS, or another scheme.
- AC-062 (FR-045): Given the owner's pick among the three concepts, then the repository holds the 1024 px master, the bundle's `.icns` and PNG set come from it through `pnpm tauri icon`, the built bundle shows the icon in the Dock and Finder at every size from 16 px, and on macOS 26 and later its dark variant shows in dark mode.
- AC-063 (FR-046): Given the Add a project page, when the harness, the repository path, the session name, or the repository rule changes, then the prompt shown is the core's text for those options, and Copy prompt puts exactly that text on the clipboard with a "Prompt copied" toast, announced; every option and Copy prompt work by keyboard; the core's text, unit-tested for each harness, names the CLI, its version, and the product from one place and gives each step's command and success; and the `setup_prompt` command reads and writes nothing.
- AC-052 (FR-037): Given the release switch off, when a check runs by hand or on schedule, through the core or the app's command, then no release source is asked and nothing is written. Given it on, in a test, a check by hand asks once and records the release and the time; with the switch off in settings, or an automatic check less than a day after the last, nothing is asked. A missing settings file reads as the defaults, a file from an older version keeps its fields, and one that isn't JSON is refused naming the file. A newer release needs one acknowledgement, and a later one needs its own.

## Dependencies

- **Cadre tracks:** none declared. The `cli-proof-of-concept` track is archived. What this track relies on from it is now in `main` and in lasting docs: ADRs 0002 to 0004, `.cadre/guidelines.md`, and the `core-invariant-guards` pattern.
- **Track `strict-cli` (#26, PR #27), a code dependency rather than a declared Cadre one:** it adds schema version 3 with human notes and fog resolutions, `ornotes link entry <entry> --human-note`, the human-note reference form, soft-removed instructions, and the skill gate and `skills ack`, and it changes `ornotes-core` and the skill code that Phases 2 and 3 build on. Phases 2 and 3 start only after it merges into `main`, and Phase 2 first merges `main` into this branch. Phases 1 and 4 don't touch `ornotes-core` or the skill code, so they can run before it lands; Phase 1's command contract follows `strict-cli`'s approved specification and is corrected in Phase 2 if the merged code differs. It isn't declared as a Cadre track dependency, because that would hold Phases 1 and 4 too.
- **Code:** `crates/ornotes-core` for every read, through Tauri commands: `store`, `workspace`, `session`, `entry`, `map`, `fog`, `instruction`, `workflow_reference`, `reference`, and `version`. The track adds a read-only open, overview and activity reads, human-note reads, the instruction reference, and the skill module to the core. The `ornotes` CLI moves its skill code onto the core and gains `skills remove` and `link instruction`.
- **Docs:** ADR 0002 (identifier, schema), ADR 0003 (references, which deep links and filters use, and which gains the instruction form), and ADR 0004 (the CLI contract, which `skills remove` and `link instruction` extend compatibly). Track `strict-cli` writes ADRs 0005 and 0006, so this track's ADRs are 0007 to 0009.
- **Tooling:** the asdf tooling (`.tool-versions` and `scripts/bootstrap.sh`) merged in PR #23, and this track's branch has merged `main` since.
- **Libraries, all inside the approved stack, none opening network connections:**
  - Tauri 2 with its official `deep-link`, `clipboard-manager`, and `opener` plugins, and `@tauri-apps/api` and `@tauri-apps/cli`;
  - Svelte 5, SvelteKit 2, `@sveltejs/adapter-static`, and Vite;
  - `mdast-util-from-markdown` with the micromark and mdast GFM extensions, for Markdown syntax trees;
  - for tests: Vitest, `@testing-library/svelte`, `@testing-library/user-event`, jsdom, and axe-core;
  - for checks: ESLint with `eslint-plugin-svelte` and `typescript-eslint`, and Prettier with `prettier-plugin-svelte`;
  - bundled font files under a licence that allows bundling, such as the SIL Open Font License, chosen with the design pick.

## Additional Information

- **ADRs.** The track records three choices that are hard to reverse, numbered after the two that track `strict-cli` writes:
  - ADR 0007, the app's read-only boundary: the read-only connection, the command allow-list and capabilities, and the CSP;
  - ADR 0008, how live updates detect changes: polling `PRAGMA data_version` on a dedicated read-only connection every 250 ms and emitting one event, rather than watching files with FSEvents or polling a version counter; and the manual refresh as a fallback that re-reads without replacing them;
  - ADR 0009, deep links and app routes: registering the `ornotes` scheme through `tauri-plugin-deep-link`'s config, which macOS reads from the bundle's `Info.plist`; reading the launch URL with `get_current` and later ones with `on_open_url`; parsing with the core's `reference::parse`; the route each reference form maps to, including the human-note form; and the new instruction reference form, with an Amended note on ADR 0003.
- **Register entries.** Phase 1 records three owner decisions in `docs/product-decisions.md` under the `docs-governance` skill, each accepted on 2026-11-29: "Show instructions in the desktop app, read-only", "Keep the desktop app live, with a manual refresh", and "Design the desktop app functionally, with strict alignment". It updates the desktop section of `docs/product/overview.md`, which never listed instructions, for all three, and for human notes as the main content and hidden dismissed fog.
- **Interface between the backend and the front end.** Phase 1 writes the command names, arguments, result shapes, and events into `docs/design/desktop-app.md`, so the backend and the front end can be built in parallel. A Rust test and a TypeScript test pin the same command list.
- **Tests in Svelte.** `docs/development/writing-tests.md` gains a section on Given/When/Then in Vitest (`describe('Given …')`, `describe('When …')`, `it('Then …')`) and on Tauri-command tests.
- **Cadre context to refresh.** `.cadre/` changes only through Cadre. The track records these in a handoff for the refresh that follows it: `guidelines.md`'s commands for the new `task check` and `task fmt`; `tech-stack.md`'s added libraries; and `product.md`'s rendering target from NFR-005 in place of its open question. `AGENTS.md`'s "Check your work" section changes in the track itself.
- **Risks.**
  - `tauri::generate_context!` needs the built front end, so `task check` builds the front end before any cargo step.
  - Tauri's crates bring an HTTP client crate into `Cargo.lock` for Android and iOS. The owner decided on 2026-11-29 that this is allowed, because the rule is that OR Notes makes no network requests, not that no HTTP library is among its dependencies.
  - macOS opens deep links only for an installed bundle, so deep-link launch is checked by hand. Routing has tests through Open reference, which uses the same router.
  - A GUI app doesn't get the shell's `PATH` or `CLAUDE_CONFIG_DIR`, so the app finds the CLI with the login shell and uses `~/.claude` unless launched with the variable set.
  - Until the bundle ships, a CLI and an app at different versions each refresh the skill to their own version. Build both from the same commit.
  - Track `strict-cli` may change the shapes this track's command contract assumes. Phase 2 reconciles the contract with the merged code before any command depends on it.
  - In Tauri's webview, `Cmd+R` reloads the page by default; the app intercepts it so it refreshes data instead (FR-027).
  - `task app:dev` opens the person's real database; NFR-002's read-only connection is what keeps that safe, and AC-041 checks it by hand.
- **System prerequisite.** Tauri needs Xcode's command line tools, which asdf can't provide. `docs/development/desktop-app.md` names them.

## Dependent-track impact

- The release-and-updates track turns on the updates this track builds switched off (FR-037): it sets `ornotes_core::updates::ENABLED`, fills in the updater's endpoint and public key, connects the app's release source to the updater plugin, and adds `ornotes update` to the CLI on the same core module. It also puts the CLI on `PATH` from the bundle, and adds signing, notarisation, and GitHub Releases CI.
- A track that adds Codex to the skill install adds a Codex row to Settings' skill rows, which is built per harness.
- Any later track that lets the app change work must reverse "Keep the desktop app read-only for work" with the owner first, and then change ADR 0007 and the pinned command list.
- **A follow-up after track `strict-cli` lands:** the Instructions screen and tab can also show which instructions are pending acknowledgement for a session. It isn't in this track's scope. If `strict-cli` has merged when Phase 8 starts, the orchestrator decides whether to fold it in through a Cadre revise.
- Track `strict-cli` gives this track the data for human notes and dismissed fog; its spec names this track as the one that shows them to people.

## Out of scope

- **Release and updates (a later track):**
  - turning on the auto-updater and update checks, which this track builds switched off (FR-037);
  - putting the CLI on `PATH` from the bundle;
  - signing and notarisation;
  - GitHub Releases CI.

  These need a public repository and its releases, which the decisions put at the first release, and that timing is still open. They also need an Apple Developer account and CI secrets, which are owner decisions about money and services. Building the app first lets the orchestrator dogfood it from a local build while the repository stays private.
- **Always out:**
  - any write to sessions, entries, fog items, workflows, or instructions from the app;
  - notifications;
  - any network access in this track: the updater is built, but never runs while it's switched off;
  - Linux and Windows builds.
- **Out for now:**
  - installing the skill for Codex (a later CLI track);
  - an app-wide activity feed across workspaces;
  - a view type kept in references, since ADR 0003 has no such filter, and the dismissed-fog toggle kept in references, for the same reason;
  - session events, fog events, and the reasons `strict-cli` records, other than a dismissed fog item's reason (FR-026);
  - instructions pending acknowledgement (see Dependent-track impact);
  - changing an instruction from the app, which stays out with every other write (FR-003).

## Approval

Pending the owner's single approval of this specification and its plan.
