# Specification: Release Orc Notes for Windows

- Track: `windows-release`
- Type: `feature`
- Revision: 2
- Status: proposed

## Goal and scope

From 0.8.0, each GitHub Release also carries a Windows installer (x86_64) with the desktop app and the `orcnotes` CLI at the release's version, published together with the Mac's and the Linux files.

The owner decided on 2026-12-25, relayed by the orchestrator: "Make a windows build. Add a new project in T3 and clone under ~/dev", then, told what works and what doesn't: "Run the exe. Update the readme for windows and publish as a release alongside linux and mac". That replaces "Windows … later" in `docs/product/overview.md`, `.cadre/product.md`, and `.cadre/tech-stack.md`. A preview of 0.7.0 was built, installed, and run on the owner's Windows 11 PC first.

The same day the owner decided that releases will be built on GitHub Actions: "move all our builds into GitHub CI; make it protected; use GitHub Secrets; approval by me only, or repository owners rather." Another change, on the branch `ci-release`, does that and rewrites how a release is cut. It calls this track's `build-windows.sh` on a GitHub Windows runner, and its `publish-windows.sh`, or the checks that shares, in the job that attaches files. This release is 0.8.0, because project linking ships in it too.

In scope:

- the preview's source, reviewed as this track's own;
- everything the app, the CLI, and the skill say or do on Windows that would mislead a person or an agent there;
- building the installer and attaching it to the release, and refusing to publish without it;
- the decision, an ADR, the docs, and version 0.8.0.

Out of scope, each listed for the orchestrator to file: a CI job that runs the tests on Windows, code signing, an updater on Windows, a tray icon, the installer adding its folder to Path, private file permissions on Windows, and moving a data folder from before the rename, which Windows never had. Also out: the GitHub Actions release workflow and how a release is cut, which `ci-release` changes; Windows on ARM64; tagging, publishing, or uploading anything; and the README, whose change is handed over as a patch because it goes straight to `main` once 0.8.0 is out.

## Functional Requirements

- FR-001: **The decision and the ADR.** `docs/product-decisions.md` gains "Release Orc Notes for Windows alongside macOS and Linux", dated 2026-12-25, quoting the owner. The entries it widens get dated Changed notes: "Publish each release only with its Linux files", "Ship one bundle from GitHub Releases, macOS first", "Manage all project tooling with asdf", "Ask whether closing the window keeps Orc Notes running", and any others the agreement search finds. ADR 0032 records the choices below with the options rejected and what is left for later, and is listed in `docs/adr/README.md`. ADRs 0004, 0007, 0013, 0014, and 0020 get dated notes where this changes what they say.
- FR-002: **The preview's source.** The changes on `origin/transfer/windows-preview-source` come in, each reviewed, tested, and changed where needed; that branch is never merged. They cover plain Windows paths without the `\\?\` prefix, a real lock around the record of deletions, `USERPROFILE` where `HOME` is missing, one running app, no console window, WebView2's profile in `<data folder>\webview`, the `.ico`, and `tauri.windows.conf.json` (NSIS, installed per user).
- FR-003: **Line endings.** A `.gitattributes` with `* text=auto eol=lf` gives every checkout the same bytes, so hashes and scripts agree on Windows. It changes no committed file.
- FR-004: **How Windows gets a release.** The core's `Delivery` gains `Installer`, and `DELIVERY` is that on Windows. Like Linux, a Windows build checks for nothing and makes no request for updates. Every place that branches on `Delivery` handles it, and the functions that give advice take the delivery as an argument, so each platform's text is tested on any machine.
- FR-005: **Update advice from the CLI.** On Windows, `orcnotes update` and `orcnotes update checks` refuse before reading or writing anything, with a new code, `UPDATES_FROM_INSTALLER`. The message and `details.download` give `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_x64-setup.exe`, and say that the user downloads and runs it over the installed copy, which keeps their data. Every other message that says how to install or update Orc Notes gives the same advice on Windows, and none names Homebrew, a Linux package, or `task install`.
- FR-006: **`NOT_INSTALLED_CLI` on Windows.** When the running CLI is the installed one (the app sits beside it) but no `orcnotes` is on Path, the message says so, names the folder, and gives the steps: open "Edit environment variables for your account" from the Start menu, edit Path, add the folder, open a new terminal, and start the agent again from it. When another `orcnotes` comes first on Path, it names that file. Otherwise it says how to install Orc Notes and then add its folder. `details.add_to_path` holds the folder when that is the fix.
- FR-007: **The setup prompt.** On Windows its install step gives the installer, the "Windows protected your PC" step for an unsigned file, and the Path step, and lists copies with `where.exe orcnotes` in place of `which -a`.
- FR-008: **Shortcuts.** The `platform` command reports `windows`. There, shortcuts are shown and bound as on Linux: Ctrl in place of ⌘, Ctrl+, for Settings, Ctrl+W, Ctrl+Q, and Alt+Left and Alt+Right. F5 refreshes too, so WebView2 doesn't reload the page. The Windows key triggers none of them.
- FR-009: **Closing the window.** Closing quits on Windows, since no icon could bring the window back. Settings shows no General group there, because its only row chooses between that and keeping Orc Notes running, and the close prompt never shows.
- FR-010: **Updates in Settings.** On Windows the group has one row, "Installer": the app's version, that Orc Notes doesn't check for updates on Windows, and that the newest installer updates the app and the CLI together and keeps the data. Its button, Download installer, opens FR-005's link in the browser. There is no switch, Check now, or Update app, and the sidebar offers no update.
- FR-011: **The CLI in Settings.** On Windows, Settings looks for `orcnotes.exe` on Path and then beside the app, runs no shell, and opens no console window when it asks for the version. A CLI found only beside the app shows its version and path with a note that its folder isn't on Path, so agents can't run it, and how to add it. `app_versions` gains `cli.on_path`. The data folder's button reads Show in Explorer.
- FR-012: **`scripts/release/build-windows.sh`.** Run in Git Bash on Windows x86_64, it writes `orc-notes_x64-setup.exe`, `SHA256SUMS-windows-x86_64`, and `build-info` (`platform=windows-x86_64`) to `target/release-bundle-windows/`. It works on a clean GitHub Windows runner that has the pinned Rust, Node.js, and pnpm, with nothing placed by hand: Tauri downloads NSIS itself.
  - Before building it refuses, naming the fix: an output folder outside `target/`; a `RELEASE_DRY_RUN` other than empty or `1`; for a release, a tree with uncommitted changes; another system; a missing tool; and a Rust, Node.js, or pnpm version other than the one `.tool-versions` pins, since no asdf checks it there.
  - It builds the CLI with `-C target-feature=+crt-static`, then the app and its installer with Tauri.
  - After building it refuses, writing nothing to publish: a CLI that reports another version; a binary that isn't x86-64; a binary that needs the Visual C++ runtime; an app that would open a console window; and an installer that Tauri named for another version or built without the CLI.
  - A failed installer step names the NSIS folder Tauri looks in and the section of `setup.md` that says how to put it there by hand.
- FR-013: **`scripts/release/publish-windows.sh <release out dir> <tag>`.** It attaches the two files to the tag's release under the rules `publish-linux.sh` follows: a clean, real Windows build of the tag's commit on GitHub, a public repository, a checksum file that gives the installer's digest, a release the Mac made, upload of only what's missing, a byte-for-byte check of each upload, never creating a release or replacing or deleting a file, and no change on a rerun. The steps both scripts share live in one file both use.
- FR-014: **`publish-release.sh --publish`** publishes only when the draft also holds both Windows files, with the installer's digest the one its checksum file gives. A draft that lacks any Linux or Windows file is refused, naming each missing file and the scripts that build and attach it. There is no way to publish without them. `latest.json` keeps only its `darwin` keys.
- FR-015: **The skill** says how Windows installs and updates Orc Notes, has a row for `UPDATES_FROM_INSTALLER`, and gives Windows' steps in the rows that name platforms.
- FR-016: **Docs.** `operations/release.md` covers this track's scripts, their files, and their refusals; `ci-release` rewrites how a release is cut. `operations/install.md` gains Windows. `development/setup.md` says how to build on Windows, with the versions of `.tool-versions` installed by hand, and NSIS placed by hand with its hash. `design/desktop-app.md` and `product/overview.md` agree.
- FR-017: **The README's Windows section**, as a patch in `.scratch/`: installing, "Windows protected your PC", adding `%LOCALAPPDATA%\Orc Notes` to Path through Windows' own dialog, updating, where the data is, and uninstalling without "Delete app data", which deletes every note.
- FR-018: **Version 0.8.0** in the root `Cargo.toml`, the workspace's own crates in `Cargo.lock`, and the setup-prompt fixture.

## Non-Functional Requirements

- NFR-001: macOS and Linux behave as before, except that publishing needs the Windows files. Their existing tests pass unchanged, apart from the lists pinned as contracts (error codes, `app_versions`' fields) and the drafts in `publish_release.rs`.
- NFR-002: No test, build, or agent touches real data, contacts GitHub's release API, or publishes, tags, or uploads anything. Every run of `orcnotes` or a test has a temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`.
- NFR-003: Every platform choice that isn't an operating-system call is a function of the platform passed in, so CI, which runs on Linux only, tests the Windows text and decisions.
- NFR-004: Windows makes no network request but the sync service's, when connected. The webview still reaches no remote origin.
- NFR-005: Every refusal names the exact fix, following `actionable-refusals`.

## Acceptance Criteria

- AC-001: Given the Windows delivery, the update refusal, install advice, setup prompt, and `NOT_INSTALLED_CLI` give the installer link or the Path steps, and none names Homebrew, a Linux package, or `task install`.
- AC-002: Given Settings and the shell on Windows, every shortcut shows Ctrl and works with Ctrl and not with the Windows key; there is no General group, switch, Check now, or Update app; and Download installer opens the installer's link. Layout tests pass at every width on Windows too.
- AC-003: Given a CLI on Path, only beside the app, or nowhere, Settings shows each case, and no shell runs.
- AC-004: `build-windows.sh`'s refusals and output, tested with stand-ins, match FR-012.
- AC-005: `publish-windows.sh` passes the same cases as `publish-linux.sh`, whose own tests pass unchanged, and `publish-release.sh --publish` refuses a draft that lacks any of the six files or holds a Windows installer with another digest.
- AC-006: The crates that allow it pass `cargo check --target x86_64-pc-windows-msvc` on the Mac; those that don't are named.
- AC-007: On the owner's Windows PC, its agent builds the pull request's head with `build-windows.sh` as a dry run, runs the Rust tests, installs the result, and checks FR-006, FR-008 to FR-011, and an update over the installed preview that keeps the data.
- AC-008: CI's `task check` is green at the pull request's head, and every decision passed the agreement search.

## Dependencies

None. ADRs 0014 and 0020 and the scripts from `release-arch-linux` and `release-deb-rpm`, both completed, are on `main` and are followed as they stand there.

## Experiment dependencies

None. The project has no experiments.

## Approach

ADR 0032 is the design. Windows follows Linux wherever Linux already answers the question: no updater, updates by installing the newest file from a link that never changes, Ctrl shortcuts, one running app, and WebView2's profile in the data folder. It differs where Windows has nothing to follow: no package manager, so the advice is a download rather than commands and has its own error code; no tray, so closing quits; and no `PATH` entry from the installer, so the CLI and Settings say how to add it.

The build isn't marked with `ORCNOTES_RELEASE_BUILD`: the mark only lets an app move a data folder from before the rename, which no Windows machine has.

## Additional Information

- Tauri's per-user NSIS installer puts both programs in `%LOCALAPPDATA%\Orc Notes`, registers the two link schemes the app opens, and adds Start menu and desktop shortcuts. Its uninstaller offers "Delete app data", unticked, which deletes every note.
- Tauri 2.13.0 looks for NSIS 3.13 and a plugin at pinned hashes, and downloads them when they're missing. That download timed out on the owner's PC.
- `ci-release` also edits `docs/operations/release.md` and may edit the publish scripts, so it takes this branch's scripts once T1.4 is pushed.
- Risk: from this track on, no release can be published without a Windows build, a fix for one platform included. That is what the owner asked for, and the ADR says so.
- `.cadre/product.md` and `.cadre/tech-stack.md` change only in a Cadre refresh, so their "Windows … later" lines stay until the next one; the decision entry says it replaces them.

## Dependent-track impact

None depends on this track. Pull requests #331 and #332 are open and paused. #332 also edits `docs/operations/release.md` and `docs/design/desktop-app.md`, so whichever merges second takes `main` in and resolves the text.

## Approval

Pending.
