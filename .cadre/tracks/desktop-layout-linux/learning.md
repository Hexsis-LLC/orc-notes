# Incremental Learning: Responsive desktop app and Linux rough edges

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | FR-025 rewrites the setup prompt's install step, which is advice a person or agent follows literally, per platform. | Name how users install on their platform: on macOS the cask, on Linux the `orc-notes-bin` package's commands. Keep `task install` to checkout builds. Build the advice from one place (`updates::install_advice`) so it can't drift from the refusals and the skill. Advice only the person can follow (`makepkg -si`) is pinned by exact text, not run, with a comment saying why. |

The catalog's two guard patterns cover core write rules and don't apply: this track changes no core rule or write path.
<!-- cadre:pattern-seed:end -->

## Phase 1: Decision and layout test harness

### Inputs read

The Pattern Seed (`patterns/actionable-refusals.md`, which doesn't apply to this phase), `docs/product-decisions.md`, `docs/development/writing-tests.md`, `docs/development/desktop-app.md`, `src/lib/testing/views.ts`, and the dev fixtures.

### Task observations

- T1.1 (`6c81b5d`): the decision is recorded, and a Changed note on the traffic-lights decision narrows "lights in the sidebar's band" to windows that show the sidebar.
- T1.2/T1.3 (`7ffd74c`): `@playwright/test` 1.65.1, with headless Chromium on port 5174. The dev fixtures take `?platform=linux` and `?database=missing|older|newer`. The suite is 37 tests, one per view and platform plus three database screens, each resizing through 11 widths; it runs in about 15 s.
- The baseline on 2026-12-01, before any fix:
  - Every view scrolls the page by 1 px at every width. The cause is the global `.visually-hidden` rule: the Announcer's live region sits in normal flow below `.app`, 1 px tall, because the rule has no `margin: -1px`.
  - Home overlaps at every width, even 1512 px: the card's metrics overlap Copy link, because three 112 px columns plus their gaps need 368 px but get 336 px. At 720 px the title and subtitle overlap Waiting on you's heading, and at 1000 px the workspace card runs into the Waiting panel.
  - Every other view breaks only at 768 px and below, with the 240 px sidebar beside it:
    - the sessions menu and the Log tab stick out of the window;
    - the toolbar's entry ID overlaps "Live";
    - entry detail's main column scrolls sideways;
    - Waiting on you's titles are cut by their `h3`;
    - Instructions' read-only note sticks out.
  - The database screens break only at 360 and 480 px.
  - Settings stacks nothing at 756 px and below, as reported.

### Decisions and corrections

- One test per view and platform, not per width: 495 separate tests took over 8 minutes.
- The checks treat a transparent control over its label (`checkVisibility({ opacityProperty })`) as not shown, and compare wrapped inline text line by line (`getClientRects`). Without that, the filter bar's selects and Settings' wrapped version spans were false positives.
- The 1 px overflow (FR-018) is global, not in Settings, so P2 fixes it with the shell instead of T4.2.

### Reusable pattern candidates

- Geometry-based layout checks over dev fixtures (no screenshots): a page-scroll check, a clipping check against each `overflow` ancestor, and a line-box overlap check, with an allowlist of boxes meant to scroll.

### Phase completion

- Commit: `7ffd74cea2e8ea48e7c90473796bf81c329ae5de`
- Human verification: persisted Track-mode authorization (the orchestrator's approval of digest d42766ae)

## Phase 2: Responsive app shell

### Inputs read

Phase 1's learning, `docs/design/desktop-app.md` (The window, Spacing and alignment), the `impeccable` adapt reference, and the shell components (AppShell, Sidebar, Toolbar, HistoryControls, Crumbs, RefreshControl, CopyLink, OpenReference) with `nav/journey.svelte.ts`.

### Task observations

- T2.4 (`65182cb`): `minWidth` is 360 and `minHeight` stays 480. The Linux window comes from the same config entry through `from_config`.
- T2.1 (`8f0e8d0`): `<html data-platform>`; the sidebar's `.head` grid keeps the 52 px band only on macOS, and on Linux Open reference sits in the band, centred. FR-018's overflow had two causes, both from `.visually-hidden`: the Announcer flowing below `.app`, and the hidden labels on diff lines escaping the diff's scroll box to the document, since no ancestor is positioned. `top: 0; left: 0; margin: -1px` fixes both.
- T2.2 (`e5e0ce6`): the drawer. The CSS breakpoint lives in AppShell and the behaviour in `drawer.svelte.ts` (`DRAWER_QUERY`); the two must stay equal. There are two Menu buttons in the same place, the toolbar's and the drawer's band's, because the open drawer covers the toolbar's.
- T2.3 (`34b7a73`): the toolbar is a container that sheds the live time, then the hints, then Copy link's label, then Forward and a quiet Live status. The breadcrumb folds to the width it measures (4, 2, 1 crumbs; no "…" below 160 px).
- `089c83d` (after T2.3): the layout suite takes a per-run dev-server port, because a second `pnpm test:layout` on the same port failed `task check`.

### Decisions and corrections

- The toolbar centred its controls at 25.5 px, not the lights' 26, because its 1 px bottom rule shifted them. `padding-top: 1px` balances it. This half pixel predates the track.
- Tab escaped the drawer to the document body even with the main column inert, so the drawer wraps Tab itself.
- `getByRole` skips hidden elements, so the drawer tests find the sidebar by `#sidebar`. The toolbar's `<header>` inside `<main>` isn't a banner landmark.
- `--lights` is 84 px: the lights' 73 pt right edge plus the 12 px gap, on the 4 px grid. It's unverified on a real Mac; the owner checks it.

### Reusable pattern candidates

- A collapsing sidebar as one component in a fixed slot with the main column inert, with focus going in and coming back, and a duplicate toggle at the same coordinates inside the drawer.

### Phase completion

- Commit: `089c83d0b9aa4796ecbd986f4a4238ebfaec99dd`
- Human verification: persisted Track-mode authorization; the orchestrator reviews headless screenshots before phase 3

## Phase 5: Linux tray and setup prompt

### Inputs read

The Pattern Seed (`patterns/actionable-refusals.md`: install advice per platform from one place, advice only the person can follow pinned rather than run), `tray.rs` and `tests/tray.rs`, `tray-icon` 0.27's ksni backend, `setup_prompt.rs`, and `updates.rs` (`install_advice`, `DELIVERY`, `ON_AUR`).

### Task observations

- Follow-up to P2, requested by the orchestrator after the screenshots (`1309bb0`): in the Linux drawer's band, Open reference's placeholder was cut to "Open refere" beside Ctrl+L. The field is now a container and drops its hint below 200 px. The layout checks gained a generic rule: an empty field's placeholder must fit, measured with a canvas in the placeholder's font. Without the fix it fails on Linux only, since macOS's ⌘L is narrower and its drawer's field takes the full width.
- T5.1 (`6c3be72`): `tray::TITLE` and `tray::ICON` (`include_image!` of the 256 px PNG, with no new Tauri feature). ksni sends the SNI Title as the tooltip's heading and the builder's tooltip as its text, so `.tooltip()` is dropped to avoid naming it twice.
- T5.2 (`31202bc`): `install_cli(Delivery)` and `setup_prompt_for(options, delivery)`. The Linux text reuses `install_advice`, so `ON_AUR` switches it to `yay` with the refusals.

### Decisions and corrections

- The Linux-only `tray::build` can't compile on the Mac (GTK), so CI's Ubuntu `task check` and the owner's Arch pass are its compile check.

### Reusable pattern candidates

- None new; this applies `actionable-refusals` to the setup prompt.

### Phase completion

- Commit: `31202bcafc4926ba0b38cdb7334d1a2da863d696`
- Human verification: persisted Track-mode authorization

## Phase 4: Responsive Settings

### Inputs read

Phase 2's learning, PR #76's diff (`update-started`, the failure shown in every window, "Connecting to GitHub…"), the about page, SettingsRow and SettingsGroup, and the about tests.

### Task observations

- T4.1 (`37b2777`): `origin/main` (621b1d1, with #76 as 138bd99) merged cleanly. Correction: T4.1's journal handoff recorded a placeholder SHA-256 for `apps/desktop/src/routes/about/+page.svelte`. Its real hash at `37b2777` is `9c579cfcafc23f1ff5853ca338abc2ea2e443f7aa20d5b68e90c935b54a8523b`; don't rely on the journal's.
- T4.2 (`d14a515`): `.settings` scrolls at full width and `.column` keeps the 760 px. `.group` is a container, and SettingsRow's grid areas stack below 560 px. FR-018 was already fixed in P2.
- T4.3 (`a728c79`), with follow-ups `000e338` and `230b082`: the commands block is `white-space: pre` and scrolls sideways; the Linux row is "System package". Headless screenshots showed the clone URL still cut at 1512 px beside Copy commands, so the block moved into the row's note, which spans the value and control columns, and a test pins it whole at 1512 px. Add a project uses the same rows and now passes the layout suite, so its baseline mark is gone.

### Decisions and corrections

- A comment between snippets in a component's children would become `children` content, so it goes inside the snippet.
- `svelte-autofixer` on the about page suggests checking `installWhenAllowed` inside an `$effect`. That code predates the track and wasn't changed.

### Reusable pattern candidates

- An expected-failure baseline that fails when a marked test passes: it caught Add a project fixed as a side effect.

### Phase completion

- Commit: `230b082a461dfab4c6231babf807d241285deac8`
- Human verification: persisted Track-mode authorization

## Phase 3: Responsive views

### Inputs read

Phase 2's learning, the owner's approval of the shell (2026-12-01, "Go"), and the views' components: home, WorkspaceCard, WorkspaceHeader, SessionsMenu, EntryRows, Activity, InstructionRows, WorkflowReference, ReadOnlyNote, EntryDetail, HumanNote, and the list page.

### Task observations

- A follow-up to P4, asked for by the orchestrator (`6c4904c`): in a narrow settings row with two or more controls, the controls go under the value (`.row:has(.control > :global(:nth-child(2)))`), so "Claude Code skill" keeps one line.
- T3.2 (`a93b7d2`, `fad44f9`): the header's `.bar` is a container. Its breakpoints come from measured widths: the full tabs with Log are 474 px and the trigger 180 px, so icons go below 680 px and the View menu replaces the tabs below 500 px. jsdom has no container queries, so `views.svelte.test.ts` leaves out controls that are `display: none`.
- T3.1 (`d9164eb`): home's grid uses areas, two columns from 880 px of `home`. The card's 336 px column holding 368 px of metrics was the overlap at every width.
- T3.3 (`60501c3`): rows stack, each by its own container.
- T3.4 (`5fd6632`): entry detail goes to one column below 760 px. The baseline is now empty.
- T3.5 (`7d8008e`): the three empty-list messages; the extra read with `{all: true}` happens only when the default view is empty.

### Decisions and corrections

- A container query block has to come after the base rules it overrides, since queries add no specificity. The list's header stayed visible until its block moved.
- `overflow-wrap: anywhere` on an `h1` that holds an ID span broke "e30" into two lines, so the ID needs `flex: none`.
- A visually hidden "View: " span lost its space in the accessible name, so ViewMenu uses `aria-label`.
- Below a 640 px column the map shows its list, not the canvas.
- Running a second layout run in the same checkout while `task check` runs makes SvelteKit's sync rewrite `.svelte-kit/`, which reloads the first run's pages ("Execution context was destroyed"). It isn't a CI problem; desktop-app.md says not to.

### Reusable pattern candidates

- Breakpoints from measured natural widths, per component container, verified by the geometry suite at fixed widths.

### Phase completion

- Commit: `f07cf47`
- Human verification: persisted Track-mode authorization; the owner approved the shell before this phase

## Phase 6: Settle after a view switch

### Inputs read

Phase 3's learning, `nav/morph.ts`, `nav/journey.svelte.ts`, `nav/scrolls.ts`, `nav/places.ts`, and MapView's timers.

### Task observations

- T6.1: in headless Chromium over the fixtures, at 1200 px, I sampled `document.getAnimations()`, a geometry signature of the screen, and layout-shift entries every 50 ms for 2 s after each switch.
  - Sidebar and tab switches settle in 70 to 290 ms; the map, which fits its camera, takes the longest.
  - Opening a place runs the documented 220 ms clip-path transition.
  - Back runs 220 ms plus the 110 ms fade, then the 1.5 s `returned` highlight.
  - Nothing else animates or moves.
  - The only layout shifts are content changes: the toolbar's Live and Refresh move when Copy link appears for a workspace view, and the workspace body moves when the header appears.
- The cause of 0.3.1's roughly one-second change, as best the evidence shows: the system's overlay scroll indicator, which WebKit (macOS and GTK) shows for about a second whenever a scrolling box appears or changes size. In 0.3.1 the window itself was scrollable by 1 px (FR-018's `.visually-hidden` overflow, fixed in P2's `8f0e8d0`), so the window's indicator flashed on every switch as well. Headless Chromium draws no overlay indicators, so the owner's pass on Omarchy confirms it.
- T6.2 (`f07cf47`, settle.spec.ts): after switching to each kind of view, from 400 ms to 1.5 s no animation runs, nothing on the screen moves, and the window has nothing to scroll. After Back only `returned` runs, and it's gone 1.9 s later.

### Decisions and corrections

- Nothing to fix beyond the 1 px overflow, which P2 fixed. The Motion section of `docs/design/desktop-app.md` records the explanation (T7.1).

### Reusable pattern candidates

- A settle check: sample `getAnimations()` and a geometry signature after a navigation, against the documented motion's durations.

### Phase completion

- Commit: `f07cf47`
- Human verification: persisted Track-mode authorization

## Phase 7: Docs and final checks

### Inputs read

The learning of phases 3 to 6, and the docs the spec's FR-029 names.

### Task observations

- T7.1 (`d5127f4`): the design and development docs follow the change; no new doc.
- T7.2: `impeccable detect` over the branch's 31 changed `.svelte` and `.css` files found nothing. Chromium ran three times in a row, 120/120 each, in 37, 35, and 34 s. WebKit on the Mac (`LAYOUT_WEBKIT=1 --project webkit`) failed the drawer's Tab test at first: macOS WebKit's Tab skips links and buttons unless keyboard navigation is on, so focus left the drawer. Once the drawer moved Tab itself (`62dfa7c`), WebKit ran 120/120 in 46 s.

### Decisions and corrections

- The drawer moves Tab and Shift+Tab through its own controls while it's open, under both engines, instead of wrapping only at the ends.

### Reusable pattern candidates

- Run the layout suite under WebKit once per change on a Mac: it catches engine differences (here, Tab) that Chromium can't.
- T7.3 (`62dfa7c`): `task fmt` changed nothing. `task check` passed with exit 0 on the Mac. PR #79 is open to `main`.
- Correction: the journal's T7.2 and T7.3 handoffs recorded placeholder SHA-256s. The real hashes at `62dfa7c` are `apps/desktop/src/lib/components/shell/AppShell.svelte` 0116ee4abc13fb1691acdc67a9e9433ee456c52471067e9b8458420353a00ca3 and `apps/desktop/playwright.config.ts` 7594512ad6125f084d07fcb2f8c10eef848fe64d3bb6beea446d32c6e656b77d. Don't rely on the journal's for these, or for T4.1's (corrected under Phase 4).

### Phase completion

- Commit: pending CI on #79 and T7.4
- Human verification: persisted Track-mode authorization; the owner's pass is P8

## Correction: three placeholder source fingerprints in the execution journal

Review round 1 of PR #79, on 2026-12-01, found that three handoffs in `executions/execution-2026-12-01T13-09-45-451Z.json` record made-up SHA-256s instead of computed ones. The journal isn't edited by hand, and Cadre has no event that amends a recorded handoff. So this is the record of the true values, for the next `cadre:refresh` or the track's review to note as superseded. Each was checked with `git show <commit>:<path> | shasum -a 256`.

| Node | Journal line | Source | Placeholder recorded | Real SHA-256, at the commit |
| --- | --- | --- | --- | --- |
| T4.1 | 711 | `apps/desktop/src/routes/about/+page.svelte` | `0000000000000000000000000000000000000000000000000000000000000000` | `9c579cfcafc23f1ff5853ca338abc2ea2e443f7aa20d5b68e90c935b54a8523b`, at `37b2777` |
| T7.2 | 1147 | `apps/desktop/src/lib/components/shell/AppShell.svelte` | `0000000000000000000000000000000000000000000000000000000000000001` | `0116ee4abc13fb1691acdc67a9e9433ee456c52471067e9b8458420353a00ca3`, at `62dfa7c` |
| T7.3 | 1186 | `apps/desktop/playwright.config.ts` | `0000000000000000000000000000000000000000000000000000000000000002` | `7594512ad6125f084d07fcb2f8c10eef848fe64d3bb6beea446d32c6e656b77d`, at `62dfa7c` |

A wrong hash fails safe: `context_read` sees that it doesn't match and reads the file again instead of reusing it. Every handoff hash from here on is computed with `shasum -a 256` before the checkpoint, never written by hand.
