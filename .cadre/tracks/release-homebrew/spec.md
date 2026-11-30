# Specification: Release Orc Notes through Homebrew

- Track: `release-homebrew`
- Type: `feature`
- Revision: 2
- Status: approved

## Goal and scope

On 2026-11-29 the owner decided how Orc Notes is released ([decision](../../../docs/product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)):

- Releases are **unsigned for now**; Developer ID signing and notarisation come later. The docs say what people see the first time they open the app and how to allow it.
- Orc Notes installs only through Homebrew, from the Hexsis tap `Hexsis-LLC/homebrew-tap`: `brew install --cask hexsis-llc/tap/orc-notes`. Checked against Homebrew 7's source: naming a tap's cask in full taps the repository itself, tap names are lowercased (`Hexsis-LLC/homebrew-tap` is `hexsis-llc/tap`), and since Homebrew 6 naming the cask in full trusts that one cask from an untrusted tap, so no `brew trust` step is needed.
- The cask installs the app into `/Applications`, links the CLI from inside the bundle with a `binary` stanza, and is marked `auto_updates true`, because the app updates itself with Tauri's updater, which PR #22 built and left switched off and this track switches on.
- `orcnotes update` hands off to the app's updater, which delivers the CLI inside the bundle. This replaces the CLI-side updater follow-up the orchestrator recorded as entry e54.
- The repository must be public before the first release; it goes public after a check that its history holds no secret.
- The first release is at the workspace version, as Orc Notes, after the rename (track `rename-orc-notes`).

On 2026-11-30 the owner changed how releases are built and published (revision 2). Their words, relayed by the orchestrator:

1. "Ignore GitHub CI... Upload the build from CLI releases." There is no GitHub Actions release workflow, no protected `release` environment, no GitHub secret, and no need for Actions billing. Each release is built **on the owner's Mac** with `scripts/release/build-macos.sh` and uploaded with `gh release create`; the cask is pushed to the tap from the same Mac with the owner's existing `gh` login, with no `HOMEBREW_TAP_TOKEN`.
2. The tap `Hexsis-LLC/homebrew-tap`, public: "Yes, you create it". The orchestrator creates it at release time, not this track's builders; the scripts refuse with the command that creates it when it's missing.
3. The updater ships **on**. The owner's key was made on their Mac: the private key at `~/.orcnotes-release/updater.key`, its password at `~/.orcnotes-release/updater.key.password`, and the public key at `~/.orcnotes-release/updater.key.pub`. The build reads the private key and password from those files by default, overridable with environment variables, and passes them to Tauri as `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Nothing prints, logs, commits, or copies the private key or its password. Only the `.pub` file's contents are committed, as `packaging/updater/update-key.pub`.

**Built ahead of approval.** Phase 1 (complete) reviewed and recorded the release scaffolding built on `feat/rename-and-release` before the first approval, including a GitHub Actions workflow that revision 2 removes. Phase 2 replaces that workflow with local release scripts.

In scope:

- The register entry and its Changed notes (FR-001), the docs (FR-012), and ADR 0013, amended for the local release.
- The cask and its template (FR-002), the unsigned bundle (FR-003), the local build (FR-004) and its checks (FR-005), the local dry run (FR-006), publishing (FR-007), and the tap update (FR-008).
- The updater's key, read from the owner's files, and its public key in the repository (FR-009); switching the updater on (FR-010) and `orcnotes update` (FR-011).
- The secrets-in-history check before the repository goes public (FR-013).
- Removing `.github/workflows/release.yml` and `.github/actions/setup-macos-build`, which nothing else uses (FR-004).
- The first release (FR-014).

Out of scope:

- Developer ID signing and notarisation; the docs say how they will change the release.
- Any install without Homebrew, a `.dmg`, or a Homebrew formula for the CLI alone; Linux and Windows.
- Any CI: a GitHub Actions workflow, environment, or secret.
- Creating the tap repository, making the repository public, pushing a release tag, uploading or publishing a release, and pushing the cask: this track's builders prepare the exact commands and the orchestrator runs them with the owner's go (NFR-001).
- The rename itself: track `rename-orc-notes`.

## Functional Requirements

- FR-001: **Register.** `docs/product-decisions.md` holds "Release Orc Notes unsigned through our own Homebrew tap", accepted 2026-11-29, with its Changed notes; Changed notes on "Ship one bundle from GitHub Releases, macOS first", "Host OR Notes on GitHub", and "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite"; and the Open question on when the repository goes public. Revision 2 adds a Changed note dated 2026-11-30 to the release entry quoting the owner's three decisions in their exact words, and notes on the entries they touch. After the updater is on, a Changed note on "Show every update setting, built and switched off" (switched on) and ADR 0011 amended. The agreement search covers every doc, `.cadre/product.md`, and `.cadre/tech-stack.md` (Homebrew joins the stack through a Cadre refresh).
- FR-002: **The cask.** `packaging/homebrew/orc-notes.rb.in` renders `Casks/orc-notes.rb` with only `{{version}}` and `{{sha256}}` changing per release: the universal archive's URL on the release, `name "Orc Notes"`, `desc`, `homepage`, `livecheck` from the latest GitHub release, `auto_updates true`, `depends_on macos: :ventura` (the app's minimum, macOS 13), `app "Orc Notes.app"`, `binary "#{appdir}/Orc Notes.app/Contents/MacOS/orcnotes"`, a `zap` of the app's data, caches, saved state, and webview folders, and `caveats` with the first-open steps. It passes `brew style` and `brew audit --cask --strict` in a tap.
- FR-003: **Unsigned, but runnable.** The bundle is ad-hoc signed as a whole (`signingIdentity: "-"`, inside out, sidecar first), so Apple silicon runs it and macOS offers Open Anyway rather than calling it damaged. No Developer ID, no notarisation, no Apple credentials. `docs/operations/install.md` says what a person sees on first open on macOS 15 and later (the "Not Opened" alert, Privacy & Security > Open Anyway, the password, the second confirmation), that Control-click > Open no longer bypasses it, and the fallback `xattr -dr com.apple.quarantine "/Applications/Orc Notes.app"` for the app and the CLI inside it.
- FR-004: **The local build.** `scripts/release/build-macos.sh`, run on the owner's Mac with every tool from `.tool-versions`, builds the CLI for both architectures, joins them with `lipo` as the app's sidecar, and builds the app with `tauri build --target universal-apple-darwin --bundles app` and a release-only config overlay (`createUpdaterArtifacts`, the sidecar, the ad-hoc identity, and the updater's public key and endpoint). It writes the universal `.app.tar.gz` (the cask's download and the updater's archive), its update signature, `latest.json`, `SHA256SUMS`, the rendered cask, and a build record (the commit, whether the tree was clean, whether it was a dry run) that publishing reads and never uploads. It sets the release mark (`ORCNOTES_RELEASE_BUILD=1`) that alone lets an app move the data folder from before the rename; nothing else sets it. The repository holds no CI workflow: `.github/workflows/release.yml` and `.github/actions/setup-macos-build` are deleted.
- FR-005: **Checks before anything is published.** The build refuses, writing nothing to publish, when: the signing key or its password file is missing or unreadable; the app's `productName` or the CLI's binary isn't the expected name; the app or the CLI inside it isn't universal; the app's ad-hoc signature doesn't pass `codesign --verify --deep --strict`; the bundled CLI reports another version; the update signature doesn't verify with the public key (`release-tools verify-signature`); for a real release, the public key isn't `packaging/updater/update-key.pub`, the one the app embeds, or the working tree isn't clean; or the cask template lacks or adds a placeholder.
- FR-006: **The local dry run.** `scripts/release/dry-run.sh` makes a throwaway key in a temporary folder, runs the build with it as a dry run, then `scripts/release/try-cask.sh`, which installs the rendered cask from a throwaway local tap with the URL pointed at the archive on disk: `brew style`, `brew trust --cask` for that cask, `brew audit --cask --strict`, and `brew install --cask` into a temporary `--appdir`, never `/Applications`. It checks the app landed in that folder and the CLI link points into the bundle, reports Gatekeeper's assessment and whether the quarantined CLI runs (with a temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`), then uninstalls, untrusts, and untaps whatever happens. It refuses before installing when Orc Notes is already installed through Homebrew or `$(brew --prefix)/bin/orcnotes` exists, never launches the app, and needs no key, token, or network beyond the build's locked packages. It publishes nothing.
- FR-007: **Publishing.** `scripts/release/publish-release.sh <out> <tag>` uses the owner's `gh` login and refuses when: the build record is a dry run, the tree was dirty, or the build's commit isn't the tag's commit on `origin`; the tag isn't `v` plus the built version; `Hexsis-LLC/orc-notes` is private; a draft for the tag is left from an earlier attempt; or the tag's release is published with other files. It creates a **draft** release with the archive, its signature, `latest.json`, and `SHA256SUMS`, and stops. `--publish` then checks the draft holds exactly those files with the same `SHA256SUMS` and makes it the latest release, so the updater never sees a release without its manifest. A rerun after the release published with the same files changes nothing.
- FR-008: **The tap update.** `scripts/release/update-tap.sh <cask>` shows, or with `--push` commits as `orc-notes <version>` and pushes, the rendered cask to `Hexsis-LLC/homebrew-tap`'s default branch, cloning over HTTPS with the owner's `gh` login as Git's credential helper, so no token appears in a URL, the remote's configuration, a file, or the process list. It refuses, naming `gh repo create Hexsis-LLC/homebrew-tap --public …`, when the tap doesn't exist, and names `gh auth login` when `gh` isn't logged in. Pushing a cask the tap already holds succeeds and changes nothing.
- FR-009: **The updater's key.** The build reads the private key from `ORCNOTES_UPDATER_KEY_FILE` (default `~/.orcnotes-release/updater.key`) and its password from `ORCNOTES_UPDATER_KEY_PASSWORD_FILE` (default `~/.orcnotes-release/updater.key.password`), and passes them to Tauri only through the environment of the build, never on a command line, in a file in the repository, or in output. A set `TAURI_SIGNING_PRIVATE_KEY` refuses, so a stray key in the shell can't sign a release. The public key, which isn't secret, is `packaging/updater/update-key.pub`, a copy of `~/.orcnotes-release/updater.key.pub`. `docs/operations/release.md` says to back up the private key and its password, because losing either strands every installed app.
- FR-010: **The updater, switched on.** `updates::UPDATER_PUBLIC_KEY` reads `packaging/updater/update-key.pub` at compile time, so the app and the release's signature check use the same bytes. `updates::ENABLED` becomes true; `UPDATER_ENDPOINT` is `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/latest.json`; `AppReleaseSource` asks the plugin's check; the app checks at most once a day while the switch is on, and Settings can download, verify, and install the update; Settings' update actions are enabled, and the reason shows only when the person has turned checks off. The webview's content security policy and capabilities stay free of remote origins (the plugin's requests run in Rust), and the network test still passes. The manifest lists `darwin-aarch64`, `darwin-x86_64`, and their `-app` forms, each pointing at the one universal archive.
- FR-011: **`orcnotes update`.** The CLI makes no network request. The app's daily check writes the newest release it found to the shared `settings.json`. `orcnotes update` opens `orcnotes://update` with the app bundle the running CLI is inside, which checks, downloads, and installs the update and asks the person to restart, and the CLI prints that it handed off, with `--json` returning `{handed_off, from, to}`. It refuses, with advice that works:
  - `UPDATES_OFF` when update checks are turned off (advice: the exact command or Settings switch that turns them on);
  - `NOT_BUNDLED_CLI` when the running CLI isn't inside an Orc Notes app bundle, such as a `task install` build (advice: install with `brew install --cask hexsis-llc/tap/orc-notes`, or rebuild from the checkout);
  - `NO_CHANGE` when the newest release found is the running version.
  The skill describes it; the codes join `ErrorCode` in the range `skill_text.rs` reads.
- FR-012: **Docs.** `docs/operations/release.md` (the parts, what a release publishes, what the scripts refuse, the local dry run, the updater's key and its backup, the order before the first release, cutting a release command by command, recovering from a failed step, and signing later) and `docs/operations/install.md` (install, first open, the quarantine fallback, updates, removal and what `--zap` deletes), both in `docs/README.md`; `docs/product/overview.md`'s Distribution section and its `update` line; ADR 0013, "Release pipeline: universal build, ad-hoc signing, static updater manifest, and the tap", amended on 2026-11-30 for the local release.
- FR-013: **Secrets-in-history check.** Before the repository goes public, every branch, tag, and pull-request ref is scanned for secrets with gitleaks, installed through asdf and pinned in `.tool-versions` and `scripts/bootstrap.sh` like every tool, and the scan's report (counts and file paths, never secret values) is a dated record in `docs/qualification/secrets-scan-YYYY-MM-DD.md`. Any finding is rotated by the owner before the repository goes public; history isn't rewritten without the owner's decision.
- FR-014: **The first release.** After `rename-orc-notes` completes and this track's pull request merges, with the owner's go: the orchestrator creates the tap, runs the scan, makes the repository public, tags `v<workspace version>` on `main`, builds, uploads the draft, publishes it, and pushes the cask; `brew install --cask hexsis-llc/tap/orc-notes` on a Mac without Orc Notes installs the app and the CLI, the first-open steps work as documented, and `orcnotes --version` prints the workspace version.

## Non-Functional Requirements

- NFR-001: **Nothing outward without the owner.** No builder creates the tap repository, makes the repository public, pushes a release tag, uploads or publishes a release, or pushes to the tap. The orchestrator runs those, with the owner's go in that moment.
- NFR-002: **Reproducible toolchain.** The build gets every tool from `.tool-versions` through `scripts/bootstrap.sh`; the only tools it uses besides those are Xcode Command Line Tools (`lipo`, `codesign`, `PlistBuddy`), Homebrew in the dry run, and `gh`, which each machine installs outside asdf.
- NFR-003: **A failed release publishes nothing.** Every check runs before anything is uploaded; the release appears to the updater only after every file is uploaded and checked; the tap push can be rerun alone.
- NFR-004: **Tested helpers.** `crates/release-tools` (version and tag, manifest, cask, signature) and the release scripts' refusals have Given/When/Then tests in `task check`; script tests use stand-in `gh` and `git` commands and never reach GitHub; the signature tests use fixtures from a throwaway key whose private half wasn't kept.
- NFR-005: **Real data untouched.** Tests and dry runs never read or write the real `~/Library/Application Support/com.exaby73.ornotes` or `com.hexsis.orcnotes`, `~/.claude`, or `~/.local/bin`, never install into `/Applications`, never use the owner's real taps, and never launch a built app.
- NFR-006: **Offline unchanged.** Apart from the app's update check and download, nothing in Orc Notes reaches the network; the CLI reaches it never.
- NFR-007: **The key stays private.** No script, test, log, commit, or report contains the updater's private key or its password.

## Acceptance Criteria

- AC-001: The register entry and its Changed notes, including the owner's 2026-11-30 decisions in their exact words, exist; the overview and both operations docs agree with them; every link and anchor resolves.
- AC-002: `cargo test -p release-tools` passes as part of `task check`, covering the tag check, the manifest's platforms and refusals, the cask's rendering and refusals, the signature check with the matching key, another key, and a changed archive, and the scripts' refusals.
- AC-003: The local dry run passes on the owner's Mac with the final names: universal app and CLI, valid ad-hoc signature, verified update signature, manifest, a cask that passes `brew style` and `brew audit --cask --strict` in a throwaway tap, and an install into a temporary folder and uninstall; its log records Gatekeeper's assessment, and the dry-run tap is gone afterwards.
- AC-004: No file under `.github/` remains for the release, and `docs/operations/release.md` names every command of a release in order, which the orchestrator confirms it can run.
- AC-005: With the updater switched on, the app's check, download, and install work through the plugin, and a test proves the check runs at most once a day and never while checks are off; the update signature check refuses an archive signed with another key.
- AC-006: `orcnotes update` hands off to the app, and refuses with `UPDATES_OFF`, `NOT_BUNDLED_CLI`, and `NO_CHANGE` as FR-011 says; advice-running tests prove each.
- AC-007: The secrets scan's dated record exists and reports no unrotated finding before the repository is made public.
- AC-008: The first release is published with the archive, its signature, `latest.json`, and `SHA256SUMS`; the tap's `Casks/orc-notes.rb` names its version and the archive's digest; installing it on a clean Mac and following `docs/operations/install.md` opens the app and runs `orcnotes --version`.
- AC-009: The next release after the first updates an installed app through its updater, the CLI inside it included; this is verified then and recorded as a follow-up, since it needs two releases.

## Dependencies

No Cadre track dependency, because a declared dependency would block work that can stack. External prerequisites, each checked by the first task of the phase that needs it:

- Phases 2 and 3 need PR #22 (`desktop-app`) merged, which it is, and the rename's names: they stack on `feat/rename-and-release` (PR #44) until it merges, merging it and then `origin/main` in, never rebasing.
- Phase 4 needs nothing from the owner: the dry run uses a throwaway key and a throwaway tap.
- Phase 5 needs the owner's go, the rename and this track merged into `main`, a clean secrets scan, and the orchestrator to create the tap and make the repository public.

## Additional Information

- **Revision 2's facts, checked on the owner's Mac (Homebrew 7.0.17):** `brew install --cask` takes `--appdir` but no folder for `binary` links, so the dry run's CLI link goes into `$(brew --prefix)/bin` for the length of the dry run; `try-cask.sh` refuses when that link already exists and removes it on uninstall. Homebrew 6+ loads casks only from trusted taps, so the throwaway tap's cask is trusted with `brew trust --cask` and untrusted afterwards.
- **The local dry run, 2026-11-29:** `scripts/release/build-macos.sh` ran end to end on the orchestrator's Mac against PR #22 merged with this branch, with the pre-rename names as overrides and a throwaway key. It found two things only a real build shows: a universal Tauri build checks for each architecture's sidecar as well as the universal one, and making update artifacts needs `plugins.updater` (public key and endpoint) in the config.
- **Facts checked against primary sources** (Homebrew 7.0.16 source, tauri-cli 2.12.6 and tauri-plugin-updater 2.14.1 source, Apple's Mac User Guide and developer news): `--no-quarantine` no longer exists (removed in Homebrew 6), so the cask can't opt out of quarantine; Homebrew propagates quarantine to the extracted app; the signing audit applies only to official taps; `--config` merges as JSON Merge Patch; the updater looks up `<os>-<arch>-app` then `<os>-<arch>`. Unconfirmed by a primary source and to be verified on a clean Mac at the first release: the exact first-open wording on macOS 26, and whether a quarantined CLI run from Terminal is blocked before the app is allowed.
- **The owner's answers, 2026-11-29** (a Changed note on the release decision):
  1. After `orcnotes update`, the updater installs the update, then asks the person to restart; it never restarts the app by itself.
  2. Only the app reaches the network; the CLI reads the app's last check from `settings.json`.
  3. The cask's `zap` deletes the data folder, but only on `brew uninstall --zap`.
  4. The secrets lived in a protected `release` environment; revision 2 removes it with CI, and the owner approves each release by giving the go for its outward commands.
  5. The history scan uses gitleaks, through asdf.
  6. Going public makes everything public, as the owner intends: "Yes, all of it public": issues, pull requests, review comments, and Cadre records.
- **The first release's version.** The workspace version is 0.3.0 and nothing has been released, so the first release is 0.3.0 unless the owner bumps it before tagging.
- **Risks.** Losing the updater's private key strands every installed app (the docs say to back it up). Building on one Mac makes that Mac's toolchain part of the release; `.tool-versions` pins it. An unsigned app may be blocked more strictly by a future macOS; signing is the fix and is planned for later.
- **References.** ADR 0011; `apps/desktop/src-tauri/src/updater.rs` and `crates/orcnotes-core/src/updates.rs`; the Tauri updater and macOS signing guides; the Homebrew Cask Cookbook and Tap Trust docs.

## Dependent-track impact

- `rename-orc-notes`: unaffected; this track uses its names and keeps its release mark, set only by `scripts/release/build-macos.sh`.
- `agent-skills` (PR #41, 0.4.0): its release follows the first one through these scripts.

## Approval

The owner approved revision 1 on 2026-11-29. Revision 2 carries the owner's decisions of 2026-11-30, relayed by the orchestrator, who approves it under them.
