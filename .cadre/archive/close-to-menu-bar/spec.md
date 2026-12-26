# Specification: Ask whether closing the window keeps Orc Notes running

- Track: `close-to-menu-bar`
- Type: `feature`
- Revision: 1
- Status: proposed

## Goal and scope

GitHub issue [#192](https://github.com/Hexsis-LLC/orc-notes/issues/192). The owner said on 2026-12-12, relayed by the orchestrator:

> "I want a setting on Linux and Mac since they have a menu bar controller. When the window is closed, it will ask me whether I want to exit the app completely or just exit the window and leave it open in the menu bar. Do that, and also add a setting for it in the settings that I can go and change."

**What's true today** (read from `main` at `3a8c4230`):

- `src-tauri/src/lib.rs`'s `CloseRequested` handler asks `tray::close_action(linux, host_registered)`: on macOS it always hides the window, and the Dock icon brings it back (`RunEvent::Reopen`); on Linux it hides the window while a StatusNotifierItem host is registered, checked at each close, and quits otherwise (release-arch-linux FR-019, ADR 0014). Nothing asks, and no setting changes it.
- macOS has **no menu bar item**: only Linux builds a tray icon (`tray::build`, Show and Quit). The macOS Dock icon stays while the window is hidden.
- Quitting doesn't pass through `CloseRequested`: ⌘Q is the app menu's predefined Quit, Ctrl+Q on Linux calls `quit_app` (`app.exit(0)`), the tray's Quit calls `app.exit(0)`, and the update's Restart calls `app.restart()`. ⌘W (File › Close Window) and Ctrl+W on Linux (`getCurrentWindow().close()`) do pass through it.
- The app writes only what ADR 0007 lists: the skill copy, `settings.json`'s update switch, the sync connection, a person's workspace delete, its log, and its view preferences.

**In scope:**

- A **close behaviour** setting on this machine: Ask every time (the default), Keep running in the menu bar (the tray on Linux), or Quit.
- The **close prompt**: the app's own dialog, shown when the window is closed with Ask set, with "Don't ask again", which writes the setting.
- A **menu bar item on macOS**, with the Linux tray's Show and Quit, from a template image of the mark, so a window kept running has somewhere to come back from; and the Dock icon hidden while the window is.
- Settings › General, a new first group, with the setting.
- The docs: the register, ADRs 0007 and 0014's notes, the design doc, the brand README, and the install doc's tray text.

**Out of scope:**

- Launching at login, hiding at launch, or any other window setting.
- A count or badge on the menu bar item or the tray icon, or more items in its menu.
- Changing how ⌘Q, Ctrl+Q, the tray's Quit, or the update's Restart quit.
- The CLI: it neither reads nor sets the close behaviour.

## Functional Requirements

- FR-001: **The setting.** The close behaviour is one of `ask`, `keep_running`, or `quit`, stored as `{"on_close": "<value>"}` in `window.json` in the data folder, written whole (`whole_file::replace`, as `settings.json` is). A missing file or field reads as `ask`. A file that isn't valid JSON, or holds another value, reads as `ask` and is logged once per read in the app's log, so a damaged file never quits the app or hides its window unasked. Only the desktop app reads or writes it.
- FR-002: **Where it applies.** The window can be kept running only where something can bring it back: on macOS always, through the menu bar item (FR-006) and the Dock; on Linux only while a StatusNotifierItem host is registered, checked at each close within `tray::HOST_CHECK_LIMIT` as today. Where it can't, as on a Linux desktop with no bar that hosts tray icons, closing the window quits, whatever the setting, without asking, as release-arch-linux FR-019 decided, so the window is never left where nothing brings it back.
- FR-003: **Deciding a close.** One pure function decides what a close request does from the setting and whether the window can be kept running: `quit` quits; `keep_running` hides; `ask` asks; and any of them quits when it can't be kept running. On `ask` the app prevents the close, keeps the window shown, and emits `close-requested` to the front end. A second close request while the prompt is open emits the event again and changes nothing else.
- FR-004: **The close prompt.** On `close-requested` the front end shows a modal dialog, styled like the app's other dialogs (`AbandonDeletesDialog`, `DeleteWorkspaceDialog`):
  - title "Keep Orc Notes running?";
  - body, on macOS: "Orc Notes can keep running in the menu bar, where its icon opens this window again, or quit."; on Linux: "Orc Notes can keep running in the tray, where its icon opens this window again, or quit.";
  - a checkbox "Don't ask again", unchecked, with the hint "Change this in Settings › General.";
  - buttons, in order: Cancel, Quit, Keep running (the default, focused when the dialog opens).

  Keep running and Quit call `answer_close` with the choice and the checkbox. Cancel, Escape, or a click on the backdrop closes the dialog and leaves the window open, calling nothing. The dialog is labelled by its title and described by its body; focus returns where it was when it closes without closing the window. A second `close-requested` while it's open keeps the one dialog. The dialog is mounted in the root layout, so it shows over every view and over the database's state screen.
- FR-005: **Answering the prompt.** `answer_close { choice: 'keep_running' | 'quit', remember: boolean }` writes the setting to the choice first when `remember` is true, then hides the window (FR-007) or quits. A failed write still closes as chosen and logs the failure; the front end isn't told, since its window is gone. With `remember` false it writes nothing.
- FR-006: **The menu bar item on macOS.** The app adds a menu bar item at launch on macOS, titled Orc Notes for assistive technology, with a template image (`icon_as_template`), so macOS draws it in the menu bar's colour in light, dark, and tinted menu bars. Its menu has the Linux tray's two items, Show Orc Notes and Quit Orc Notes; clicking the item opens the menu, as macOS menu bar items do. The image is a new brand file, `docs/design/brand/menu-bar.svg`, drawn from the hand-tuned 32 px mark (`icon-32.svg`) without the icon's square: the ink as the template's opaque shapes and the cut-outs transparent. Its PNG in `src-tauri/icons/` is 36 px tall, for the menu bar's 18 pt at 2×. The item is shown whatever the setting, like the Linux tray icon.
- FR-007: **Keeping running, and the Dock.** Hiding the window to keep running also hides the Dock icon on macOS (`ActivationPolicy::Accessory`), so the app lives in the menu bar alone, as the owner asked. Every path that shows the window again (`deep_link::show_main`: the menu bar item's Show, the Dock's reopen, a second launch from Finder, an `orcnotes://` link, and the app menu's items) first restores the Dock icon (`ActivationPolicy::Regular`). Linux has no Dock; hiding there is unchanged.
- FR-008: **Quitting still quits.** ⌘Q, Ctrl+Q, Quit Orc Notes in the menu bar item's or the tray's menu, and Restart Orc Notes after an update quit or restart without asking and without reading the setting. ⌘W and Ctrl+W close the window, so they follow the setting.
- FR-009: **Settings › General.** A new group, General, comes first in Settings, above Updates. Its one row, "Closing the window", has a native `<select>` labelled by the row, with the options "Ask every time", "Keep running in the menu bar" (on Linux "Keep running in the tray"), and "Quit Orc Notes". The row's value reads "What the close button and ⌘W do. ⌘Q always quits." (on Linux "What closing the window and Ctrl+W do. Ctrl+Q always quits."). Changing it calls `set_close_behaviour`, confirms with a toast ("Closing the window now asks" / "…now keeps Orc Notes running" / "…now quits Orc Notes"), and shows a failure as Settings' other rows do. On Linux while no tray host is registered, the row's note says: "No bar is showing the tray icon, so closing the window quits Orc Notes. This setting applies once one does." The select stays enabled, since a bar may start later.
- FR-010: **Keeping Settings current.** A change made from the prompt's "Don't ask again" emits `close-behaviour-changed`, and an open Settings reads the setting again, so it never shows a stale choice.
- FR-011: **The command contract.** Three commands join ADR 0007's pinned lists, 41 in all:
  - `close_behaviour` reads `{ on_close: 'ask' | 'keep_running' | 'quit', can_keep_running: boolean }`, where `can_keep_running` is FR-002's answer now; it writes nothing;
  - `set_close_behaviour { on_close }` writes `window.json` and returns what `close_behaviour` would; an unknown value is refused with `INVALID_INPUT`, writing nothing;
  - `answer_close { choice, remember }` (FR-005).

  Each manages Orc Notes itself and touches no session, entry, instruction, or workspace. The capability gains their three permissions and nothing else; the CSP is unchanged. The dev fixture backend answers all three.
- FR-012: **Docs.** The register records the owner's request as a decision with the orchestrator's choices (FR-001's default and storage, FR-002, FR-006, FR-007, FR-009's placement), adding a dated Changed note to "Release Orc Notes for Arch Linux through the AUR", whose "closing the window hides it to the icon" becomes the setting's default of asking. ADR 0007 gains a dated note for the three commands and the `window.json` write, and ADR 0014 one for the Linux close behaviour. `docs/design/desktop-app.md` describes the setting, the prompt, the menu bar item, the Dock, and the contract; `docs/design/brand/README.md` lists `menu-bar.svg` and how its PNG is made; `docs/operations/install.md`'s tray text says what closing does. `GLOSSARY.md` gains no term unless the domain-modeling review finds one is needed.

## Non-Functional Requirements

- NFR-001: **Never stranded.** No setting, file content, or failure leaves the app running with its window hidden and nothing that can bring it back (FR-002, FR-001's fallback to `ask`).
- NFR-002: **Accessible.** The prompt and the row pass the view tests' axe-core check, every control is a native button, checkbox, or select reachable by Tab, and the dialog traps focus as a modal `<dialog>` does.
- NFR-003: **Responsive.** The prompt and Settings › General fit from 360 px to 1512 px wide on macOS and Linux with nothing clipped or overlapping, by the layout tests' geometry checks.
- NFR-004: **Isolated tests.** Every test and every try-out uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`; nothing reads or writes the owner's data folder, `~/.claude`, or `~/.codex`; nothing opens anything on the desktop or captures it; screenshots come from headless Playwright over the dev fixtures.

## Acceptance Criteria

- AC-001: Rust tests show the decision function (FR-003) giving ask, hide, and quit for each setting where the window can be kept running, and quit for every setting where it can't.
- AC-002: Rust tests show `window.json` read as `ask` when missing, empty, invalid, or holding another value; written and read back for each value; `set_close_behaviour` refusing an unknown value and writing nothing; and `answer_close`'s `remember` writing the choice only when true.
- AC-003: The boundary tests pin the 41 commands, the capability's permissions, and the front end's list, with the three new ones, and the CSP unchanged.
- AC-004: Vitest component tests show the prompt opening on `close-requested` with Keep running focused; Keep running and Quit calling `answer_close` with the choice and the checkbox; Cancel and Escape calling nothing; a second event keeping one dialog; and the platform's wording.
- AC-005: Vitest tests show Settings › General listing the three options with the stored one selected, a change calling `set_close_behaviour` and toasting, `close-behaviour-changed` reloading the row, and the no-tray note on Linux only while `can_keep_running` is false.
- AC-006: Layout tests show the prompt and Settings › General fitting at every checked width on macOS and Linux, and the view tests' axe-core check passing with the prompt open.
- AC-007: Headless screenshots of the prompt and of Settings › General, on macOS and Linux, light and dark, and of the menu bar template image on a light and a dark menu bar, are attached to the pull request, with their absolute paths reported.
- AC-008: CI's `task check` is green on the pull request's head.

## Dependencies

None declared. The open tracks `desktop-layout-linux`, `workspace-delete`, and `sync-service` touch Settings and the Linux shell; this track only adds a group above Updates and changes the close handler, `deep_link::show_main`, and the tray, so it reads each as merged on `main` and needs no ordering.

## Additional Information

- **Why a file of its own:** `settings.json` holds the settings the CLI and the app share, and the CLI rewrites it whole through the core's `Settings`; an app-only setting there would be dropped by an older CLI's write. `window.json` belongs to the app alone and needs no core change.
- **Why the decision stays in Rust:** with `keep_running` or `quit` set, the close is decided without a round trip to the webview, so a busy or broken page can't stop the window closing. Only `ask` waits for the front end.
- **Why the Dock icon hides:** the owner asked to "leave it open in the menu bar", and a Dock icon beside the menu bar item would show the app twice. Launching the app again from Finder or Spotlight still opens the window (`RunEvent::Reopen`).
- **Risks:** with `ask` set and a front end that never answers, the window can't close by its button; ⌘Q, Ctrl+Q, and the menu bar's Quit still quit. The template image is a new use of the mark, which the owner sees in AC-007's screenshots before release.
- **Rules for every task:** never run the app against the owner's real data, `~/.claude`, or `~/.codex`; never run `task app:dev` against real data; never open anything on the owner's desktop or capture its screen; never point anything at `https://orc.ex3.dev`; every test is Given/When/Then with `gwt-tester`, asserting only what its name says; every Svelte change goes through the `svelte` MCP server and `svelte-autofixer` until clean; every tool comes from asdf. Before a push, run the affected tests and lint and format for the touched files, and `scripts/check-names.sh` after `git add`; CI runs `task check`, and nothing merges until it's green. No force-push or rebase. Manual verification tasks are run by agents, headless, as the owner decided on 2026-12-11.

## Dependent-track impact

- **`desktop-layout-linux`:** its Settings and tray work keeps applying; Settings gains a group above Updates, and the tray's close handling now reads the setting.
- **`workspace-delete`, `sync-service`:** their Settings groups move down one place; nothing else changes.

## Approval

Pending.
