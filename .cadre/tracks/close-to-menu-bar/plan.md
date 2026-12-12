# Plan: Ask whether closing the window keeps Orc Notes running

- Track: `close-to-menu-bar`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

The track runs on the branch `feat/close-to-menu-bar`, in its own worktree, and ships as one pull request into `main` that says "Fixes #192". `main` comes into the branch by merge, never rebase. The spec's rules for every task apply to every task here.

## Phase 1: The close behaviour, the prompt, and the menu bar item

- Phase dependencies: none

### Outcome

Closing the window follows the close behaviour: it asks by default, with "Don't ask again"; it keeps Orc Notes running in the macOS menu bar, with the Dock icon hidden, or in the Linux tray; or it quits. A Linux desktop with no tray host quits as before. Settings › General changes the setting. ⌘Q, Ctrl+Q, the menu's Quit, and the update's Restart quit without asking. The docs and the register say so, and the owner has screenshots.

Manual verification, by an agent, headless (the owner's decision of 2026-12-11): the affected Vitest and layout specs, `scripts/test-desktop.sh`, lint, format, and `scripts/check-names.sh` pass; the screenshots of AC-007 read right; CI's `task check` is green on the pull request's head.

- [x] T1.1 Load the `docs-governance` and `domain-modeling` skills. Record the decision in `docs/product-decisions.md`, quoting the owner's words of 2026-12-12 exactly and listing the orchestrator's choices, with the dated Changed note FR-012 names on "Release Orc Notes for Arch Linux through the AUR" and any others an agreement search for "closing the window", "hides it", "tray", and "Dock" finds. Add dated notes to ADR 0007 (the three commands, 41 in all, and the `window.json` write) and ADR 0014 (the Linux close behaviour) (FR-012). <!-- commit: 801b8595 -->
  - Task dependencies: none
  - Commit group: decisions
- [x] T1.2 Test first, in `apps/desktop/src-tauri`: the close behaviour's file (FR-001), the pure decision function (FR-003, AC-001), the three commands in `commands.rs` and `ipc.rs` with their registration in `build.rs`, the capability, and the boundary tests' pinned lists (FR-011, AC-002, AC-003), and the `CloseRequested` handler using them, emitting `close-requested` on `ask` and `close-behaviour-changed` after a write (FR-002, FR-003, FR-005, FR-010). Keep the quit paths as they are (FR-008). Run the crate's tests through `scripts/test-desktop.sh`. <!-- commit: 7c378b493243e875b9a478f76cb4fa37626ab908 -->
  - Task dependencies: none
  - Commit group: close-backend
- [x] T1.3 The macOS menu bar item and the Dock (FR-006, FR-007): draw `docs/design/brand/menu-bar.svg` from `icon-32.svg`'s mark, render its 36 px PNG into `src-tauri/icons/` headless, and list both in the brand README; build the item at launch on macOS with the template image, Show Orc Notes, and Quit Orc Notes, sharing the Linux tray's menu and IDs; hide the Dock icon when the window is hidden to keep running, and restore it in `deep_link::show_main`. Test the menu's shape and the activation policy each path asks for through pure functions; the item itself needs a running app and is checked by building the crate on macOS. <!-- commit: d2247fe7e7a0f46f8d815098974e68a135a3a595 -->
  - Task dependencies: T1.2
  - Commit group: menu-bar
- [x] T1.4 Test first, in the front end: the types, client functions, events, and dev fixtures for the three commands and two events in `src/lib/api`; the close prompt, mounted in the root layout (FR-004, AC-004); Settings › General with its row (FR-009, FR-010, AC-005); the view tests' axe-core check with the prompt open, and layout tests for the prompt and the row at every width on macOS and Linux (NFR-002, NFR-003, AC-006). Read the Svelte docs through the `svelte` MCP server, and run `svelte-autofixer` on every changed component until it reports nothing. <!-- commit: b2f4bd25 -->
  - Task dependencies: T1.2
  - Commit group: close-front-end
- [x] T1.5 Update `docs/design/desktop-app.md` (the window's close, the prompt, Settings › General, the menu bar item, the Dock, the three commands and two events) and `docs/operations/install.md`'s tray text (FR-012). Take headless screenshots with Playwright over the dev fixtures: the prompt and Settings › General on macOS and Linux, light and dark, and the menu bar template image on a light and a dark bar; report their absolute paths and attach them to the pull request (AC-007). <!-- commit: 9491540f -->
  - Task dependencies: T1.1, T1.3, T1.4
  - Commit group: close-docs
- [x] T1.6 User Manual Verification <!-- commit: 9491540f -->

- Phase completion commit: `9491540f`

## Phase 2: Track-level User Manual Verification

### Outcome

An agent verifies the complete track against the approved specification and acceptance criteria, headless, as the owner decided on 2026-12-11: CI's `task check` is green on the merged head (AC-008), and the owner has seen the screenshots before the next release.

- [x] T2.1 User Manual Verification <!-- commit: 9491540f -->

- Phase completion commit: `9491540f`

## Approval

Pending.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
