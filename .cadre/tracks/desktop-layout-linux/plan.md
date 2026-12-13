# Plan: Responsive desktop app and Linux rough edges

- Track: `desktop-layout-linux`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

Phase 1 records the owner's decision and builds the layout test harness, so every later phase proves its layouts with it. Phase 5 (Linux backend) is independent and can run in parallel with Phases 1 to 4. Phase 2 makes the shell responsive. Phases 3 and 4 make the views and Settings responsive after it; Phase 4 waits for PR #76 to merge. Phase 6 settles view switches once the views are stable. Phase 7 updates the docs and checks everything before the PR.

Rules for every phase:

- Every Svelte change goes through the `svelte` MCP server's docs, and `svelte-autofixer` runs on each changed component until it reports nothing.
- Every UI change follows the `impeccable` skill's craft floor and `docs/design/desktop-app.md`: spacing from the scale, one gutter, fixed heights, and hairlines.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`.
- No window or screenshot is opened or taken on the owner's machines. Layout is checked in headless Chromium over the fixtures.
- Each phase ends with `task check` passing on its tree.
- `main` comes into the branch by merge, never rebase.

## Phase 1: Decision and layout test harness

- Phase dependencies: none

### Outcome

The owner's responsive decision is in the register, and `pnpm test:layout` runs a Given/When/Then Playwright suite in headless Chromium over the fixtures, inside `task check`, `task setup`, and CI. The suite's checks run on every view at every width. Its known failures are listed in learning as the baseline, and marked expected-to-fail (`test.fail`) so `task check` stays green until each later phase fixes them.

Manual verification:
- `task setup` downloads the browser;
- `pnpm test:layout` runs;
- the baseline lists the reported bugs;
- `task check` passes.

- [x] T1.1 Record the owner's decision of 2026-12-01, that the desktop app is responsive down to phone width, in `docs/product-decisions.md` with the docs-governance skill, linking the spec's reasons for 360 px and the drawer (FR-029). <!-- commit: 6c81b5de822e1c7160f24a28d178368931111657 -->
  - Task dependencies: none
  - Commit group: decision
- [x] T1.2 Add the harness (FR-027): <!-- commit: 7ffd74cea2e8ea48e7c90473796bf81c329ae5de -->
  - `@playwright/test`, pinned exactly in `apps/desktop/package.json` and the lockfile;
  - `playwright.config.ts`, which starts `vite dev` on a port of its own with `--strictPort`;
  - tests in `apps/desktop/tests/layout/`, outside Vitest's `include`, linted, formatted, and type-checked;
  - `pnpm test:layout`;
  - `?platform=linux` in the dev fixtures' load (`+layout.ts`);
  - `task setup` downloading the Chromium headless shell;
  - `app:check` running the suite after Vitest;
  - CI installing the browser's system dependencies.
  - Task dependencies: none
  - Commit group: harness
- [x] T1.3 Write the shared layout checks: <!-- commit: 7ffd74cea2e8ea48e7c90473796bf81c329ae5de -->
  - no page scroll on either axis;
  - nothing sticking out of the window or its scroll box, outside an allowlist of boxes meant to scroll;
  - no overlapping text or controls;
  - one-line headings.

  Then add the per-view suite over `src/lib/testing/views.ts` × both platforms × FR-028's widths, resizing one loaded page through the widths. Record the failing cases in learning as the baseline, and mark each as expected to fail with the phase that fixes it (FR-028).
  - Task dependencies: T1.2
  - Commit group: harness
- [x] T1.4 User Manual Verification <!-- commit: 7ffd74cea2e8ea48e7c90473796bf81c329ae5de -->

- Phase completion commit: `7ffd74cea2e8ea48e7c90473796bf81c329ae5de`

## Phase 2: Responsive app shell

- Phase dependencies: P1

### Outcome

The shell works from 360 px up on both platforms:
- the platform marks the root element;
- Linux has no empty band;
- below 720 px the sidebar is a keyboard-complete drawer whose Menu button shows the waiting count;
- the toolbar keeps its breadcrumb and controls inside the window;
- the gutter is 16 px below 480 px;
- the window's minimum width is 360 px.

Manual verification:
- the shell's layout tests pass at every width on both platforms;
- the drawer keyboard scenario passes;
- `task check` passes.

- [x] T2.1 Set `<html data-platform>` from `setPlatform` (FR-002). Keep the 52 px lights band only on macOS, and on Linux centre Open reference in a 52 px band on the toolbar's centre line (FR-003). Add tests for both platforms (AC-003). <!-- commit: 8f0e8d08aee28d4368bf4bfa2fa4cf169c6979e9 -->
  - Task dependencies: none
  - Commit group: platform-band
- [x] T2.2 Collapse the sidebar into the off-canvas drawer below 720 px: <!-- commit: e5e0ce66be26bde460dc7bf22edf5135215c6a7c -->
  - the Menu button leads the toolbar and carries the waiting badge, or the "?" mark (FR-004, FR-006);
  - the drawer is modal, with an inert main column, focus moving in and back, Esc, the scrim, closing on navigation and on widening, and reduced motion (FR-005);
  - Cmd/Ctrl+L opens it and focuses Open reference, and Esc stays with the drawer (FR-007);
  - on macOS, the toolbar's leading inset clears the traffic lights while collapsed (FR-008).

  Add layout and keyboard tests (AC-004), and extend the jsdom view tests where they cover the shell.
  - Task dependencies: T2.1
  - Commit group: drawer
- [x] T2.3 Make the toolbar narrow-safe: <!-- commit: 34b7a739f0c31e6b1ad909fd3ba42434d3c4f62d -->
  - Copy link drops its hint, then shows its icon alone, keeping its accessible name and tooltip;
  - the breadcrumb folds sooner and truncates only its current crumb last;
  - nothing is clipped (FR-009);
  - the 16 px gutter below 480 px (FR-010).

  Add tests at every width.
  - Task dependencies: T2.2
  - Commit group: toolbar
- [x] T2.4 Set the window's `minWidth` to 360 in `tauri.conf.json`, and pin it in `src-tauri/tests/config.rs` (FR-001). <!-- commit: 65182cb0b4bae85b14cbd48b3cd3f1aae5718680 -->
  - Task dependencies: none
  - Commit group: min-width
- [x] T2.5 User Manual Verification <!-- commit: 089c83d0b9aa4796ecbd986f4a4238ebfaec99dd -->

- Phase completion commit: `089c83d0b9aa4796ecbd986f4a4238ebfaec99dd`

## Phase 3: Responsive views

- Phase dependencies: P2

### Outcome

Every view other than Settings passes the layout suite at every width on both platforms. The home, workspace header, rows, and empty-list fixes are in, and none of these views has an expected failure left.

Manual verification:
- the layout suite shows no expected failures for these views;
- the jsdom view tests pass;
- `task check` passes.

- [x] T3.1 Home: <!-- commit: d9164eb81f4d567469a12f3a20201e53deb23cb6 -->
  - the two columns, then the panel full width below the cards;
  - card metrics under the name at middle widths and stacked at phone width;
  - the name and path whole beside the metrics at 1200 px;
  - the Waiting on you heading on one line, on home and on `/waiting` (FR-011, FR-012, AC-001, AC-002).
  - Task dependencies: none
  - Commit group: home
- [x] T3.2 Workspace header: the title and path wrap; the tabs drop their icons, then become the View menu with the sessions menu's keyboard behaviour; the sessions menu stays whole (FR-013). Add component tests for the View menu. <!-- commit: fad44f9846d048e316f443a417b31026229896ed -->
  - Task dependencies: none
  - Commit group: workspace-header
- [x] T3.3 Stack rows when narrow in the entry list (`EntryRows`), Activity, a session's Log, versions, the comparison, instructions rows, and Waiting on you's items. Fit the filter bar, Kanban's board, the map's zoom control and Key, and toasts inside 360 px (FR-014, FR-015). <!-- commit: 60501c36a2c7a78cfd574e9b0943b172536e3542 -->
  - Task dependencies: T3.2
  - Commit group: rows
- [x] T3.4 Fit entry detail, the human note, Add a project, and the database-state screens in one column with nothing clipped (FR-016). <!-- commit: 5fd6632d5cdee35381d98d25ec743a2d73a6b979 -->
  - Task dependencies: T3.3
  - Commit group: detail
- [x] T3.5 Show the entry list's three empty states: no entries, every entry done (with a link to show all), and filters matching nothing. Read whether any entries exist only when the default view is empty. Add component tests (FR-022, AC-006). <!-- commit: 7d8008e67fe687a8c3f3c7ef9521d43438faf32a -->
  - Task dependencies: none
  - Commit group: empty-list
- [x] T3.6 User Manual Verification <!-- commit: f07cf47 -->

- Phase completion commit: `f07cf47`

## Phase 4: Responsive Settings

- Phase dependencies: P2

### Outcome

After PR #76 merges and `main` is merged into the branch, Settings meets FR-017 to FR-021:
- it scrolls as one full-width box with a 760 px column;
- nothing overflows by 1 px;
- labels stack above values below a 560 px group;
- the commands never wrap and scroll inside their block;
- the Linux row is labelled "System package".

Manual verification:
- the Settings layout tests pass at every width on both platforms;
- the about tests pass;
- `task check` passes.

- [x] T4.1 Confirm PR #76 has merged, then merge `main` into the track branch with `git merge`, resolving nothing by hand that Cadre recorded. If it hasn't merged, stop and report the block. <!-- commit: 37b2777f04483beff31be53011d112b181c1bb4d -->
  - Task dependencies: none
  - Commit group: merge-main
- [x] T4.2 Move the scroll to a full-width box with the 760 px column inside (FR-017). Find and remove the 1 px page overflow in every view, with a test (FR-018). Stack each settings row's label above its value below a 560 px group (FR-019). <!-- commit: d14a515d2963cec05364f1cbbc52aecc593c3b42 -->
  - Task dependencies: T4.1
  - Commit group: settings-layout
- [x] T4.3 Show the Linux update commands in a non-wrapping mono block that scrolls sideways inside itself, and label the row "System package". Add Settings layout tests at 360 and 1512 px on Linux (FR-020, FR-021, AC-005), and update `about.svelte.test.ts` for the label. <!-- commit: a728c79bb64c9f810d78613c9d836963652cdb41 -->
  - Task dependencies: T4.2
  - Commit group: settings-commands
- [x] T4.4 User Manual Verification <!-- commit: 230b082a461dfab4c6231babf807d241285deac8 -->

- Phase completion commit: `230b082a461dfab4c6231babf807d241285deac8`

## Phase 5: Linux tray and setup prompt

- Phase dependencies: none

### Outcome

The Linux tray item is titled "Orc Notes" and sends the 256 px icon. The setup prompt's install step follows the platform's delivery, from one place.

Manual verification:
- the Rust and core tests pass;
- reading the setup prompt for each delivery shows the right install text;
- `task check` passes.

- [x] T5.1 Set the tray's title to `names::PRODUCT`, and build its icon from `icons/128x128@2x.png`, enabling the Tauri image feature this needs if it isn't already on. Pin both in a Rust test that runs off Linux too, through pure values the builder reads (FR-023, FR-024, AC-007). <!-- commit: 6c3be728051b820fcad793634b2926a00a5aa2d1 -->
  - Task dependencies: none
  - Commit group: tray
- [x] T5.2 Replace `INSTALL_CLI` with an install text built from the delivery: <!-- commit: 31202bcafc4926ba0b38cdb7334d1a2da863d696 -->
  - macOS keeps today's text;
  - Linux uses `updates::install_advice(Delivery::PackageManager)`, says `makepkg -si` asks for the user's password, and ends with `task install` for checkouts;
  - `setup_prompt` uses `DELIVERY`, through a delivery-taking function the tests call for both.

  Update `crates/orcnotes-core/tests/setup_prompt.rs` for both texts, following the actionable-refusals pattern's rule on advice only the person can follow (FR-025, AC-007).
  - Task dependencies: none
  - Commit group: setup-prompt
- [x] T5.3 User Manual Verification <!-- commit: 31202bcafc4926ba0b38cdb7334d1a2da863d696 -->

- Phase completion commit: `31202bcafc4926ba0b38cdb7334d1a2da863d696`

## Phase 6: Settle after a view switch

- Phase dependencies: P3

### Outcome

The roughly one-second change after each view switch is explained, fixed if it's a bug, and guarded by a test.

Manual verification:
- read the recorded cause;
- the settling test passes;
- `task check` passes.

- [x] T6.1 Find the cause in headless Chromium. After switching between views, record `document.getAnimations()`, layout shifts, and DOM and style changes for 1.5 s, and compare them with the documented 220 ms transition and the 1.5 s return highlight. Record the cause and the evidence in learning (FR-026, AC-008). <!-- commit: f07cf47 -->
  - Task dependencies: none
  - Commit group: settle
- [x] T6.2 Fix it if it's a bug, and add the layout test: after a view switch, no animation or layout shift once the documented motion ends. If it isn't a bug, explain why in learning and in `docs/design/desktop-app.md`'s Motion section (FR-026, AC-008). <!-- commit: f07cf47 -->
  - Task dependencies: T6.1
  - Commit group: settle
- [x] T6.3 User Manual Verification <!-- commit: f07cf47 -->

- Phase completion commit: `f07cf47`

## Phase 7: Docs and final checks

- Phase dependencies: P3, P4, P5, P6

### Outcome

The docs describe the responsive app and the layout suite. The whole suite passes with no expected failures left. It has run once under WebKit on the Mac. `task check` passes on the Mac, and the PR is open with its result.

Manual verification:
- read the changed docs against the spec;
- every link resolves;
- `task check` passes;
- CI passes on the PR.

- [x] T7.1 Update the docs (FR-029): <!-- commit: d5127f4a5e3bd3212c8a70a718e71ecb3d0ca8dd -->
  - `docs/design/desktop-app.md`: Spacing and alignment (the breakpoints, the gutter below 480 px, stacked rows, and the no-scroll-bars rule with the command block), The window (360 px, the drawer, the lights inset), On Linux (no band), Settings (stacking, commands), Toasts if changed, and the structure list;
  - `docs/development/desktop-app.md`, `docs/development/setup.md` (browser download, Arch packages, CI), and `docs/development/writing-tests.md`;
  - `docs/README.md` if a doc is added.
  - Task dependencies: none
  - Commit group: docs
- [x] T7.2 Remove any expected failure left in the suite. Run `pnpm test:layout` three times in a row, and once under WebKit on the Mac (`--project` or an environment switch that stays out of `task check`). Record the results and timings in learning (NFR-003, AC-009). Run `.claude/skills/impeccable/scripts/impeccable detect --json --changed` and fix its findings. <!-- commit: 62dfa7cc6a1cfcab0c648ebc36d89b0126b9c7f4 -->
  - Task dependencies: T7.1
  - Commit group: final-checks
- [x] T7.3 Run `task fmt` and `task check` on the Mac, then push the branch and open one PR to `main`. The body gives the `task check` result, the owner's manual steps, and the attribution line. Report CI's result (AC-009). <!-- commit: 62dfa7cc6a1cfcab0c648ebc36d89b0126b9c7f4 -->
  - Task dependencies: T7.2
  - Commit group: final-checks
- [x] T7.4 User Manual Verification <!-- commit: 8ab50d572a44a26de81381fc2462383e08c97d5b -->

- Phase completion commit: `e3ff90879f24ec281f2dc2ad64f09a13ad1fab16`

## Phase 8: Track-level User Manual Verification

### Outcome

The owner verifies the complete track against the approved specification and acceptance criteria (AC-010):

- **On Omarchy:** check the app at 1512 px, at half screen, at about 640 px, and at 360 px:
  - the drawer, its badge, and the keys Ctrl+L and Esc;
  - no band above Open reference;
  - the Settings commands;
  - the tray's tooltip "Orc Notes" and its sharp icon;
  - the Add a project prompt naming `orc-notes-bin`;
  - `task check` on Arch.
- **On macOS:** check full screen, half, and narrowest, with the traffic lights clear of the toolbar while the sidebar is collapsed, and the band intact while it's inline.

- [x] T8.1 User Manual Verification <!-- commit: 9bbb25d7 -->

- Phase completion commit: `9bbb25d7`

## Approval

Pending: the orchestrator approves on the owner's behalf.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
