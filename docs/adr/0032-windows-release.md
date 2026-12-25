---
status: accepted
---

# Release Orc Notes for Windows as one per-user installer

> Amended on 2026-12-25: GitHub Actions makes the Windows build, with the same `build-windows.sh`, on a `windows-2025` runner. The runner is thrown away afterwards, so the job also installs the installer twice, checks that the data stays, and uninstalls it (`try-windows-installer.sh`) ([decision](../product-decisions.md#build-each-release-in-github-actions-approved-by-an-owner), [ADR 0013](0013-release-pipeline.md)).

> Amended on 2026-12-25: from the release after 0.8.0 the app updates itself on Windows. The section [Updates](#updates) is rewritten; it said that nothing checks for updates and that `orcnotes update` refuses with `UPDATES_FROM_INSTALLER`. This replaces "Tauri's updater on Windows. Not now" under Considered Options and "an updater" under Left for later ([decision](../product-decisions.md#update-orc-notes-from-the-app-on-windows), [spec](../../.cadre/tracks/windows-updater/spec.md)).

On 2026-12-25 the owner decided that Orc Notes ships for Windows in the same release as macOS and Linux ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux)). Installed copies and published advice depend on the installer's name, where it puts things, and how an installed copy learns of a new release, so these choices are hard to change later.

## The installer

- **NSIS, from Tauri's bundler, per user.** `orc-notes_x64-setup.exe` installs the app (`orcnotes-desktop.exe`) and the CLI (`orcnotes.exe`) into `%LOCALAPPDATA%\Orc Notes`, adds shortcuts to the Start menu and the desktop, and registers the two link schemes the app opens. It needs no administrator.
- **A name without a version.** `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_x64-setup.exe` always gives the newest, which is how the advice can name it, as with the `.deb` and the `.rpm` ([ADR 0020](0020-deb-and-rpm-packages.md#the-releases-files)).
- **Nothing on PATH.** `orcnotes` refuses with `NOT_INSTALLED_CLI` until the person adds the folder, and `details.add_to_path` names it. The running CLI knows it's the installed one by the app and the uninstaller beside it, which a build folder doesn't have together.
- **No runtime to install.** The app and the CLI carry the C runtime inside them (`crt-static`). The app uses WebView2, which Windows 10 and 11 have.
- **Unsigned.** Windows may show "Windows protected your PC" for a new file.

## Updates

The core's `Delivery` has a third value, `Installer`: the app's updater downloads the installer and runs it. Every function that words the advice takes the delivery as an argument, so CI, which runs on Linux, tests what Windows says.

- **Tauri's updater plugin, as on macOS** ([ADR 0011](0011-desktop-app-updater.md)), with the same endpoint and public key. `latest.json` has one entry for Windows, `windows-x86_64`: the release's own installer and its signature.
- **Download, then restart.** The plugin's install starts the installer and ends the app at once. So Update app only downloads and verifies, the app keeps the verified file in memory, and Restart Orc Notes hands it to the plugin. A person who quits first downloads it again.
- **The CLI hands off through Windows' shell.** `orcnotes update` opens `orcnotes://app/update` with the app beside it. Started directly, the app would inherit the caller's output pipe and keep an agent's command waiting until the app closed.
- **The installer moves the programs aside** (`nsis/hooks.nsh`). Windows won't overwrite a running program but lets it be renamed. Before the installer or the uninstaller changes anything, it renames `orcnotes.exe` and the app to `<name>.old<number>`, so a running `orcnotes.exe` carries on from there. If either can't be renamed for 30 seconds, it puts back what it moved, says why, and stops with exit code 2. A moved file goes at the end, or with the next install or uninstall.
- **0.8.0 has no updater,** so the person installs the next release by hand, from the link that always gives the newest.

Rejected: waiting until no `orcnotes.exe` runs, since one started between the wait and the copy still leaves half an install; ending an agent's process; and installing as soon as the download ends, which would close the app without the person asking.

## The app on Windows

- **Closing quits.** The app has no tray icon there, so nothing could bring a hidden window back.
- **Shortcuts are Linux's,** with F5 for refresh too, which WebView2 would otherwise take to reload the page.
- **Settings finds the CLI without a shell:** on the app's own PATH, then beside the app. `app_versions` says which with `cli.on_path`.
- **WebView2's profile is in the data folder,** `%APPDATA%\com.hexsis.orcnotes\webview`, so a test's data folder holds everything the app writes.
- **A copy in use is emptied, not deleted.** Windows won't delete a database the open app holds, so a read-only copy that has to be rebuilt, or forgotten once the service is restored from a backup, is emptied in place through SQLite's backup API and rebuilt into. What it held leaves the file and its log too, as deleting them does elsewhere.

## The build and the release

- **Built on Windows,** by `scripts/release/build-windows.sh` in Git Bash. asdf doesn't run there, so the script checks Rust, Node.js, and pnpm against `.tool-versions` itself. It refuses a binary for another processor, one that needs the Visual C++ runtime, an app that would open a console, and an installer without the CLI.
- **NSIS stays in `target/`.** Tauri downloads it into `target/.tauri` and checks its hash, so the build changes nothing else on the machine.
- **Not marked as a release build.** `ORCNOTES_RELEASE_BUILD` lets an app move a data folder from before the rename ([ADR 0012](0012-rename-to-orc-notes.md)), which no Windows machine has.
- **Published with the rest.** `publish-windows.sh` attaches the installer, its update signature, and `SHA256SUMS-windows-x86_64` to the tag's draft, with the steps `publish-linux.sh` uses (`attach-files.sh`). `publish-release.sh --publish` refuses a draft without them, so the advice's link always works.

## Considered Options

- **An `.msi`, or an installer for every user.** Rejected. Both ask for an administrator, and Tauri's `.msi` is built with WiX, a second tool to fetch, for the same files.
- **A zip with no installer.** Rejected. It would register no link schemes and leave no way to uninstall.
- **winget or Scoop.** Not now. Each needs a manifest in someone else's repository for every release. Either can point at this installer later.
- **Tauri's updater on Windows.** Not now. It would need Windows entries in `latest.json`, signed with the updater's key, and `orcnotes.exe` can't be replaced while an agent runs it.
- **The installer adding its folder to PATH.** Not now. It needs an NSIS hook of our own that edits the registry, and a mistake there can cut a person's PATH short.
- **Cross-compiling from the Mac or Linux.** Rejected. Nothing could run what it built, and the result would differ from what the Windows tests check.

## Left for later

A CI job that runs the tests on Windows, code signing, an updater, a tray icon, an installer that adds PATH, a build for Windows on ARM, and file permissions that keep other users of the machine out of the data folder beyond what `%APPDATA%` gives.

Accepted on 2026-12-25 ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux)).
