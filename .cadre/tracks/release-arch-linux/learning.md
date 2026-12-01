# Incremental Learning: Release Orc Notes for Arch Linux

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":3,"planRevision":4,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 3
- Plan revision: 4

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | The track adds the CLI refusal `UPDATES_FROM_PACKAGE_MANAGER`, changes `NOT_INSTALLED_CLI`'s advice for a packaged CLI, and adds refusals to `build-linux.sh`, `dry-run-linux.sh`, `publish-linux.sh`, `update-aur.sh`, and `publish-release.sh --publish`. | Give the exact backticked command the agent or person runs from where they stand: the update commands (the PKGBUILD rebuild with `makepkg -si` while `orc-notes-bin` isn't on the AUR, then `yay -Syu orc-notes-bin`), the removal command for a shadowing `orcnotes`, `pacman -S --needed <packages>` for a missing system package, `gh release delete-asset` for a wrong draft asset, and the Mac's `publish-release.sh` when no release exists. Never let a refusal block the command that clears it. Prove the `NOT_INSTALLED_CLI` advice with a test that runs it in a temporary `PATH` and then retries. The package-manager advice can't be run by a test, because it installs a system package, which only the user can do; the test pins its exact text and `details.commands`, and its comment records that limit. |

The core-invariant and scope-guard patterns don't apply. This track adds no core rule over sessions, entries, fog, or workflows, and no bulk or derived-property guard: its changes are to platform behaviour, the update delivery's refusal, the installed-CLI check's advice, and the release scripts.

Refresh `20261130d` reassessed this seed. It renamed the pattern's commands to `orcnotes` and added guidance on ties, advice only the person can follow, and scripts' refusals, which this track's phases 3, 5, and 6 already follow. The constraints above are unchanged, and the core-invariant and scope-guard patterns still don't apply.

Refresh `20261201` reassessed this seed again. `actionable-refusals` gained the install-advice rule from PR #69, which this track's `UPDATES_FROM_PACKAGE_MANAGER` and `NOT_INSTALLED_CLI` advice already follow, and the sync service's start-up refusals, which don't apply here; its hash moves from `feb5822d…` to `4800e090…`. The constraints above are unchanged, and the core-invariant and scope-guard patterns still don't apply. The same refresh records the first Linux release, 0.3.1, in the project context.
<!-- cadre:pattern-seed:end -->

## Phase 1: The decision and the ADR

### Inputs read

- The Pattern Seed above; the approved spec and plan; `docs/product-decisions.md`, `docs/product/overview.md`, `docs/operations/install.md` and `release.md`, ADRs 0002, 0011, 0012, and 0013; `skills/orcnotes/SKILL.md`; `.cadre/product.md`, `tech-stack.md`, and `guidelines.md`; the owner's answers of 2026-11-30, relayed by the orchestrator.

### Task observations

- T1.1 (`8d20996`): the new entry quotes the owner's three choices and the two answers ("It has a status bar (via Dbus)", "I don't have an AUR account yet"), and records the orchestrator's rulings. The agreement search found seven entries the Linux behaviour narrows, not three: "Give agents a CLI and nothing else" (`orcnotes update`), "Show every update setting" (Settings), "Hide the desktop app's title bar" and "Go back and forward like a Mac app" (window and keys) also got notes. Outcomes: the overview's Distribution and window lines are amended; `install.md` and `release.md` (macOS-only, "nothing released yet") wait for T7.1; the skill's Updates section and `NOT_BUNDLED_CLI` row wait for T3.1; `setup.md` waits for T7.2; ADR 0002 and ADR 0013's "no install without the app" agree; `.cadre/product.md` and `tech-stack.md` ("macOS first") wait for the orchestrator's queued Cadre refresh; the glossary has no platform terms.
- T1.1, review round 1 of #55 (`623ce3b`, `5101045`): the agreement search missed four more entries the Linux shortcuts and window narrow: "Keep the desktop app live, with a manual refresh" (⌘R), "Open an entry over its place, and come back to it" (⌘[), "Make the map a canvas that pans and zooms" (Cmd with the wheel and keys), and "Design the desktop app with treatment A, quiet neutral" (macOS's title bar). Each now has a note. A search of the register for ⌘, Cmd, Finder, the Dock, traffic lights, and macOS found no others. The rest agree or record macOS history only. The Linux entry now links the owner's CI decision instead of quoting it.
- The Cadre refresh must change three `.cadre/` files:
  - `product.md`: "One bundle … from GitHub Releases, macOS first, installed through the Homebrew cask", and that no release exists yet;
  - `tech-stack.md`: Distribution ("macOS first", Homebrew only), the updater as an every-platform Tauri plugin, and `scripts/release/build-macos.sh` as the only release build;
  - `guidelines.md`:
    - the release mark set only by `build-macos.sh` and the app-bundle rule (Linux adds `build-linux.sh` and `/usr/bin/orc-notes`);
    - what `scripts/test-desktop.sh` isolates (it now also moves the XDG base folders, the session bus, and the openers);
    - the only network traffic being the update check (Linux makes none).
- T1.1: `docs/operations/install.md` still says Orc Notes "installs only through Homebrew". That is phase 7's (T7.1), as are `release.md`'s macOS-only description and the setup and desktop-app docs (T7.2).
- T1.1: the track's own files (committed in `1a08dc0`) failed `scripts/check-names.sh`, because they name the old scheme and the old data folder. `scripts/check-names.allow` now allows `.cadre/tracks/release-arch-linux/**`, as it does the rename's track, and ADR 0014's `x-scheme-handler/ornotes` by a line rule. Phase 5's desktop file needs its own line rule.
- T1.2 (`8d20996`): ADR 0014 is `docs/adr/0014-linux-release.md`; ADRs 0011 to 0013 carry dated amendments.

### Decisions and corrections

- On Linux, `scripts/check-names.sh` runs `comm` in the user's locale over input sorted with `LC_ALL=C`, and `comm` warns "not in sorted order" under `en_US.UTF-8`. Phase 2 runs `comm` with `LC_ALL=C` as well (T2.2, linux-build).
- Phases 1 and 2 go up as one pull request: `task check` can't pass on Linux until Phase 2 fixes the desktop crate's build.

### Reusable pattern candidates

- None yet.

### Phase completion

- Commit: `8d20996769f20156312ff4730501562ad520d4ff`
- Human verification: track approval mode; the orchestrator's review of the pull request reads the entry and the ADR.

## Phase 2: Build and test on Linux

### Inputs read

- Phase 1's learning above; `docs/development/writing-tests.md`; the `gwt-tester` skill; `scripts/test-desktop.sh`, `apps/desktop/src-tauri/tests/{isolation,ipc,navigation,data_folder}.rs`, `apps/desktop/src-tauri/src/{lib,state,navigation}.rs`, `crates/orcnotes/tests/{support/mod,update,data_move,skills}.rs`, `crates/release-tools/tests/{build_macos,support/mod}.rs`, `scripts/release/build-macos.sh`, `scripts/check-names.sh`; Tauri 2.12.7's `manager/webview.rs`.

### Task observations

- T2.1 (`20cd437`): the new isolation test failed under `scripts/test-desktop.sh` with the shell's `XDG_DATA_HOME` (it resolved a real folder) and passes once the script moves the four XDG base folders. The CLI's harness already set `XDG_DATA_HOME` in `command_with_home`; the core's tests never resolve the default folder.
- T2.2 (`ff8e4af`): on Linux, beyond `RunEvent::Reopen`, clippy failed on an unused import in `tests/navigation.rs` (its origin test was macOS-only; Linux's origin is also `tauri://localhost`). Then the IPC tests failed with `NotADirectory`: on Linux and Windows, Tauri creates every webview's data folder in `app_local_data_dir()` unless it's given one (`manager/webview.rs`), so before T2.1 these tests wrote into the real `~/.local/share/<mock identifier>`. They now pass a folder inside the test's data folder.
- T2.2: `build_macos.rs`'s whole-build tests are gated to macOS instead of using a stand-in `uname`. Past `uname` the script needs `shasum`, which isn't on this Arch machine, and calls `/usr/libexec/PlistBuddy` by absolute path. `update.rs` is gated whole: every test there is the macOS hand-off.
- T2.3 (`279609b`): `state::may_move` keeps macOS's bundle rule and adds Linux's `/usr/bin/orc-notes` (`LINUX_INSTALLED_APP`). On Linux, `tauri::Manager::path().app_data_dir()` equals `store::app_data_base()` joined with the identifier.

### Decisions and corrections

- **Deviations from the plan in T2.2:**
  - the tests of a whole `build-macos.sh` build are gated to macOS instead of run with a stand-in `uname`, because the script calls `/usr/libexec/PlistBuddy` by absolute path and needs `shasum`; changing macOS's script for that would breach NFR-003;
  - moving `tauri-plugin-updater` to a macOS-only dependency moved to T3.2, where Linux's replacement is defined. It compiles on Linux, so T2.2 didn't need it, and #55's review round 1 raised it as a Medium that #56 fixes.
- **Found after the phase (`eafe5b1`):** the IPC test that invokes every command ran `reveal_data_folder`, and on Linux `tauri-plugin-opener`'s `reveal_item_in_dir` asks the file manager over the session bus (`org.freedesktop.FileManager1.ShowItems`). So every Linux run of the desktop tests from `ff8e4af` on opened the owner's file manager on a temporary folder, and zbus found the bus at `/run/user/<uid>/bus` even with a cleared environment. Now:
  - the host reveals the folder, and the fixed host every test builds records it instead;
  - `scripts/test-desktop.sh` points the session bus inside its missing file and puts failing stand-ins for every opener first on `PATH`;
  - isolation tests fail if either guard is missing.
- **For Phase 4:** on Linux the app's own window keeps WebKit's data (local storage, caches) in `app_local_data_dir()`, which is the Orc Notes data folder `~/.local/share/com.hexsis.orcnotes`. That is where WebKit's files sit beside `orcnotes.db` on a fresh install. Phase 4 decides whether the main window's webview gets its own subfolder, such as `<data folder>/webview`.
- `task check` on Linux needs the XDG folders, `HOME`, `CLAUDE_CONFIG_DIR`, and `ORCNOTES_DATA_DIR` isolated when an agent runs it. The builder's `env -i` runner keeps asdf's shims on `PATH` and points `CARGO_HOME` and `RUSTUP_HOME` at asdf's Rust install.

### Reusable pattern candidates

- On Linux, isolating `HOME` doesn't isolate the app-data folder: move the XDG base folders too, and give Tauri test webviews a data folder of their own.

### Phase completion

- Commit: `279609b`
- Human verification: track approval mode; `task check` passes on Linux; macOS is checked by the orchestrator on the Mac.

## Phase 3: Updates and the installed CLI on Linux

### Inputs read

- Phase 2's learning above; `crates/orcnotes-core/src/{updates,error}.rs`, `crates/orcnotes/src/{main,skill}.rs`, `crates/orcnotes/src/commands/update.rs`, `crates/orcnotes/tests/{contract,skill_text,skills,support/mod}.rs`, `apps/desktop/src-tauri/src/{lib,updater,ipc,commands}.rs`, `apps/desktop/src-tauri/tests/{updates,ipc}.rs`, `skills/orcnotes/SKILL.md`, and ADR 0004.

### Task observations

- T3.1 and T3.2 (`503ffd5`): the core holds `Delivery` (`AppUpdater`, `PackageManager`), `DELIVERY` per platform, `ON_AUR` (false), `package_update_commands(on_aur)`, and `PACKAGE_MANAGER_REASON`. `check()` goes through `check_delivered`, which on `PackageManager` returns `Disabled` before it reads anything. `Status` gains `delivery` and `package_update_commands`, and `enabled` is false on Linux, with that reason. The CLI refuses `update` and `update checks` with `UPDATES_FROM_PACKAGE_MANAGER` before it reads `settings.json`. `tauri-plugin-updater` is a macOS-only dependency, and `Cargo.lock` didn't change. `updater.rs` has `with_plugin` (macOS) and `without_plugin` (`NoReleaseSource`, and an install that refuses).
- T3.2: two core tests and six desktop tests described the macOS app updater as "this build". They now name the delivery (`status_delivered(Delivery::AppUpdater, …)`) or are gated to macOS, and Linux tests cover the refusal.
- T3.3 (`f72c0cc`): a packaged CLI (canonical `/usr/bin/orcnotes`; tests use `ORCNOTES_TEST_PACKAGED_CLI`, read only in debug builds) that another `orcnotes` shadows gets removal advice from the generalised `LEGACY_INSTALL_FOUND` helpers. The old code failed 2 of the 4 new tests.
- Manual check: the built CLI's `update` and `update checks off` print the refusal with the four rebuild commands, exit 1, and leave the data folder empty.

### Decisions and corrections

- **For Phase 4, the WebKitGTK blank-window question, found read-only on 2026-11-30:**
  - this is a hybrid ASUS laptop: Intel Raptor Lake UHD (`i915`, card0) and an NVIDIA RTX 4060 Max-Q (open module 615.78.08, card1);
  - the internal panel `eDP-1` is on card1, and Omarchy's `omarchy-hw-nvidia-display` says NVIDIA drives the display (dGPU-only mode);
  - no `WEBKIT_DISABLE_*` or `DMABUF` setting exists in `~/.config/hypr`, `~/.config/uwsm`, `~/.config/environment.d`, `/etc/environment`, or the shell profiles, nor in any launcher or wrapper (EasyCLIProxyAPI's `/usr/bin/easycliproxyapi` sets none);
  - the session sets Omarchy's defaults: `GDK_BACKEND=wayland,x11,*` (`default/hypr/envs.lua`), and, because NVIDIA drives the display, `__GLX_VENDOR_LIBRARY_NAME=nvidia`, `LIBVA_DRIVER_NAME=nvidia`, and `NVD_BACKEND` (`default/hypr/nvidia.lua`);
  - the builder's isolated runner (`env -i`) drops all of them.

  Phase 4 launches a debug build once with the session's environment, and once each with `GDK_BACKEND`, `__GLX_VENDOR_LIBRARY_NAME`, and `LIBVA_DRIVER_NAME` removed, and records whether the window renders. No WebKit workaround goes in code, and `install.md` gets one troubleshooting line (T7.1).

### Reusable pattern candidates

- None.

### Phase completion

- Commit: `f72c0cc`
- Human verification: track approval mode; `task check` passes on Linux; macOS is checked by the orchestrator.

## Phase 4: The app on Linux

### Inputs read

- Phase 3's learning above; `apps/desktop/src-tauri/src/{lib,menu,state,commands,ipc,deep_link}.rs`, `tauri.conf.json`, `capabilities/default.json`, `build.rs`, `tests/{boundary,ipc,data_folder,deep_link,isolation}.rs`; the front end's `src/lib/nav/shortcuts.ts`, `src/lib/components/{shortcut.ts,Shortcut.svelte}`, `src/routes/+layout.{ts,svelte}`, and `src/routes/about/+page.svelte`; Tauri 2.12.7's window config and `manager/webview.rs`; tauri-plugin-single-instance 2.5.5's Linux implementation; Tauri's tray docs.

### Task observations

- T4.1 and T4.2 (`565a487`): two new commands, `platform` and `quit_app` (31 in all, ADR 0007 note). On Linux there is no app menu, Ctrl shortcuts apply, and hints read as text. The main window is built in `setup` from its config entry (`create: false`), because a config `dataDirectory` resolves under `~/.local/share/<label>`, outside the data folder. On Linux WebKit's data goes in `<data folder>/webview`.
- T4.3 (`3807734`): Settings' Linux Updates row with the package commands and Copy commands, and "Show in Files".
- T4.4 (`5cdda8a`): `tauri-plugin-single-instance` ~2.5.5 (Apache-2.0 OR MIT, one new crate), Linux-only with `deep-link`, registered first. Its callback shows the window. Tauri's `MockRuntime` doesn't track window visibility, so tests pin the wiring.
- T4.5 (`eef2fc9`): the tray (Tauri's `tray-icon` feature, Linux only) and the close action from `org.kde.StatusNotifierWatcher`'s `IsStatusNotifierHostRegistered`, read with zbus each time the window closes. Tauri sends no tray click events on Linux, so a click opens the icon's menu, which differs from FR-019's "Clicking it shows the window".
- After the restacks and the revise, the new execution is `2026-11-30T12-59-10-940Z`.

### Decisions and corrections

- **Render check, 2026-11-30, debug build from `tauri build --debug --no-bundle` (unmarked):** each run had temporary `HOME`, `XDG_*`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, logging stand-in openers first on `PATH`, and an unreachable session bus.
  - With the session's environment, the window maps, then the process exits with code 1 within 0.5 s: GDK "Error 71 (Protocol error) dispatching to Wayland display".
  - Removing `GDK_BACKEND`, `__GLX_VENDOR_LIBRARY_NAME`, `LIBVA_DRIVER_NAME`, or `NVD_BACKEND`, alone or all together, changes nothing.
  - With `WEBKIT_DISABLE_DMABUF_RENDERER=1` (a diagnostic run only), it stays up.

  So this machine (NVIDIA driving the display, open module 615.78.08) has WebKitGTK's DMABUF renderer problem, as a crash rather than a blank window. Following the orchestrator, nothing works around it in code; it is reported for a decision. Nothing was opened on any run, and the data folder held only `orcnotes-desktop.log` and `webview`.
- **For Phase 5:** Hyprland reports the window's class (Wayland app ID) as `orcnotes-desktop`, the binary's name, not `com.hexsis.orcnotes`. Installed as `/usr/bin/orc-notes` it would be `orc-notes`. The desktop file needs a matching `StartupWMClass`, or the app sets its program name to `com.hexsis.orcnotes` before GTK starts.
- A screenshot of the window's region caught another app behind it, because Orc Notes had already exited, with the owner's account details. It was deleted at once. Render checks now record liveness and the window list only, never a screenshot of the screen.

- **The owner's answers, relayed on 2026-11-30:**
  - WebKit: "App sets it itself". `df2c944` sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` first thing in `main` on Linux, unless the person set it (any value is kept). The rule is the pure function `webkit::dmabuf_default`. The register and ADR 0014 record it.
  - Tray click: "Menu is fine", so FR-019 and the owner's check change through a Cadre revise after this phase.
- **Render check at `df2c944`** (debug build, temporary folders, logging stand-in openers, no session bus, no screen capture):
  - nothing set: the process and the window are up after 4 s;
  - the person's own `0` kept: Error 71, which is expected, since the app keeps their value;
  - the person's own `1` kept: up;
  - nothing set, with the session's GPU variables also removed: up.

  Nothing was opened on any run. The data folder held only `orcnotes-desktop.log` and `webview`.
- **For Phase 7 (T7.1):** `install.md`'s Arch section keeps one troubleshooting line about hybrid graphics. It says the app now sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` itself, that a blank or crashing window on such laptops is a known WebKitGTK problem, and that a person can keep their own value by setting the variable themselves. It links tauri-apps/tauri#10702.
- Standing rule from the orchestrator: no screenshot or screen capture of any kind on the owner's machine. Rendering is checked by process and window state only.

- **After the phase, `24a59e3`, at the orchestrator's request:**
  - Tauri went from 2.12 to 2.13, which was checked against Tauri's changelog: it adds no network behaviour, brings gtk 0.19, webkit2gtk 3, wry 0.58, tao 0.38, and tray-icon 0.27, and adds five crates, ksni (Unlicense) and four under MIT OR Apache-2.0.
    - Review #60 round 1 (notes): with `tauri-plugin-single-instance` from T4.4, this track adds six crates in all. ksni is under the Unlicense, so #47's licence allow-list, when it lands, must allow `Unlicense`.
  - The `linux-ksni` tray delivers `TrayIconEvent::Click`, so a left click shows the window, as FR-019 first said. The owner's "Menu is fine" fallback isn't needed, and the FR-019 revise is dropped.
  - The tray no longer uses libayatana-appindicator, so FR-012's reviewed extra `libayatana-appindicator` is no longer needed. That is a spec change for Phase 5 (T5.2) through Cadre.
  - Without a session bus, ksni's tray fails to build. `setup` now logs that and goes on, where before the app panicked at startup.
  - The window's Wayland app ID comes from GTK's program name, which `main` now sets to `com.hexsis.orcnotes`. `enableGTKAppId` was tried: it registers the identifier on the bus but leaves the app ID at the binary's name.
  - Live checks on the real session bus with Omarchy's bar, with temporary folders, stand-in openers, and no screen capture:
    - the class is `com.hexsis.orcnotes`;
    - closing hides the window, and the item's `Activate` (the bar's click) shows it again;
    - a second launch with an `orcnotes://` link reaches the running app;
    - with no bus, the app starts and closing quits.
  - Hyprland 0.56 takes Lua dispatch syntax: closing a window is `hyprctl dispatch 'hl.dsp.window.close({ window = "pid:<pid>" })'`.
  - A test script must `exec` the app so that `$!` is the app's PID. One run left an orphan for a few minutes until this was fixed; the orphan was stopped.

### Phase completion

- Commit: `df2c944`
- Human verification: track approval mode; the render check above; `task check` passes on Linux.

## Phase 5: The Linux release build and the dry run

### Inputs read

- Phase 2's learning (this phase's declared dependency) and phase 4's; `scripts/release/build-macos.sh`; `crates/release-tools/src/{main,lib,cask}.rs`; `crates/release-tools/tests/{cask,build_macos,support/mod}.rs`; `packaging/homebrew/orc-notes.rb.in`; makepkg's `--printsrcinfo` output; the Arch Wiki's PKGBUILD and `.SRCINFO` guidelines.

### Task observations

- Revision 3 (`7fc1afa`) dropped `libayatana-appindicator` from FR-012, and the new execution is `2026-11-30T14-04-40-996Z`.
- T5.1 and T5.2 (`df9616a`):
  - `release-tools pkgbuild` and `srcinfo` render `packaging/aur/PKGBUILD.in` and `SRCINFO.in`. The `.SRCINFO` template was derived from makepkg's own output, and a Linux test checks the two match byte for byte.
  - The `depends` came from `readelf -d` and `pacman -Qo`. On this Arch, `libgcc_s.so.1` belongs to `libgcc` (gcc-libs is split).
  - The desktop file has `StartupWMClass=com.hexsis.orcnotes`.
- T5.3 (`99876e9`): `build-linux.sh` and 17 tests with stand-ins. The first commit failed `task check` on the names check (`tests/desktop_file.rs`, untracked when the check last ran) and on clippy (an unused import), and was amended before it was recorded or pushed.
- T5.4 (`5320260`): `dry-run-linux.sh` passed on this machine:
  - the real release binaries' `depends` matched;
  - makepkg validated the sha256 and built `orc-notes-bin-0.3.0-1`;
  - the package holds the 8 expected files;
  - the `.SRCINFO` matched makepkg's;
  - the packaged `orcnotes --version` was right;
  - `pacman -Q` was unchanged;
  - only the text files were left behind.

  No system package was missing.

### Decisions and corrections

- Run `task check` before committing. A file is only names-checked once Git tracks it, so a check run before `git add` can pass a file the commit then fails on.
- The tarball is reproducible: `tar --sort=name`, owner 0, and the commit's time.
- The release PKGBUILD names the GitHub URL. The dry run rewrites `source_x86_64` to the local tarball and leaves the sha256 check on.

### Reusable pattern candidates

- None.

### Phase completion

- Commit: `5320260`
- Human verification: track approval mode; the dry run above; `task check` passes on Linux.

## Phase 6: Upload to the release, and the AUR

### Inputs read

- Phase 5's learning (this phase's declared dependency); FR-014, FR-015, NFR-003, NFR-005, AC-011, and AC-012; ADR 0014; `scripts/release/{publish-release,update-tap,build-linux,dry-run-linux}.sh`; `crates/release-tools/tests/{publish_release,manifest,aur,support/mod}.rs`; the stand-in `gh`; `.cadre/patterns/actionable-refusals.md`.

### Task observations

- T6.1 and T6.2 (`6044984`):
  - `publish-linux.sh` checks the local `SHA256SUMS-linux-x86_64` against the tarball, then every Linux file the release already holds, before any upload. It uploads only what's missing, without `--clobber`, and downloads each upload back to compare it.
  - The stand-in `gh` gained `release upload`, which stores each file the way GitHub would, and `upload-corrupts`, so the check after uploading is tested against real bytes.
  - `publish-release.sh --publish` accepts the Mac's four files plus the Linux pair, both or neither. When one is there without the other, the refusal names `publish-linux.sh`, which uploads only what's missing. Any other extra file keeps today's refusal text. The digest check uses `sha256sum`, or `shasum -a 256` on the Mac.
  - `manifest.rs` already pinned exactly four `darwin` keys; its comment now gives the Linux reason.
- T6.3 (`c29a561`): `update-aur.sh` reads the AUR remote from `AUR_REMOTE`. The tests point it at a local bare repository standing in for the AUR, and at a missing path for the no-access refusal, so no stand-in `git` was needed. `--push` checks access with `git ls-remote` under `ssh -o BatchMode=yes`, so a missing key fails at once instead of prompting.
- Mutation checks: dropping each guard (the byte check after uploading, the never-replace rule, the published check, the digest check) failed exactly its tests. A first attempt left a shell syntax error, which failed every test; it was redone so that only the guard changed.

### Decisions and corrections

- **For Phase 7 (T7.2):** `update-aur.sh --push`'s refusal points at `docs/operations/release.md` under the heading "Set up the AUR account", so `release.md` must use that heading.
- When a mutation check fails every test, check the mutated script still parses (`bash -n`) before reading anything into it.

### Reusable pattern candidates

- None.

### Phase completion

- Commit: `c29a561`
- Human verification: track approval mode; `cargo test -p release-tools` and `task check` pass on Linux; nothing was uploaded, published, or pushed.

## Phase 7: Docs and the final checks

### Inputs read

- Phases 3, 4, and 6's learning (this phase's declared dependencies); FR-014 to FR-019 and FR-017; ADR 0014; the decision register's Linux entry; `docs/operations/{install,release}.md`, `docs/development/{setup,desktop-app,cli}.md`, `docs/design/desktop-app.md`, `docs/README.md`, the root `README.md`, `docs/product/overview.md`, `skills/orcnotes/SKILL.md`; the code each new sentence describes (`crates/orcnotes-core/src/updates.rs`, `crates/orcnotes/src/skill.rs`, `apps/desktop/src/lib/nav/shortcuts.ts`, `src/lib/components/{shortcut.ts,Shortcut.svelte}`, `src/routes/{+layout.svelte,about/+page.svelte}`, `src-tauri/src/lib.rs`, `src-tauri/tests/single_instance.rs`); the `docs-governance` skill.

### Task observations

- T7.1 and T7.2 (`d74f10a`): `install.md` became "Install Orc Notes", with macOS and Arch Linux sections and a shared section on installing the skill. `release.md` gained the Linux parts, every Linux refusal, "The Linux dry run", "Set up the AUR account" (the heading `update-aur.sh --push` names), the Linux steps after the Mac's draft, and recovery. `setup.md`, both desktop-app docs, `docs/README.md`, and the root `README.md` followed. The headings that scripts and the register link to are unchanged, and every relative link and anchor in the changed files resolves.
- The agreement search found the overview, the skill, and ADRs 0011 to 0013 already agreeing, from phases 1 and 3.
- Two claims were corrected against the code before the commit: Linux shortcut hints read "Ctrl+Shift+C" (`Shortcut.svelte` joins with +), and `single_instance.rs` pins the second launch's wiring rather than running one.
- The names check refused `release.md` naming the old scheme; the row now says "the two link schemes the app opens".
- T7.3: at `d74f10a`, `dry-run-linux.sh` passed (makepkg built `orc-notes-bin 0.3.0-1`; the `pacman -T` check found nothing missing; `pacman -Q` unchanged; only the text files left), and `task check` passed on Linux. The macOS `task check` is the orchestrator's, on the pull request.

### Decisions and corrections

- Correction: this machine has no `~/.local/share/com.hexsis.orcnotes`. Earlier reports that "the data folder's timestamp is unchanged" meant it was absent before and after each run; no run created it.
- Review #62 round 2 (`013dbf6`, `b17c5b0`): a failed download after an upload now says the file was uploaded; the stand-in `gh` gained `upload-unreadable` and `upload-publishes`, and a test proves the advice reads the release's state again.

### The README's Arch Linux text for T8.3

Review #67 round 1 kept the root `README.md` out of phase 7: merged before phase 8, it would say Orc Notes runs on Arch while `packaging/aur/orc-notes-bin/` doesn't exist yet, and the owner's rule is that README changes go straight to `main`. Revision 4's T8.3 applies this text to `main`'s README after the first Linux release, replacing `<version>` with the release's version. It carries the reviewer's three changes: the real version, the tray icon only "if the bar shows tray icons", and "On macOS," before the two macOS update paragraphs. Each block replaces the README's matching text, or is added where it says.

In the opening paragraph, the last sentence becomes:

~~~markdown
It runs on your Mac or your Arch Linux machine, with no account and no cloud.
~~~

The `### Linux` section ("An Arch Linux package is in progress.") becomes:

~~~markdown
### Arch Linux

From <version>, Orc Notes installs on Arch Linux (x86_64) as the package `orc-notes-bin`. Until it's on the AUR, install it from the PKGBUILD in this repository:

```sh
cd "$(mktemp -d)"
git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git
cd orc-notes/packaging/aur/orc-notes-bin
makepkg -si
```

This puts **Orc Notes** in your launcher, its icon in your bar if the bar shows tray icons, and the `orcnotes` CLI at `/usr/bin/orcnotes`. [docs/operations/install.md](docs/operations/install.md#arch-linux) has the details: the tray icon, updates, and removing it.
~~~

Under `## Update`, the two macOS paragraphs begin "On macOS,", and a Linux paragraph follows them:

~~~markdown
On macOS, the app checks for a new release at most once a day, installs it, and asks you to restart. The CLI inside the app updates with it. To hand an update to the app from the terminal, run:

On macOS, `brew upgrade` leaves Orc Notes alone, because the app updates itself. If the app ever can't, reinstall the newest release with `brew upgrade --cask --greedy orc-notes`, which keeps your data.

On Linux the app doesn't update itself: your package manager does. `orcnotes update` and the app's Settings give the commands.
~~~

(The `orcnotes update` code block stays between the first two paragraphs.)

`## Privacy` becomes:

~~~markdown
Orc Notes works offline. It has no accounts and no telemetry, and nothing about your work leaves your machine. On macOS its only network use is the update check, at most once a day, which you can turn off in the app's Settings or with `orcnotes update checks off`. On Linux it uses no network at all.

Your data stays in `~/Library/Application Support/com.hexsis.orcnotes` on macOS, and in `~/.local/share/com.hexsis.orcnotes` on Linux.
~~~

Under `## Uninstall`, before the line about `orcnotes skills remove`:

~~~markdown
On Arch Linux, `sudo pacman -R orc-notes-bin` removes the app and the CLI and keeps your data folder.
~~~

### Reusable pattern candidates

- None.

### Phase completion

- Commit: `d74f10a`
- Human verification: track approval mode; the docs read against the spec; the dry run and `task check` pass on Linux; the macOS `task check` runs on the pull request.

## Phase 8: The first Linux release

### Inputs read

- Phase 7's learning (this phase's declared dependency) and revision 4; `docs/operations/release.md`'s Cut a release; the root `Cargo.toml` and `Cargo.lock`; `apps/desktop/src-tauri/tests/setup_prompt.rs` and its fixture.

### Task observations

- Revision 4 (`53609b6`) was re-prepared from `main` after #67 merged: the staged files and `.scratch/` had been deleted from this worktree in the meantime, so it was rebuilt from the same edits on the refresh's track files. The new execution is `2026-11-30T17-14-44-384Z` (`16af23d`).
- T8.1 (`b3232ea`, #72, merged as `937073a`): the version is 0.3.1, set only in the root `Cargo.toml`. `cargo update --workspace` changed only the workspace's four crates. The desktop setup-prompt fixture names the version, because a test keeps it equal to the core's prompts.
- T8.2 (`b6e3230`): at `v0.3.1` (`937073a`), `build-linux.sh` built a clean, marked release (`dry_run=false`), and `publish-linux.sh` attached `Orc.Notes_0.3.1_linux_x86_64.tar.gz` (10,594,808 bytes) and `SHA256SUMS-linux-x86_64` to the Mac's draft, checking both byte for byte; a separate `cmp` and `sha256sum -c` agreed. The orchestrator published v0.3.1 at 2026-11-30T17:50:24Z and pushed the cask.
  - The release holds `latest.json`, the Mac's archive, its `.sig`, `SHA256SUMS`, the Linux tarball, and `SHA256SUMS-linux-x86_64`.
  - `latest.json`'s platform keys are exactly `darwin-aarch64`, `darwin-aarch64-app`, `darwin-x86_64`, and `darwin-x86_64-app`.
  - The PKGBUILD's sha256, `dfa215d25cec377d20471ebe98dae09858f9285c4eba3fab7aee0a1dbae09652`, is the release's `SHA256SUMS-linux-x86_64` entry, and `makepkg --printsrcinfo` matches the committed `.SRCINFO`.
  - Nothing was installed or pushed to the AUR, and `pacman -Q` was unchanged.
- T8.3 (`1fd18a1`): the README's Arch Linux text went straight to `main` after #73 merged, with 0.3.1 for `<version>`, as revision 4 and the owner's README rule allow. No `task check` run on `1fd18a1` itself is on record; the change is README-only, and `main`'s first CI run of `task check` (`c21044d`, which contains it) passed, as has every later push to `main`.
- T8.4: the owner signed off on 2026-12-01, choosing "Sign off (Recommended)" to "Close the Linux release now; the layout fixes ship in the next release." The checks ran on the owner's Omarchy laptop (Arch, Hyprland), with 0.3.1 built from `packaging/aur/orc-notes-bin`:
  - Package and headless checks, run by an agent on that machine at the owner's request: `orc-notes-bin-0.3.1-1-x86_64.pkg.tar.zst` (sha256 `4ccf326f376c92ffefee428ace8c7f3ea1fb809fb2cb3bb752b8bc859472d041`) installed with pacman, and the download matched the PKGBUILD's sha256, with no other package owning `/usr/bin/orcnotes`. `orcnotes --version` prints 0.3.1, and `command -v orcnotes` prints `/usr/bin/orcnotes`. `desktop-file-validate` passes, with `Exec=orc-notes %u` and `x-scheme-handler/orcnotes;x-scheme-handler/ornotes;`, and `xdg-mime query default x-scheme-handler/orcnotes` gives `com.hexsis.orcnotes.desktop`. `orcnotes update` exits 1 with `UPDATES_FROM_PACKAGE_MANAGER` and the makepkg steps. `orcnotes init` and `workspace list` work in a temporary repo. `ldd` finds every library for `/usr/bin/orc-notes` and `/usr/bin/orcnotes`. `~/.local/share/com.hexsis.orcnotes` was created.
  - On-screen checks, made with the owner's one-off permission for computer use while the owner watched: the launcher shows Orc Notes with its icon, and the window opens in about 230 ms. The tray icon is in the bar; clicking it shows the window, closing the window hides it to the tray with the process still running, and clicking again brings it back. `xdg-open orcnotes://or-notes` focuses the one window, with no second process. Ctrl+R, Ctrl+, and Alt+Left work. Settings shows the four makepkg commands with Copy commands, and no in-app update.
  - Not in the evidence from phase 8's ten listed checks: the `pacman -Ql` comparison with FR-012, the class in `hyprctl clients` and the real workspaces, `xdg-open` while the app is closed, Ctrl+L, Ctrl+Shift+C, Alt+Right and Ctrl+Q, Settings' CLI row and installing the skill, the tray menu's Quit, and `sudo pacman -R` keeping the data folder. The owner signed off without them.
  - Known issues, left to the track `desktop-layout-linux` and not blocking this sign-off: home's columns overlap below full width, the empty top band on Linux, Settings' commands wrapping, toolbar clipping, the 720 px minimum width, the tray tooltip reading "main", and the soft tray icon.

### Decisions and corrections

- Correction: the `complete_group` record for T8.1 and T8.2 lists two hand-off source digests that were sent before they were computed. The right ones are `Cargo.toml` `a92bf2a232aba96f3e6a9a6419cf0e3bdbbb2bc4adcbc0091c1d255266afdb2c` (recorded as `f3c79d44…`) and `packaging/aur/orc-notes-bin/PKGBUILD` `e06ce81c4d3841ae3a6c4ec554d304b40f0aba7f78a4b7463bdfa43d71f9af06` (recorded as `4c2b3f8d…`); the `.SRCINFO` is `08b6baccfcf275fa726ad5a1a1e35ae75b55755190eca42aa2eec6bd37ac8b42`. Compute every digest a Cadre record cites before the call, never in the same batch.
- Record no branch on a phase's start: a recorded branch that still exists keeps Cadre from applying a revision.
- T8.1's ordering rule didn't hold for 0.3.1 (review #73 round 1, low). The Linux tarball was public from 2026-11-30T17:50:24Z, when v0.3.1 was published, until #73 put `packaging/aur/orc-notes-bin/` on `main` at 18:02:57Z. In those 13 minutes the tarball's `orcnotes update` advice sent someone to a folder that wasn't on `main` yet. The rule can't hold as written: `update-aur.sh` refuses a draft release, so the PKGBUILD can only be rendered after publishing. Proposal for the next release, left to the orchestrator: let `update-aur.sh --write` accept a draft whose `SHA256SUMS-linux-x86_64` lists the PKGBUILD's digest, keeping `--push` for a published release only, so the PKGBUILD's pull request merges before the release is published.

### Reusable pattern candidates

- None.

### Phase completion

- Commits: `b3232ea` (#72, merged as `937073a`, the tag `v0.3.1`), `b6e3230` (#73, merged as `bfa5ed9`), and `1fd18a1` (the README, on `main`).
- Human verification: the owner's sign-off of 2026-12-01 on the Omarchy checks above.

## Phase 9: Track-level User Manual Verification

### Inputs read

- Every phase's learning above, the spec's acceptance criteria, and `main` at `621b1d1`.

### Track verification

- Every phase is on `main`: phases 1 and 2 (#55), 3 (#56), 4 (#60), 5 (#61), 6 (#62), 7 (#67), and 8 (#72, #73, and `1fd18a1`). Each pull request had its recorded review rounds before merging.
- The owner's Omarchy checks recorded under Phase 8 are the track's manual verification, and the owner signed off on 2026-12-01: "Close the Linux release now; the layout fixes ship in the next release."
- `main`'s CI `task check` passed at `621b1d1`.

### Phase completion

- Commit: `621b1d1`
- Human verification: the owner's sign-off of 2026-12-01.
