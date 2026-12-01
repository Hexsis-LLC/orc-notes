# Plan: Release Orc Notes for Arch Linux

- Track: `release-arch-linux`
- Spec revision: 3
- Plan revision: 4
- Status: proposed

The phases run in this order:

1. Phase 1 records the owner's decision and ADR 0014.
2. Phase 2 makes the code build and `task check` pass on Linux, with tests that can't reach real data.
3. Phase 3 switches updates off on Linux and fixes the installed CLI's advice.
4. Phase 4 makes the app fit Linux: its window, tray icon, keys, Settings, deep links, and single instance.
5. Phase 5 adds the Linux release build, the tarball, the PKGBUILD, and a dry run that leaves the machine unchanged. It needs only Phase 2, so it can run beside Phases 3 and 4.
6. Phase 6 adds the upload to the Mac build's release and the AUR script.
7. Phase 7 writes the docs and runs the final checks.
8. Phase 8 is the first Linux release, in the next version after 0.3.0, with the Mac build in the same release. The orchestrator runs it with the owner's go, and its manual gate is the owner's checks on Omarchy. Publishing to the AUR isn't part of it: that follows once the owner has an AUR account.

The track works on `feat/linux-release` from `origin/main` (`74ae0df`). It merges `origin/main` in when needed, never rebasing.

Guardrails for every phase:

- No builder runs `sudo`, `pacman -S/-R/-U`, `yay`, or `makepkg -i/-s`. None installs the package, runs Homebrew, or runs or opens a marked release build.
- No builder pushes a tag, uploads to or edits a GitHub release, or pushes to the AUR.
- No builder touches `~/.local/share/com.hexsis.orcnotes`, `~/.local/share/*orcnotes*`, `~/.claude`, `~/.local/bin`, or `~/.local/share/applications`. Every test, build, and app launch uses a temporary `HOME`, `XDG_*`, `PATH`, `CLAUDE_CONFIG_DIR`, and `ORCNOTES_DATA_DIR` (NFR-001).
- A missing system package is named for the owner, never installed.
- Every refusal follows `.cadre/patterns/actionable-refusals.md`. Every test follows `docs/development/writing-tests.md` and the `gwt-tester` skill. Every Svelte change uses the `svelte` MCP server and `svelte-autofixer`. Every doc change follows the `docs-governance` skill.
- Every phase ends with `task check` passing on Linux, and on macOS where the phase changes code that macOS compiles, run by the orchestrator on the owner's Mac.

## Phase 1: The decision and the ADR

- Phase dependencies: none

### Outcome

The register records the owner's Linux decision with its Changed notes. ADR 0014 records the Linux release's hard-to-reverse choices, and ADRs 0011 to 0013 carry dated amendments. Manual verification: read the new entry and the notes against the owner's words in the spec, the agreement search's list of outcomes, ADR 0014, and the amendments.

- [x] T1.1 Load the `docs-governance` skill. Add the register entry "Release Orc Notes for Arch Linux through the AUR", accepted on 2026-11-30, quoting the owner's words and three choices. Add dated Changed notes, linking it, to "Ship one bundle from GitHub Releases, macOS first", "Release Orc Notes unsigned through our own Homebrew tap", and "Test the desktop app only through a Homebrew release". Run the agreement search over every doc, ADR, dated record, and `.cadre/` file, and record each outcome in the phase learning. Amend `docs/product/overview.md`'s Distribution section to agree. List the `.cadre/` files the Cadre refresh must change (FR-001, AC-001). <!-- commit: 8d20996769f20156312ff4730501562ad520d4ff -->
  - Task dependencies: none
  - Commit group: decision
- [x] T1.2 Write ADR 0014, "Release Orc Notes for Linux as a tarball and an AUR `-bin` package". It covers the hand-made tarball from `tauri build --no-bundle`, `SHA256SUMS-linux-x86_64` beside an unchanged `SHA256SUMS`, the reverse-DNS desktop file and icon, the single-instance plugin on Linux, the tray icon on Linux with close hiding to it only while a StatusNotifierItem host is registered, the updater plugin as a macOS-only dependency with no update check on Linux, the release mark's Linux rule (`/usr/bin/orc-notes`), and `depends` proved from `NEEDED` and `pacman -Qo`, each with the options considered. List it in `docs/adr/README.md`, and add dated amendment notes to ADRs 0011, 0012, and 0013 (FR-017). <!-- commit: 8d20996769f20156312ff4730501562ad520d4ff -->
  - Task dependencies: T1.1
  - Commit group: decision
- [x] T1.3 User Manual Verification <!-- commit: 8d20996769f20156312ff4730501562ad520d4ff -->

- Phase completion commit: `8d20996769f20156312ff4730501562ad520d4ff`

## Phase 2: Build and test on Linux

- Phase dependencies: P1

### Outcome

`task check` passes on this Arch machine from a clean checkout. The desktop tests can't reach `~/.local/share` through `XDG_DATA_HOME`. macOS-only code is compiled only for macOS. The data folder and the rename's move have Linux rules and tests. Manual verification: run `task check` on Linux in the isolated environment and read its result; the orchestrator runs `task check` on the owner's Mac; read the isolation test and the Linux data-folder tests.

- [x] T2.1 Test first: add a test that the desktop tests' app-data base resolves inside the missing folder when `XDG_DATA_HOME` is set, and watch it fail. Then make `scripts/test-desktop.sh` point `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, and `XDG_STATE_HOME` inside its missing folder, and make the CLI's and the core's test harnesses set them to each test's temporary folders (FR-003, AC-003). <!-- commit: 20cd437 -->
  - Task dependencies: none
  - Commit group: isolation
- [x] T2.2 Compile macOS-only code only for macOS: `RunEvent::Reopen` and the `macos` module, and `tauri-plugin-updater` as a `cfg(target_os = "macos")` dependency, with `updater.rs` and its commands gated to macOS. Give `build-macos.sh`'s tests a stand-in `uname`. Gate the `orcnotes update` hand-off tests that run `open` to macOS, with a comment naming the Linux `ETXTBSY` race. Run every desktop test on Linux, and fix or gate each failure, saying why. `task check` passes on Linux (FR-002, AC-002). <!-- commit: ff8e4af -->
  - Task dependencies: T2.1
  - Commit group: linux-build
- [x] T2.3 Test first: on Linux, the core's `app_data_base()` joined with `com.hexsis.orcnotes` equals Tauri's `app_data_dir()`. `state::may_move` allows the move on Linux only when the build is marked, isn't a debug build, and the canonical executable is `/usr/bin/orc-notes`, with Given/When/Then cases for each input. Resolving the folder with no `com.exaby73.ornotes` folder creates nothing beyond a fresh install's files, in the CLI and the app's state. Then make the change, keeping the macOS rule byte for byte (FR-004, AC-003, AC-004). <!-- commit: 279609b -->
  - Task dependencies: T2.2
  - Commit group: data-folder
- [x] T2.4 User Manual Verification <!-- commit: 279609b -->

- Phase completion commit: `279609b`

## Phase 3: Updates and the installed CLI on Linux

- Phase dependencies: P2

### Outcome

On Linux nothing checks for updates or reaches the network. `orcnotes update` refuses with `UPDATES_FROM_PACKAGE_MANAGER` and the package-manager command, and the skill says so. A packaged CLI shadowed on `PATH` gets removal advice that works. Manual verification: run the built CLI against temporary folders on Linux and read each refusal; read the skill's change; `task check` passes on Linux and macOS.

- [x] T3.1 Test first: the core states each platform's update delivery (macOS: the app's updater; Linux: the system package manager). On Linux, `orcnotes update` and `orcnotes update checks on|off` refuse with the new `UPDATES_FROM_PACKAGE_MANAGER`, placed between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`, and read or write no `settings.json`. The message and `details.commands` come from one core constant saying whether `orc-notes-bin` is on the AUR: while it isn't (now), the PKGBUILD rebuild commands, and once it is, `yay -Syu orc-notes-bin`. Tests cover both values. Update `skills/orcnotes/SKILL.md` for the code and the Linux behaviour. The skill text test passes. Record the advice-running limit in the test's comment (FR-006, AC-006). <!-- commit: 503ffd5 -->
  - Task dependencies: none
  - Commit group: updates
- [x] T3.2 Test first: on Linux the app registers no updater and starts no automatic check, and its manual check command refuses with the same code. A test with a source that counts its calls finds zero. The network test still passes on both platforms (FR-006, NFR-002, AC-006). <!-- commit: 503ffd5 -->
  - Task dependencies: T3.1
  - Commit group: updates
- [x] T3.3 Test first: a CLI whose canonical path is `/usr/bin/orcnotes`, shadowed by another `orcnotes` earlier on `PATH`, refuses with `NOT_INSTALLED_CLI`. The refusal names the shadowing one and its removal command (`cargo uninstall --root …`, the asdf steps, or `rm <path>`) and doesn't advise `task install`. A test runs the advice in a temporary `PATH`, then the command succeeds. Make the path that counts as packaged injectable, so the test needs no `/usr/bin` (FR-005, AC-005). <!-- commit: f72c0cc -->
  - Task dependencies: none
  - Commit group: installed-cli
- [x] T3.4 User Manual Verification <!-- commit: f72c0cc -->

- Phase completion commit: `f72c0cc`

## Phase 4: The app on Linux

- Phase dependencies: P3

### Outcome

On Linux the app has the system's window decorations and no menu bar, and a tray icon with Show and Quit. Closing the window hides it to the icon while a StatusNotifierItem host is registered, and quits when none is. Its shortcuts use Ctrl, and back and forward use Alt+Left and Alt+Right. Settings says updates come from the system, with the commands and Copy. A second launch or a link reaches the one running window. Manual verification: read the component and Rust tests. Optionally, launch a debug build to see the window and the tray icon, only with a temporary `HOME`, `XDG_*`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, with deep links tested as `docs/development/desktop-app.md` will say, never registering a scheme in the real home folder. `svelte-autofixer` is clean, and `task check` passes on Linux and macOS.

- [x] T4.1 Test first: a backend command gives the front end its platform once. On Linux the app builds no menu bar and keeps the system's decorations. On macOS the menu, the overlay title bar, and hiding on close are unchanged (FR-008). <!-- commit: 565a487b723c8ca7a80ec50ca85f56fc98d58659 -->
  - Task dependencies: none
  - Commit group: window
- [x] T4.2 Test first: `shortcutFor` takes the platform. On macOS it keeps ⌘ as today. On Linux, Ctrl+L, Ctrl+Shift+C, Ctrl+R (preventing the webview's reload), Ctrl+, and Ctrl+Q work, back and forward are Alt+Left and Alt+Right and Ctrl+[ and Ctrl+], and ⌘ does nothing. Wire it through the shell and run `svelte-autofixer` on each changed component (FR-008, AC-007). <!-- commit: 565a487b723c8ca7a80ec50ca85f56fc98d58659 -->
  - Task dependencies: T4.1
  - Commit group: window
- [x] T4.3 Test first: on Linux, Settings' Updates group shows only the row "Orc Notes updates with your system", with the update commands from T3.1's core constant, Copy with its toast, and the app's version. The data folder's action reads "Show in Files". macOS's Settings is unchanged. Use the `svelte` MCP server and run `svelte-autofixer` until it's clean (FR-007, AC-007). <!-- commit: 3807734 -->
  - Task dependencies: T4.1
  - Commit group: settings
- [x] T4.4 Test first: add `tauri-plugin-single-instance` with its `deep-link` feature as a Linux-only dependency, after checking its licence and the crates it adds to `Cargo.lock`, which go in the phase learning. A second launch's arguments bring the window forward and route each `orcnotes://` or `ornotes://` link through `deep_link::open`. The app never calls the deep-link plugin's runtime `register` (FR-009, AC-008). <!-- commit: 5cdda8a -->
  - Task dependencies: T4.1
  - Commit group: deep-links
- [x] T4.5 Test first: on Linux the app shows a tray icon through Tauri's tray support, with the app's icon. Clicking it, or its menu's Show, shows the window, and Quit exits. Closing the window hides it while a StatusNotifierItem host is registered on the session bus (`org.kde.StatusNotifierWatcher` with a registered host), and quits when none is, checked when the window closes. A relaunch or a link shows the hidden window through T4.4's path. The host check is injectable, so the tests need no session bus. macOS gets no tray (FR-019, AC-015). <!-- commit: eef2fc9 -->
  - Task dependencies: T4.1, T4.4
  - Commit group: tray
- [x] T4.6 User Manual Verification <!-- commit: df2c94493aaeff1c64b05211cc97a88c3856f8ca -->

- Phase completion commit: `df2c94493aaeff1c64b05211cc97a88c3856f8ca`

## Phase 5: The Linux release build and the dry run

- Phase dependencies: P2

### Outcome

`scripts/release/build-linux.sh` builds and checks the tarball, `SHA256SUMS-linux-x86_64`, the PKGBUILD, and the `.SRCINFO`, and marks only a real release. `scripts/release/dry-run-linux.sh` builds the package with plain `makepkg` in a temporary folder, checks it, and leaves the machine as it was. Manual verification: run `scripts/release/dry-run-linux.sh` on this machine. Compare `pacman -Q` and the guarded paths before and after. Read the rendered PKGBUILD, its `depends`, and the package's file list. `task check` passes.

- [x] T5.1 Test first: `release-tools pkgbuild --template packaging/aur/PKGBUILD.in --version <v> --sha256 <d>` and `release-tools srcinfo` render the PKGBUILD and `.SRCINFO`, refusing an unknown or leftover placeholder. On Linux, a test checks that the `.SRCINFO` equals `makepkg --printsrcinfo` for the rendered PKGBUILD, run in a temporary folder, and a comment says why the test is Linux-only (FR-012, AC-012). <!-- commit: df9616a02959a50fe9bb0b02998b4fbb1fbe9f6a -->
  - Task dependencies: none
  - Commit group: aur-tools
- [x] T5.2 Add `packaging/linux/com.hexsis.orcnotes.desktop` (FR-009's `Exec` and `MimeType`, `Icon=com.hexsis.orcnotes`, `Categories=Development;`). Add `packaging/aur/PKGBUILD.in` (FR-012: `orc-notes-bin`, `x86_64`, `provides`, `conflicts`, `depends`, `options=('!strip' '!debug')`, the reviewed extras `xdg-utils` and `hicolor-icon-theme`, no maintainer line, and `package()` installing exactly the listed files), and allow `ornotes` in `scripts/check-names.allow` for the desktop file's `MimeType` line, with its reason. `desktop-file-validate` passes (FR-009, FR-011, FR-012, AC-008). <!-- commit: df9616a02959a50fe9bb0b02998b4fbb1fbe9f6a -->
  - Task dependencies: T5.1
  - Commit group: aur-tools
- [x] T5.3 Test first, with stand-in `cargo`, `pnpm`, `uname`, `readelf`, `pacman`, and `desktop-file-validate`: `scripts/release/build-linux.sh` refuses off Linux x86_64, on a missing tool (naming the `pacman -S --needed` command), on a changed tree for a release, and on `RELEASE_OUT` outside `target/`. It marks the build with `ORCNOTES_RELEASE_BUILD=1` only for a real release. It checks the CLI's version, ELF x86-64, the desktop file, `depends` against the `NEEDED` owners (failing on a missing or extra package), and the tarball's exact file list. It writes the tarball, `SHA256SUMS-linux-x86_64`, the PKGBUILD, the `.SRCINFO`, and `build-info`. Then write the script (FR-010, FR-011, NFR-006, AC-009). <!-- commit: 99876e9630532b933d13a163e5c4e6409b3c7af9 -->
  - Task dependencies: T5.2
  - Commit group: linux-build-script
- [x] T5.4 Write `scripts/release/dry-run-linux.sh` (FR-013): an unmarked build into `target/release-dry-run-linux`, and a PKGBUILD whose source is the local tarball. It runs plain `makepkg` with `BUILDDIR`, `PKGDEST`, `SRCDEST`, `LOGDEST`, and `HOME` in one temporary folder, checks the package's file list and `.SRCINFO`, and runs the extracted `orcnotes --version` with temporary folders. Cleanup on exit keeps only the text files. Run it on this machine. Record `pacman -Q` before and after, the guarded paths unchanged, the real `depends` list, and any system package found missing (named for the owner, never installed) (FR-013, AC-010). <!-- commit: 5320260b4f34b4741e59ec44cb34ee11a6f7555b -->
  - Task dependencies: T5.3
  - Commit group: linux-dry-run
- [x] T5.5 User Manual Verification <!-- commit: 5320260b4f34b4741e59ec44cb34ee11a6f7555b -->

- Phase completion commit: `5320260b4f34b4741e59ec44cb34ee11a6f7555b`

## Phase 6: Upload to the release, and the AUR

- Phase dependencies: P5

### Outcome

`scripts/release/publish-linux.sh` attaches the Linux files to the tag's draft or published release, never replacing anything, and checks them byte for byte. `publish-release.sh --publish` accepts exactly those two files. `scripts/release/update-aur.sh` shows, writes, or pushes the PKGBUILD and `.SRCINFO` only for a published release with a matching digest. Manual verification: read the scripts and run `cargo test -p release-tools`; `task check` passes on Linux and macOS.

- [x] T6.1 Test first, with a stand-in `gh`: `scripts/release/publish-linux.sh <out> <tag>` covers each refusal in FR-014, uploads to a draft and to a published release, makes an idempotent rerun, compares each uploaded file byte for byte after uploading, and never runs `--clobber`, `delete-asset`, `release create`, or `release edit`. Then write the script (FR-014, NFR-005, AC-011). <!-- commit: 6044984 -->
  - Task dependencies: none
  - Commit group: publish-linux
- [x] T6.2 Test first: `publish-release.sh --publish` accepts a draft holding the four Mac files plus exactly `Orc.Notes_<v>_linux_x86_64.tar.gz` and `SHA256SUMS-linux-x86_64`, with the tarball's digest matching. It refuses any other extra file, or a Linux pair whose digests don't match. Its published rerun still compares only `SHA256SUMS`. Pin `latest.json`'s exactly four `darwin` keys. The Mac's existing tests are unchanged (FR-014, NFR-003, AC-011). <!-- commit: 6044984 -->
  - Task dependencies: T6.1
  - Commit group: publish-linux
- [x] T6.3 Test first, with a stand-in `gh` and `git`: `scripts/release/update-aur.sh <out>` shows the files by default, copies them into `packaging/aur/orc-notes-bin/` with `--write`, and with `--push` commits them in a temporary clone of `ssh://aur@aur.archlinux.org/orc-notes-bin.git` and pushes. Each mode refuses unless the tag's release is published and its `SHA256SUMS-linux-x86_64` lists the PKGBUILD's digest. `--push` refuses without SSH access to the AUR, naming the account setup. `--push` stays unused until the owner has an AUR account. Then write the script (FR-015, AC-012). <!-- commit: c29a561 -->
  - Task dependencies: none
  - Commit group: aur-push
- [x] T6.4 User Manual Verification <!-- commit: c29a561 -->

- Phase completion commit: `c29a561`

## Phase 7: Docs and the final checks

- Phase dependencies: P3, P4, P6

### Outcome

The docs say how to install Orc Notes on Arch, how a release adds the Linux build, and how to work on Orc Notes on Linux. The final dry run and `task check` pass on Linux, and `task check` passes on macOS. Manual verification: read `install.md`, `release.md`, `setup.md`, and the desktop-app docs against the spec. Check every link. Run the dry run and `task check` on Linux, and have the orchestrator run `task check` on the Mac.

- [x] T7.1 Rewrite `docs/operations/install.md` as "Install Orc Notes", with macOS and Arch Linux sections. The Arch section leads with `makepkg -si` from `packaging/aur/orc-notes-bin/`, says `yay -S orc-notes-bin` comes once the package is on the AUR, and covers the tray icon (FR-017). Extend `docs/operations/release.md` with the Linux parts, what a release publishes for Linux, each script's refusals, the Linux dry run, the AUR account setup, the Linux steps after the Mac draft, and recovery (FR-014, FR-015, FR-017). <!-- commit: d74f10a -->
  - Task dependencies: none
  - Commit group: docs
- [x] T7.2 Extend `docs/development/setup.md` with Linux development: the exact `pacman -S --needed` packages and the `XDG_*` isolation rule. Extend `docs/development/desktop-app.md` with testing deep links on Linux without registering anything in the real home folder. Extend `docs/design/desktop-app.md` with the Linux window, keys, and Settings row. Update `docs/README.md`. Check every relative link and anchor touched (FR-017). <!-- commit: d74f10a -->
  - Task dependencies: none
  - Commit group: docs
- [x] T7.3 Run `scripts/release/dry-run-linux.sh` and `task check` on this machine in the isolated environment, and have the orchestrator run `task check` on the owner's Mac. Record each result in the phase learning (AC-002, AC-010). <!-- commit: d74f10a -->
  - Task dependencies: T7.1, T7.2
  - Commit group: docs
- [x] T7.4 User Manual Verification <!-- commit: d74f10a -->

- Phase completion commit: `d74f10a`

## Phase 8: The first Linux release

- Phase dependencies: P7

### Outcome

The next release after 0.3.0, the first whose tag contains this track, holds the Mac files and the Linux tarball and `SHA256SUMS-linux-x86_64`, all at the new version. `packaging/aur/orc-notes-bin/` holds its PKGBUILD and `.SRCINFO`, and the owner has installed it on Omarchy and run the checks. The orchestrator runs every outward command with the owner's go. Builders only prepare them. Manual verification: the owner's checks on Omarchy after installing (AC-013):

1. installing with `makepkg -si` in `packaging/aur/orc-notes-bin/`, and comparing `pacman -Ql orc-notes-bin` with FR-012;
2. `command -v orcnotes` and `orcnotes --version`, with no `NOT_INSTALLED_CLI`;
3. the launcher entry and icon, the real workspaces, and the class in `hyprctl clients`;
4. a CLI write showing live;
5. `xdg-open` of an `orcnotes://` reference while the app is open and while it is closed, and one window on relaunch;
6. Ctrl+L, Ctrl+Shift+C, Ctrl+R, Ctrl+,, Alt+Left and Alt+Right, and Ctrl+Q;
7. Settings' Updates row with the update commands, the CLI row at `/usr/bin/orcnotes`, and installing the skill;
8. `orcnotes update` refusing with `UPDATES_FROM_PACKAGE_MANAGER`;
9. the tray icon appearing in the bar, closing the window hiding it to the icon, clicking the icon restoring it, and the icon's Quit quitting the app;
10. `sudo pacman -R orc-notes-bin` keeping the data folder.

- [x] T8.1 In a reviewed pull request, set the workspace version to the next version after 0.3.0 and update the lock file with `cargo update --workspace`. Check the preconditions, and write the exact commands for the orchestrator: this track has merged into `main`; the Cadre refresh from FR-001 has run; the owner gave the go; the tag for the new version is on GitHub at a commit that contains this track; and the Mac flow's draft exists for the tag. The commands are `scripts/release/build-linux.sh` at the tag on this machine, `scripts/release/publish-linux.sh target/release-bundle-linux v<version>`, and `scripts/release/update-aur.sh target/release-bundle-linux --write` in a pull request. Publishing to the AUR isn't part of this phase (FR-018). Ordering rule: the release's `packaging/aur/orc-notes-bin/` PKGBUILD and `.SRCINFO` are on `main` before any build whose `UPDATES_FROM_PACKAGE_MANAGER` refusal sends someone to update from there is released or installed. <!-- commit: b6e3230 -->
  - Task dependencies: none
  - Commit group: first-linux-release
- [x] T8.2 Once the orchestrator has run the build and upload with the owner's go, commit the rendered `packaging/aur/orc-notes-bin/PKGBUILD` and `.SRCINFO` from `update-aur.sh --write`. Record the release's assets, `latest.json`'s keys, and the PKGBUILD's digest against `SHA256SUMS-linux-x86_64` (FR-014, FR-015, AC-014). <!-- commit: b6e3230 -->
  - Task dependencies: T8.1
  - Commit group: first-linux-release
- [x] T8.3 Once T8.2's `packaging/aur/orc-notes-bin/` PKGBUILD and `.SRCINFO` are on `main`, prepare the root `README.md`'s Arch Linux text as a commit on top of `main`: the text recorded in `learning.md` under Phase 7, "The README's Arch Linux text for T8.3", with the release's real version in place of `<version>`. Run `task check` on that exact commit, and once the first Linux release is published, push it straight to `main` yourself, as the owner's rule for README changes allows, and give the orchestrator its SHA (review #67 round 1). The README never says Orc Notes runs on Arch before its commands work. <!-- commit: 1fd18a11f9a1be705af78a370de901e29451caa7 -->
  - Task dependencies: T8.2
  - Commit group: readme-linux
- [x] T8.4 User Manual Verification <!-- commit: 1fd18a11f9a1be705af78a370de901e29451caa7 -->

- Phase completion commit: `1fd18a11f9a1be705af78a370de901e29451caa7`

## Phase 9: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria.

- [x] T9.1 User Manual Verification <!-- commit: 621b1d146 -->

- Phase completion commit: `621b1d146`

## Approval

The owner approved the plan on 2026-11-30 ("Approve"), with the answers in the spec's Additional Information, relayed by the orchestrator, who decided the rest under the owner's standing rules.

Revision 2, 2026-11-30: T8.1 gains the ordering rule for the PKGBUILD on `main`, approved by the orchestrator under the owner's standing rule 2.

Revision 3, 2026-11-30: T5.2's reviewed extras drop `libayatana-appindicator`, approved by the orchestrator under the owner's standing rule 4.

Revision 4, 2026-11-30: phase 8 gains T8.3, which pushes the README's Arch Linux text straight to `main` after the first Linux release's PKGBUILD is there, so phase 7 changes no README (review #67 round 1), approved by the orchestrator under the owner's standing rule 2.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
