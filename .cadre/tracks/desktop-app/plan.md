# Plan: Desktop app (read-only)

- Track: `desktop-app`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

Phase 1 lays the foundation. Two lines then run in parallel: the Rust line (Phase 2, then Phase 3) and the front-end foundation (Phase 4), which builds against the command contract that Phase 1 writes in `docs/design/desktop-app.md`, with Tauri's IPC mocked. Phase 4 ends with the owner's first look at the visual design (T4.6): the views in Phases 5 to 8 wait until the owner approves the look, including in Autonomous mode. Once both lines finish, Phases 5, 6, 7, and 8 run in parallel. Each of them owns its own routes and components, and they share only the API client, the navigation model, and the workspace shell from Phase 4. Phase 9 hardens and hands off.

Rules for every phase:

- Every test follows `docs/development/writing-tests.md` and the `gwt-tester` skill.
- Every Svelte component passes `svelte-autofixer` with no issues or suggestions.
- Node.js and pnpm come from `.tool-versions` through asdf, and nothing is installed globally.
- Every phase ends with `task check` passing on its merged tree.

## Phase 1: Scaffold, checks, and architecture records

- Phase dependencies: none

### Outcome

When this phase is done:

- the Tauri 2 and SvelteKit app builds and starts with `pnpm tauri dev`;
- `task check` runs the front end's checks and the Rust checks;
- Svelte's agent skills are pinned;
- ADRs 0005 to 0007 and the command contract are written before any code depends on them.

Manual verification: on a checkout with the asdf `.tool-versions` merged, `scripts/bootstrap.sh`, `task setup`, and `task check` pass, and `pnpm tauri dev` opens an empty OR Notes window. The ADRs and the design doc agree with the spec and are listed in `docs/adr/README.md` and `docs/README.md`.

- [ ] T1.1 Rebase onto the merged asdf tooling pull request, then scaffold `apps/desktop`:
  - a SvelteKit project in TypeScript, with Svelte 5 and `@sveltejs/adapter-static` in SPA mode (`fallback: 'index.html'`, `ssr = false`, no prerendering);
  - `apps/desktop/src-tauri`, added to the Cargo workspace as the `ornotes-desktop` crate, with identifier `com.exaby73.ornotes`, product name "OR Notes", the workspace version, and macOS-only bundle settings;
  - `@tauri-apps/cli` as a devDependency, run as `pnpm tauri`;
  - a committed `pnpm-lock.yaml`, with `node_modules`, `.svelte-kit`, and `build` ignored;
  - one smoke test each in Vitest and Rust (FR-001, NFR-010, NFR-011).
  - Task dependencies: none
  - Commit group: scaffold
- [ ] T1.2 Add the front end's checks:
  - Prettier with `prettier-plugin-svelte`, and a `.prettierignore` that excludes `.cadre/`;
  - ESLint with `eslint-plugin-svelte` and `typescript-eslint`, where `svelte/no-at-html-tags` is an error, and `no-restricted-globals` and `no-restricted-syntax` ban `fetch`, `XMLHttpRequest`, `WebSocket`, and `EventSource`;
  - `svelte-check`;
  - Vitest with jsdom and `@testing-library/svelte`.

  Extend `task check` to run `pnpm install --frozen-lockfile`, Prettier's check, ESLint, `svelte-check`, Vitest, and the front-end build before the cargo steps, and `task fmt` to run Prettier. Update `AGENTS.md`'s "Check your work" section and check that `readlink CLAUDE.md` still prints `AGENTS.md` (NFR-001, NFR-003, NFR-008, AC-001).
  - Task dependencies: T1.1
  - Commit group: checks
- [ ] T1.3 Read the sources of `svelte-code-writer` and `svelte-core-bestpractices` in `sveltejs/ai-tools`, install them for Claude Code and Codex as `docs/development/manage-agent-skills.md` says, and commit `skills-lock.json`.
  - Task dependencies: none
  - Commit group: svelte-skills
- [ ] T1.4 Write ADR 0005, the app's read-only boundary:
  - the connection opened with `SQLITE_OPEN_READ_ONLY` and `PRAGMA query_only`, never creating, migrating, or backing up the database;
  - the command allow-list through `tauri_build`'s `AppManifest::commands`, and the capability file;
  - the exact plugin permissions;
  - the CSP, which allows only the app's assets and IPC;
  - why the skill commands are the only writing commands (NFR-001, NFR-002).
  - Task dependencies: none
  - Commit group: adrs
- [ ] T1.5 Write ADR 0006, live-update detection: a background thread polls `PRAGMA data_version` on a dedicated read-only connection every 250 ms and notices when the database appears, and the app emits one `data-changed` event that makes the visible view fetch again. Record FSEvents file watching and polling the newest version ID as the options considered (NFR-004).
  - Task dependencies: none
  - Commit group: adrs
- [ ] T1.6 Write ADR 0007, deep links and app routes:
  - the `ornotes` scheme in `plugins.deep-link.desktop.schemes`, which macOS reads from the bundle's `Info.plist`;
  - `get_current` at launch and `on_open_url` while running;
  - parsing with the core's `reference::parse`;
  - the app route for every ADR 0003 form;
  - the Open reference field sharing that router.

  List ADRs 0005 to 0007 in `docs/adr/README.md` (FR-017, FR-018).
  - Task dependencies: T1.4, T1.5
  - Commit group: adrs
- [ ] T1.7 Write `docs/design/desktop-app.md`: the app's structure, routes, each command's name, arguments, and result shape, the error shape, and the events, as the contract the backend and the front end build to. Write `docs/development/desktop-app.md`: the asdf prerequisites plus Xcode's command line tools, running against a temporary `ORNOTES_DATA_DIR`, checking, building a bundle, and testing deep links from `/Applications`. Add a Vitest and Tauri-command section to `docs/development/writing-tests.md`, and list the new docs in `docs/README.md`.
  - Task dependencies: T1.6
  - Commit group: app-docs
- [ ] T1.8 User Manual Verification

- Phase completion commit: pending

## Phase 2: Core reads, read-only store, and shared skill rules

- Phase dependencies: P1

### Outcome

When this phase is done:

- the core can open the database read-only and report whether it's missing or at another schema;
- it serves the overview, activity, and Waiting on you reads the app needs;
- it owns the skill rules, which the CLI now uses, and the CLI gains `skills remove`.

Manual verification: core and CLI tests show the read-only open refusing writes and leaving a missing or older database untouched, workspace cards with correct counts and order, a paged activity feed, Waiting on you across workspaces, and `ornotes skills install`, `status`, and `remove` working against a temporary `CLAUDE_CONFIG_DIR`.

- [ ] T2.1 Add the core's read-only open, which returns missing, ready, or a schema mismatch (older or newer) without creating, migrating, or backing up anything. The connection is opened read-only with `query_only`, and a `data_version` read is exposed. Tests cover each outcome, a refused write, and unchanged bytes (FR-002, NFR-002, AC-002).
  - Task dependencies: none
  - Commit group: read-only-store
- [ ] T2.2 Add the core's overview reads in a new module:
  - workspace cards: last activity, open-session count, waiting-on-you count, in FR-004's order;
  - Waiting on you across workspaces;
  - the workspace's activity feed: versions newest first, filtered by session, with a cursor on the version ID and pages of 100;
  - the entries a given entry blocks.

  Each read has Given/When/Then tests (FR-004, FR-011, FR-012, FR-015).
  - Task dependencies: none
  - Commit group: overview-reads
- [ ] T2.3 Move the skill code from `crates/ornotes/src/skill.rs` into an `ornotes_core::skill` module, and make the CLI use it with no change to its behaviour. The module embeds `skills/ornotes/SKILL.md` and covers the path, contents, version marker, status, write, refresh, and a new remove that refuses symbolic links. Add `ornotes skills remove`, its JSON shape, the pinned contract entry, and the skill's mention of it, and update `docs/development/cli.md`, following the `core-invariant-guards` pattern so both adapters refuse the same way (FR-022, AC-025).
  - Task dependencies: none
  - Commit group: skill-core
- [ ] T2.4 User Manual Verification

- Phase completion commit: pending

## Phase 3: App backend: commands, boundary, live updates, deep links, and window

- Phase dependencies: P2

### Outcome

When this phase is done:

- `ornotes-desktop` serves every command in the design doc's contract over the read-only store;
- the allow-list, capabilities, and CSP are enforced and pinned;
- the app emits data-changed events and routes deep links;
- closing the window hides it.

Manual verification: Rust tests pass against temporary data folders. In `pnpm tauri dev`, the window hides on close and returns from the Dock, and an `ornotes` write logs a data-changed event within a second.

- [ ] T3.1 Implement the command layer in `ornotes-desktop`:
  - plain functions over an app state holding the read-only store, reopened when the database appears or its schema changes;
  - Tauri command wrappers for every command in the design doc: workspaces, Waiting on you, a workspace with its sessions and workflows, the entry list with ADR 0003 filters, the map, an entry, history, a version, a comparison, activity, building and resolving references, app and CLI versions (the CLI found through the login shell with a timeout), and skill status, install, update, and remove;
  - errors carry the core's code, message, and details;
  - a `tauri::test` harness that seeds a temporary `ORNOTES_DATA_DIR` through the core, with tests per command (FR-002, FR-021, FR-022, AC-003, AC-024, AC-025).
  - Task dependencies: none
  - Commit group: commands
- [ ] T3.2 Enforce the boundary from ADR 0005: a `build.rs` app manifest listing the commands, `capabilities/default.json` granting exactly them plus the plugin permissions, and the CSP in `tauri.conf.json`. Add pinned tests for the command list, the permissions, and the CSP's origins, each saying why it's pinned, and a test that every non-skill command leaves `data_version`, row counts, and the newest version ID unchanged (NFR-001, NFR-002, AC-004, AC-005, AC-026).
  - Task dependencies: T3.1
  - Commit group: boundary
- [ ] T3.3 Implement the watcher from ADR 0006: a background thread polls `data_version` every 250 ms, notices when the database appears, and emits `data-changed`. A test commits through another connection and receives the event within 1 second (FR-019, NFR-004, AC-003, AC-023).
  - Task dependencies: T3.1
  - Commit group: live-updates
- [ ] T3.4 Implement deep links from ADR 0007: `tauri-plugin-deep-link` configured for `ornotes`, with `get_current` in `setup` and `on_open_url` both showing and focusing the window and emitting `open-reference`, with the route resolved by the core. Tests map every reference form to its route and reject malformed ones (FR-017, AC-022).
  - Task dependencies: T3.1
  - Commit group: deep-links
- [ ] T3.5 Implement the window lifecycle: a close request hides the window, `RunEvent::Reopen` shows it, and Quit exits. Add the app menu (About, Open reference, Copy link, Quit) and a local log file in the app-data folder (FR-020, NFR-007).
  - Task dependencies: T3.1
  - Commit group: window
- [ ] T3.6 User Manual Verification

- Phase completion commit: pending

## Phase 4: Front-end foundation: design, API client, navigation, and workspace list

- Phase dependencies: P1

### Outcome

When this phase is done:

- the app has its visual design in light and dark, a typed API client with IPC mocks for tests, the route and filter model shared with references, copy-link and Open reference, the workspace list with its database-state screens, and the workspace shell with its sessions panel and remembered view;
- every view built later has its place;
- the owner has approved the look.

Manual verification: the owner approves the screenshots of the workspace list, the workspace shell, and the design system in both themes (T4.6), and Vitest passes with the IPC mocked.

- [ ] T4.1 Set the visual design with the `impeccable` skill:
  - colour, type, spacing, and focus tokens for light and dark, following the system;
  - motion that honours `prefers-reduced-motion`;
  - the app shell with navigation for Workspaces, Waiting on you, and About and settings, and a header holding Open reference.

  Record the design in `docs/design/desktop-app.md`. Add a unit test that every declared text and background pair reaches 4.5:1 (NFR-006, AC-028).
  - Task dependencies: none
  - Commit group: design-foundation
- [ ] T4.2 Write the typed API client in `src/lib/api`: one function per command in the design doc, the events (`data-changed`, `open-reference`), and the error type. Add shared test utilities built on `@tauri-apps/api/mocks` (`mockIPC`) and a live-query helper that fetches again on `data-changed` and keeps the component's state. Add a test pinning the command names to the same list the Rust test pins (FR-019, AC-023).
  - Task dependencies: none
  - Commit group: api-client
- [ ] T4.3 Build navigation:
  - SvelteKit routes per ADR 0007;
  - a filter model that converts one-to-one between URL search parameters and ADR 0003 filtered-view references;
  - the Open reference field (`Cmd+L`) with clear errors;
  - a copy-link component using the clipboard plugin, with an announced confirmation, and `Cmd+Shift+C` for the current view (FR-009, FR-016, FR-018, AC-014, AC-021, AC-022).
  - Task dependencies: T4.1, T4.2
  - Commit group: navigation
- [ ] T4.4 Build the workspace list: cards in FR-004's order with every field and copy link, plus the screens for no database, an older schema, and a newer schema, each telling the person what to do (FR-002, FR-004, AC-007).
  - Task dependencies: T4.3
  - Commit group: workspace-list
- [ ] T4.5 Build the workspace shell: the header with copy link, the sessions panel (open sessions by default, closed ones on request, selecting one sets the session filter), and the view switcher. The switcher remembers the last view per workspace in the webview's storage, wrapped so a storage failure falls back to the list (FR-008, FR-010, AC-013, AC-016).
  - Task dependencies: T4.3
  - Commit group: workspace-shell
- [ ] T4.6 Owner's first look at the visual design, a manual verification by the owner:
  - The orchestrator brings the owner screenshots, in light and dark, of the workspace list, the workspace shell, and the design system (tokens, type, focus, and motion).
  - Phases 5 to 8 don't start until the owner approves the look, including in Autonomous mode, where this is a pause for an external prerequisite.
  - The task applies any changes the owner asks for to the design foundation, takes new screenshots, and asks again.
  - It records the approval date in `docs/design/desktop-app.md`.
  - Task dependencies: T4.4, T4.5
  - Commit group: design-first-look
- [ ] T4.7 User Manual Verification

- Phase completion commit: pending

## Phase 5: List, Kanban, and filters

- Phase dependencies: P3, P4

### Outcome

When this phase is done, a workspace shows its entries in the grouped list and the Kanban view, narrowed by every filter, and the filters round-trip through references. Manual verification: in `pnpm tauri dev` against a temporary seeded data folder, apply each filter, switch between list and Kanban, copy the filtered view's link, and open it again through Open reference.

- [ ] T5.1 Build the filter bar for session, workflow, status group, status, needing the human, text, include done, and deleted. It reads and writes the Phase 4 filter model, so the URL always matches the reference (FR-009, AC-014).
  - Task dependencies: none
  - Commit group: filters
- [ ] T5.2 Build the grouped list view: groups in order with counts, rows with every FR-005 field and copy link, the done group only with `all`, and live updates that keep scroll and focus (FR-005, FR-019, AC-008).
  - Task dependencies: T5.1
  - Commit group: list-view
- [ ] T5.3 Build the Kanban view: status-group columns across workflows, or one workflow's statuses when that workflow is filtered, with read-only cards (FR-007, AC-012).
  - Task dependencies: T5.1
  - Commit group: kanban-view
- [ ] T5.4 User Manual Verification

- Phase completion commit: pending

## Phase 6: Map

- Phase dependencies: P3, P4

### Outcome

When this phase is done, the map shows the workspace, a session, or an entry in wayfinder-pane's layout, with chains, fog, drill-down, and filter dimming. Manual verification: in `pnpm tauri dev` against a seeded data folder with blocked-by chains, nested entries, and fog, highlight a chain by mouse and by keyboard, drill into an entry's map and back, and turn on reduced motion.

- [ ] T6.1 Write the map's layout model as pure TypeScript over the map command's result: depth columns from "blocked by" links within the map, lanes per session, card states in FR-006's order, chains upstream and downstream, where fog sits, blockers outside the map, and child and fog counts. Unit tests cover each rule (FR-006, AC-009, AC-011).
  - Task dependencies: none
  - Commit group: map-layout
- [ ] T6.2 Render the map:
  - cards with their state as text and copy link, Bézier arrows between them, and fog cards;
  - chain highlighting on hover and focus, with cards taking focus in column order;
  - motion that honours reduced motion;
  - a list layout for narrow windows.

  Component tests cover focus and highlighting (FR-006, NFR-006, AC-010).
  - Task dependencies: T6.1
  - Commit group: map-render
- [ ] T6.3 Add map navigation: drill-down into an entry's own map with a breadcrumb, opening entry detail from a card, and dimming cards that don't match the filters while they keep their places (FR-006, FR-009, AC-010, AC-015).
  - Task dependencies: T6.2
  - Commit group: map-navigation
- [ ] T6.4 User Manual Verification

- Phase completion commit: pending

## Phase 7: Entry detail, versions, activity, and Waiting on you

- Phase dependencies: P3, P4

### Outcome

When this phase is done, people can read any entry with its rendered body, links, versions, and comparisons; follow the activity feed; and see everything waiting on them. Manual verification: in `pnpm tauri dev` against a seeded data folder, open an entry with hostile Markdown, step through its versions and a comparison, scroll the activity feed past 100 items, and open Waiting on you.

- [ ] T7.1 Build the Markdown renderer: parse with `mdast-util-from-markdown` and the GFM extensions, and render each node with Svelte components. Raw HTML nodes show as text, images as links, `ornotes://` links route in the app, `http`, `https`, and `mailto` links go to the opener, and other links show as text. Tests use AC-018's hostile body (FR-013, NFR-003, AC-018).
  - Task dependencies: none
  - Commit group: markdown
- [ ] T7.2 Build entry detail with every FR-012 field, the entries it blocks, attached fog, the deleted mark, copy link, and live updates (FR-012, FR-019).
  - Task dependencies: T7.1
  - Commit group: entry-detail
- [ ] T7.3 Build versions and comparisons: the history list, a past version rendered as the entry was, and a comparison of any two (the previous one by default) with the changed fields and the body's line diff, each with copy link (FR-014, AC-019).
  - Task dependencies: T7.2
  - Commit group: versions
- [ ] T7.4 Build the activity feed: versions newest first, a session filter, more loaded on scroll in pages of 100, and each item opening its comparison with the version before it (FR-011, AC-017).
  - Task dependencies: none
  - Commit group: activity
- [ ] T7.5 Build Waiting on you: entries needing the human across workspaces, grouped by workspace and most recently changed first, with the total in the navigation, announced politely when it changes (FR-015, AC-020).
  - Task dependencies: none
  - Commit group: waiting
- [ ] T7.6 User Manual Verification

- Phase completion commit: pending

## Phase 8: About and settings

- Phase dependencies: P3, P4

### Outcome

When this phase is done, the About and settings screen shows the app, CLI, and skill versions, and installs, updates, and removes the skill. Manual verification: launch the dev app with `CLAUDE_CONFIG_DIR` set to a temporary folder, then install, update (after editing the marker to an older version), and remove the skill, and see the versions and any mismatch reported.

- [ ] T8.1 Build the versions section: the app's version, the CLI's version and path or that none was found, the skill's path and installed version per harness (Claude Code for now), and the mismatches pointed out (FR-021, AC-024).
  - Task dependencies: none
  - Commit group: about
- [ ] T8.2 Build skill management: install when the skill is absent, update when its version differs, and remove after a confirmation dialog, each refreshing the status, with the core's refusals (such as a symbolic link) shown clearly (FR-022, AC-025).
  - Task dependencies: T8.1
  - Commit group: skill-management
- [ ] T8.3 User Manual Verification

- Phase completion commit: pending

## Phase 9: Accessibility, read-only and offline checks, performance, and handoff

- Phase dependencies: P5, P6, P7, P8

### Outcome

When this phase is done:

- every view passes axe-core and keyboard checks;
- no view offers an action on work;
- the rendering target is measured;
- the docs describe the finished app;
- the Cadre refresh changes are handed off.

Manual verification: `task check` and `task bench` pass. A hand check of contrast and focus in both themes, and of the seeded 1,000-entry workspace against NFR-005's interaction targets, is recorded in the handoff.

- [ ] T9.1 Accessibility: run axe-core in a component test for every view with seeded data, add keyboard tests for every interactive path, and fix what they find. Check rendered contrast, focus visibility, and reduced motion by hand in both themes (NFR-006, AC-028).
  - Task dependencies: none
  - Commit group: accessibility
- [ ] T9.2 Add the cross-view tests: no view holds a control that changes a session or an entry, its only actions being navigating, filtering, switching views, copying links, and opening references; and ESLint rejects a planted `fetch` and `{@html}` (NFR-001, NFR-002, NFR-003, AC-006, AC-026).
  - Task dependencies: none
  - Commit group: boundary-ui
- [ ] T9.3 Extend `scripts/bench-cli.sh` or add a script beside it, run by `task bench`, that seeds NFR-005's reference workspace and times each read command of `ornotes-desktop` with a release build, failing at an average of 50 ms. Run it, and check the list, filter, and map interaction targets by hand (NFR-005, AC-027).
  - Task dependencies: none
  - Commit group: performance
- [ ] T9.4 Finish `docs/design/desktop-app.md` and `docs/development/desktop-app.md` to match the built app. Record in the phase handoff, without editing `.cadre/`, the refresh changes: `guidelines.md`'s commands for the new `task check` and `task fmt`, `tech-stack.md`'s added libraries, and `product.md`'s NFR-005 rendering target. Run `scripts/bootstrap.sh`, `task setup`, and `task check` from a fresh clone and record the result (NFR-008, NFR-011, AC-001, AC-029).
  - Task dependencies: T9.1, T9.2, T9.3
  - Commit group: handoff
- [ ] T9.5 User Manual Verification

- Phase completion commit: pending

## Phase 10: Track-level User Manual Verification

### Outcome

The orchestrator verifies the complete track against the approved specification and acceptance criteria. The deciding step is AC-030:

1. Build the release `.app` from the track's branch with `pnpm tauri build --bundles app`, copy it into `/Applications`, and open it on the orchestrator's own real dogfood workspace.
2. Use every view: the workspace cards; the list, map (drill-down and chain highlight), and Kanban views; every filter, with a copied filtered-view link opened again; the activity feed; an entry's detail, a past version, and a comparison; and Waiting on you.
3. Run `open ornotes://<workspace>/entry/<entry>` and check that it lands on the entry.
4. Make an `ornotes` write and see it appear within a second.
5. Close the window and bring it back from the Dock.
6. Read the real versions on the About screen.
7. Exercise install and remove by launching the app's binary with `CLAUDE_CONFIG_DIR` set to a temporary folder.

The track passes when every step works and nothing in the real database or the real skill copy changes.

- [ ] T10.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending the owner's single approval of the specification and this plan.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
