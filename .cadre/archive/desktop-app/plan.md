# Plan: Desktop app (read-only)

- Track: `desktop-app`
- Spec revision: 14
- Plan revision: 17
- Status: approved

Phase 1 lays the foundation. Two lines then run in parallel: the Rust line (Phase 2, then Phase 3) and the front-end foundation (Phase 4), which builds against the command contract that Phase 1 writes in `docs/design/desktop-app.md`, with Tauri's IPC mocked.

- **The Rust line waits for track `strict-cli`:** Phase 2 starts only after `strict-cli` (#26, PR #27) merges into `main`, because it changes `ornotes-core` and the skill code that Phases 2 and 3 build on. Phase 2's first task merges `main` and reconciles the command contract with the merged code.
- **The front-end line waits for the design pick:** Phase 4 starts only after the orchestrator sends the owner's pick among the three prototype treatments (NFR-012), including in Autonomous mode, where this is a pause for an external prerequisite. Phase 4 ends with the owner's first look at the visual design (T4.7): the views in Phases 5 to 8 wait until the owner approves the look.
- **`task app:dev`** exists from Phase 1 and opens the owner's real database read-only once Phase 3's commands exist; Phase 4's verification barrier waits for Phase 3 to be integrated, so the command works on the real database by the end of Phase 4 (NFR-013).

Once Phase 4's build tasks (T4.1 to T4.7) are done, Phases 5, 6, 7, and 8 run in parallel. They're declared on P1 because a phase dependency would also wait for Phase 4's own manual verification, which needs Phase 3; their code builds on Phase 4's completed client, navigation, preferences, and shell. They're built and tested against the command contract through the typed API client and the dev-only fixture backend, whose data keeps the contract's shapes exactly, so swapping in the real commands in Phase 3 changes no view code. Each of them owns its own routes and components, and they share only the API client, the navigation model, the view preferences, and the workspace shell from Phase 4. Each phase's User Manual Verification runs in `task app:dev` against the read-only database, so, like T4.8, it waits for Phase 3 to be integrated. Phase 9 hardens and hands off.

Rules for every phase:

- Every test follows `docs/development/writing-tests.md` and the `gwt-tester` skill.
- Every Svelte component passes `svelte-autofixer` with no issues or suggestions.
- Every UI task loads the `impeccable` skill and follows its design rules and craft floor, but not its direction interview, and keeps NFR-012's alignment: one spacing scale, shared edges and baselines, columns that line up across rows, and tabular numerals.
- Node.js and pnpm come from `.tool-versions` through asdf, and nothing is installed globally.
- Every phase ends with `task check` passing on its merged tree.

## Phase 1: Scaffold, checks, architecture records, and product docs

- Phase dependencies: none

### Outcome

When this phase is done:

- the Tauri 2 and SvelteKit app builds and starts with `task app:dev`;
- `task check` runs the front end's checks and the Rust checks;
- Svelte's agent skills are pinned;
- ADRs 0007 to 0009 and the command contract are written before any code depends on them;
- the register and the overview record the read-only instructions views.

Manual verification: on this branch, `scripts/bootstrap.sh`, `task setup`, and `task check` pass, and `task app:dev` opens an empty OR Notes window. The ADRs and the design doc agree with the spec and are listed in `docs/adr/README.md` and `docs/README.md`, and the register entry and the overview agree with the spec.

- [x] T1.1 On this branch, which has merged `main` with the asdf tooling, scaffold `apps/desktop`: <!-- commit: c2e6e4b -->
  - a SvelteKit project in TypeScript, with Svelte 5 and `@sveltejs/adapter-static` in SPA mode (`fallback: 'index.html'`, `ssr = false`, no prerendering);
  - `apps/desktop/src-tauri`, added to the Cargo workspace as the `ornotes-desktop` crate, with identifier `com.exaby73.ornotes`, product name "OR Notes", the workspace version, and macOS-only bundle settings;
  - `@tauri-apps/cli` as a devDependency, run as `pnpm tauri`;
  - `task app:dev`, which installs the front end from the frozen lockfile and runs `pnpm tauri dev` without setting `ORNOTES_DATA_DIR`;
  - a committed `pnpm-lock.yaml`, with `node_modules`, `.svelte-kit`, and `build` ignored;
  - one smoke test each in Vitest and Rust;
  - the removal of the CLI's test that `Cargo.lock` names no HTTP client crate, which Tauri's mobile dependencies fail, and a Changed note on "Keep OR Notes offline-only and open source" in `docs/product-decisions.md` that an HTTP library among the dependencies is allowed and only network requests are forbidden (owner decision of 2026-11-29) (FR-001, NFR-001, NFR-010, NFR-011, NFR-013).
  - Task dependencies: none
  - Commit group: scaffold
- [x] T1.2 Add the front end's checks: <!-- commit: e71555c -->
  - Prettier with `prettier-plugin-svelte`, and a `.prettierignore` that excludes `.cadre/`;
  - ESLint with `eslint-plugin-svelte` and `typescript-eslint`, where `svelte/no-at-html-tags` is an error, and `no-restricted-globals` and `no-restricted-syntax` ban `fetch`, `XMLHttpRequest`, `WebSocket`, and `EventSource`;
  - `svelte-check`;
  - Vitest with jsdom and `@testing-library/svelte`.

  Extend `task check` to run `pnpm install --frozen-lockfile`, Prettier's check, ESLint, `svelte-check`, Vitest, and the front-end build before the cargo steps, and `task fmt` to run Prettier. Update `AGENTS.md`'s "Check your work" section and check that `readlink CLAUDE.md` still prints `AGENTS.md` (NFR-001, NFR-003, NFR-008, AC-001).
  - Task dependencies: T1.1
  - Commit group: checks
- [x] T1.3 Read the sources of `svelte-code-writer` and `svelte-core-bestpractices` in `sveltejs/ai-tools`, install them for Claude Code and Codex as `docs/development/manage-agent-skills.md` says, and commit `skills-lock.json`. <!-- commit: 788517a -->
  - Task dependencies: none
  - Commit group: svelte-skills
- [x] T1.4 Write ADR 0007, the app's read-only boundary: <!-- commit: 5ff4e07 -->
  - the connection opened with `SQLITE_OPEN_READ_ONLY` and `PRAGMA query_only`, never creating, migrating, or backing up the database;
  - the command allow-list through `tauri_build`'s `AppManifest::commands`, and the capability file;
  - the exact plugin permissions;
  - the CSP, which allows only the app's assets and IPC, with bundled fonts;
  - why the skill commands are the only writing commands, and why instructions stay read-only (NFR-001, NFR-002, FR-030).
  - Task dependencies: none
  - Commit group: adrs
- [x] T1.5 Write ADR 0008, live-update detection: a background thread polls `PRAGMA data_version` on a dedicated read-only connection every 250 ms and notices when the database appears, and the app emits one `data-changed` event that makes the visible view fetch again. Record FSEvents file watching and polling the newest version ID as the options considered, and the manual refresh as a fallback that re-reads the view without replacing live updates (NFR-004, FR-027). <!-- commit: 5ff4e07 -->
  - Task dependencies: none
  - Commit group: adrs
- [x] T1.6 Write ADR 0009, deep links and app routes: <!-- commit: 5ff4e07 -->
  - the `ornotes` scheme in `plugins.deep-link.desktop.schemes`, which macOS reads from the bundle's `Info.plist`;
  - `get_current` at launch and `on_open_url` while running;
  - parsing with the core's `reference::parse`;
  - the app route for every ADR 0003 form, including `strict-cli`'s human-note form;
  - the instruction reference form, which can't be mistaken for a workspace reference, with an Amended note on ADR 0003;
  - the Open reference field sharing that router.

  List ADRs 0007 to 0009 in `docs/adr/README.md` (FR-017, FR-018, FR-025, FR-030).
  - Task dependencies: T1.4, T1.5
  - Commit group: adrs
- [x] T1.7 Write `docs/design/desktop-app.md`: the app's structure, routes, each command's name, arguments, and result shape (including the human-note, instruction, and workflow-reference reads, and fog with its resolution, following `strict-cli`'s approved specification), the error shape, and the events, as the contract the backend and the front end build to. Write `docs/development/desktop-app.md`: the asdf prerequisites plus Xcode's command line tools, `task app:dev` on the real database and running against a temporary `ORNOTES_DATA_DIR`, checking, building a bundle, and testing deep links from `/Applications`. Add a Vitest and Tauri-command section to `docs/development/writing-tests.md`, and list the new docs in `docs/README.md` (NFR-013). <!-- commit: 9dcf2d7 -->
  - Task dependencies: T1.6
  - Commit group: app-docs
- [x] T1.8 Following the `docs-governance` skill, record three owner decisions in `docs/product-decisions.md`, each accepted on 2026-11-29: <!-- commit: 182adbf -->
  - "Show instructions in the desktop app, read-only": the machine-level Instructions screen and the workspace's Instructions tab, each instruction with its text, cadence, ID, and copy link; the app changes no instruction, and a person asks an agent to.
  - "Keep the desktop app live, with a manual refresh": every new entry and every change shows with no refresh, which is the owner's own requirement, confirmed on 2026-11-29; a toolbar refresh button and `Cmd+R` re-read the current view as a fallback, with brief, quiet feedback, and never replace live updates.
  - "Design the desktop app functionally, with strict alignment": functional, clean, and uncluttered, minimal but not stark; the owner is pedantic about alignment and UI principles; the `impeccable` skill's design rules guide it, without its direction interview; prototypes come first, and the owner's pick becomes the brief.

  Update the desktop section of `docs/product/overview.md`, which never listed instructions, for all three: the Instructions screen and tab, read-only; live updates with the manual refresh beside them; and the functional design with strict alignment. It also describes human notes as the main content with the agent's notes collapsed, and dismissed fog hidden by default behind a toggle (FR-023, FR-026, FR-027, FR-028, FR-029, FR-030, NFR-012).
  - Task dependencies: none
  - Commit group: product-docs
- [x] T1.9 User Manual Verification <!-- commit: e71555c -->

- Phase completion commit: `e71555c`

## Phase 2: Core reads, read-only store, and shared skill rules

- Phase dependencies: P1

### Outcome

When this phase is done:

- this branch has track `strict-cli`'s code, and the command contract matches it;
- the core can open the database read-only and report whether it's missing or at another schema;
- it serves the overview, activity, Waiting on you, human-note, and instruction reads the app needs, and builds and parses the instruction reference;
- it owns the skill rules, which the CLI now uses, and the CLI gains `skills remove` and `link instruction`.

Manual verification: core and CLI tests show the read-only open refusing writes and leaving a missing or older database untouched, workspace cards with correct counts and order, a paged activity feed, Waiting on you across workspaces, human notes now and as of a version with their diff, instructions grouped by layer and harness, `ornotes link instruction` and `ornotes show` of it, and `ornotes skills install`, `status`, and `remove` working against a temporary `CLAUDE_CONFIG_DIR`.

- [x] T2.1 Once track `strict-cli` has merged into `main`, merge `main` into this branch, run `scripts/bootstrap.sh`, `task setup`, and `task check`, and commit any `skills-lock.json` change. Reconcile `docs/design/desktop-app.md`'s contract with the merged code: human notes, fog resolutions, removed instructions, the skill gate and `skills ack`, and schema version 3 (spec Dependencies). <!-- commit: 936d3ca -->
  - Task dependencies: none
  - Commit group: strict-cli-catch-up
- [x] T2.2 Add the core's read-only open, which returns missing, ready, or a schema mismatch (older or newer) without creating, migrating, or backing up anything. The connection is opened read-only with `query_only`, and a `data_version` read is exposed. Tests cover each outcome, a refused write, and unchanged bytes (FR-002, NFR-002, AC-002). <!-- commit: caf71e0 -->
  - Task dependencies: T2.1
  - Commit group: read-only-store
- [x] T2.3 Add the core's overview reads in a new module: <!-- commit: 4ab7c85 -->
  - workspace cards: last activity, open-session count, waiting-on-you count, in FR-004's order;
  - Waiting on you across workspaces;
  - the workspace's activity feed: versions newest first, filtered by session, with a cursor on the version ID and pages of 100;
  - the entries a given entry blocks;
  - open fog counts per session;
  - a session's log lines, newest first, in pages of 100 with a cursor, each with the entries it names.

  Each read has Given/When/Then tests (FR-004, FR-010, FR-011, FR-012, FR-015, FR-026, FR-031, AC-043).
  - Task dependencies: T2.1
  - Commit group: overview-reads
- [x] T2.4 Add the core's human-note reads for the app, reusing what `strict-cli` added: an entry's human note now or as of a version, and a line diff of the note between two versions. Check that the reads the app shares with the CLI carry `has_human_note` and never the note's text. Each read has Given/When/Then tests (FR-014, FR-024, AC-033). <!-- commit: 1dfeee5 -->
  - Task dependencies: T2.1
  - Commit group: human-note-reads
- [x] T2.5 Add the instruction reads and reference: <!-- commit: 117b0e3 -->
  - the machine's instructions, global then harness instructions grouped by harness, and a workspace's instructions, each with its text, cadence, and ID, leaving out removed instructions;
  - the workspace's generated workflow reference as data: statuses in order with groups and needing-the-human marks, and transitions;
  - the instruction reference form from ADR 0009 in the core's `reference` module, built and parsed;
  - `ornotes link instruction <instruction>` and `ornotes show` of the reference, with their JSON shapes, the pinned contract entries, and `docs/development/cli.md`.

  Each has Given/When/Then tests (FR-028, FR-029, FR-030, AC-037, AC-038, AC-039).
  - Task dependencies: T2.1
  - Commit group: instruction-reads
- [x] T2.6 Move the skill code into an `ornotes_core::skill` module, keeping `strict-cli`'s skill gate and `skills ack`, and make the CLI use it with no change to its behaviour. The module embeds `skills/ornotes/SKILL.md` and covers the path, contents, version marker, status, write, refresh, and a new remove that refuses symbolic links. Add `ornotes skills remove`, its JSON shape, the pinned contract entry, and the skill's mention of it, and update `docs/development/cli.md`, following the `core-invariant-guards` pattern so both adapters refuse the same way (FR-022, AC-025). <!-- commit: b4511eb -->
  - Task dependencies: T2.1
  - Commit group: skill-core
- [x] T2.7 User Manual Verification <!-- commit: b4511eb -->

- Phase completion commit: `b4511eb`

## Phase 3: App backend: commands, boundary, live updates, deep links, and window

- Phase dependencies: P2

### Outcome

When this phase is done:

- `ornotes-desktop` serves every command in the design doc's contract over the read-only store;
- the allow-list, capabilities, and CSP are enforced and pinned;
- the app emits data-changed events and routes deep links;
- closing the window hides it;
- `task app:dev` opens the real database read-only.

Manual verification: Rust tests pass against temporary data folders. In `task app:dev`, the window hides on close and returns from the Dock, an `ornotes` write logs a data-changed event within a second, and the owner's real database is unchanged after browsing (AC-041).

- [x] T3.1 Implement the command layer in `ornotes-desktop`: <!-- commit: 35678b5 -->
  - plain functions over an app state holding the read-only store, reopened when the database appears or its schema changes;
  - Tauri command wrappers for every command in the design doc: workspaces, Waiting on you, a workspace with its sessions and workflows, the entry list with ADR 0003 filters, the map with each fog item's resolution, an entry, its human note now or at a version, history, a version, a comparison with the human note's diff, activity, a session's log, the machine's instructions, a workspace's instructions and workflow reference, building and resolving references, app and CLI versions (the CLI found through the login shell with a timeout), and skill status, install, update, and remove;
  - errors carry the core's code, message, and details;
  - a `tauri::test` harness that seeds a temporary `ORNOTES_DATA_DIR` through the core, with tests per command (FR-002, FR-021, FR-022, FR-024, FR-026, FR-028, FR-029, FR-031, AC-003, AC-024, AC-025, AC-033, AC-043).
  - Task dependencies: none
  - Commit group: commands
- [x] T3.2 Enforce the boundary from ADR 0007: a `build.rs` app manifest listing the commands, `capabilities/default.json` granting exactly them plus the plugin permissions, and the CSP in `tauri.conf.json`. Add pinned tests for the command list, the permissions, and the CSP's origins, each saying why it's pinned, and a test that every non-skill command leaves `data_version`, row counts, and the newest version ID unchanged (NFR-001, NFR-002, AC-004, AC-005, AC-026). <!-- commit: 5c18f17 -->
  - Task dependencies: T3.1
  - Commit group: boundary
- [x] T3.3 Implement the watcher from ADR 0008: a background thread polls `data_version` every 250 ms, notices when the database appears, and emits `data-changed`. A test commits through another connection and receives the event within 1 second (FR-019, NFR-004, AC-003, AC-023). <!-- commit: 1c035e2 -->
  - Task dependencies: T3.1
  - Commit group: live-updates
- [x] T3.4 Implement deep links from ADR 0009: `tauri-plugin-deep-link` configured for `ornotes`, with `get_current` in `setup` and `on_open_url` both showing and focusing the window and emitting `open-reference`, with the route resolved by the core. Tests map every reference form to its route, including the human-note and instruction forms, and reject malformed ones (FR-017, FR-025, FR-030, AC-022). <!-- commit: 6afe95e -->
  - Task dependencies: T3.1
  - Commit group: deep-links
- [x] T3.5 Implement the window lifecycle: a close request hides the window, `RunEvent::Reopen` shows it, and Quit exits. Add the app menu (About, Open reference, Copy link, Refresh with `Cmd+R`, Quit), where Refresh emits a `refresh` event instead of reloading the webview, and a local log file in the app-data folder (FR-020, FR-027, NFR-007). <!-- commit: ba7453b -->
  - Task dependencies: T3.1
  - Commit group: window
- [x] T3.6 User Manual Verification <!-- commit: e631b7d -->

- Phase completion commit: `e631b7d`

## Phase 4: Front-end foundation: design, API client, navigation, workspace list, and manual refresh

- Phase dependencies: P1

### Outcome

When this phase is done:

- the app has its visual design in light and dark, following the owner's pick, with bundled fonts;
- it has a typed API client with IPC mocks for tests, the route and filter model shared with references, copy-link and Open reference, the manual refresh, the workspace list with its database-state screens, and the workspace shell with its sessions panel, remembered view, and view preferences;
- every view built later has its place;
- the owner has approved the look.

This phase starts only after the orchestrator sends the owner's design pick. Manual verification: the owner approves the screenshots of the workspace list, the workspace shell, and the design system in both themes (T4.7), and Vitest passes with the IPC mocked. The barrier also waits for Phase 3 to be integrated, then `task app:dev` opens the owner's real database read-only (NFR-013, AC-041).

- [x] T4.1 Set the visual design from the owner's pick among the three prototype treatments, with the owner's comments, loading the `impeccable` skill and following its design rules and craft floor but not its direction interview: <!-- commit: dc28719 -->
  - colour, type, spacing, and focus tokens for light and dark, following the system, with one spacing scale;
  - bundled font files under a licence that allows it, loaded with `@font-face` from local assets;
  - tabular numerals for counts, IDs, versions, and times, and shared edges, baselines, and columns;
  - motion that honours `prefers-reduced-motion`;
  - the app shell with navigation for Workspaces, Waiting on you, Instructions, and About and settings, and a toolbar holding Open reference and the refresh button.

  Record the pick, the tokens, and the alignment rules in `docs/design/desktop-app.md`, and record two owner decisions of 2026-11-29 in `docs/product-decisions.md` under the `docs-governance` skill: the pick of treatment A, quiet neutral, and showing each session's log in a Log tab. Add unit tests that every declared text and background pair reaches 4.5:1, and that every `@font-face` source is a bundled relative URL and no stylesheet names a remote origin (NFR-006, NFR-012, FR-031, AC-028, AC-040).
  - Task dependencies: none
  - Commit group: design-foundation
- [x] T4.2 Write the typed API client in `src/lib/api`: one function per command in the design doc, the events (`data-changed`, `open-reference`, `refresh`), and the error type. Add shared test utilities built on `@tauri-apps/api/mocks` (`mockIPC`) and a live-query helper that fetches again on `data-changed` and on a manual refresh and keeps the component's state. Add the `session_log` command and the session Log tab's route to the design doc's contract first. Add a test pinning the command names to the same list the Rust test pins (FR-019, FR-027, FR-031, AC-023). <!-- commit: 6c43551 -->
  - Task dependencies: none
  - Commit group: api-client
- [x] T4.3 Build navigation: <!-- commit: 8a02ff3 -->
  - SvelteKit routes per ADR 0009, including the human-note and instruction routes;
  - a filter model that converts one-to-one between URL search parameters and ADR 0003 filtered-view references;
  - the Open reference field (`Cmd+L`) with clear errors;
  - a copy-link component using the clipboard plugin, with an announced confirmation, and `Cmd+Shift+C` for the current view (FR-009, FR-016, FR-018, AC-014, AC-021, AC-022).
  - Task dependencies: T4.1, T4.2
  - Commit group: navigation
- [x] T4.4 Build the workspace list: cards in FR-004's order with every field and copy link, plus the screens for no database, an older schema, and a newer schema, each telling the person what to do (FR-002, FR-004, AC-007). <!-- commit: 81d4cde -->
  - Task dependencies: T4.3
  - Commit group: workspace-list
- [x] T4.5 Build the workspace shell: the header with copy link, the sessions panel (open sessions by default, closed ones on request, each with its open fog count, selecting one sets the session filter), the view switcher, the Instructions tab's place beside the views, and each session's Log tab place, reached from the sessions panel and from a workspace filtered to one session. Add the view preferences in the webview's storage, wrapped so a storage failure falls back to the defaults: the last view per workspace (list, map, or Kanban, never the Instructions tab) and the dismissed-fog toggle, off by default (FR-008, FR-010, FR-026, FR-029, FR-031, AC-013, AC-016). <!-- commit: 17e271a -->
  - Task dependencies: T4.3
  - Commit group: workspace-shell
- [x] T4.6 Build the manual refresh: the toolbar's refresh button, `Cmd+R` (through the menu's `refresh` event and a key handler that stops the webview reloading), re-running every live query the current view holds while keeping filters, scroll position, and focus, and a brief, quiet confirmation announced politely. Live updates keep running before, during, and after it (FR-027, AC-036). <!-- commit: 0401264 -->
  - Task dependencies: T4.1, T4.2
  - Commit group: manual-refresh
- [x] T4.7 Owner's first look at the visual design, a manual verification by the owner: <!-- commit: 89d49e3 -->
  - The orchestrator brings the owner screenshots, in light and dark, of the workspace list, the workspace shell, and the design system (tokens, type, focus, alignment, and motion).
  - Phases 5 to 8 don't start until the owner approves the look, including in Autonomous mode, where this is a pause for an external prerequisite.
  - The task applies any changes the owner asks for to the design foundation, takes new screenshots, and asks again.
  - It records the approval date in `docs/design/desktop-app.md`.
  - Task dependencies: T4.4, T4.5, T4.6
  - Commit group: design-first-look
- [x] T4.8 User Manual Verification <!-- commit: e631b7d -->

- Phase completion commit: `e631b7d`

## Phase 5: List, Kanban, and filters

- Phase dependencies: P1

### Outcome

When this phase is done, a workspace shows its entries in the grouped list and the Kanban view, narrowed by every filter, and the filters round-trip through references. The build tasks need only Phase 4's completed build tasks (T4.1 to T4.7); this phase's manual verification waits for Phase 3 to be integrated, like T4.8. Manual verification: in `task app:dev` against a temporary seeded data folder, apply each filter, switch between list and Kanban, copy the filtered view's link, and open it again through Open reference.

- [x] T5.1 Build the filter bar for session, workflow, status group, status, needing the human, text, include done, and deleted. It reads and writes the Phase 4 filter model, so the URL always matches the reference (FR-009, AC-014). <!-- commit: a120754 -->
  - Task dependencies: none
  - Commit group: filters
- [x] T5.2 Build the grouped list view: groups in order with counts, rows with every FR-005 field and copy link, the done group only with `all`, and live updates and manual refresh that keep scroll and focus (FR-005, FR-019, FR-027, AC-008). <!-- commit: 11c7fce -->
  - Task dependencies: T5.1
  - Commit group: list-view
- [x] T5.3 Build the Kanban view: status-group columns across workflows, or one workflow's statuses when that workflow is filtered, with read-only cards (FR-007, AC-012). <!-- commit: ac7096f -->
  - Task dependencies: T5.1
  - Commit group: kanban-view
- [x] T5.4 User Manual Verification <!-- commit: e631b7d -->

- Phase completion commit: `e631b7d`

## Phase 6: Map

- Phase dependencies: P1

### Outcome

When this phase is done, the map shows the workspace, a session, or an entry in wayfinder-pane's layout, with chains, open fog, the dismissed-fog toggle, drill-down, and filter dimming. Revision 7 adds the owner's decision of 2026-11-29 to make the map a canvas that pans and zooms like Figma (FR-032), as T6.4, and the owner's three decisions from the hands-on pass that day, opening entries over their place on the map and coming back to it (FR-033 to FR-035), as T6.5, revision 8 adds the toolbar's back and forward on one fixed line as T6.6, revision 9 adds the map's key, focus ring, and dot grid (FR-039) as T6.7 and the lineage (FR-038) as T6.8, revision 10 adds the roll-up of what's inside (FR-040) as T6.9, revision 11 applies it all to the list (FR-041) as T6.10, and revision 12 wraps the filter row (FR-043) as T6.11, before this phase's manual verification. The build tasks need only Phase 4's completed build tasks (T4.1 to T4.7); this phase's manual verification waits for Phase 3 to be integrated, like T4.8. Manual verification: in `task app:dev` against a seeded data folder with blocked-by chains, nested entries, and open and dismissed fog, highlight a chain by mouse and by keyboard, show and hide dismissed fog, drill into an entry's map and back, and turn on reduced motion. On a trackpad, pan with two fingers, pinch to zoom about the pointer, and use the zoom control and its keys; reopen a map and find the view it was left in. From Waiting on you, open an item, go back to its card on the map and back again to the item, with Cmd+[, the back control, and Esc, and forward again with Cmd+] and the forward control, checking the breadcrumb starts on the same line on every page, and swipe back and forward on the trackpad; follow a nested map three levels down and back up through its lineage and the "…" menu; open and close the map's key; Shift-Tab to the canvas and click it to see the ring come and go; and pan and zoom across the dot grid; find an entry waiting on you two levels down from its parent's card, row, and crumb, and open it from the roll-up's list; in the list, open a Waiting on you item and go back to its row, step into a parent's children and back out through the breadcrumb; narrow the window and see the filter row wrap with no scroll bar; watch each page grow out of its card, row, or item and shrink back, and the highlight on return, with reduced motion on and off.

- [x] T6.1 Write the map's layout model as pure TypeScript over the map command's result: depth columns from "blocked by" links within the map, lanes per session, card states in FR-006's order, chains upstream and downstream, where fog sits, open fog only unless dismissed fog is asked for, blockers outside the map, and child and open fog counts. Unit tests cover each rule (FR-006, FR-026, AC-009, AC-011). <!-- commit: 76bc64a -->
  - Task dependencies: none
  - Commit group: map-layout
- [x] T6.2 Render the map: <!-- commit: 5a91291 -->
  - cards with their state as text and copy link, Bézier arrows between them, and fog cards, with dismissed ones marked dismissed with their reason;
  - chain highlighting on hover and focus, with cards taking focus in column order;
  - motion that honours reduced motion;
  - a list layout for narrow windows.

  Component tests cover focus and highlighting (FR-006, FR-026, NFR-006, AC-010).
  - Task dependencies: T6.1
  - Commit group: map-render
- [x] T6.3 Add map navigation and controls: drill-down into an entry's own map with a breadcrumb, opening entry detail from a card, dimming cards that don't match the filters while they keep their places, and the "Show dismissed fog" toggle backed by the Phase 4 view preference (FR-006, FR-009, FR-026, AC-010, AC-015, AC-035). <!-- commit: 7ba6128 -->
  - Task dependencies: T6.2
  - Commit group: map-navigation
- [x] T6.4 Make the map a canvas (FR-032, AC-044, AC-045, AC-046): <!-- commit: 3040791 -->
  - a camera model as pure TypeScript: pan, zoom about a point, zoom steps clamped to 10% to 400%, fit the whole map, and fit one card, with unit tests;
  - gestures on the canvas, moved by CSS transform: two-finger scroll pans with no page scroll; a trackpad pinch (WebKit's gesture events) and Cmd or Ctrl with the wheel zoom about the pointer; dragging empty canvas, or Space with a drag, pans; arrow keys pan while no card has focus; Cmd +, Cmd −, and Cmd 0 zoom in, out, and to 100%, and Shift 1 fits; DOM tests cover each;
  - a zoom control in the map's corner: the percentage, zoom in, zoom out, Fit, and 100%;
  - a map opens fitted, a `focus` entry centres and fits that card, and the view is remembered per map on this machine; focusing a card brings it into view; reduced motion makes every zoom an instant jump; chain highlighting, drill-down, filter dimming, the dismissed-fog toggle, and the list layout for narrow windows keep working.
  - Task dependencies: T6.3
  - Commit group: map-canvas
- [x] T6.5 Open entries over their places and come back to them (FR-033, FR-034, FR-035, AC-047, AC-048, AC-049): <!-- commit: b0ce377 -->
  - every card, row, and Waiting on you item is a place keyed by workspace and entry; Waiting on you items, on their page and in the workspace list, link to the entry by way of its card's map with `?focus=`, with copy links; entry detail has "Show on map";
  - a trail records where each place was opened from; Back (Cmd+[, a toolbar back control, Esc on an entry's page) returns to it, gives its link focus, centres an off-screen map card, highlights it for 1.5 seconds, and announces it;
  - a grow and shrink transition between a place and the page it opens, by clip-path over a frozen copy of the page with the Web Animations API, 220 ms, eased; reduced motion switches instantly and keeps a still highlight;
  - unit tests for the trail and the highlight, and DOM tests for the link targets, the back stack and keys, and the return with and without reduced motion.
  - Task dependencies: T6.4
  - Commit group: map-places
- [x] T6.6 Lead the toolbar with back and forward on one fixed line: a forward control and Cmd+], both controls always shown and dimmed when unavailable, in one fixed-width group so the breadcrumb starts on the same line on every page, with DOM tests for when Forward is available (FR-033, AC-050). <!-- commit: affb02f -->
  - Task dependencies: T6.5
  - Commit group: toolbar-history
- [x] T6.7 Hide the map's key behind a Key button beside the zoom control, remembered and closed by default; show the canvas's focus ring only after keyboard input, following the input modality, for every container that takes focus; and draw a dot grid that follows the camera, with DOM tests (FR-039, AC-055). <!-- commit: ebc76bb -->
  - Task dependencies: T6.6
  - Commit group: map-key-focus-dots
- [x] T6.8 Back, forward, and a lineage breadcrumb, the way a Mac app does it: destination tooltips, the trackpad's swipe through WebKit, the page restored as it was left (scroll per history entry, and the map's pan and zoom over its `?focus=`), lineage crumbs through the "part of" chain that go up with the level below highlighted, the "…" fold, the map glyph in an entry map's header, and the opens-a-map mark on cards, with unit and DOM tests (FR-038, AC-053, AC-054). <!-- commit: 9d8e632 -->
  - Task dependencies: T6.7
  - Commit group: lineage
- [x] T6.9 Roll up what's inside an entry onto its card, row, and crumb: `ornotes_core::rollup` over live descendants at any depth (waiting on the human, done of total, open fog, blocked), each entry's `rollup` in the map and entries commands, the accent waiting count with a list of links through the new navigation, the quiet progress in the map mark, Kanban's tooltip form, and the waiting counts on lineage crumbs and the "…", with core, command, and DOM tests (FR-040, AC-056, AC-057). <!-- commit: 72ec40a -->
  - Task dependencies: T6.8
  - Commit group: rollup
- [x] T6.10 Apply the map's getting around to the list and Kanban: links that land through the workspace's view (`placeHref`), a parent's children as a level (`?parent=`) with its own lineage, the row's parent label and roll-up stepping into it, list-view lineage crumbs, and Kanban cards as places, with DOM tests; the design doc's map, list, and Kanban table (FR-041, AC-058). <!-- commit: 4455c25 -->
  - Task dependencies: T6.9
  - Commit group: list-rule
- [x] T6.11 Wrap the filter row instead of scrolling: the text filter shrinks, then the row wraps with its toggles at the right; the list drops Workflow and Session below 760 px; the custom scroll bar styles go, so macOS's overlay bars show; screenshots of the map, list, and Kanban at 1440, 1100, and 900 px (FR-043, AC-060). <!-- commit: 9a0c267 -->
  - Task dependencies: T6.10
  - Commit group: filter-row
- [x] T6.12 User Manual Verification <!-- commit: e631b7d -->

- Phase completion commit: `e631b7d`

## Phase 7: Entry detail, human notes, versions, activity, session logs, and Waiting on you

- Phase dependencies: P1

### Outcome

When this phase is done, people can read any entry with its human note first, its agent's notes, links, versions, and comparisons; follow the activity feed and each session's log; and see everything waiting on them, led by human notes. The build tasks need only Phase 4's completed build tasks (T4.1 to T4.7); this phase's manual verification waits for Phase 3 to be integrated, like T4.8. Manual verification: in `task app:dev` against a seeded data folder, open an entry with hostile Markdown in its body and its human note, expand its "Agent notes", open an entry's human-note reference with and without a note, step through its versions and a comparison, scroll the activity feed past 100 items, read a session's Log tab past 100 lines and follow an entry ID from it, and open Waiting on you.

- [x] T7.1 Build the Markdown renderer: parse with `mdast-util-from-markdown` and the GFM extensions, and render each node with Svelte components. Raw HTML nodes show as text, images as links, `ornotes://` links route in the app, `http`, `https`, and `mailto` links go to the opener, and other links show as text. Tests use AC-018's hostile body, as a body and as a human note (FR-013, NFR-003, AC-018). <!-- commit: 598d138 -->
  - Task dependencies: none
  - Commit group: markdown
- [x] T7.2 Build entry detail with every FR-012 field, the entries it blocks, attached fog following the dismissed-fog toggle, the deleted mark, copy link, and live updates. Build the notes component it shares with Waiting on you: the human note first, the "Agent notes" section collapsed when there's a note and expanded when there isn't, and the no-note message. Route the human-note reference to this page with the note focused, saying when a person asked for a missing note, and add copy link for that reference (FR-012, FR-019, FR-023, FR-025, FR-026, AC-031, AC-034, AC-035). <!-- commit: 7acc51d -->
  - Task dependencies: T7.1
  - Commit group: entry-detail
- [x] T7.3 Build versions and comparisons: the history list, a past version rendered as the entry was with its human note then, and a comparison of any two (the previous one by default) with the changed fields, the body's line diff, and the human note's line diff, each with copy link (FR-014, FR-024, AC-019, AC-033). <!-- commit: f649420 -->
  - Task dependencies: T7.2
  - Commit group: versions
- [x] T7.4 Build the activity feed: versions newest first, a session filter, more loaded on scroll in pages of 100, and each item opening its comparison with the version before it (FR-011, AC-017). <!-- commit: 3427b04 -->
  - Task dependencies: none
  - Commit group: activity
- [x] T7.5 Build Waiting on you: entries needing the human across workspaces, grouped by workspace and most recently changed first, each led by its human note through the shared notes component, with the total in the navigation, announced politely when it changes (FR-015, FR-023, AC-020, AC-032). <!-- commit: 0ec2e90 -->
  - Task dependencies: T7.2
  - Commit group: waiting
- [x] T7.6 Build each session's Log tab: its lines newest first with text and time, each named entry as a link to its detail, more loaded on scroll in pages of 100, copy link for the session's reference, read-only, and live updates (FR-031, FR-019, AC-042). <!-- commit: 971ead7 -->
  - Task dependencies: none
  - Commit group: session-log
- [x] T7.7 User Manual Verification <!-- commit: e631b7d -->

- Phase completion commit: `e631b7d`

## Phase 8: About, settings, and instructions

- Phase dependencies: P1

### Outcome

Revision 8 adds the owner's decisions of 2026-11-29 to rename About and settings to Settings and to show every update setting, built and switched off (FR-036, FR-037), as T8.5, revision 9 adds Settings… and About in the app menu and the trackpad's swipe as T8.6, revision 11 adds toasts (FR-042) as T8.7, and revision 13 adds the bundle's metadata (FR-044) as T8.8 and its icon (FR-045) as T8.9, and revision 14 adds Add a project (FR-046) as T8.10. When this phase is done, the Settings screen shows updates, built and switched off, the app, CLI, and skill versions, and installs, updates, and removes the skill, and About; the Instructions screen and each workspace's Instructions tab show instructions, read-only. The build tasks need only Phase 4's completed build tasks (T4.1 to T4.7); this phase's manual verification waits for Phase 3 to be integrated, like T4.8. Manual verification: launch the dev app with `CLAUDE_CONFIG_DIR` set to a temporary folder, then install, update (after editing the marker to an older version), and remove the skill, and see the versions and any mismatch reported; turn the automatic update check off and see `settings.json` in the data folder say so, see Check now, Update app, and Update CLI disabled with the reason, and Reveal in Finder show the data folder; choose Settings… with Cmd+, and About OR Notes from the app menu; copy a link and refresh and see each toast, and open a reference that doesn't exist and see the error toast stay; against a seeded data folder, read global, harness, and workspace instructions and a workspace's workflow reference, and copy an instruction's link and open it again. Build the bundle, read its `Info.plist`, and see the picked icon in the Dock, in Finder, and in Get Info, light and, on macOS 26 and later, dark. Open Add a project from the sidebar's `+`, change each option and see the prompt follow, copy it, and paste it into an agent in a fresh repository with temporary `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR`, and see the workspace appear.

- [x] T8.1 Build the versions section: the app's version, the CLI's version and path or that none was found, the skill's path and installed version per harness (Claude Code for now), and the mismatches pointed out (FR-021, AC-024). <!-- commit: 135012d -->
  - Task dependencies: none
  - Commit group: about
- [x] T8.2 Build skill management: install when the skill is absent, update when its version differs, and remove after a confirmation dialog that says the strict CLI refuses agents' writes until the skill is back, each refreshing the status, with the core's refusals (such as a symbolic link) shown clearly (FR-022, AC-025). <!-- commit: f73402e -->
  - Task dependencies: T8.1
  - Commit group: skill-management
- [x] T8.3 Build the Instructions screen: global instructions, then harness instructions grouped by harness, each with its text, cadence, ID, and copy link, read-only, with live updates and the instruction route bringing one into view (FR-028, FR-030, AC-037, AC-039). <!-- commit: 5016393 -->
  - Task dependencies: none
  - Commit group: instructions-screen
- [x] T8.4 Build the workspace's Instructions tab: the workspace's instructions with the Instructions screen's rows, and the generated workflow reference (statuses in order with their groups and needing-the-human marks, and transitions), read-only, with live updates (FR-029, FR-030, AC-038). <!-- commit: 9903883 -->
  - Task dependencies: T8.3
  - Commit group: instructions-tab
- [x] T8.5 Turn About into Settings, with updates built and switched off (FR-036, FR-037, AC-051, AC-052): <!-- commit: 2117542 -->
  - an updates module in `ornotes-core` for the CLI to reuse: the shared settings file, the release source, version comparison, the once-a-day check, the per-version acknowledgement, and the release switch `updates::ENABLED`, off, with named placeholders for the endpoint and public key; unit tests, including that no source is asked while it's off;
  - Tauri's updater plugin, pinned and its licences checked, registered only while the switch is on; four commands (`update_status`, `set_update_check`, `check_for_updates`, `reveal_data_folder`) with the capability and command tests updated, and a test that the app's check asks for no release; ADR 0010 and an ADR 0007 amendment;
  - the Settings screen in the quiet neutral design, laid out like a macOS settings pane, with Updates, Versions (the CLI's match, the skill's content hash, acknowledgement, and out-of-date project copies), and About; the sidebar item renamed Settings; DOM tests.
  - Task dependencies: T8.2
  - Commit group: settings-updates
- [x] T8.6 Add Settings… (Cmd+,) to the app menu, make About OR Notes open Settings at its About section, and turn on WebKit's two-finger swipe back and forward in `macos.rs`, with menu tests (FR-036, FR-038, AC-053). <!-- commit: 869e2f1 -->
  - Task dependencies: T8.5
  - Commit group: settings-menu
- [x] T8.7 Confirm actions that show nothing with a toast: one toast system in the bottom right corner, announced, at most two, 2 seconds and held on hover, errors staying until dismissed, no fade with reduced motion; on copy link, refresh, Settings' actions, and every failure with nothing else to show it, with DOM tests (FR-042, AC-059). <!-- commit: f9f737e -->
  - Task dependencies: T8.6
  - Commit group: toasts
- [x] T8.8 Give the bundle its metadata: the copyright in `bundle.copyright`, equal to `LICENSE`'s holder and year; the name in `productName`, also the window's title; the version left to the workspace; with tests pinning each value and the `Info.plist` of a built bundle checked (FR-044, AC-061). <!-- commit: a24377a -->
  - Task dependencies: T8.7
  - Commit group: bundle-metadata
- [x] T8.9 Build the app icon from the owner's pick of three branding concepts: the 1024 px SVG master in the repository, the `.icns` and PNG set from `pnpm tauri icon`, and an Icon Composer file for macOS 26's light and dark icons, checked in a built bundle in the Dock and Finder (FR-045, AC-062). <!-- commit: 0d3e4bd -->
  - Task dependencies: T8.8
  - Commit group: app-icon
- [x] T8.10 Add a project: `ornotes-core`'s `names` and `setup_prompt` with unit tests per harness; a `setup_prompt` command, pinned with the others; the Add a project page from the sidebar's `+`, the Workspaces page, and the empty state, with live options, Copy prompt, and its toast; DOM tests, the view checks, and light and dark screenshots (FR-046, AC-063). <!-- commit: 4b3755d -->
  - Task dependencies: T8.9
  - Commit group: add-project
- [x] T8.11 User Manual Verification <!-- commit: e631b7d -->

- Phase completion commit: `e631b7d`

## Phase 9: Accessibility, read-only and offline checks, performance, and handoff

- Phase dependencies: P3, P4, P5, P6, P7, P8

### Outcome

Revision 15 adds two fixes found during the phase as T9.5 and T9.6: structured human notes shown well, and the list's preview of a structured note.

Revision 16 corrects what T9.3's and T9.7's hand checks showed. They timed a debug build at launch only: on warm runs, the 1,000-entry list drawn 0.6 to 0.7 s after the window appeared. They didn't time a filter change or a chain highlight inside a running window, nor opening the workspace from a click, so those NFR-005 targets aren't met here. A text filter applied at launch was compared with the 1 s target, not the 200 ms one, so that comparison doesn't count either. A figure of 1.0 to 1.3 s in a report was a misstatement: the first, cold run showed rows between +1 and +2 s, and the warm runs 0.6 to 0.7 s. The untimed targets and the timing on a release build move to T10.1, on the first Homebrew release ([#46](https://github.com/Hexsis-LLC/or-notes/issues/46)).

When this phase is done:

- every view passes axe-core and keyboard checks;
- no view offers an action on work;
- the rendering target is measured;
- the docs describe the finished app;
- the Cadre refresh changes are handed off.

Manual verification: `task check` and `task bench` pass. A hand check of contrast, focus, and alignment in both themes, and of the seeded 1,000-entry workspace against NFR-005's interaction targets, is recorded in the handoff. Revision 16: of NFR-005's interaction targets, the hand check took only the debug-build launch timing, which doesn't count towards them; the three targets are timed in T10.1.

- [x] T9.1 Accessibility: run axe-core in a component test for every view with seeded data, including the Instructions screen and tab, a session's Log tab, and the "Agent notes" section, add keyboard tests for every interactive path, and fix what they find. Check rendered contrast, focus visibility, and reduced motion by hand in both themes (NFR-006, AC-028). <!-- commit: 7b3db93 -->
  - Task dependencies: none
  - Commit group: accessibility
- [x] T9.2 Add the cross-view tests: no view holds a control that changes a session, an entry, a fog item, or an instruction, its only actions being navigating, filtering, switching views, expanding or collapsing sections, toggling dismissed fog, refreshing, copying links, and opening references; and ESLint rejects a planted `fetch` and `{@html}` (NFR-001, NFR-002, NFR-003, AC-006, AC-026). <!-- commit: e3034bc -->
  - Task dependencies: none
  - Commit group: boundary-ui
- [x] T9.3 Extend `scripts/bench-cli.sh` or add a script beside it, run by `task bench`, that seeds NFR-005's reference workspace and times each read command of `ornotes-desktop` with a release build, failing at an average of 50 ms. Run it, and check the list, filter, and map interaction targets by hand (NFR-005, AC-027). <!-- commit: b9c207f -->
  - Task dependencies: none
  - Revision 16 note: of the interaction targets, only the debug-build launch timing was taken, which doesn't count towards them; the three are timed in T10.1.
  - Commit group: performance
- [x] T9.4 Finish `docs/design/desktop-app.md` and `docs/development/desktop-app.md` to match the built app. Record in the phase handoff, without editing `.cadre/`, the refresh changes: `guidelines.md`'s commands for the new `task check`, `task fmt`, and `task app:dev`, `tech-stack.md`'s added libraries and bundled fonts, and `product.md`'s NFR-005 rendering target. Run `scripts/bootstrap.sh`, `task setup`, and `task check` from a fresh clone and record the result (NFR-008, NFR-011, NFR-013, AC-001, AC-029). <!-- commit: 6343547 -->
  - Task dependencies: T9.1, T9.2, T9.3
  - Commit group: handoff
- [x] T9.5 Show structured human notes well: the app's sample notes in the six-section shape, and a note's `##` sections as labels one heading level under "Note for you", with the answer to "What I need from you" as the lead, with tests of the heading levels (FR-023). <!-- commit: dbd5d45 -->
  - Task dependencies: T9.4
  - Commit group: human-note-shape
- [x] T9.6 Preview a structured human note in the list by its ask: `leadOf` takes the first line under `## What I need from you`, keeping the first line for other notes, with tests of both (FR-023). <!-- commit: 77db502 -->
  - Task dependencies: T9.5
  - Commit group: list-excerpt
- [x] T9.7 User Manual Verification <!-- commit: 8a5f179 -->

- Phase completion commit: `8a5f179`

## Phase 10: Track-level User Manual Verification

### Outcome

The track is verified on the first Homebrew release, not on a local build: the owner said on 2026-11-29, "I will use the app once the brew install version comes in. … After that, all testing will be done through a release in brew. I will not be testing the local dev versions." The deciding step is AC-030:

1. The owner installs the first Homebrew release with Brew, and track `release-homebrew`'s clean-install test covers the install.
2. On the owner's real dogfood workspace, use every view: the workspace cards; the list, map (drill-down, chain highlight, and dismissed fog hidden then shown), and Kanban views; every filter, with a copied filtered-view link opened again; the activity feed; an entry's detail with its human note first and its collapsed "Agent notes", a past version, and a comparison; Waiting on you, led by human notes; the Instructions screen and a workspace's Instructions tab; a session's Log tab; Add a project; and the refresh button and `Cmd+R`.
3. Run `open ornotes://<workspace>/entry/<entry>` and `open ornotes://<workspace>/entry/<entry>/human-note`, and check that each lands where it should.
4. Make an `ornotes` write and see it appear within a second, with no refresh.
5. Close the window and bring it back from the Dock.
6. Read the real versions in Settings.
7. Exercise install and remove by launching the app's binary with `CLAUDE_CONFIG_DIR` set to a temporary folder.
8. Check spacing, edges, baselines, and numeric columns against NFR-012.
9. Time NFR-005's targets on the release build, against the reference workspace seeded with `scripts/bench-desktop.sh --seed`, recording each start and end point and every run: from choosing the workspace until its 1,000-entry list is drawn (1 s), from a filter keystroke until the list updates (200 ms), and, on session `s01`'s map, from hovering a card until its chain highlights (no visible lag). Don't count the debug-build timings from T9.7.

The track passes when every step works and nothing in the real database or the real skill copy changes. Issues the owner finds in use are reported against the release. Issue [#46](https://github.com/Hexsis-LLC/or-notes/issues/46) tracks this check until the release.

- [x] T10.1 User Manual Verification <!-- commit: 74ae0df1ddced7bf8d5976896193ec73fe0b940f -->

- Phase completion commit: `74ae0df1ddced7bf8d5976896193ec73fe0b940f`

## Approval

Pending the owner's single approval of the specification and this plan.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
