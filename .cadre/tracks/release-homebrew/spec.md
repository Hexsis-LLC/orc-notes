# Specification: Release Orc Notes through Homebrew

- Track: `release-homebrew`
- Type: `feature`
- Revision: 1
- Status: proposed

## Goal and scope

On 2026-11-29 the owner decided how Orc Notes is released ([decision](../../../docs/product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)):

- Releases are **unsigned for now**; Developer ID signing and notarisation come later. The docs say what people see the first time they open the app and how to allow it.
- Orc Notes installs only through Homebrew, from the Hexsis tap `Hexsis-LLC/homebrew-tap`: `brew install --cask hexsis-llc/tap/orc-notes`. Checked against Homebrew 7's source: naming a tap's cask in full taps the repository itself, tap names are lowercased (`Hexsis-LLC/homebrew-tap` is `hexsis-llc/tap`), and since Homebrew 6 naming the cask in full trusts that one cask from an untrusted tap, so no `brew trust` step is needed.
- The cask installs the app into `/Applications`, links the CLI from inside the bundle with a `binary` stanza, and is marked `auto_updates true`, because the app updates itself with Tauri's updater, which PR #22 built and left switched off and this track switches on.
- `orcnotes update` hands off to the app's updater, which delivers the CLI inside the bundle. This replaces the CLI-side updater follow-up the orchestrator recorded as entry e54.
- A GitHub Actions workflow, on a `v*` tag, builds a universal macOS app (arm64 and x86_64) on a macOS runner with the tools from `.tool-versions` through asdf, signs the update with Tauri's updater key from a secret, publishes a GitHub Release with the update archive and the updater's manifest, and updates the tap's cask (version and SHA-256) automatically.
- The repository must be public before the first release; the owner makes it public, after a check that its history holds no secret.
- The owner adds the secrets; the docs name each one and say exactly how to create it. The updater's key comes from `pnpm tauri signer generate`, run by the owner on their own machine, never in a chat.
- The first release is 0.3.0, as Orc Notes, after the rename (track `rename-orc-notes`).

**Built ahead of approval.** At the orchestrator's request, the parts that don't depend on unmerged code were built on the planning branch `feat/rename-and-release` before this spec's approval: the release workflow with its dry-run mode and the `release` environment, its shared setup action, `scripts/release/` (the build, the local cask check, the release publish, the tap update), `crates/release-tools` with its tests, the cask template, `docs/operations/release.md`, `docs/operations/install.md`, the register entry, and the overview's Distribution section. Phase 1 reviews that work against this spec, finishes it, and records it; it isn't redone.

In scope:

- The register entry and Changed notes (FR-001), the docs (FR-012), and ADR 0013 for the release pipeline.
- The cask and its template (FR-002), the unsigned bundle (FR-003), the workflow and its dry run (FR-004, FR-005), and the tap update (FR-006).
- The secrets, named and documented (FR-007), and the updater's public key in the repository (FR-008).
- Switching the updater on (FR-009) and `orcnotes update` (FR-010).
- The secrets-in-history check before the repository goes public (FR-011).
- The first release, 0.3.0 (FR-013).

Out of scope:

- Developer ID signing and notarisation; the docs say how they will change the release.
- Any install without Homebrew, a `.dmg`, or a Homebrew formula for the CLI alone; Linux and Windows.
- Creating the tap repository, adding secrets, making the repository public, and fixing GitHub billing: the owner does each, and this track's agents never do.
- The rename itself: track `rename-orc-notes`.

## Functional Requirements

- FR-001: **Register.** `docs/product-decisions.md` holds "Release Orc Notes unsigned through our own Homebrew tap", accepted 2026-11-29, with Changed notes on "Ship one bundle from GitHub Releases, macOS first", "Host OR Notes on GitHub", and "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite", and the Open question on when the repository goes public updated; after PR #22 merges, a Changed note on "Show every update setting, built and switched off" (switched on) and ADR 0011 amended. Owner choices this spec asks for (Additional Information) become Changed notes once approved. The agreement search covers the overview, `.cadre/product.md`, and `.cadre/tech-stack.md` (GitHub Actions and Homebrew join the stack through a Cadre refresh).
- FR-002: **The cask.** `packaging/homebrew/orc-notes.rb.in` renders `Casks/orc-notes.rb` with only `{{version}}` and `{{sha256}}` changing per release: the universal archive's URL on the release, `name "Orc Notes"`, `desc`, `homepage`, `livecheck` from the latest GitHub release, `auto_updates true`, `depends_on macos: :ventura` (the app's minimum, macOS 13), `app "Orc Notes.app"`, `binary "#{appdir}/Orc Notes.app/Contents/MacOS/orcnotes"`, a `zap` of the app's data, caches, saved state, and webview folders, and `caveats` with the first-open steps. It passes `brew style` and `brew audit --cask --strict` in a tap.
- FR-003: **Unsigned, but runnable.** The bundle is ad-hoc signed as a whole (`signingIdentity: "-"`, inside out, sidecar first), so Apple silicon runs it and macOS offers Open Anyway rather than calling it damaged. No Developer ID, no notarisation, no Apple credentials in CI. `docs/operations/install.md` says what a person sees on first open on macOS 15 and later (the "Not Opened" alert, Privacy & Security > Open Anyway, the password, the second confirmation), that Control-click > Open no longer bypasses it, and the fallback `xattr -dr com.apple.quarantine "/Applications/Orc Notes.app"` for the app and the CLI inside it.
- FR-004: **The workflow.** `.github/workflows/release.yml` runs on a `v*` tag (publish), a push to a `release-dry-run/**` branch, or a manual run (both dry runs). The build job runs on `macos-26` (arm64), installs asdf with `asdf-vm/actions/setup` pinned by commit, runs `scripts/bootstrap.sh` so every tool comes from `.tool-versions`, adds both Rust targets, and runs `scripts/release/build-macos.sh`, which builds the CLI for both architectures, joins them with `lipo` as the app's sidecar, builds the app with `tauri build --target universal-apple-darwin --bundles app` and a release-only config overlay (`createUpdaterArtifacts`, the sidecar, the ad-hoc identity, and the updater's public key and endpoint, which the bundler needs to make update artifacts), and refuses, publishing nothing, when FR-005's checks fail. For a tag, the `build` job builds and signs with the release key, and the `publish` job publishes a draft GitHub Release with every file, then makes it the latest, and pushes the cask. Both name the protected `release` environment (FR-008); the dry run runs as its own `dry-run` job, which names no environment. The shared setup is a local composite action. Third-party actions are pinned by full commit SHA; the build jobs' tokens can only read; only the publish job can write contents.
- FR-005: **Checks before anything is published.** The workflow refuses when: the tag isn't `v` plus the workspace version; a signing secret is missing; the app's `productName` or the CLI's binary isn't the expected name; the app or the CLI inside it isn't universal; the app's ad-hoc signature doesn't pass `codesign --verify --deep --strict`; the bundled CLI reports another version; the update signature doesn't verify with the public key the app embeds (`release-tools verify-signature`); the cask template lacks or adds a placeholder; the repository is private; a draft release for the tag is left from an earlier attempt; or the tag's release is published with other files. A rerun of the publish job after the release published with the same files leaves it and pushes the cask.
- FR-006: **The dry run.** A dry run builds and checks everything a release would, signs the update with a throwaway key made on the runner, installs the rendered cask from a throwaway local tap (with the URL pointed at the archive on disk), checks the app is in `/Applications` and the CLI link points into the bundle, reports Gatekeeper's assessment and whether the quarantined CLI runs, uninstalls it, and uploads the release's files as a workflow artifact. It needs no secrets and publishes nothing.
- FR-007: **The tap update.** `scripts/release/update-tap.sh` shows, or with `--push` commits as `orc-notes <version>` and pushes, the rendered cask to `Hexsis-LLC/homebrew-tap`'s default branch, reading the token through an askpass helper so it never appears in a URL, the remote's configuration, or the process list. Pushing a cask the tap already holds succeeds and changes nothing, so the tap job can be rerun.
- FR-008: **Secrets, in a protected environment.** The owner creates a GitHub environment named `release` with themself as required reviewer and deployments limited to `v*` tags, and adds three secrets to it as environment secrets, each documented with exact creation steps in `docs/operations/release.md`:
  - `TAURI_SIGNING_PRIVATE_KEY`: the whole updater private key file, made by the owner with `pnpm tauri signer generate --write-keys ~/.tauri/orc-notes-updater.key` and set with `gh secret set … < file`;
  - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password, set with `gh secret set` reading standard input;
  - `HOMEBREW_TAP_TOKEN`: a fine-grained personal access token, resource owner Hexsis-LLC, only `Hexsis-LLC/homebrew-tap`, Contents read and write, with an expiry.
  Only the `build` and `publish` jobs name the environment, so the owner approves each release twice: before the key signs the build, and before anything is published. Required reviewers are free for public repositories and need a paid plan while the repository is private. The built-in `GITHUB_TOKEN` publishes the release. The docs say to back up the private key and its password, because losing either strands every installed app.
- FR-009: **The updater, switched on.** The updater's public key, which isn't secret, lives in `packaging/updater/update-key.pub`, and `updates::UPDATER_PUBLIC_KEY` reads it at compile time, so the app and the release's signature check use the same bytes. `updates::ENABLED` becomes true; `UPDATER_ENDPOINT` is `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/latest.json`; `AppReleaseSource` asks the plugin's check; the app checks at most once a day while the switch is on, downloads, verifies, and installs the update; Settings' update actions are enabled, and `DISABLED_REASON` shows only when the person has turned checks off. The webview's content security policy and capabilities stay free of remote origins (the plugin's requests run in Rust), and the network test still passes. The manifest lists `darwin-aarch64`, `darwin-x86_64`, and their `-app` forms, each pointing at the one universal archive.
- FR-010: **`orcnotes update`.** The CLI makes no network request. The app's daily check writes the newest release it found to the shared `settings.json`, which the CLI reads for its once-per-version acknowledgement. `orcnotes update` opens `orcnotes://update` with the app, which checks, downloads, and installs the update and asks the person to restart, and the CLI prints that it handed off, with `--json` returning `{handed_off, from, to}`. It refuses, with advice that works:
  - `UPDATES_OFF` when update checks are turned off (advice: the exact command or Settings switch that turns them on);
  - `NOT_BUNDLED_CLI` when the running CLI isn't inside an Orc Notes app bundle, such as a `task install` build (advice: install with `brew install --cask hexsis-llc/tap/orc-notes`, or rebuild from the checkout);
  - `NO_CHANGE` when the newest release found is the running version.
  The skill describes it; the codes join `ErrorCode` in the range `skill_text.rs` reads. This replaces entry e54's CLI-side updater.
- FR-011: **Secrets-in-history check.** Before the owner makes the repository public, every branch, tag, and pull-request ref is scanned for secrets with gitleaks, installed through asdf and pinned in `.tool-versions` and `scripts/bootstrap.sh` like every tool, and the scan's report (counts and file paths, never secret values) is a dated record in `docs/qualification/secrets-scan-YYYY-MM-DD.md`. Any finding is rotated by the owner before the repository goes public; history isn't rewritten without the owner's decision.
- FR-012: **Docs.** `docs/operations/release.md` (the parts, what a release publishes, what the workflow refuses, dry runs, secrets and how to make them, the order before the first release, cutting a release, recovering from a failed job, and signing later) and `docs/operations/install.md` (install, first open, the quarantine fallback, updates, removal and what `--zap` deletes), both in `docs/README.md`; `docs/product/overview.md`'s Distribution section and its `update` line; ADR 0013, "Release pipeline: universal build, ad-hoc signing, static updater manifest, and the tap", with the alternatives considered (tauri-action, a `.dmg`, a CLI formula, separate architecture builds).
- FR-013: **The first release.** After `rename-orc-notes` completes, the tap exists, the secrets are set, the history scan is clean, the repository is public, and GitHub Actions can run macOS jobs, the orchestrator asks the owner's go, then tags `v0.3.0`; the workflow publishes the release and the cask; `brew install --cask hexsis-llc/tap/orc-notes` on a Mac without Orc Notes installs the app and the CLI, the first-open steps work as documented, and `orcnotes --version` prints `orcnotes 0.3.0`.

## Non-Functional Requirements

- NFR-001: **Nothing outward without the owner.** No agent creates the tap repository, adds or reads a secret's value, makes the repository public, or pushes a release tag without the owner's explicit go in that moment.
- NFR-002: **Reproducible toolchain.** CI gets every tool from `.tool-versions` through `scripts/bootstrap.sh`; the only tools it uses besides those are the runner's Xcode Command Line Tools (`lipo`, `codesign`, `PlistBuddy`) and Homebrew in the dry run.
- NFR-003: **A failed release publishes nothing.** Every check runs before the release job; the release appears to the updater only after every file is uploaded; a failed tap job can be rerun alone.
- NFR-004: **Tested helpers.** `crates/release-tools` (version and tag, manifest, cask, signature) has Given/When/Then tests in `task check`; the signature tests use fixtures from a throwaway key whose private half wasn't kept.
- NFR-005: **Time.** A release build finishes in under 60 minutes on the hosted runner; the job's timeout is 90.
- NFR-006: **Offline unchanged.** Apart from the app's update check and download, nothing in Orc Notes reaches the network; the CLI reaches it never.

## Acceptance Criteria

- AC-001: The register entry and Changed notes exist; the overview and both operations docs agree with them; every link and anchor resolves.
- AC-002: `cargo test -p release-tools` passes as part of `task check`, covering the tag check, the manifest's platforms and refusals, the cask's rendering and refusals, and the signature check with the matching key, another key, and a changed archive.
- AC-003: A dry run of the merged desktop app (before the rename with name overrides, then after it without) succeeds end to end on a `macos-26` runner: universal app and CLI, valid ad-hoc signature, verified update signature, manifest, cask that passes `brew style` and `brew audit`, and a local install and uninstall; its log records Gatekeeper's assessment.
- AC-004: `docs/operations/release.md` names each secret with exact creation steps, and the owner confirms they could follow them.
- AC-005: With the updater switched on, a test build whose endpoint is a manifest served from a local folder (over local HTTP with the plugin's insecure-transport option, in test builds only, never in a release) verifies, downloads, and installs a newer test bundle, and refuses one signed with another key.
- AC-006: `orcnotes update` hands off to the app, and refuses with `UPDATES_OFF`, `NOT_BUNDLED_CLI`, and `NO_CHANGE` as FR-010 says; advice-running tests prove each.
- AC-007: The secrets scan's dated record exists and reports no unrotated finding before the repository is made public.
- AC-008: The first release `v0.3.0` is published with the archive, its signature, `latest.json`, and `SHA256SUMS`; the tap's `Casks/orc-notes.rb` names 0.3.0 and the archive's digest; installing it on a clean Mac and following `docs/operations/install.md` opens the app and runs `orcnotes --version`.
- AC-009: The next release after 0.3.0 updates an installed 0.3.0 app through its updater, the CLI inside it included; this is verified then and recorded as a follow-up, since it needs two releases.

## Dependencies

No Cadre track dependency, because Phase 1 runs now and a declared dependency would block it. External prerequisites, each checked by the first task of the phase that needs it:

- Phase 2 needs PR #22 (`desktop-app`) merged, for the app, the updater plugin, and `ornotes_core::updates`, and the track `rename-orc-notes` completed, for the final names, identifier, and repository.
- Phase 3 needs the owner to create the tap, add the secrets and the public key, and fix GitHub Actions billing.
- Phase 4 needs the repository public and the owner's go to tag.

## Additional Information

- **Found while building Phase 1:** GitHub Actions can't start any job in `Hexsis-LLC/or-notes` today: "The job was not started because recent account payments have failed or your spending limit needs to be increased." The dry run on a throwaway branch (`release-dry-run/desktop-app`) was refused for that reason, so it ran on the orchestrator's Mac instead, without the cask install. macOS runners also bill at a multiple of Linux minutes while the repository is private.
- **The local dry run, 2026-11-29:** `scripts/release/build-macos.sh` ran end to end on the orchestrator's Mac against PR #22 merged with this branch, with the pre-rename names as overrides and a throwaway key: a universal app (`lipo` shows x86_64 and arm64 for the app and the CLI), the CLI in `Contents/MacOS` beside the app's binary and reporting `ornotes 0.3.0`, an ad-hoc signature that passes `codesign --verify --deep --strict`, a 16.6 MiB update archive whose signature `release-tools` verified, a manifest listing all four platform keys, and the cask. It found and fixed two things only a real build shows: a universal Tauri build checks for each architecture's sidecar (`<name>-aarch64-apple-darwin`, `<name>-x86_64-apple-darwin`) as well as the universal one, and making update artifacts needs `plugins.updater` (public key and endpoint) in the config. `try-cask.sh` didn't run there, since it installs into `/Applications`; it runs on the first runner dry run.
- **Facts checked against primary sources** (Homebrew 7.0.16 source, tauri-cli 2.12.6 and tauri-plugin-updater 2.14.1 source, Apple's Mac User Guide and developer news, GitHub's runner images): `--no-quarantine` no longer exists (removed in Homebrew 6), so the cask can't opt out of quarantine; Homebrew propagates quarantine to the extracted app; the signing audit applies only to official taps; `--config` merges as JSON Merge Patch; `APPLE_SIGNING_IDENTITY` overrides the config's identity; the updater looks up `<os>-<arch>-app` then `<os>-<arch>`; `macos-latest` is `macos-26`, arm64. Unconfirmed by a primary source and to be verified on real machines in Phase 4: the exact first-open wording on macOS 26, and whether a quarantined CLI run from Terminal is blocked before the app is allowed.
- **The owner's answers, 2026-11-29** (recorded as a Changed note on the release decision in Phase 1):
  1. After `orcnotes update`, the updater installs the update, then asks the person to restart; it never restarts the app by itself.
  2. Only the app reaches the network; the CLI reads the app's last check from `settings.json`.
  3. The cask's `zap` deletes the data folder, but only on `brew uninstall --zap`.
  4. The secrets live in a protected `release` environment that needs the owner's approval for each release (FR-008).
  5. The history scan uses gitleaks, through asdf.
  6. Going public makes everything public, as the owner intends: "Yes, all of it public": issues, pull requests, review comments, and Cadre records.
- **Risks.** Losing the updater's private key strands every installed app (the docs say to back it up). An expired tap token fails only the tap job, which can be rerun. An unsigned app may be blocked more strictly by a future macOS; signing is the fix and is planned for later.
- **References.** ADR 0011 (PR #22); `apps/desktop/src-tauri/src/updater.rs` and `crates/ornotes-core/src/updates.rs` on PR #22's branch; the Tauri updater and macOS signing guides; the Homebrew Cask Cookbook and Tap Trust docs; GitHub's events and runner-images docs.

## Dependent-track impact

- `rename-orc-notes`: unaffected; this track uses its names from Phase 2 on.
- `agent-skills` (PR #41, 0.4.0): its release follows the first one through this pipeline unchanged.

## Approval

Pending owner approval.
