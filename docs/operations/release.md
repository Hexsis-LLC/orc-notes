# Release Orc Notes

How a release is built, checked, and published from the owner's Mac, the updater's key it signs with, and what must be true before the first one. Read this before you change `scripts/release/`, `crates/release-tools/`, or `packaging/`, and before you cut a release.

Each release is one bundle at one version (the desktop app, the `orcnotes` CLI inside it, and the skill) for macOS, published as a GitHub Release and installed through the Homebrew cask `orc-notes` in `Hexsis-LLC/homebrew-tap` ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)). Releases don't use CI, which only checks pull requests ([setup.md](../development/setup.md#continuous-integration)): the owner's Mac builds every release, and the owner's own `gh` login uploads it and pushes the cask. Releases are unsigned for now: [install.md](install.md) says what people see. The first release, [0.3.0](https://github.com/Hexsis-LLC/orc-notes/releases/tag/v0.3.0), was published on 2026-11-30.

## The parts

| Part | What it does |
| --- | --- |
| `scripts/release/build-macos.sh` | Builds the universal app with the CLI inside it, ad-hoc signed and marked as a release build, signs the update with the owner's key, checks everything, and writes the release's files and a build record to `target/release-bundle/`. |
| `scripts/release/publish-release.sh` | Uploads the build as a draft GitHub Release; with `--publish`, checks the draft's files and makes it the latest release. |
| `scripts/release/update-tap.sh` | Shows, or with `--push` commits and pushes, the rendered cask in the tap. |
| `scripts/release/dry-run.sh` | Builds with a throwaway key, then runs `try-cask.sh`. Publishes nothing. |
| `scripts/release/try-cask.sh` | Installs a dry run's cask from a throwaway local tap into a temporary app folder, checks where Homebrew put the app and the CLI link, and uninstalls it. |
| `crates/release-tools` | The workspace version, the updater manifest (`latest.json`), the cask, and the update-signature check; it also tests the scripts above with stand-in `gh` and `brew`. All of it runs in `task check`. |
| `packaging/homebrew/orc-notes.rb.in` | The cask template. Only `{{version}}` and `{{sha256}}` change per release; change anything else here, in a reviewed pull request, never in the tap. |
| `packaging/updater/update-key.pub` | The updater's public key, which the app embeds. Not secret. |

### What one release publishes

- `Orc.Notes_<version>_universal.app.tar.gz`: the app, Apple silicon and Intel in one bundle, which both the cask and the updater download;
- `Orc.Notes_<version>_universal.app.tar.gz.sig`: its update signature;
- `latest.json`: the updater's manifest, listing the archive and signature for `darwin-aarch64` and `darwin-x86_64` (and their `-app` forms), which the app reads from `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/latest.json`;
- `SHA256SUMS`;
- and, in the tap, `Casks/orc-notes.rb` with the new version and the archive's SHA-256.

The build also writes `orc-notes.rb` (the rendered cask) and `build-info` (the commit, whether the tree was clean, and whether it was a dry run) beside them. Neither is uploaded.

### What the scripts refuse

`build-macos.sh` stops, writing nothing to publish, when:

- `TAURI_SIGNING_PRIVATE_KEY` or its password is set in the shell (name the key's files instead, below);
- the updater's private key or its password file is missing or unreadable;
- for a release, not a dry run: the working tree has uncommitted changes, or the public key isn't `packaging/updater/update-key.pub`;
- the app's `productName` or the CLI's binary isn't the name the release expects;
- the app or the CLI inside it isn't universal, the app's ad-hoc signature doesn't verify, or the CLI reports another version;
- the update signature doesn't verify with the public key, which would leave every installed app unable to update;
- the cask template lacks a placeholder or holds an unknown one.

`publish-release.sh` stops, uploading nothing, when the build is a dry run, was built from a changed tree, or has no build record; when the tag isn't `v` plus the built version; when `gh` isn't logged in; when `Hexsis-LLC/orc-notes` is private, since installed apps couldn't download the release; when the tag isn't on GitHub, or points at another commit than the build; when a draft for the tag holds other files; or when the tag's release is already published with other files. `--publish` stops when there's no draft, or the draft lacks a file, holds an extra one, or has other `SHA256SUMS`.

`update-tap.sh` stops when the cask still holds a placeholder, `gh` isn't logged in, or the tap doesn't exist, naming the command that creates it.

## The updater's key

The updater only installs an update signed with the key whose public half the app embeds. The owner made the key on their Mac:

| File | What it is |
| --- | --- |
| `~/.orcnotes-release/updater.key` | The private key. Secret. |
| `~/.orcnotes-release/updater.key.password` | Its password. Secret. |
| `~/.orcnotes-release/updater.key.pub` | The public key, committed as `packaging/updater/update-key.pub`. |

`build-macos.sh` reads the private key and password from those files, or from the files `ORCNOTES_UPDATER_KEY_FILE` and `ORCNOTES_UPDATER_KEY_PASSWORD_FILE` name, and hands them only to Tauri's signer, which it runs on the finished archive (`tauri signer sign --app-version`), never to the app's build, which runs the front end's tools. Never print, paste, commit, or copy either: not into a chat, an issue, a log, or the repository.

Back up the private key and its password, together, somewhere only the owner can reach, such as a password manager. If either is lost, no installed copy of Orc Notes can update again: a new key needs every person to reinstall with Homebrew.

## The local dry run

A dry run builds and checks everything a release would, signs the update with a throwaway key it makes and deletes, then installs the cask from a throwaway local tap and uninstalls it. It needs no key, token, or login, never opens the app, and publishes nothing.

```sh
scripts/release/dry-run.sh
```

It needs both Rust targets (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`) and Homebrew. The release's files, but the archive, stay in `target/release-dry-run/`.

The install goes into a temporary `--appdir`, never `/Applications`. Homebrew has no folder option for a cask's `binary` link, so the CLI's link sits in `$(brew --prefix)/bin/orcnotes` until the uninstall; `try-cask.sh` refuses to start when Orc Notes is already installed through Homebrew, that link already exists, or the throwaway tap `orc-release/dry-run` is left from before, and on the way out, even after a failure or Ctrl-C, it uninstalls only its own cask, with Homebrew's autoremove off, untrusts it, and untaps, then fails, naming them, if any formula installed before it began is gone. It reports Gatekeeper's assessment of the installed app and the CLI's quarantine flag, but runs nothing from the quarantined install, which would put macOS's block message on the screen; it checks the CLI link points at an executable in the bundle instead.

**A dry run's bundle can't move real data.** Only a bundle `build-macos.sh` marks as a real release moves the data folder from before the rename ([ADR 0012](../adr/0012-rename-to-orc-notes.md#the-data-folder-move)), and it never marks a dry run's. A real release's bundle is marked, so open it only as the installed app. `dry-run.sh` deletes the bundle and the archive it built when it's done, and `try-cask.sh` points `HOMEBREW_CACHE` at its own temporary folder, so Homebrew's real cache is never written.

`RELEASE_APP_NAME`, `RELEASE_CLI_PACKAGE`, `RELEASE_CLI_BIN`, `RELEASE_REPOSITORY`, and `RELEASE_OUT` override the build's names and output folder, which must be under `target/` because the build deletes it first.

## The `release` environment

There is none. Revision 2 of the release track removed the GitHub Actions workflow and its protected `release` environment on 2026-11-30, when the owner decided releases are built and uploaded from their Mac ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)). The owner now approves each release by giving the go for the commands under [Cut a release](#cut-a-release).

## Before the first release

Done for 0.3.0, the first release, on 2026-11-30. What had to be true before it, in order:

1. The rename (`rename-orc-notes`, pull request #44) and the release track's pull request have merged into `main`.
2. The public key is in `packaging/updater/update-key.pub`, the updater is switched on, and a [local dry run](#the-local-dry-run) has passed on `main`.
3. The tap exists:

   ```sh
   gh repo create Hexsis-LLC/homebrew-tap --public --add-readme --description "Homebrew tap for Hexsis software"
   ```

4. Nothing secret is anywhere in the repository's history: the secrets scan has run over every branch, tag, and pull-request ref, and anything it found has been rotated. Run it on the day, with gitleaks from `.tool-versions`, as [the last scan's record](../qualification/secrets-scan-2026-11-30.md) says:

   ```sh
   git clone --mirror git@github.com:Hexsis-LLC/orc-notes.git <scratch folder>/orc-notes.git
   gitleaks git <scratch folder>/orc-notes.git --log-opts="--all --diff-merges=first-parent" --redact
   ```

5. The repository is public:

   ```sh
   gh repo edit Hexsis-LLC/orc-notes --visibility public --accept-visibility-change-consequences
   gh repo view Hexsis-LLC/orc-notes --json visibility
   ```

## Cut a release

The orchestrator runs these on the owner's Mac, with the owner's go, from a checkout of `main` with nothing uncommitted. `0.3.0` stands for the version in the root `Cargo.toml`; a later release first sets it, and updates the lock file with `cargo update --workspace`, in a reviewed pull request.

1. Tag the commit and push the tag:

   ```sh
   git switch main && git pull --ff-only
   git tag v0.3.0
   git push origin v0.3.0
   ```

2. Build:

   ```sh
   scripts/release/build-macos.sh
   ```

3. Upload a draft, look at it on GitHub, then publish it:

   ```sh
   scripts/release/publish-release.sh target/release-bundle v0.3.0
   scripts/release/publish-release.sh target/release-bundle v0.3.0 --publish
   ```

4. Push the cask:

   ```sh
   scripts/release/update-tap.sh target/release-bundle/orc-notes.rb
   scripts/release/update-tap.sh target/release-bundle/orc-notes.rb --push
   ```

5. On a Mac without Orc Notes, or a fresh user account, run `brew install --cask hexsis-llc/tap/orc-notes`, open the app as [install.md](install.md) says, and run `orcnotes --version`.

### If a step fails

- **The build fails:** nothing was published; fix the cause and build again. The tag can stay.
- **The upload fails, or the draft is wrong:** delete the draft with `gh release delete v0.3.0 --repo Hexsis-LLC/orc-notes --yes` (the tag stays), fix the cause, and upload again. Nobody's updater sees a draft.
- **The build needs a new commit:** delete the draft, then the tag (`git push origin :refs/tags/v0.3.0` and `git tag -d v0.3.0`), and start again from step 1.
- **The tap push fails:** fix the cause and push again; the published release stays as it is, and pushing the same cask twice changes nothing.
- **Don't rebuild after publishing.** A rebuild makes a new archive with a new digest, which `update-tap.sh` refuses, since the cask must name the published archive. If `target/release-bundle/orc-notes.rb` is from another build, render it from the published release with the command the refusal gives, which reads the digest from the release's `SHA256SUMS`.

Never replace a published release's files: people may have installed it. Release a new version instead.

## Later: signing and notarisation

Releases will be signed with an Apple Developer ID and notarised later. That replaces the ad-hoc identity (`-`) the build uses today and adds Apple's notarisation step, so the first-open steps in [install.md](install.md) go away.
