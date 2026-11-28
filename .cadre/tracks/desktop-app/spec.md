# Specification: Desktop app (read-only)

- Track: `desktop-app`
- Type: `feature`
- Revision: 1
- Status: proposed

## Goal and scope

Deliver the first release of the OR Notes desktop app: a live, read-only view of everything orchestrators track, for the people who run them. It delivers GitHub issue [#17](https://github.com/exaby73/or-notes/issues/17), "Desktop app (read-only)".

This spec builds on decisions it doesn't reopen: `docs/product-decisions.md`, especially "Keep the desktop app read-only for work", "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite" with its Svelte 5 and SvelteKit change, "Ship one bundle from GitHub Releases, macOS first", "Keep OR Notes offline-only and open source" with its changes, and "Install and update the skill from the CLI". It also follows the owner's decision that all project tooling comes through asdf, which a parallel pull request records with a root `.tool-versions` and `scripts/bootstrap.sh`. It follows `docs/product/overview.md#the-desktop-app`, `GLOSSARY.md`, ADRs 0001 to 0004, and `.cadre/product.md`, `.cadre/tech-stack.md`, and `.cadre/guidelines.md`. Code, screens, and docs use the glossary's terms.

In scope:

- **Scaffolding:** a Tauri 2 app with a SvelteKit front end under `apps/desktop`, the front end's checks in `task check`, and Svelte's official agent skills in `skills-lock.json`.
- **Views:** workspace cards; inside a workspace, a list grouped by status group (the default), the map, and an optional Kanban view, with the last view remembered; an activity feed; entry detail with versions and comparisons; and a Waiting on you section.
- **Navigation:** filters that live in references, copy-link everywhere, and opening `ornotes://` references.
- **Behaviour:** live updates when the CLI writes, and closing the window leaves the app running.
- **Management:** an About and settings screen showing the app, CLI, and skill versions, where a person installs, updates, or removes the skill.

The release itself (updater, PATH install, signing, and Releases CI) is a later track; see Out of scope.

The acceptance bar has two parts. First, agents can test the app without a person: component tests, plus Tauri-command tests against a temporary `ORNOTES_DATA_DIR`. Second, the orchestrator opens the app on its own real dogfood workspace and uses every view.

## Functional Requirements

### App and boundary

- FR-001: The app lives in `apps/desktop`, a SvelteKit project with its Tauri 2 shell in `apps/desktop/src-tauri`. The shell is a crate in the Cargo workspace, named `ornotes-desktop`. SvelteKit uses `@sveltejs/adapter-static` in SPA mode: `fallback: 'index.html'`, `ssr = false` in the root layout, and no prerendering. Its Tauri identifier is `com.exaby73.ornotes` ([ADR 0002](../../../docs/adr/0002-storage-location-and-schema-shape.md)) and its product name is "OR Notes". Its version is the Cargo workspace's, so the app, the CLI, and the skill share one number.
- FR-002: The front end gets data only by calling the app's Tauri commands, and those commands read through `ornotes-core`. The front end never opens the database. The app opens the database read-only: it never creates, migrates, or backs it up. When the database doesn't exist, the app says so and tells the person to run `ornotes init` in a repository. When it's at an older schema, the app asks the person to run any `ornotes` command to upgrade it. When it's at a newer schema, the app asks the person to update the app. When the database appears or is upgraded later, the app picks it up without a restart.
- FR-003: No command, control, or shortcut in the app changes a workspace, session, entry, fog item, workflow, or instruction. The app writes three things only: the skill copy, when the person installs, updates, or removes it (FR-020); its log file in the app-data folder; and its own per-machine view preferences (FR-008).

### Workspace list

- FR-004: The app opens on the workspace list, with one card per workspace. Cards are ordered most recently active first; a workspace with no activity sorts by when it was created. Each card shows the workspace's name, its repository path (or that it has none), its last activity (relative, with the exact time on hover), its number of open sessions, and its number of entries waiting on the human. Activating a card opens the workspace.

### Inside a workspace

- FR-005: A workspace's default view is its entries in a list grouped by status group: to do, in progress, waiting, then done, each group with its count. Each row shows the entry's ID, title, workflow and status, session, a needing-the-human mark, and its last change. As in `ornotes entry list`, done entries appear only with the `all` filter, and deleted entries only with the `deleted` filter.
- FR-006: The map view follows wayfinder-pane's layout. Each entry is a card. Its column is its depth: 0 with no "blocked by" link inside the map, otherwise 1 plus its deepest blocker's depth. Each lane is a row: the workspace map has one lane per session, and a session's or an entry's map has one. Arrows draw each "blocked by" link between two cards on the map. A blocker outside the shown map is named on the card instead.
  - A card's state comes from its status, first match wins: in the done group, done; needing the human, waiting on you; in progress; waiting; to do with every blocker done, ready; otherwise blocked. The state shows as text as well as colour.
  - Pointing at or focusing a card highlights its whole chain, upstream and downstream.
  - Fog items show at the end of their session's lane, or beside the card of the entry they attach to.
  - The workspace and session maps show top-level entries. A card for an entry with children or fog shows how many and opens that entry's own map. A breadcrumb leads back to the map it came from.
  - Activating any card also offers its entry detail.
- FR-007: The Kanban view has one column per status group, across workflows. When the workflow filter names one workflow, the columns are that workflow's statuses, in order. Cards are read-only: nothing can be dragged.
- FR-008: The app remembers on this machine the last view used in each workspace (list, map, or Kanban) and opens the workspace in it.
- FR-009: Filters: session, workflow, status group, status, needing the human, and text (title and body). The other filters that [ADR 0003](../../../docs/adr/0003-references-and-ids.md) defines, `parent`, `all`, and `deleted`, also work. Filters narrow the list and the Kanban view. On the map, entries that don't match are dimmed and keep their place. A workspace's filters are one-to-one with the ADR 0003 filtered-view reference, so copying the view's link and opening it later restores exactly those filters.
- FR-010: The workspace shows its sessions: by default the open ones, and the closed ones too when asked. Each shows its harness, last activity, unfinished-entry count, and fog count. Selecting a session sets the session filter.
- FR-011: The activity feed lists every version written in the workspace, newest first. Each item shows the entry's ID and title, the version number, the acting session, the time, and the fields that changed. The feed filters by session and loads more as the person scrolls, in pages of 100. Activating an item opens that version compared with the one before it.
- FR-012: Entry detail shows the entry's ID, title, workflow, status (with its group and any needing-the-human mark), session, parent, children, "blocked by" links, the entries it blocks, "related to" links, attached fog items, and when it was created and last changed. It renders the body as Markdown. A deleted entry is marked deleted.
- FR-013: Markdown is CommonMark plus GitHub-flavoured tables, task lists, strikethrough, and autolinks. Task-list checkboxes can't be ticked.
  - Raw HTML in a body shows as literal text, never interpreted.
  - Images are never loaded: each shows as a link with its alt text.
  - An `ornotes://` link opens in the app. An `http`, `https`, or `mailto` link opens in the person's default browser or mail app. Any other link shows as text.
- FR-014: Entry detail lists the entry's versions, with each one's number, time, acting session, and changed fields. Any version can be shown as the entry was then. Any two can be compared, the previous one by default, showing the changed fields and a line diff of the body, both computed by the core's `entry::diff`.
- FR-015: The Waiting on you section lists, across every workspace, the entries whose status needs the human, grouped by workspace and most recently changed first. Its count shows in the navigation.

### Links and references

- FR-016: Copy link is on every workspace card, session, entry, version, comparison, and filtered view. It copies the ADR 0003 reference, which the core builds. `Cmd+Shift+C` copies the reference of the current view. A visible and announced confirmation follows each copy.
- FR-017: The app registers the `ornotes` URL scheme. Opening a reference anywhere in macOS, for example with `open ornotes://…` or by clicking it in a terminal, launches the app or brings it forward, and shows what the reference names:
  - a workspace opens it in its remembered view;
  - a session opens its workspace filtered to that session;
  - an entry, a version, or a comparison opens that page;
  - a filtered view opens its workspace with those filters.
- FR-018: An "Open reference" field (`Cmd+L`) accepts a pasted reference and routes it the same way. A malformed reference, or one that names something that doesn't exist, shows a clear message and leaves the current view as it was.

### Behaviour

- FR-019: When any process commits a change to the database, the view on screen updates without the person doing anything. This covers cards, lists, the map, Kanban, the feed, entry detail, and Waiting on you counts. Scroll position, focus, and filters stay as they were. An entry that's deleted while it's on screen shows as deleted.
- FR-020: Closing the window hides it and leaves the app running, and live updates continue. Clicking the Dock icon, or opening a reference, shows the window again. Quitting (`Cmd+Q` or the app menu) exits.

### Management

- FR-021: The About and settings screen shows the app's version, the `ornotes` CLI's version and path, and the skill's status. When no CLI is found, it says so. The CLI is found with the person's login shell, which GUI apps on macOS otherwise lack, and its version is read with `ornotes --version`, which touches neither the database nor the skill. The skill's status covers Claude Code's global skill folder: its path, whether it's installed, and its installed version. The screen points out when any of the three versions differ.
- FR-022: The same screen installs the skill when it's absent, updates it when its version differs from the app's, and removes it, after a confirmation. The app and the CLI share one implementation of these rules in `ornotes-core`: a copy is never written through a symbolic link, never inside a repository, and never created except by an install. The CLI gains `ornotes skills remove`, so the two can do the same things.

## Non-Functional Requirements

- NFR-001 (offline): the app makes no network connection.
  - Its content security policy allows only the app's own assets and Tauri's IPC.
  - Its capabilities grant no plugin that reaches the network.
  - The front end's code calls no `fetch`, `XMLHttpRequest`, `WebSocket`, or `EventSource`, which ESLint enforces.
  - A test pins the CSP's origins and fails on any remote origin, per `docs/development/writing-tests.md`.
  - The CLI's existing check that `Cargo.lock` names no HTTP client crate still passes with the app in the workspace.
- NFR-002 (read-only, enforced in three layers):
  1. The app's connection opens SQLite with `SQLITE_OPEN_READ_ONLY` and `PRAGMA query_only`.
  2. `tauri_build`'s app manifest limits the app's commands to an allow-list, and the capability file grants exactly those commands. The only plugin permissions are event listening, deep links' `get-current`, the clipboard's `write-text`, and the opener's URL opening for `http`, `https`, and `mailto`. A test pins both lists exactly, so any addition needs review.
  3. No view offers a control that changes a session or an entry, which a component test checks.
- NFR-003 (no raw HTML): Markdown renders from a syntax tree into Svelte components. No component uses `{@html}`, which ESLint's `svelte/no-at-html-tags` rule enforces as an error. Tests cover bodies holding `<script>`, `<img onerror>`, an `<iframe>`, and a `javascript:` link.
- NFR-004 (live-update latency): a change committed by the CLI shows on screen within 1 second. While the app runs, change detection costs at most one `PRAGMA data_version` query every 250 ms, on a background thread.
- NFR-005 (rendering size): this proposes the target `.cadre/product.md` leaves open. The reference workspace has 1,000 entries, 10,000 versions, and 20 sessions, and one session holds 200 top-level entries.
  - With a release build, each read command averages under 50 ms, which `task bench` measures.
  - Opening the workspace shows its list within 1 second.
  - A filter change updates the list within 200 ms.
  - That session's map renders and highlights chains without visible lag, checked by hand against a seeded workspace.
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

## Acceptance Criteria

Each criterion names the requirements it covers. Rust tests set `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` to temporary folders and seed data through `ornotes-core`. Front-end tests mock Tauri's IPC.

- AC-001 (FR-001, NFR-008, NFR-011): Given a fresh checkout, when `task check` runs, then it installs the front end from the frozen lockfile and passes Prettier's check, ESLint, `svelte-check`, Vitest, the front-end build, `cargo fmt --check`, clippy, and every Rust test, including those of `ornotes-desktop`.
- AC-002 (FR-002): Given no database in the data folder, when the app's workspace command runs, then it reports that there's no database and the folder still holds no database file. Given a database at an older schema, when the app opens it, then it reports the schema mismatch, and the file's schema version and bytes are unchanged with no backup written.
- AC-003 (FR-002, FR-019): Given the app started with no database, when the core creates one and adds a workspace, then a data-changed event fires and the workspace list command returns that workspace.
- AC-004 (FR-003, NFR-002): Given a seeded database, when every registered app command runs with valid arguments, except the skill commands, then the database's `data_version`, row counts, and newest version ID are unchanged. And when the app's connection tries to write, then SQLite refuses with a read-only error.
- AC-005 (NFR-002): Given the app's build manifest and capability files, then the registered commands and the granted permissions each equal a pinned list. The test says that an addition needs review, because the list enforces the read-only decision.
- AC-006 (NFR-002): Given each view rendered with seeded data, then it holds no control whose action would change a session or an entry. Its only actions are navigating, filtering, switching views, copying links, and opening references.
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
- AC-024 (FR-021): Given `CLAUDE_CONFIG_DIR` naming a folder with the skill installed at an older version, and an `ornotes` executable that reports a version, when the About command runs, then it reports the app's version, the CLI's version and path, and the skill's path and installed version, and it marks the versions as different. Given no CLI, it reports none found.
- AC-025 (FR-022): Given no installed skill, when install runs, then the copy holds the embedded skill with the app's version marker. When update runs on an older copy, then the marker shows the app's version. When remove runs, then the copy is gone. When the skill folder is a symbolic link, then install and remove refuse and leave the link alone. `ornotes skills remove` behaves the same, and the CLI's pinned contract lists it.
- AC-026 (NFR-001): Given `tauri.conf.json` and the capability files, then the CSP names no remote origin and no granted permission reaches the network. ESLint fails on a `fetch` call in the front end. `Cargo.lock` names no HTTP client crate.
- AC-027 (NFR-005): Given a release build and the reference workspace of NFR-005, when `task bench` times the app's read commands, then each averages under 50 ms.
- AC-028 (NFR-006): Given each view rendered with seeded data, when axe-core runs, then it reports no violations. Every interactive element can be reached with Tab and used with Enter or Space. Every declared text and background token pair has a contrast ratio of at least 4.5:1 in both themes.
- AC-029 (NFR-011, fresh machine): Given a fresh clone on a Mac with only asdf, Git, and Xcode's command line tools, when the person runs `scripts/bootstrap.sh`, `task setup`, and `task check`, then every step succeeds and `task check` runs the app's checks. No tool is installed globally outside asdf and pnpm.
- AC-030 (all, final, manual): Given a release `.app` built from the track's branch with `pnpm tauri build --bundles app` and copied into `/Applications`, when the orchestrator opens it on its own real dogfood workspace, then it uses every view:
  - the workspace cards;
  - the list, map (with a drill-down and a chain highlight), and Kanban views;
  - every filter, and a copied filtered-view link opened again;
  - the activity feed;
  - an entry's detail, a past version, and a comparison;
  - Waiting on you.

  It also checks that:
  - `open ornotes://<workspace>/entry/<entry>` lands on the entry;
  - an `ornotes` write appears within a second;
  - closing the window keeps the app running and the Dock icon brings it back;
  - the About screen reports the real versions. Install and remove are exercised by launching the app's binary with `CLAUDE_CONFIG_DIR` set to a temporary folder, so the real skill copy isn't touched.

  Nothing in the real database changes.

## Dependencies

- **Cadre tracks:** none declared. The `cli-proof-of-concept` track is archived. What this track relies on from it is now in `main` and in lasting docs: ADRs 0002 to 0004, `.cadre/guidelines.md`, and the `core-invariant-guards` pattern.
- **Code:** `crates/ornotes-core` for every read, through Tauri commands: `store`, `workspace`, `session`, `entry`, `map`, `fog`, `reference`, and `version`. The track adds a read-only open, overview and activity reads, and the skill module to the core. The `ornotes` CLI moves its skill code onto the core and gains `skills remove`.
- **Docs:** ADR 0002 (identifier, schema), ADR 0003 (references, which deep links and filters use), and ADR 0004 (the CLI contract, which `skills remove` extends compatibly).
- **Tooling:** the parallel pull request that adds `.tool-versions` (Rust, Task, Node.js LTS, pnpm) and `scripts/bootstrap.sh` must merge before Phase 1 starts. This track's branch rebases onto it.
- **Libraries, all inside the approved stack, none opening network connections:**
  - Tauri 2 with its official `deep-link`, `clipboard-manager`, and `opener` plugins, and `@tauri-apps/api` and `@tauri-apps/cli`;
  - Svelte 5, SvelteKit 2, `@sveltejs/adapter-static`, and Vite;
  - `mdast-util-from-markdown` with the micromark and mdast GFM extensions, for Markdown syntax trees;
  - for tests: Vitest, `@testing-library/svelte`, `@testing-library/user-event`, jsdom, and axe-core;
  - for checks: ESLint with `eslint-plugin-svelte` and `typescript-eslint`, and Prettier with `prettier-plugin-svelte`.

## Additional Information

- **ADRs.** The track records three choices that are hard to reverse:
  - ADR 0005, the app's read-only boundary: the read-only connection, the command allow-list and capabilities, and the CSP;
  - ADR 0006, how live updates detect changes: polling `PRAGMA data_version` on a dedicated read-only connection every 250 ms and emitting one event, rather than watching files with FSEvents or polling a version counter;
  - ADR 0007, deep links and app routes: registering the `ornotes` scheme through `tauri-plugin-deep-link`'s config, which macOS reads from the bundle's `Info.plist`; reading the launch URL with `get_current` and later ones with `on_open_url`; parsing with the core's `reference::parse`; and the route each reference form maps to.
- **Interface between the backend and the front end.** Phase 1 writes the command names, arguments, result shapes, and events into `docs/design/desktop-app.md`, so the backend and the front end can be built in parallel. A Rust test and a TypeScript test pin the same command list.
- **Tests in Svelte.** `docs/development/writing-tests.md` gains a section on Given/When/Then in Vitest (`describe('Given …')`, `describe('When …')`, `it('Then …')`) and on Tauri-command tests.
- **Cadre context to refresh.** `.cadre/` changes only through Cadre. The track records these in a handoff for the refresh that follows it: `guidelines.md`'s commands for the new `task check` and `task fmt`; `tech-stack.md`'s added libraries; and `product.md`'s rendering target from NFR-005 in place of its open question. `AGENTS.md`'s "Check your work" section changes in the track itself.
- **Risks.**
  - `tauri::generate_context!` needs the built front end, so `task check` builds the front end before any cargo step.
  - If Tauri's crates bring an HTTP client crate into `Cargo.lock`, the offline check fails. The track then brings it to the owner, and doesn't weaken the check.
  - macOS opens deep links only for an installed bundle, so deep-link launch is checked by hand. Routing has tests through Open reference, which uses the same router.
  - A GUI app doesn't get the shell's `PATH` or `CLAUDE_CONFIG_DIR`, so the app finds the CLI with the login shell and uses `~/.claude` unless launched with the variable set.
  - Until the bundle ships, a CLI and an app at different versions each refresh the skill to their own version. Build both from the same commit.
- **System prerequisite.** Tauri needs Xcode's command line tools, which asdf can't provide. `docs/development/desktop-app.md` names them.

## Dependent-track impact

- The release-and-updates track adds Tauri's updater, with the release endpoint as the CSP's only remote origin, and changes the offline tests to allow exactly that origin. It also adds the update-check setting, shared with the CLI, to the About screen, puts the CLI on `PATH` from the bundle, and adds signing, notarisation, and GitHub Releases CI.
- A track that adds Codex to the skill install adds a Codex row to the About screen's skill section, which is built per harness.
- Any later track that lets the app change work must reverse "Keep the desktop app read-only for work" with the owner first, and then change ADR 0005 and the pinned command list.

## Out of scope

- **Release and updates (a later track):**
  - the auto-updater, update checks, and the update-check setting;
  - putting the CLI on `PATH` from the bundle;
  - signing and notarisation;
  - GitHub Releases CI.

  These need a public repository and its releases, which the decisions put at the first release, and that timing is still open. They also need an Apple Developer account and CI secrets, which are owner decisions about money and services. Building the app first lets the orchestrator dogfood it from a local build while the repository stays private.
- **Always out:**
  - any write to sessions, entries, fog items, workflows, or instructions from the app;
  - notifications;
  - any network access, including the future updater's, in this track;
  - Linux and Windows builds.
- **Out for now:**
  - installing the skill for Codex, and warning about older copies inside projects (a later CLI track);
  - an app-wide activity feed across workspaces;
  - a view type kept in references, since ADR 0003 has no such filter.

## Approval

Pending the owner's single approval of this specification and its plan.
