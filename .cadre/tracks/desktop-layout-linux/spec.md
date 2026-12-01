# Specification: Responsive desktop app and Linux rough edges

- Track: `desktop-layout-linux`
- Type: `bug`
- Revision: 1
- Status: proposed

## Goal and scope

An agent tested 0.3.1 on 2026-12-01 on the owner's Omarchy laptop (Arch, Hyprland, 1512 px wide screen) and found the desktop app breaking at every width below full screen. The owner reported the top gap and the poor responsiveness too. On 2026-12-01 the owner decided: "Can't we just do some responsive design and let it go down to a mobile width?" and, for the home view, "Just build a responsive layout."

This track makes every view of the desktop app work from a 360 px window, a phone width, up to wide desktop screens, on macOS and Linux. It also fixes the Linux rough edges found in the same test:

- the empty band at the top of the sidebar on Linux;
- the tray icon's title and its blurry image;
- the setup prompt's install step, which covers only Homebrew;
- the wrong empty-list message;
- the window still changing for about a second after a view switch.

It adds automated layout tests in a headless browser over the dev fixtures, so these layouts stay fixed.

In scope:
- every route in `docs/design/desktop-app.md`'s route table;
- the app shell (sidebar, toolbar, toasts);
- the window's minimum size;
- the Linux tray;
- the core's setup-prompt install text;
- the docs these change.

Out of scope:
- touch input and touch-sized targets: the app is still a desktop app driven by pointer and keyboard;
- a mobile build;
- changes to commands, data, or the read-only boundary;
- the map canvas's own behaviour beyond fitting its controls;
- anything in the sync service.

## Functional Requirements

### Shell and window

- FR-001: The window's minimum width is 360 px. Its minimum height stays 480 px.
  - Why 360 px: it's the narrowest common phone width in CSS pixels, which the owner asked for. Below it, a 28 px control row and two 16 px gutters leave no room for a title beside its actions.
  - `src-tauri/tests/config.rs` pins the value.
- FR-002: The front end marks the platform the backend reports on the root element (`<html data-platform="macos|linux|other">`), set once where `setPlatform` runs. Styles read it; nothing reads the user agent.
- FR-003: macOS keeps the sidebar's 52 px top band, where the system places the traffic lights. On Linux and other platforms there's no empty band.
  - On Linux the window manager draws any title bar outside the webview, as on GNOME, or draws none, as on Hyprland, so no inset is needed.
  - The sidebar's first row, the Open reference field, then sits in a 52 px band centred on the toolbar's centre line, so the two still share one line.
- FR-004: When the window is narrower than 720 px, the 240 px sidebar collapses into an off-canvas drawer.
  - Why 720 px: it was the old minimum, every view already fits beside the sidebar from there, and it keeps the sidebar in half of the owner's 1512 px screen.
  - A Menu button opens the drawer. It leads the toolbar, before Back and Forward.
  - The drawer holds the same sidebar component, with the same content and order. It slides in over the main column from the left, 240 px wide, or the window's width less 48 px when that's smaller, over a scrim.
- FR-005: The drawer behaves as one modal surface:
  - while it's open, the main column is inert;
  - opening it moves focus to its Open reference field;
  - Tab cycles within the drawer;
  - Esc, a click on the scrim, and the Menu button close it, and focus returns to the Menu button;
  - following any link in it closes it;
  - it closes by itself when the window widens past the breakpoint;
  - the open slide takes 150 ms with ease-out, and none with reduced motion.
- FR-006: While the sidebar is collapsed, the Menu button shows the Waiting on you count as the sidebar's accent badge does, or the sidebar's "?" mark when it couldn't be read. Its accessible name includes the count, for example "Menu, 3 waiting on you".
- FR-007: Every shortcut works in every layout. While the sidebar is collapsed, Cmd/Ctrl+L opens the drawer and focuses its Open reference field, and the drawer's Esc doesn't trigger Esc's go-back on an entry page.
- FR-008: On macOS, while the sidebar is collapsed, the toolbar's leading edge clears the traffic lights, as Finder's toolbar does with its sidebar hidden. Its padding becomes the lights' width, a system-derived token beside `--titlebar`. Debug builds already log the buttons' edges, which confirm the value by hand.
- FR-009: The toolbar never hides the breadcrumb. When the toolbar is narrow:
  - Copy link first drops its shortcut hint, then shows its icon alone. Its accessible name stays "Copy link" with the shortcut, and its tooltip names both.
  - The breadcrumb folds its middle crumbs sooner, always keeping the current one, which truncates with an ellipsis before anything else is lost.
  - No toolbar control is ever cut off at the window's edge.
- FR-010: Below 480 px of window width, the gutter is 16 px instead of 24 px. It's still one token, `--gutter`, so every main-column element still starts on it.

### Views

- FR-011: Home:
  - The workspace cards and the Waiting on you panel sit side by side while the page has room for both. Below that, the panel goes full width below the cards, keeping the reading and Tab order.
  - A workspace card's three metrics move under its name and path when the card is too narrow to keep them beside it. At phone width they stack as label and value rows.
  - The name and path never collide with the metrics. The path truncates with an ellipsis only when the card can't show it whole.
- FR-012: The Waiting on you heading, on home and on its own page, stays on one line with its count at every width.
- FR-013: The workspace header:
  - Its title and repository path wrap, the path below the name, rather than clip.
  - When the tabs (List, Map, Kanban, Activity, Instructions, and a session's Log) and the sessions menu don't fit on one row, the tabs first drop their icons. If they still don't fit, they become one View menu button naming the current tab, which opens a menu of the tabs with the same keyboard behaviour as the sessions menu.
  - The sessions menu stays whole and inside the window.
- FR-014: Tables and column lists become stacked rows when narrow, keeping the one-template-per-view rule at each width. At phone width each row shows:
  - first, the ID and the title;
  - below them, the status, the other columns that fit, and Changed, right-aligned.

  This covers the entry list, Activity, a session's Log, entry versions, the comparison's fields, the instructions rows, and Waiting on you's items.
- FR-015: The filter bar keeps its rule of wrapping and never scrolling sideways, and at phone width each control fits inside the window. Kanban's board still scrolls sideways inside its own box, never the page. The map's zoom control, Key, and toasts fit inside a 360 px window.
- FR-016: Entry detail, its human note, versions, comparison, Instructions, Add a project, and every database-state screen lay out in one column at narrow widths with nothing clipped. Long IDs, paths, and references wrap or truncate, and code and prompt blocks scroll inside their own box.

### Settings

PR #76 changes Settings, so this work starts after it merges.

- FR-017: Settings scrolls as one full-width box. Its column stays 760 px at most, inside the box, so the scroll bar sits at the window's edge, not in the middle of the page.
- FR-018: The page never overflows the window. No 1 px scroll of the whole window remains in Settings or any other view.
- FR-019: When a settings group is narrower than 560 px, each row puts its label above its value. The control stays on the label's line at the right.
- FR-020: The Linux update commands show in a mono block whose lines never wrap or break inside a word, URL, or flag. The block scrolls sideways inside itself when a line is longer than the block, at every width.
- FR-021: On Linux, the row under the Updates heading is no longer also labelled "Updates". It's labelled "System package".

### Empty states

- FR-022: The entry list's empty message says which of three cases it is:
  - The workspace has no entries: "No entries in this workspace yet."
  - The default view, which hides done entries, is empty but done entries exist: "Every entry here is done.", with a link that shows them all (`?all`).
  - Filters the person set match nothing: "No entries match these filters.", with Clear the filters, as today.

### Linux

- FR-023: The tray item's title is "Orc Notes" (`orcnotes_core::names::PRODUCT`), so bars show that rather than the tray's ID "main".
- FR-024: The tray icon sends the app's 256 px image (`icons/128x128@2x.png`) instead of the 32 px window icon, so bars scale down from a sharp image.
  - `tray-icon` 0.27's StatusNotifierItem backend sends one pixmap per icon.
  - It names theme icons only from a fixed set, which has no app icon.
  - So one larger image is the most this version allows.
- FR-025: The setup prompt's install step follows the platform's delivery (`updates::DELIVERY`), from one place:
  - macOS keeps today's Homebrew text.
  - Linux names the `orc-notes-bin` package and the commands from `updates::install_advice` (today `makepkg -si` from `packaging/aur/orc-notes-bin`; `yay` once `ON_AUR` turns on). It says `makepkg -si` asks for the user's password, so the agent asks the user to run it.
  - Both end with the build from a checkout (`task install`) for contributors.
  - `INSTALL_CLI` becomes a function of the delivery, and both texts are tested.

### Settling

- FR-026: After a view switch, nothing keeps moving except the documented motion: the 220 ms open or back transition, and the 1.5 s return highlight after Back.
  - The cause of the roughly one-second change that 0.3.1 showed after each switch is found and recorded.
  - It's fixed if it's a bug, such as a late re-layout, an animation that runs longer than documented, or a highlight on a page that wasn't returned to.

### Tests and docs

- FR-027: `@playwright/test`, pinned exactly as a devDependency, runs layout tests in headless Chromium against `vite dev` and its fixture backend, on its own port so it never clashes with `task app:dev`.
  - The dev fixtures take `?platform=linux` to report Linux.
  - `pnpm test:layout` runs the suite, and `task check` runs it after Vitest.
  - `task setup` downloads the browser.
  - CI installs the browser's system dependencies.
  - Every test is Given/When/Then.
- FR-028: The layout suite opens every view in `src/lib/testing/views.ts`, on macOS and on Linux, at 360, 480, 640, 720, 756, 768, 1000, 1024, 1200, 1280, and 1512 px. At each width it checks:
  - no scroll of the whole page on either axis;
  - no visible control or text that sticks out of the window or its scroll box, other than inside the boxes meant to scroll (Kanban's board, code and command blocks, the map's canvas);
  - no two pieces of text or controls overlapping.

  It also checks:
  - the sidebar's state at each width;
  - the drawer's keyboard behaviour (FR-005 to FR-007);
  - the band on each platform (FR-003);
  - one-line headings (FR-012);
  - Settings' command block (FR-020);
  - the settling of FR-026.
- FR-029: The docs follow the change:
  - the owner's decision in `docs/product-decisions.md`, with docs-governance;
  - `docs/design/desktop-app.md`'s spacing, alignment, window, Linux, and Settings sections, covering the breakpoints, the drawer, the gutter, and the band;
  - `docs/development/desktop-app.md` on running the layout suite;
  - `docs/development/setup.md` on the browser download, the Arch packages it needs, and CI;
  - `docs/development/writing-tests.md` on Playwright tests in Given/When/Then.

## Non-Functional Requirements

- NFR-001: Alignment stays pedantic. Every new spacing value comes from the 4 to 48 scale, except the two system-derived macOS values (`--titlebar` and the lights' width). Breakpoints are named once, as tokens or documented constants, and are content-driven: container queries for components, and the one 720 px window query for the shell.
- NFR-002: Accessibility doesn't regress:
  - the jsdom view tests (axe, Tab reach, native controls, the read-only buttons) pass for every view;
  - every layout is fully keyboard-usable;
  - focus is visible in both themes;
  - reduced motion turns off the drawer's slide and every new transition.
- NFR-003: The layout suite is stable: three runs in a row pass with no retries, and it takes under 3 minutes on the Mac.
- NFR-004: Nothing new reaches the app's runtime. Playwright and its browser are development tools only, and the CSP, capabilities, read-only boundary, and the no-network tests are unchanged.
- NFR-005: The wide layouts at 1280 px and above look as they do today, apart from the fixes: no regression for the owner's full-screen use.

## Acceptance Criteria

- AC-001: At each width of FR-028, on both platforms, the layout suite passes for every view, so there's no page scroll, clipping, or overlap. That includes the reported cases:
  - home at 720, 756, 1000, and 1200 px;
  - Settings at 720 and 756 px;
  - the workspace list header at 720 and 756 px;
  - Waiting on you's heading at 720 and 756 px.
- AC-002: At 1200 px, with the fixtures, the workspace card shows each workspace's whole name and path apart from the metrics.
- AC-003: On Linux there's no empty band above Open reference, and the field is centred on the toolbar's centre line. On macOS the 52 px band is still there.
- AC-004: Below 720 px:
  - the sidebar is a drawer, with a Menu button showing the waiting count;
  - the keyboard scenario of FR-005 to FR-007 passes;
  - at 720 px and above, the sidebar is inline and there's no Menu button.
- AC-005: In Settings at 360 px, labels sit above values, and the `git clone` line is one unbroken line inside a box that scrolls sideways. At 1512 px the scroll bar is at the window's right edge.
- AC-006: The three empty-list cases show their three messages (FR-022), in a component test.
- AC-007: A Rust test pins the tray's title and the larger icon's source. A core test pins the setup prompt's install text for each delivery, Linux naming `orc-notes-bin` and `makepkg -si` and macOS the cask.
- AC-008: The settling cause is written in the track's learning, and a layout test shows no layout shift or animation after the documented ones end following a view switch (FR-026).
- AC-009: `task check` passes on the Mac. The PR's CI run passes on Linux with the layout suite. The suite has been run once by hand under WebKit on the Mac.
- AC-010: The owner checks the app by hand on Omarchy and on macOS at full screen, half screen, and the narrowest width, with the drawer, the tray, and the setup prompt (Track-level User Manual Verification).

## Dependencies

No track dependencies. PR #76, the updater fix, changes `apps/desktop/src/routes/about/+page.svelte` and its test. The Settings phase starts only after it merges into `main`, and `main` comes into this branch by merge.

## Additional Information

- Causes found on 2026-12-01:
  - The card's grid gives its metrics a fixed 336 px column, though they need 368 px.
  - The home grid keeps a fixed 384 px panel beside it.
  - Settings' 200 px label column never stacks, and its scroll box also carries the `max-width`.
  - The toolbar's actions don't shrink, so the breadcrumb, which can shrink, takes all the loss.
  - The sidebar's `.lights` band is on every platform.
  - The tray sets no title, and the ksni backend falls back to the item's ID.
  - `INSTALL_CLI` is one Homebrew constant.
  - The list's default view leaves out done entries, so "no match" is shown for a workspace with no unfinished entries.
- Recommended collapse: an off-canvas drawer, not an icon rail.
  - The sidebar is mostly named items: every workspace shares the folder icon, and Open reference is a text field. A rail would show identical icons and hide the names people choose by.
  - At 360 px, a 48 px rail would take 13% of the width all the time.
  - The drawer keeps one sidebar component, its content and its order, and is a pattern people know from narrow windows.
  - The Menu button sits in the existing toolbar, so no new bar is added.
- Engine: Playwright's WebKit build doesn't run on Arch, so `task check` uses Chromium (the owner chose this on 2026-12-01). Grid, flex, and container-query geometry agree between the engines; WebKit runs once by hand on the Mac, and the owner's manual pass covers WKWebView and WebKitGTK.
- Container queries are in WebKit from Safari 16, inside the app's macOS 13 floor, and in current WebKitGTK.
- `.cadre/tech-stack.md` gains Playwright through the next Cadre refresh, since `.cadre/` changes only through Cadre's commands.
- Risk: headless Chromium's dependencies on Arch. `setup.md` names the `pacman` packages, and the owner's manual pass runs `task check` on Arch.
- No screenshot or window is taken or opened on the owner's machines. Layouts are checked by geometry in a headless browser, and offscreen headless captures are used only for the agent's own review.

## Dependent-track impact

`release-arch-linux` (in progress) owns the Linux packaging. This track changes only the tray and the setup prompt's advice, built from the same `updates` constants, so turning `ON_AUR` on still updates every place. `sync-service` (in progress) may add Settings rows. They follow FR-019's stacking with no extra work, and its Settings changes merge through `main`.

## Approval

Pending: the orchestrator approves on the owner's behalf.
