# Specification: Release Orc Notes for Arch Linux

- Track: `release-arch-linux`
- Type: `feature`
- Revision: 3
- Status: proposed

## Goal and scope

On 2026-11-30 the owner asked for a Linux release: "Also start on a Linux release as well. Specifically, I want to run this on my Omarchy (Arch) machine." Omarchy is Arch Linux with Hyprland. The owner then chose, relayed by the orchestrator:

- **Install: "AUR package".** An `orc-notes-bin` AUR package, built from a tarball attached to the same GitHub Release as the macOS build, installs with `yay -S orc-notes-bin` and updates with normal system updates. The app's own updater is off on Linux. Publishing to the AUR needs the owner's AUR account. Until it exists, the owner installs from the PKGBUILD kept in this repository with `makepkg -si`.
- **Scope: "CLI and app together".** One bundle at one version, as on macOS: the Tauri desktop app, the `orcnotes` CLI on `PATH` at `/usr/bin/orcnotes`, and the skill. Linux x86_64 only.
- **Builds:** releases are built locally and uploaded with `gh`, with no GitHub Actions ("Upload the build from CLI releases"). The Linux build is made on the owner's Arch machine and attached to the release the Mac build creates.

This track makes Orc Notes build, test, and run on Linux. It adds the Linux release build, the AUR package, and the upload to the Mac build's release. It switches the app's updater off on Linux, and it updates the decision register and the docs. The first Linux release, and the owner's checks on Omarchy after installing it, close the track.

In scope:

- `task check` passing on Linux x86_64 (Arch) as well as macOS, with tests that can't reach real data on Linux, where `XDG_DATA_HOME` comes before `HOME`.
- The desktop app on Linux: its window, tray icon, menu, shortcuts, deep links (`orcnotes://`), single instance, live updates, and Settings.
- Updates on Linux: no update check, no network, and `orcnotes update` refusing with advice to use the system package manager.
- The CLI as the installed one at `/usr/bin/orcnotes`, the data folder at `$XDG_DATA_HOME/com.hexsis.orcnotes` (by default `~/.local/share/com.hexsis.orcnotes`), the move of the data folder from before the rename, the checks for old installs, and the skill install.
- `scripts/release/build-linux.sh` and its dry run, the tarball, its checksums, the upload to the release, and the PKGBUILD and `.SRCINFO` for each release, kept in `packaging/aur/`.
- The register, an ADR, and `install.md`, `release.md`, `setup.md`, and the desktop-app docs.

Out of scope: other distributions and package formats (`.deb`, `.rpm`, AppImage, Flatpak), aarch64 Linux, Windows, an updater on Linux, a tray icon on macOS, signing the Linux build, creating the AUR account, and publishing to the AUR, which follows once the owner has an account (see Additional Information).

## Functional Requirements

- FR-001: **The decision.** The register gains a new entry, "Release Orc Notes for Arch Linux through the AUR", dated 2026-11-30. It quotes the owner's words and choices above and links this track. It adds dated Changed notes to "Ship one bundle from GitHub Releases, macOS first" and "Release Orc Notes unsigned through our own Homebrew tap", each linking the new entry. These notes say the bundle now also ships for Linux x86_64, that "installs only through Homebrew" now holds for macOS only, and that the Linux app doesn't update itself. "Test the desktop app only through a Homebrew release" gains a note that on Linux the owner tests the installed AUR or PKGBUILD package. The agreement search covers every doc, ADR, dated record, and `.cadre/` file that mentions distribution, install, updates, or macOS-only behaviour. Each is amended, gets a dated note, or is recorded as agreeing. `docs/product/overview.md`'s Distribution section is amended to agree. `.cadre/product.md`, `tech-stack.md`, and `guidelines.md` change only through a Cadre refresh, which the orchestrator runs before the first Linux release.
- FR-002: **Builds and checks on Linux.** On Linux x86_64 the desktop crate compiles and `task check` passes, as it does on macOS. Code that exists only on macOS is compiled only for macOS: `RunEvent::Reopen`, the `macos` module, the overlay title bar, and the updater plugin, which becomes a macOS-only dependency. Tests of macOS-only behaviour are gated to macOS, or run on Linux against stand-ins. The `build-macos.sh` tests give the script a stand-in `uname`, and the `orcnotes update` hand-off tests run only on macOS. Tests that have a Linux meaning gain Linux cases. No test is skipped on Linux without a comment saying why.
- FR-003: **Test isolation on Linux.** `scripts/test-desktop.sh` points `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, and `XDG_STATE_HOME` inside its missing folder as well, as it already points `HOME`. The CLI's and the core's test harnesses set them to the test's temporary folders. On Linux, `dirs::data_dir()` reads `XDG_DATA_HOME` before `HOME`, so a test that moves only `HOME` still reaches `~/.local/share` today. A test proves that the desktop tests' app-data base resolves inside the missing folder.
- FR-004: **The data folder on Linux.** The core's data folder, `store::app_data_base()` joined with `com.hexsis.orcnotes`, is the folder Tauri's `app_data_dir()` gives the app on Linux: `$XDG_DATA_HOME/com.hexsis.orcnotes`, by default `~/.local/share/com.hexsis.orcnotes`. A test on Linux pins that both resolve to the same folder. The rename's one-time move (ADR 0012) runs on Linux under the same rules. The CLI runs it only after `NOT_INSTALLED_CLI`. The app runs it only from a release build marked by `scripts/release/build-linux.sh` that runs as the installed binary: on Linux, a non-debug build marked `ORCNOTES_RELEASE_BUILD=1` whose canonical executable is `/usr/bin/orc-notes`, in place of macOS's `.app/Contents/MacOS/`. On a machine that never had OR Notes, no `com.exaby73.ornotes` folder exists, so resolving the folder moves nothing and makes no folder or file beyond what a fresh install makes. Tests show this for the CLI and for the app's state. The checks for old installs (`ENV_VAR_RENAMED`, `REFERENCE_SCHEME_RENAMED`, `LEGACY_INSTALL_FOUND`) behave on Linux as on macOS.
- FR-005: **The installed CLI on Linux.** The `NOT_INSTALLED_CLI` rule doesn't change: the installed CLI is the first `orcnotes` on `PATH`, compared by canonical path. The package installs the CLI as `/usr/bin/orcnotes`, so it is the installed one when nothing earlier on `PATH` is named `orcnotes`. A packaged CLI is one whose canonical path is `/usr/bin/orcnotes`. When a packaged CLI is shadowed by another `orcnotes`, such as a `task install` copy in `~/.local/bin`, the refusal names the shadowing one and the exact command that removes it. That is `cargo uninstall --root ~/.local orcnotes` when cargo's records list it, the asdf steps for an asdf shim, and `rm <path>` otherwise, the same removal advice as `LEGACY_INSTALL_FOUND`. The refusal doesn't advise `task install`. Its advice is proved by a test that runs it. Settings' CLI row finds `/usr/bin/orcnotes` through the login shell as before.
- FR-006: **No updater on Linux.** The core states how each platform gets updates: on macOS the app's updater, on Linux the system package manager. On Linux:
  - the app registers no updater plugin and runs no automatic or manual update check, so Orc Notes makes no network request at all;
  - `orcnotes update` and `orcnotes update checks on|off` refuse with a new error code, `UPDATES_FROM_PACKAGE_MANAGER`. The code goes in the range from `NOT_INSTALLED_CLI` to `STALE_SESSIONS` that the skill test reads. The message says Orc Notes on Linux updates through the system package manager, and tells the agent to ask the user to run the update commands, which `error.details.commands` lists in order. Nothing is read or written first, not even `settings.json`;
  - the commands depend on one constant in the core that says whether `orc-notes-bin` is on the AUR. While it isn't, as for the first Linux release, they rebuild from the newest release's PKGBUILD in the repository, starting in a new temporary folder so they work again for every release: `cd "$(mktemp -d)"`, `git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git`, `cd orc-notes/packaging/aur/orc-notes-bin`, then `makepkg -si`. Once it is, the command is `yay -Syu orc-notes-bin`. The release that first publishes to the AUR flips the constant;
  - the "newer release" acknowledgement never comes due, because nothing records a newer release.

  The skill documents the code and the Linux behaviour. Tests pin the refusal's text and details for both values of the constant. The `actionable-refusals` limit is recorded: the advice installs a system package, which only the user can do, so the test checks that it names the commands exactly but doesn't run them. macOS behaviour is unchanged, and so are its tests.
- FR-007: **Settings on Linux.** The Updates group in Settings shows no update-check switch, Check now, or Update app on Linux. In their place, one row says "Orc Notes updates with your system", gives the update commands from FR-006 in the mono face with a Copy button that confirms with a toast, and adds the app's version. The data folder's action reads "Show in Files" in place of "Show in Finder". Everything else in Settings is unchanged: the CLI and skill rows, skill install, refresh, and remove, and About. Every changed component passes `svelte-autofixer`, and component tests cover the Linux variant.
- FR-008: **The app's window and keys on Linux.** On Linux the window keeps the system's decorations, with no overlay title bar, and shows no in-window menu bar. Every menu action keeps a shortcut, with Ctrl in place of ⌘: Ctrl+, opens Settings, Ctrl+L opens a reference, Ctrl+Shift+C copies a link, Ctrl+R refreshes and never reloads the webview, and Ctrl+Q quits. Back and forward are Alt+Left and Alt+Right, and also Ctrl+[ and Ctrl+]. The map's zoom keys and Ctrl with the wheel work as they already do. Ctrl+Q and the tray's Quit quit the app; closing the window follows FR-019. The front end reads the platform once from the backend, never from the user agent string, and its shortcut tests cover both platforms. macOS behaviour is unchanged.
- FR-009: **Deep links, a single instance, and live updates on Linux.** The package's desktop file, `com.hexsis.orcnotes.desktop`, has `Exec=orc-notes %u` and `MimeType=x-scheme-handler/orcnotes;x-scheme-handler/ornotes;`, matching the two schemes in `tauri.conf.json`. Its name matches the app's Wayland app ID, so the compositor and the launcher find its name and icon. The app never registers a scheme at runtime and writes nothing into `~/.local/share/applications`. On Linux the app uses Tauri's single-instance plugin with its deep-link feature, so launching it again, from the launcher or through a link, shows the running window, even when it is hidden to the tray, and opens the link there. It never starts a second instance. A link that launches the app opens once it is ready, as on macOS (ADR 0009). Live updates work unchanged: the watcher polls `PRAGMA data_version` (ADR 0008). The app ID the window reports is confirmed in a manual check (`hyprctl clients`). If it differs from `com.hexsis.orcnotes`, the desktop file gains a matching `StartupWMClass`, or the app sets its ID.
- FR-010: **The Linux release build.** `scripts/release/build-linux.sh` builds the bundle on Linux x86_64 with the tools `.tool-versions` pins:
  - the CLI is `cargo build --release --locked -p orcnotes --bin orcnotes`;
  - the app is `pnpm tauri build --ci --no-bundle`, which makes the app's binary without Tauri's Linux bundles;
  - it sets `ORCNOTES_RELEASE_BUILD=1` for a real release only, as `build-macos.sh` does, so `release_mark!()` marks the binary, and unsets it for a dry run;
  - it refuses a real release from a changed tree, refuses `RELEASE_OUT` outside `target/`, and refuses to run anywhere but Linux x86_64;
  - it names each missing tool or system library with the exact `pacman -S --needed` command that installs it, and installs nothing itself.

  Before it writes anything to publish, it checks:
  - the CLI reports `orcnotes <version>`;
  - both binaries are x86-64 ELF;
  - `desktop-file-validate` accepts the desktop file;
  - the libraries that both binaries link directly (each `NEEDED` entry, resolved and owned per `pacman -Qo`) belong exactly to the packages in the PKGBUILD template's `depends`, apart from the template's reviewed extra runtime packages;
  - the tarball holds exactly the expected files.

  It writes `Orc.Notes_<version>_linux_x86_64.tar.gz`, `SHA256SUMS-linux-x86_64`, the rendered `PKGBUILD` and `.SRCINFO`, and a `build-info` record with the platform, version, commit, cleanliness, and dry-run flag to `RELEASE_OUT` (default `target/release-bundle-linux`). It never reads or needs the updater key.
- FR-011: **The tarball.** The archive has one top folder, `orc-notes-<version>/`, holding:
  - `orc-notes`, the app's binary;
  - `orcnotes`, the CLI;
  - `com.hexsis.orcnotes.desktop`;
  - `icons/32x32.png`, `icons/128x128.png`, `icons/256x256.png`, and `icons/512x512.png`, from `apps/desktop/src-tauri/icons/`;
  - `LICENSE`.

  The skill ships inside both binaries, as on macOS. The desktop file and the PKGBUILD template live in `packaging/linux/` and `packaging/aur/`, and only `{{version}}` and `{{sha256}}` change per release.
- FR-012: **The PKGBUILD and `.SRCINFO`.** `packaging/aur/PKGBUILD.in` is the template. It sets:
  - `pkgname=orc-notes-bin`, `arch=('x86_64')`, `license=('MIT')`, and the repository as `url`;
  - `provides=('orc-notes' 'orcnotes')` and `conflicts=('orc-notes' 'orcnotes')`;
  - `depends` per FR-010, which must include `webkit2gtk-4.1` and `gtk3`, with the reviewed extras `xdg-utils` and `hicolor-icon-theme`;
  - `source_x86_64` as the release's tarball URL and `sha256sums_x86_64` as its digest;
  - `options=('!strip' '!debug')`, so the binaries install byte for byte as built.

  `package()` installs:
  - `/usr/bin/orc-notes` and `/usr/bin/orcnotes`;
  - `/usr/share/applications/com.hexsis.orcnotes.desktop`;
  - `/usr/share/icons/hicolor/<size>/apps/com.hexsis.orcnotes.png`;
  - `/usr/share/licenses/orc-notes-bin/LICENSE`.

  The package writes nothing into any home folder and has no install script, because pacman's own hooks update the desktop, MIME, and icon caches. `release-tools` renders both files, refusing an unknown or leftover placeholder. A test checks that the `.SRCINFO` it renders equals `makepkg --printsrcinfo` for the same PKGBUILD. After each release is published, the rendered pair is committed to `packaging/aur/orc-notes-bin/` in a reviewed pull request. The PKGBUILD has no maintainer line until the owner has an AUR account and names one.
- FR-013: **The dry run.** `scripts/release/dry-run-linux.sh` runs `build-linux.sh` with `RELEASE_DRY_RUN=1` into `target/release-dry-run-linux`, unmarked. It renders a PKGBUILD whose source is the local tarball, then runs plain `makepkg`, never `-i`, `-s`, or `--install`. `BUILDDIR`, `PKGDEST`, `SRCDEST`, `LOGDEST`, and `HOME` all point at one temporary folder, so it writes nothing outside that folder and `target/`. It checks the package's file list against FR-012 and the `.SRCINFO` against `makepkg --printsrcinfo`. It extracts the package into a temporary root and runs that `orcnotes --version`, with `HOME`, `XDG_*`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR` in temporary folders. It never opens the app. On the way out, even after a failure or Ctrl-C, it deletes the binaries, the archive, the package, and the temporary folder, and keeps only the release's text files. It needs no key, token, login, root, or network beyond the locked package downloads. It installs nothing, so `pacman -Q` is the same before and after.
- FR-014: **Upload to the Mac build's release.** `scripts/release/publish-linux.sh <out> <tag>` attaches `Orc.Notes_<version>_linux_x86_64.tar.gz` and `SHA256SUMS-linux-x86_64` to the GitHub Release the Mac flow created for that tag, whether it is a draft or published. It never creates a release and never replaces or deletes an asset. It refuses, uploading nothing, when:
  - the build is a dry run, came from a changed tree, or has no `build-info`;
  - the tag isn't `v` plus the version, or isn't on GitHub at the build's commit;
  - `gh` isn't logged in, or the repository is private;
  - no release exists for the tag (the advice gives the Mac's `publish-release.sh` command);
  - the release already holds a Linux asset with other bytes (a draft's advice gives `gh release delete-asset`; a published release's says to release a new version).

  If both files are already there with the same bytes, it changes nothing and succeeds. After uploading, it downloads each file and compares it byte for byte with the build's. The Mac's `SHA256SUMS` is never changed. `publish-release.sh --publish` accepts exactly these two Linux files beside the four Mac files. It checks that the Linux tarball's digest matches `SHA256SUMS-linux-x86_64`, and refuses any other extra file as it does today. Its rerun on an already published release still compares only `SHA256SUMS`. `latest.json` gains no Linux platform, and a test pins its exact four `darwin` keys.
- FR-015: **The AUR.** `scripts/release/update-aur.sh <out>` shows the rendered `PKGBUILD` and `.SRCINFO`. With `--write`, it copies them into `packaging/aur/orc-notes-bin/` for a pull request. With `--push`, it commits them to `ssh://aur@aur.archlinux.org/orc-notes-bin.git` in a temporary clone and pushes. Each mode first checks that the tag's release is published and that its `SHA256SUMS-linux-x86_64` lists the PKGBUILD's digest. `--push` also refuses without SSH access to the AUR, naming the account setup in `release.md`. The owner has no AUR account yet, so `--push` stays in place but unused: nobody runs it before the owner has an account and gives the go, and no release depends on it. Until then the owner installs with `makepkg -si` from `packaging/aur/orc-notes-bin/`.
- FR-016: **The skill.** The skill installs on Linux as on macOS. The CLI (`orcnotes skills install`) or Settings writes the embedded skill to `$CLAUDE_CONFIG_DIR/skills/orcnotes/SKILL.md`, or to `~/.claude/skills/orcnotes/SKILL.md` when that variable isn't set. The package installs no skill file. `install.md` says to run `orcnotes skills install` after installing.
- FR-017: **Docs.**
  - `docs/operations/install.md` becomes "Install Orc Notes", with macOS and Arch Linux sections. The Arch section leads with `makepkg -si` from `packaging/aur/orc-notes-bin/`, and says `yay -S orc-notes-bin` comes once the package is on the AUR. It covers removing a `task install` copy first, installing the skill, the tray icon, updating with the commands from FR-006, and removing with `sudo pacman -R orc-notes-bin`, which keeps the data folder at `~/.local/share/com.hexsis.orcnotes`.
  - `docs/operations/release.md` adds the Linux parts and the Linux steps of a release, in order after the Mac draft. It also adds the Linux dry run, the AUR account setup, and recovery steps.
  - `docs/development/setup.md` adds Linux development: the exact system packages for Arch and the `XDG_DATA_HOME` isolation rule.
  - `docs/development/desktop-app.md` adds how to test deep links on Linux without registering anything in the real home folder.
  - `docs/design/desktop-app.md` adds the Linux window and keys.
  - ADR 0014 records the hard-to-reverse choices. ADRs 0011, 0012, and 0013 get dated amendment notes. `docs/README.md` and `docs/adr/README.md` list the changes.
- FR-018: **The first Linux release.** 0.3.0 is already released for macOS, and its tag lacks this track, so Linux ships in the next version, and the Mac build goes into the same release. The workspace version is set to that version in a reviewed pull request. The orchestrator runs the release with the owner's go: the Mac flow first, which makes the draft, then `build-linux.sh` on the owner's Arch machine at the tag, `publish-linux.sh`, and `update-aur.sh --write` in a pull request. The release doesn't depend on the AUR. The owner installs it with `makepkg -si` and runs the manual checks in AC-013.
- FR-019: **The tray icon on Linux.** On Linux, Orc Notes shows a tray icon through Tauri's tray support. Omarchy's bar shows tray icons over the StatusNotifierItem D-Bus protocol. The icon uses the app's icon. Clicking it shows the window, and its menu has Show and Quit. Closing the window hides it to the icon. Clicking the icon, launching the app again, or opening an `orcnotes://` link shows the same window. When no StatusNotifierItem host is registered on the session bus (`org.kde.StatusNotifierWatcher` is absent or reports no host), closing the window quits instead, so the window never becomes unreachable. The app decides this when the window closes, not only at startup. macOS has no tray icon and keeps hiding on close with the Dock icon to bring it back.

## Non-Functional Requirements

- NFR-001: **Real data is never touched.** No test, build, dry run, or agent run reads or writes `~/.local/share/com.hexsis.orcnotes`, any `~/.local/share/*orcnotes*`, `~/.claude`, `~/.local/bin`, or `~/.local/share/applications`. Tests, builds, and any agent launch of the app use a temporary `HOME`, `XDG_*`, `PATH`, `CLAUDE_CONFIG_DIR`, and `ORCNOTES_DATA_DIR`. Agents never run `sudo`, `pacman -S/-R/-U`, `yay`, or `makepkg -i/-s`, never install the package, never run Homebrew, and never run or open a marked release build.
- NFR-002: **No new network traffic.** The Linux app and CLI make no network request at runtime. The Linux build and dry run reach the network only for the locked Cargo and pnpm packages. The network test (CSP and capabilities) still passes on both platforms.
- NFR-003: **macOS is unchanged.** On macOS every behaviour, refusal, file name, and test result is as before, and `build-macos.sh`, `dry-run.sh`, `try-cask.sh`, and `update-tap.sh` keep their tests. Only `publish-release.sh --publish` changes, to accept the two Linux files.
- NFR-004: **Strict and actionable.** Every new refusal, in the CLI or in a script, names the file, package, or command to fix it, in backticks, following `.cadre/patterns/actionable-refusals.md`. No command or script falls back silently.
- NFR-005: **Nothing published is replaced.** No script replaces or deletes a release asset, rewrites `SHA256SUMS`, or pushes to the AUR without the matching published digest.
- NFR-006: **One version.** The app, the CLI, the skill, the tarball, and the PKGBUILD's `pkgver` share the workspace version, and the build refuses a mismatch.

## Acceptance Criteria

- AC-001: The register has the new entry and the Changed notes from FR-001. The agreement search lists every doc it touched, each with its outcome, and the overview agrees.
- AC-002: `task check` passes on this Arch machine (x86_64) and on the owner's Mac, from the same commit, with the isolated environment from NFR-001.
- AC-003: A test shows the desktop tests' app-data base resolves inside the missing folder with `XDG_DATA_HOME` set, and on Linux the core's data folder equals Tauri's `app_data_dir()`.
- AC-004: Tests show the app moves the data from before the rename on Linux only when it is marked, not a debug build, and running from `/usr/bin/orc-notes`. They also show that resolving on a machine without the old folder creates nothing beyond a fresh install's files.
- AC-005: A test shows a packaged CLI shadowed on `PATH` refuses with `NOT_INSTALLED_CLI` and removal advice, and that running that advice makes the command succeed.
- AC-006: On Linux, `orcnotes update` and `orcnotes update checks on|off` refuse with `UPDATES_FROM_PACKAGE_MANAGER`, the exact advice, and details, leaving `settings.json` unchanged or absent. The skill test passes with the new code. The app registers no updater and runs no check on Linux; tests prove it with a source that counts its calls and finds zero.
- AC-007: Component tests show Settings' Linux variant (FR-007) and the shortcuts of both platforms (FR-008). `svelte-autofixer` reports nothing on each changed component.
- AC-008: The desktop file passes `desktop-file-validate`, and its `MimeType` and `Exec` match FR-009. A Rust test shows that a second launch with a link routes the link to the first instance's window.
- AC-009: The tests of `build-linux.sh` with stand-ins show the release mark set only for a real release, every refusal in FR-010, the `depends` check failing on a missing or extra package, and the tarball's exact file list.
- AC-010: `scripts/release/dry-run-linux.sh` passes on this machine. It leaves `pacman -Q` and every path in NFR-001 unchanged, and leaves no binary, archive, or package behind.
- AC-011: Tests of `publish-linux.sh` and `publish-release.sh --publish` with a stand-in `gh` show every refusal in FR-014, a draft and a published upload, an idempotent rerun, the byte checks, and that no asset or `SHA256SUMS` is ever replaced. The `latest.json` test pins exactly four `darwin` keys.
- AC-012: Tests of `release-tools pkgbuild` and `srcinfo` show exactly two placeholders and that the `.SRCINFO` equals `makepkg --printsrcinfo`. Tests of `update-aur.sh` with stand-in `gh` and `git` show each refusal in FR-015.
- AC-013: Manual checks the owner runs on Omarchy after installing the first Linux release, recorded with their outcomes:
  1. `makepkg -si` in `packaging/aur/orc-notes-bin/` installs it, and `pacman -Ql orc-notes-bin` lists exactly the files from FR-012.
  2. `command -v orcnotes` prints `/usr/bin/orcnotes`, and `orcnotes --version` prints the release's version. No `NOT_INSTALLED_CLI` appears: if a `task install` copy shadows it, its refusal's advice removes the copy.
  3. Orc Notes appears in the launcher with its icon. It opens on the owner's real workspaces from `~/.local/share/com.hexsis.orcnotes`, and `hyprctl clients` shows its class.
  4. An `orcnotes` write in a terminal appears in the app with no refresh.
  5. `xdg-open 'orcnotes://<a real reference>'` opens that place in the running app, and, with the app closed, launches it there. Launching it again from the launcher brings back the one window.
  6. Ctrl+L, Ctrl+Shift+C (with its toast), Ctrl+R, Ctrl+,, Alt+Left and Alt+Right, and Ctrl+Q work.
  7. Settings shows the Updates row with the update commands from FR-006 and Copy. The CLI row shows `/usr/bin/orcnotes` at the app's version, and installing the skill from Settings or with `orcnotes skills install` works.
  8. `orcnotes update` refuses with `UPDATES_FROM_PACKAGE_MANAGER` and its commands.
  9. Orc Notes's icon appears in the bar. Closing the window hides it to the icon, clicking the icon brings the window back, and the icon's Quit quits the app.
  10. `sudo pacman -R orc-notes-bin` removes the app, the CLI, and the desktop entry, and keeps the data folder.
- AC-014: The release on GitHub holds the Mac files, the Linux tarball, and `SHA256SUMS-linux-x86_64`. Its `latest.json` lists only `darwin` keys, and `packaging/aur/orc-notes-bin/` holds that release's PKGBUILD and `.SRCINFO`. Both the Mac and the Linux files are at the new version, not 0.3.0.
- AC-015: Rust tests show the close decision on Linux: with a StatusNotifierItem host registered, closing hides the window; with none, closing quits. Show from the tray, a relaunch, and a link each show the hidden window, and Quit exits. The decision reads the host through an injectable check, so no test needs a session bus.

## Dependencies

No Cadre track dependency, following `release-homebrew`: a declared dependency would block work that can stack. `release-homebrew`, `rename-orc-notes`, and `desktop-app` are still `in_progress` in Cadre, but their code is on `main` (`74ae0df`), which this track branches from. External prerequisites, each checked by the first task of the phase that needs it:

- Phases 2 to 7 need the system libraries Tauri's Linux build uses, which are installed on this machine: `webkit2gtk-4.1` 2.54.1, `gtk3`, `libsoup3`, `librsvg`, `openssl`, `base-devel`, `curl`, `file`, `desktop-file-utils`, `xdg-utils`, and `hicolor-icon-theme`. Phase 5's `depends` check may surface others; the task names them for the owner and installs none.
- Phase 8 needs the owner's go, the next version set in the workspace, and a tag that contains this track. It needs the Mac release flow to run first for that tag (`publish-release.sh` makes the draft), and the Cadre refresh from FR-001, which the orchestrator has queued. It doesn't need the AUR.

## Additional Information

- **Baseline on this machine, 2026-11-30, `main` at `74ae0df`, with `HOME`, `XDG_*`, `CLAUDE_CONFIG_DIR`, and `ORCNOTES_DATA_DIR` in temporary folders:**
  - the front end's checks, the names check, and `cargo fmt --check` pass;
  - clippy fails to compile the desktop crate, because `tauri::RunEvent::Reopen` exists only on macOS (`apps/desktop/src-tauri/src/lib.rs:139`);
  - outside the desktop crate, all but 8 tests pass. The 7 in `release-tools/tests/build_macos.rs` fail because `build-macos.sh` refuses to run off macOS. `orcnotes/tests/update.rs` `given_update_checks_turned_off::when_the_advice_is_run_then_update_hands_off` fails with `ETXTBSY` ("Text file busy") on its stand-in `open` script, a Linux race when a file just written is executed.

  The desktop crate's tests haven't run on Linux yet, because the crate doesn't compile.
- **The test-isolation hazard.** This machine's shell sets `XDG_DATA_HOME=/home/exaby73/.local/share`. `scripts/test-desktop.sh` moves only `HOME`, so on Linux the desktop tests' default app-data base could resolve to the real folder (FR-003).
- **macOS-only code found:**
  - `RunEvent::Reopen`, the Dock icon that brings back a hidden window;
  - `titleBarStyle: Overlay` and `hiddenTitle`;
  - the `macos` module;
  - `state::may_move`, which checks `.app/Contents/MacOS/`;
  - `orcnotes update`'s hand-off through `open -a` to `Orc Notes.app`, and its `NOT_BUNDLED_CLI` advice to use Homebrew;
  - the front end's shortcuts, which need `metaKey` (`src/lib/nav/shortcuts.ts`);
  - the sidebar's band for the traffic lights;
  - "Show in Finder".
- **Engineering choices for ADR 0014:**
  - a hand-made tarball from `tauri build --no-bundle` over Tauri's `.deb` or AppImage, so the AUR package installs exactly the reviewed files;
  - a separate `SHA256SUMS-linux-x86_64` rather than a rewritten `SHA256SUMS`, so no published file changes and the Mac publish's rerun check stays sound;
  - the reverse-DNS desktop file and icon name, for Wayland's app ID;
  - Tauri's single-instance plugin (official, with its deep-link feature) on Linux only;
  - the tray icon on Linux, with close hiding to it only while a StatusNotifierItem host is registered;
  - the updater plugin as a macOS-only dependency;
  - the Linux rule for the release mark;
  - `depends` proved from the binaries' `NEEDED` entries and `pacman -Qo`.
- **Risks.** GTK and WebKitGTK on Hyprland may render the window chrome or focus differently than expected; AC-013 checks this on the real machine. The `-bin` package depends on Arch's current `webkit2gtk-4.1` ABI, so a soname bump in Arch needs a rebuild and a `pkgrel` bump. A bar that hosts no StatusNotifierItem falls back to quitting on close.
- **The owner's answers, 2026-11-30, relayed by the orchestrator:**
  1. Closing the window: "It has a status bar (via Dbus)". Omarchy's bar shows tray icons over StatusNotifierItem, so closing hides the window to a tray icon, and quits when no host is available (FR-019).
  2. The AUR account: "I don't have an AUR account yet". The owner installs with `makepkg -si` from the repository's PKGBUILD. The PKGBUILD has no maintainer line, and `update-aur.sh --push` stays unused.
  3. Decided by the orchestrator under the owner's standing rules: the package name is `orc-notes-bin`; the update advice is `yay -Syu orc-notes-bin` once the package is on the AUR, and the PKGBUILD rebuild until then (FR-006); the track declares no dependencies; Linux ships in the next version after 0.3.0, which is already released for macOS, with the Mac build in the same release; and the Cadre refresh before phase 8 is queued.
- **Follow-up, waiting for the owner's AUR account:** create the account and SSH key, add the maintainer line, push `orc-notes-bin` with `update-aur.sh --push`, flip the core's AUR constant so the update advice becomes `yay -Syu orc-notes-bin`, and change `install.md` to lead with `yay -S orc-notes-bin`. This track doesn't wait for it.
- **References.** ADRs 0008, 0009, 0011, 0012, and 0013; `docs/operations/release.md`; `scripts/release/`; `apps/desktop/src-tauri/src/{lib,state,menu,deep_link,updater}.rs`; `crates/orcnotes/src/{skill.rs,commands/update.rs}`; `crates/orcnotes-core/src/{store,updates,skill}.rs`; Tauri's Linux prerequisites, deep-link, and single-instance plugin docs; the Arch Wiki's PKGBUILD, AUR submission, and `.SRCINFO` guidelines.

## Dependent-track impact

- `release-homebrew`: `publish-release.sh --publish` learns to accept the two Linux files. Its other scripts and the Mac release are unchanged, and the Mac release still runs first for each tag.
- `rename-orc-notes`: its data-folder move and release mark gain a Linux rule. ADR 0012 gets a dated amendment, and its tests gain Linux cases without changing the macOS ones.
- `desktop-app`: its window, menu, shortcuts, and Settings gain Linux variants, and macOS's are unchanged.
- `agent-skills` (PR #41) and later releases: each later release also runs the Linux steps.

## Approval

The owner approved the plan on 2026-11-30 ("Approve"), with the answers above, relayed by the orchestrator, who decided the rest under the owner's standing rules.

Revision 2, 2026-11-30: FR-006's commands are the code's, after review round 1 of #56, and phase 8 gains the ordering rule that the PKGBUILD is on `main` before any refusal sends someone to update from it. The orchestrator approved it under the owner's standing rule 2 (review remediation within spec).

Revision 3, 2026-11-30: FR-012's reviewed extra dependencies drop `libayatana-appindicator`, because since Tauri 2.13 the tray speaks StatusNotifierItem itself (`linux-ksni`) and loads no tray library. The orchestrator approved it under the owner's standing rule 4.
