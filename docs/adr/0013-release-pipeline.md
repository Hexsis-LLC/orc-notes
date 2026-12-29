---
status: accepted
---

# Release pipeline: one universal build, ad-hoc signing, a static updater manifest, and the tap

> Amended on 2026-12-30: once an owner approves a release, the workflow also publishes it and pushes its cask to the tap ([decision](../product-decisions.md#build-each-release-in-github-actions-approved-by-an-owner), [operations/release.md](../operations/release.md)). This replaces, in the note of 2026-12-25 just below, "It never publishes" and "Publishing needs no second approval, since it is a separate step from the terminal":
>
> - **One approval, so one job.** GitHub asks for an approval for each job that names the `release` environment. So `sign and attach` became `sign and publish`, one job that signs, attaches, runs `publish-release.sh --publish`, and runs `update-tap.sh --push`. The approval now makes the release public.
> - **A deploy key for the tap.** The job's own token reaches only this repository, so the environment gains a third secret, `HOMEBREW_TAP_DEPLOY_KEY`: the private half of an SSH deploy key that can write to `Hexsis-LLC/homebrew-tap` and to nothing else. Only the step that checks that it can write and the step that pushes get it. `update-tap.sh` takes it out of its environment first, keeps it only in a file its user alone can read, deletes that file at the end, and accepts only GitHub's SSH host key, pinned in the script. From the terminal the script still uses the person's `gh` login.
> - **What shares a job with the keys.** Tauri's CLI, from two npm packages checked against the lockfile, runs in this job. It already could have read the updater's key, and a harmful one could now also publish, which that job's token already allowed, or stay running and read the tap's key. That is accepted: the updater's key is worth more than the tap's, and the alternative costs a second approval. The tap's key is first used before that CLI is installed, and `release-tools` still runs only in its container.
> - **Refusing early, in a job whose token could write.** `check the draft` runs beside the builds and refuses, before an owner is asked, a release that couldn't be finished. GitHub shows a draft only to a token with `contents: write`, so this job has one, and with it could change or delete a release. What limits it: the job only checks out the code, without keeping the token there, and runs `publish-release.sh --before-approval`, which only reads; it installs and builds nothing, and uses no cache, artifact, or secret. The workflow's test pins each of these. The tap's key can be read only after the approval, so it's checked then, before anything is signed.
> - **A run publishes only the files it built.** Signing again makes other files, and two builds of one commit needn't match. So the draft's check, on every attempt, and `sign and publish` on a run's first attempt refuse a draft that already holds any of the release's files. A rerun that finds all seven signed files takes the attached signatures and signs nothing; the scripts that attach the files then compare every one with this run's builds, and `publish-release.sh` checks every digest and both signatures. A rerun after publishing touches only the tap.
> - **Never backwards.** The check before signing, publishing, and the tap push each refuse when a newer version is already out, comparing versions as numbers. Two tags' runs can publish side by side, so publishing checks again right before it makes the release the latest. That leaves about a second in which an older release can still replace a newer one that came out in between; `gh release edit v<newer> --latest` repairs it. `gh release edit` can't have GitHub decide in the same request, and a request of our own through `gh api` isn't worth it for that second.
>
> Rejected:
>
> - **A second job, or a second environment, for publishing.** A second job in `release` asks the owner twice. An environment that asks nobody would let any workflow on a `v*` tag use the tap's key without an approval.
> - **A personal access token, or a GitHub App, for the tap.** A token belongs to a person, expires, and is easily given more than one repository. An app has a private key to keep too, and more to set up. A deploy key is for one repository by design.
> - **Asking GitHub for its host key during the run,** as `ssh-keyscan` does. It trusts whoever answers.
> - **Rebuilding or signing again on every rerun.** It would replace files on a draft that were already checked, or fail against a published release.

> Amended on 2026-12-25: releases are built in GitHub Actions again ([decision](../product-decisions.md#build-each-release-in-github-actions-approved-by-an-owner), [operations/release.md](../operations/release.md)). This replaces the note of 2026-11-30 that begins "there is no CI", and, below:
>
> - **Publishing, "Three jobs":** `.github/workflows/release.yml` runs only when someone starts it, on a `v*` tag of the workspace's version, or on any ref as a dry run. After a short job that checks the tag, macOS, Linux, and Windows build side by side with no secret and a read-only token. `sign and attach` then signs the Mac's update and attaches every platform's files to the tag's draft, which `gh release create` made. It never publishes: `publish-release.sh --publish` does, from the terminal, once it has checked the draft's own files, and `update-tap.sh` renders the cask from the published digest.
> - **Publishing, "A protected environment", and Considered Options, "One approval per release":** two secrets, the updater's key and its password, live in the `release` environment, and one job names it, so an owner approves each release once. That job signs and can write to releases, but builds nothing, so the reason for two approvals, write permission beside the build's dependencies, doesn't arise. Publishing needs no second approval, since it is a separate step from the terminal.
> - **Signing apart from the build.** `sign-macos.sh` signs what `build-macos.sh` made, and also writes `latest.json` and `SHA256SUMS`, which now lists `latest.json` too. In the workflow the two run in different jobs, so the app's build never shares a machine with the key. The signing job takes Tauri's CLI from two npm packages checked against the lockfile, and runs `release-tools`, which another job built, only in a container with no network, no write access, and none of the job's environment: a program in the same job could otherwise read the key from the runner's memory.
> - **The build, "Tools from asdf":** the macOS and Linux builds install them so. The Windows build and the signing job take the versions `.tool-versions` pins without asdf.
> - **No cache in a release.** A cache another run saved could change what people install, so no job restores one, at the cost of a few minutes.
> - **Rejected: letting the workflow start on a pushed tag.** The owner wants a manual workflow, and the draft must exist first.

> Amended on 2026-11-30: each release also carries the Linux build, made on the owner's Arch machine and attached to the Mac build's release as `Orc.Notes_<version>_linux_x86_64.tar.gz` and `SHA256SUMS-linux-x86_64`. The Mac's `SHA256SUMS` and `latest.json`'s four `darwin` keys don't change, and `publish-release.sh --publish` accepts exactly the two Linux files ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur), [ADR 0014](0014-linux-release.md)).

> Amended on 2026-11-30: a GitHub Actions workflow now runs `task check` on every pull request. It builds and publishes nothing, so releases still don't use CI, and the note below still holds for them ([decision](../product-decisions.md#run-task-check-in-ci-on-every-pull-request)).

> Amended on 2026-11-30: there is no CI; releases are built and published from the owner's Mac ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap), [operations/release.md](../operations/release.md)). This replaces, below:
>
> - **The build, "A release-only config overlay":** `createUpdaterArtifacts` is now false. `build-macos.sh` archives the app itself and signs the archive in a separate `tauri signer sign --app-version` step, so the signing key reaches only the signer, never the app's build.
> - **The build, "Tools from asdf":** no CI installs asdf; the owner's Mac has the tools `.tool-versions` pins, through `scripts/bootstrap.sh`.
> - **Publishing, "Three jobs":** `publish-release.sh` uploads a draft and, with `--publish`, checks each of the draft's files against the build byte for byte before making it the latest release; `update-tap.sh` pushes the cask with the owner's `gh` login only once that release is published and its `SHA256SUMS` lists the cask's digest. `dry-run.sh` and `try-cask.sh` replace the `dry-run` job: an unmarked build with a throwaway key, installed from a throwaway tap into a temporary app folder.
> - **Publishing, "A protected environment":** there is no `release` environment and no GitHub secret. The build reads the updater key from the owner's files (`~/.orcnotes-release/`) and refuses one left in the shell; a real release needs a clean tree and the committed public key, and publishing refuses a dry run's build or one whose commit isn't the tag's. The owner approves each release by giving the go for its commands.
> - **Publishing, "Safe reruns":** unchanged in effect, now properties of the scripts rather than jobs.
> - **Considered Options, "tauri-action" and "One approval per release":** moot without CI.
>
> The build's universal app, its ad-hoc signing and checks, the updater's manifest and keys, and the tap are unchanged.

> Amended on 2026-12-25: the release also carries the Windows installer and `SHA256SUMS-windows-x86_64`, and `--publish` refuses a draft without them. `latest.json` still lists only macOS ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux), [ADR 0032](0032-windows-release.md)).

> Amended on 2026-12-25: `latest.json` gains `windows-x86_64`, with the installer and its signature. Its four `darwin` entries don't change. `sign-macos.sh` is now `sign-updates.sh`, which signs both updates in the same job, and also writes `orc-notes_x64-setup.exe.sig` and its digest in `SHA256SUMS-windows-x86_64`. By hand, the Windows build must be there before anything is signed ([decision](../product-decisions.md#update-orc-notes-from-the-app-on-windows), [ADR 0032](0032-windows-release.md#updates)).

Orc Notes ships as one bundle at one version (the desktop app, the `orcnotes` CLI inside it, and the skill), installed only through the Homebrew cask `orc-notes` in `Hexsis-LLC/homebrew-tap`, and updated by the app's Tauri updater from GitHub Releases. Releases are unsigned for now ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)). This ADR records how the release is built and published, which is hard to change once installed apps depend on it: the updater's manifest address, its platform keys, and its signing key are fixed in every copy people have. [operations/release.md](../operations/release.md) is the runbook.

## The build

- **One universal app.** `scripts/release/build-macos.sh` builds the CLI for `aarch64-apple-darwin` and `x86_64-apple-darwin`, joins them with `lipo`, and bundles the result as the app's sidecar, so it sits at `Orc Notes.app/Contents/MacOS/orcnotes` beside the app's own binary. The app is built with `tauri build --target universal-apple-darwin --bundles app`. A universal build checks for each architecture's sidecar while it builds that slice, so the script provides `<name>-aarch64-apple-darwin`, `<name>-x86_64-apple-darwin`, and `<name>-universal-apple-darwin`.
- **A release-only config overlay.** The script writes a JSON file that `tauri build --config` merges over `tauri.conf.json` (JSON Merge Patch): `createUpdaterArtifacts`, the sidecar, the ad-hoc identity, and `plugins.updater` with the public key and the endpoint, which the bundler needs to make update artifacts. The sidecar stays out of `tauri.conf.json`, so `tauri dev` never needs it.
- **Ad-hoc signing.** `bundle.macOS.signingIdentity` is `-`: the whole bundle, sidecar first, carries an ad-hoc signature. Apple silicon runs only signed code, and a quarantined bundle with no valid signature is reported as damaged with no way to open it; with an ad-hoc signature macOS offers Open Anyway instead. There is no Developer ID and no notarisation yet.
- **Checks before anything ships.** The build refuses unless both binaries are universal, `codesign --verify --deep --strict` passes, the bundled CLI reports the workspace version, and the update archive's signature verifies with the app's public key (`release-tools verify-signature`).
- **Tools from asdf.** CI installs asdf with `asdf-vm/actions/setup` and runs `scripts/bootstrap.sh`, so every tool comes from `.tool-versions`, as on a developer's machine.

## The updater

- **One archive, a static manifest.** The release publishes `Orc.Notes_<version>_universal.app.tar.gz`, its `.sig`, `latest.json`, and `SHA256SUMS`. The app reads `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/latest.json`, which always resolves to the newest published release.
- **Platform keys.** Each slice of the universal app looks up its own architecture: the updater tries `<os>-<arch>-app`, then `<os>-<arch>`. The manifest lists `darwin-aarch64`, `darwin-x86_64`, `darwin-aarch64-app`, and `darwin-x86_64-app`, all pointing at the one archive and signature. `release-tools` pins that list in a test.
- **One public key.** The updater's public key lives in `packaging/updater/update-key.pub`; the app embeds that file, and the release checks each signature against it, so a release signed with any other key never ships.

## Publishing

- **Three jobs.** `dry-run` runs for every branch push to `release-dry-run/**` and every manual run, with a throwaway key and a local-tap install of the cask, and needs no secrets. For a pushed `v*` tag, `build` signs and builds, and `publish` creates the GitHub Release (a draft with every file, then published as the latest, so the updater never sees a release without its manifest) and pushes the cask to the tap.
- **A protected environment.** The three secrets live in the `release` environment, which only `v*` tags can use and which needs the owner's approval. Only `build` and `publish` name it, so the owner approves each release twice: before the key signs, and before anything is published. The build job's token can only read; only `publish` can write contents.
- **Safe reruns.** `publish` refuses a leftover draft and a release published with other files, and skips a release already published with the same `SHA256SUMS`, so it can be rerun after the tap push fails. Pushing the same cask to the tap changes nothing.
- **The tap.** `packaging/homebrew/orc-notes.rb.in` holds the cask; only `{{version}}` and `{{sha256}}` change per release. It installs the app, links the CLI from inside the bundle with a `binary` stanza, and is marked `auto_updates true`, so `brew upgrade` leaves the app to its own updater.

## Considered Options

- **tauri-apps/tauri-action.** It builds, uploads, and writes `latest.json` in one step. Rejected: it installs its own toolchain rather than the pinned asdf tools, hides the checks this pipeline runs before publishing, and would hold write permission in the job that builds third-party code.
- **A `.dmg` instead of the `.app.tar.gz`.** Rejected for now: Homebrew installs from either, and the updater needs the `.app.tar.gz` anyway, so one archive serves both. A `.dmg` can be added when there is an install without Homebrew.
- **A Homebrew formula for the CLI alone.** Rejected: v1 has no install without the app, and the CLI must stay at the app's version, which the bundle guarantees.
- **Separate Apple silicon and Intel builds.** Rejected: two archives double the release's files and the cask's logic, while one universal archive serves both with one signature.
- **One approval per release.** Possible only by publishing from the build job, which would give write permission to the job that runs the build's dependencies. Rejected for two approvals.

Accepted on 2026-11-29 ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)).
