# Specification: Update Orc Notes from the app on Windows

- Track: `windows-updater`
- Type: `feature`
- Decides experiment: none
- Revision: 1
- Status: proposed

## Goal and scope

On Windows, Orc Notes updates itself from the app as it does on macOS, in the next release after 0.8.0 ([#339](https://github.com/Hexsis-LLC/orc-notes/issues/339)).

On 2026-12-25 the owner opened Settings on Windows, saw no update there, and asked: "On Windows, isn't an update available through the GUI?" The register lists the updater as "Left for later". On rare cases the owner said the same day: "don't get held up on the 1% of rare cases where things might break. We can fix that when we need to."

This track succeeds `windows-release` and replaces these of its requirements: FR-004's "checks for nothing", FR-005's refusals, FR-010, FR-014's "`latest.json` keeps only its `darwin` keys", and NFR-004. That track's files stay as they are, to be reviewed against what 0.8.0 shipped.

In scope: the app, the CLI, the installer, the release's signing and checks, the skill, and the docs. Out of scope: Linux, which stays as it is; the version bump, tagging, and publishing; and [what is left out](#left-out).

## Functional Requirements

- FR-001: **Settings.** On Windows the Updates group has macOS's rows: the switch, Status, Last checked with Check now, and Update with Update app. The sidebar offers an update as on macOS, and the automatic check runs at most once a day while the switch is on. The Installer row goes.
- FR-002: **Update, then restart.** Update app downloads the release and verifies its signature, then Settings says it's downloaded and offers Restart Orc Notes. Restart runs the installer, which closes the app, updates the app and the CLI together, and opens the app again. Nothing closes the app before the person presses Restart. An update whose signature doesn't verify is refused, and the installed copy keeps working.
- FR-003: **The CLI.** On Windows `orcnotes update` and `orcnotes update checks` do what they do on macOS: the same output, `UPDATES_OFF`, `NO_CHANGE`, and the shared switch. `orcnotes update` opens the app installed beside the CLI with `orcnotes://app/update`, returns at once, and leaves the caller's output closed when it ends, even when it started the app. A CLI that isn't the installed one refuses with `NOT_BUNDLED_CLI`, whose advice on Windows names the installer. `UPDATES_FROM_INSTALLER` goes, since nothing returns it.
- FR-004: **The installer never leaves half an install.** Before it writes anything, it closes the app as it does today, then moves the app and `orcnotes.exe` aside. An agent's running `orcnotes.exe` carries on from the moved file. If either can't be moved, the installer retries for 30 seconds, puts back what it moved, and stops: it says that another program has the file open, that nothing was changed, and to try again. It never ends an `orcnotes` process. A moved file is deleted once nothing uses it: at the end of the install, or by the next install or the uninstaller. This holds for an update from the app and for an installer run by hand.
- FR-005: **Signing.** The release workflow's `sign and attach` job signs the Mac's update and the Windows installer in one step, with the key, the secrets, and the approval it has now. `sign-macos.sh` becomes `sign-updates.sh <macOS build> <Windows build>`, which also writes `orc-notes_x64-setup.exe.sig`, adds its digest to `SHA256SUMS-windows-x86_64`, and writes `latest.json`. It refuses a release without the Windows build, naming how to get it. Only a dry run may leave Windows out, as the Mac's local one does.
- FR-006: **`latest.json`** gains one entry, `windows-x86_64`, with that release's installer and its signature. The four `darwin` entries keep their bytes.
- FR-007: **Publishing.** `publish-windows.sh` attaches the signature too. `publish-release.sh` refuses a draft that lacks it, whose installer isn't signed with the key the app embeds, or whose `latest.json` doesn't give each platform its own file and signature.
- FR-008: **`try-windows-installer.sh`**, which the release workflow runs, does its second install while an `orcnotes.exe` is running.
- FR-009: **The advice and the docs.** The core's `Installer` advice, the setup prompt, the skill, `install.md`, `release.md`, `design/desktop-app.md`, and `product/overview.md` say what is true afterwards, including that 0.8.0 on Windows has no updater and needs one last manual install, from the same download link as now. The decision register and ADR 0032 record the change, with dated notes on the other ADRs and entries the agreement search finds. The README describes the published release, so its change is handed over as a patch, as `windows-release` did.

## Non-Functional Requirements

- NFR-001: macOS and Linux behave as before. Published 0.7.0 and 0.8.0 Macs read the new `latest.json` as they read today's.
- NFR-002: On Windows the app reaches the network for updates only as macOS does: the check while the switch is on, and the download the person asks for. Every request is made in Rust.
- NFR-003: The updater's key stays in the one job of the protected `release` environment. No secret is added, and who approves doesn't change.
- NFR-004: The shipped build opens no debugging port and accepts no other key, endpoint, or plain `http://` address.
- NFR-005: No installer, unreleased build, or test touches the owner's PC, its registry, or real data.

## Acceptance Criteria

- AC-001: Given Windows, component tests show macOS's rows, the downloaded state with Restart, and the sidebar's offer, and Linux's tests pass unchanged.
- AC-002: On Windows, `orcnotes update` with its output captured returns while the app it started still runs, and the app gets `orcnotes://app/update`.
- AC-003: A test pins a whole `latest.json`: without its Windows entry it is byte for byte what today's code writes from the same input, and the updater version those Macs run reads it.
- AC-004: `publish-release.sh` refuses a draft with a missing or wrong Windows signature or entry, tested as the Mac's are.
- AC-005: On a GitHub Windows runner, from a trial branch deleted afterwards, with a throwaway key and files served on the runner itself, an installed older build updates to a newer one through Settings:
  - plainly: both programs report the new version, and the app is open again;
  - with `orcnotes.exe` running: the same, that process carries on, and its moved file is gone after the next install;
  - with `orcnotes.exe` held open so it can't be moved: the installer stops with its message, and both programs are the old ones and work;
  - with a wrong signature: the update is refused, and the old copy works;
  - each time, the workspace and the entry made before the update read back the same.
- AC-006: The checks for Windows only pass on the owner's PC, and CI's `task check` is green at the pull request's head.

## Dependencies

None in Cadre: `windows-release`, which this follows, is on `main` but still awaits its review, so a declared dependency would block this track.

## Experiment dependencies

None. The project has no experiments.

## Approach

This section is the design; there is no `design.md`.

- **The app.** Tauri's updater plugin, now built for Windows too, with the endpoint, public key, and timeouts macOS uses. On Windows the plugin's install starts the installer and exits the app at once, so the app splits the two halves: it keeps the verified download in memory, in a new install state, `downloaded`, and hands it to the plugin on Restart. If the person quits first, they download it again.
- **The delivery.** `Delivery::Installer` stays, for its advice, and now has an updater. `update_status` loses `installer_url`, which nothing shows any more.
- **The hand-off.** The CLI finds the app by the files the installer puts beside it, as `NOT_INSTALLED_CLI` already does, and starts it through Windows' shell with the `open` crate, already in `Cargo.lock`. A process started directly would inherit the caller's output pipe and hold it until the app closed. The app's single-instance plugin passes the link to a running copy.
- **The installer.** An NSIS hook file, `installerHooks` in `tauri.windows.conf.json`. Windows won't overwrite a running program but lets it be renamed, checked on the owner's PC with a copy of another program in a temporary folder. The hook runs Tauri's own check for a running app before it moves anything, so that a cancelled install changes nothing.
- **The proof.** The trial branch alone changes the key, the endpoint, and the versions, and allows `http://` to the runner itself. A script presses Update app and Restart through WebView2's debugging port, which only the runner's environment variable opens.

Rejected: waiting for `orcnotes.exe` to be free, since a command started between the wait and the copy still leaves half an install; ending the agent's process; and installing as soon as the download ends, since the app would close without the person asking.

## Additional Information

- The Windows files must be built before the updates are signed. The workflow already does so; by hand, the Windows build folder has to be brought to the machine that signs. `release.md` says how.
- A rerun of the signing job after a partly finished attach makes new signatures, so the draft's old ones must be deleted first, as already for the Mac's.
- `.cadre/guidelines.md` and `.cadre/product.md` say only macOS checks for updates. They change only in a Cadre refresh.

## Left out

- Naming the program that holds a file open.
- Resuming or keeping a download after the app quits.
- A full disk, or a power cut, while the installer writes.
- The second or two in which an agent's new `orcnotes` command finds no program, while the installer writes it.
- Windows showing "Windows protected your PC" for an update, which code signing would settle.
- An installer run by hand from a different account, or with a changed folder.
- Windows on ARM.

## Dependent-track impact

None depends on this track.

## Approval

Pending.
