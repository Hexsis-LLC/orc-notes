---
status: accepted
---

# Release Orc Notes for Windows as one per-user installer

> Amended on 2026-12-25: GitHub Actions makes the Windows build, with the same `build-windows.sh`, on a `windows-2025` runner. The runner is thrown away afterwards, so the job also installs the installer twice, checks that the data stays, and uninstalls it (`try-windows-installer.sh`) ([decision](../product-decisions.md#build-each-release-in-github-actions-approved-by-an-owner), [ADR 0013](0013-release-pipeline.md)).

> Amended on 2026-12-25: from the release after 0.8.0 the app updates itself on Windows. The section [Updates](#updates) is rewritten; it said that nothing checks for updates and that `orcnotes update` refuses with `UPDATES_FROM_INSTALLER`. This replaces "Tauri's updater on Windows. Not now" under Considered Options and "an updater" under Left for later ([decision](../product-decisions.md#update-orc-notes-from-the-app-on-windows), [spec](../../.cadre/archive/windows-updater/spec.md)).

> Amended on 2026-12-25: from the release after 0.8.0 the installer puts its folder on the person's PATH, and the uninstaller takes it out. The section [PATH](#path) is new, and it replaces "Nothing on PATH" under The installer, "The installer adding its folder to PATH. Not now" under Considered Options, and "an installer that adds PATH" under Left for later ([issue #348](https://github.com/Hexsis-LLC/orc-notes/issues/348), [decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux)).

> Amended on 2026-12-25: CI runs the core's, the CLI's, and the sync client's Rust tests on Windows for every pull request. That replaces "a CI job that runs the tests on Windows" under Left for later ([issue #352](https://github.com/Hexsis-LLC/orc-notes/issues/352), [setup.md](../development/setup.md#continuous-integration)).

On 2026-12-25 the owner decided that Orc Notes ships for Windows in the same release as macOS and Linux ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux)). Installed copies and published advice depend on the installer's name, where it puts things, and how an installed copy learns of a new release, so these choices are hard to change later.

## The installer

- **NSIS, from Tauri's bundler, per user.** `orc-notes_x64-setup.exe` installs the app (`orcnotes-desktop.exe`) and the CLI (`orcnotes.exe`) into `%LOCALAPPDATA%\Orc Notes`, adds shortcuts to the Start menu and the desktop, and registers the two link schemes the app opens. It needs no administrator.
- **A name without a version.** `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_x64-setup.exe` always gives the newest, which is how the advice can name it, as with the `.deb` and the `.rpm` ([ADR 0020](0020-deb-and-rpm-packages.md#the-releases-files)).
- **Its folder on the person's PATH** ([PATH](#path)). Where it's missing, or a program was open before the install, `orcnotes` run by its full path refuses with `NOT_INSTALLED_CLI`, and `details.add_to_path` names the folder. The running CLI knows it's the installed one by the app and the uninstaller beside it, which a build folder doesn't have together.
- **No runtime to install.** The app and the CLI carry the C runtime inside them (`crt-static`). The app uses WebView2, which Windows 10 and 11 have.
- **Unsigned**, for now ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux)). Windows may show "Windows protected your PC" for a new file.

## PATH

The installer adds its folder to the end of the person's own PATH (`HKCU\Environment`), and the uninstaller takes it out. Neither touches the machine's PATH or needs an administrator. A mistake here could cut a person's PATH short, so:

- **The app edits it, in Rust, never NSIS.** A string in the NSIS that Tauri uses holds 1,024 characters at most (`makensis -HDRINFO`), which many people's PATH exceeds, and a longer one can't be read whole. So `nsis/hooks.nsh` runs the installed app with `--add-to-path` or `--remove-from-path`, which opens no window, and reads only its exit code. The app was chosen over `orcnotes.exe` because a Windows program without a console shows none, because Settings already needs the code that reads PATH, and because agents then find no such command in the CLI. The app refuses unless the uninstaller is beside it, so a build never edits PATH, and it takes a flag only when it's the sole argument, so an `orcnotes://` link can't pass one.
- **One entry changes.** The edit is a pure function over the value's text (`src-tauri/src/user_path.rs`). Every other entry, the order, unexpanded parts such as `%USERPROFILE%\bin`, and the value's type (`REG_EXPAND_SZ` or `REG_SZ`) stay as they are. A person with no PATH of their own gets a `REG_EXPAND_SZ`.
- **The folder counts however it's written:** expanded or with `%LOCALAPPDATA%`, in any letter case, with or without a trailing backslash or a pair of quotes. So an install adds no second one, and an uninstall also removes one the person added. In a `REG_SZ` value, which Windows doesn't expand, an entry with `%LOCALAPPDATA%` finds nothing, so an install still adds the folder. A `;` inside a pair of quotes is part of an entry.
- **A PATH that can't be edited stays as it was,** and the install still succeeds. The CLI, Settings, and the docs keep the steps in Windows' own dialog for that.
- **Running programs are told,** with `WM_SETTINGCHANGE` for `Environment`, only when PATH changed. A program that was already open keeps its PATH and hands it on, so a new terminal in an open editor doesn't find the CLI until the editor is closed and opened again.
- **Settings reads PATH as Windows holds it now,** the machine's and then the person's, so it's right as soon as PATH changes.

The app's own updates leave PATH alone: a person who took the folder out doesn't get it back, and one whose install couldn't add it finds the steps in Settings. Installing a newer version by hand runs it first unless the person chooses otherwise, which moves the entry to the end.

Rejected: editing PATH in NSIS, with its own string functions or a plugin such as EnVar, since the first can't hold a long value and the second is one more binary to fetch and trust; and `setx`, which cuts a value at 1,024 characters.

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
- **Settings finds the CLI without a shell:** on [PATH as Windows holds it now](#path), then beside the app. `app_versions` says which with `cli.on_path`.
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

A CI job that runs the tests on Windows, code signing ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux), [issue #346](https://github.com/Hexsis-LLC/orc-notes/issues/346)), an updater, a tray icon, an installer that adds PATH, a build for Windows on ARM, and file permissions that keep other users of the machine out of the data folder beyond what `%APPDATA%` gives.

Accepted on 2026-12-25 ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux)).
