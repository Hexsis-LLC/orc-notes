# Release Orc Notes

How a release is built, checked, and published, the secrets it needs, and what must be true before the first one. Read this before you change `.github/workflows/release.yml`, `scripts/release/`, `crates/release-tools/`, or `packaging/`, before you cut a release, and before you add or rotate a release secret.

Each release is one bundle at one version (the desktop app, the `orcnotes` CLI inside it, and the skill) for macOS, published as a GitHub Release and installed through the Homebrew cask `orc-notes` in `Hexsis-LLC/homebrew-tap` ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)). Releases are unsigned for now: [install.md](install.md) says what people see. Nothing has been released yet; the first release is 0.3.0, as Orc Notes ([decision](../product-decisions.md#rename-or-notes-to-orc-notes)).

## The parts

| Part | What it does |
| --- | --- |
| `.github/workflows/release.yml` | For a `v*` tag, `build` signs and builds on a `macos-26` runner, then `publish` creates the release and pushes the cask; both run in the protected `release` environment, so each needs the owner's approval. Every other run is the `dry-run` job, which needs neither. |
| `.github/actions/setup-macos-build` | The build jobs' shared setup: asdf, every tool `.tool-versions` pins through `scripts/bootstrap.sh`, and both macOS Rust targets. |
| `scripts/release/build-macos.sh` | Builds the universal app with the CLI inside it, ad-hoc signed, with the update archive and its signature; checks them; writes the release's files to `target/release-bundle/`. |
| `scripts/release/try-cask.sh` | Dry runs only: installs the rendered cask from a throwaway local tap, checks where Homebrew put the app and the CLI link, and uninstalls it. Never run it on your own Mac: it installs into `/Applications`. |
| `scripts/release/publish-release.sh` | Creates the GitHub Release as a draft with every file, then publishes it. A rerun after the release published with the same files changes nothing. |
| `scripts/release/update-tap.sh` | Shows, or with `--push` commits, the rendered cask in the tap. A rerun with the same cask changes nothing. |
| `crates/release-tools` | The workspace version, the tag check, the updater manifest (`latest.json`), the cask, and the update-signature check, each tested in `task check`. |
| `packaging/homebrew/orc-notes.rb.in` | The cask template. Only `{{version}}` and `{{sha256}}` change per release; change anything else here, in a reviewed pull request, never in the tap. |
| `packaging/updater/update-key.pub` | The updater's public key, which the app embeds. Not secret. The `release-homebrew` track adds it once the owner has made the key. |

### What one release publishes

- `Orc.Notes_<version>_universal.app.tar.gz`: the app, Apple silicon and Intel in one bundle, which both the cask and the updater download;
- `Orc.Notes_<version>_universal.app.tar.gz.sig`: its update signature;
- `latest.json`: the updater's manifest, listing the archive and signature for `darwin-aarch64` and `darwin-x86_64` (and their `-app` forms), which the app reads from `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/latest.json`;
- `SHA256SUMS`;
- and, in the tap, `Casks/orc-notes.rb` with the new version and the archive's SHA-256.

### What the workflow refuses

The build stops, publishing nothing, when:

- the tag isn't `v` followed by the workspace version in the root `Cargo.toml`;
- a signing secret is missing;
- the app's `productName` or the CLI's binary isn't the name the release expects;
- the app or the CLI inside it isn't universal, the app's ad-hoc signature doesn't verify, or the CLI reports another version;
- the update signature doesn't verify with `packaging/updater/update-key.pub`, which would leave every installed app unable to update;
- the cask template lacks a placeholder or holds an unknown one.

Publishing stops when the repository is private, since installed apps couldn't download the release; when a draft for the tag is left from an earlier attempt; or when the tag's release is already published with other files. The release is created as a draft with every file, then published, so the updater never sees a release without its manifest.

## Dry runs

A dry run builds and checks everything a release would, signs the update with a throwaway key it makes on the runner, installs the cask from a local tap, and uploads the release's files as the workflow artifact `release-bundle`, kept for 7 days. It publishes nothing and needs no secrets.

- **On a branch:** push to a branch named `release-dry-run/<anything>`.
- **By hand:** once the workflow is on `main`, run **Actions > Release > Run workflow**, or `gh workflow run release.yml --ref <branch>`. A manual run is always a dry run, even on a tag; only pushing a `v*` tag releases.
- **On your Mac:** with the desktop app in the checkout, both Rust targets (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`), and a throwaway key from `pnpm tauri signer generate --ci --password "" --write-keys <scratch folder>/dry-run.key` run in `apps/desktop`:

  ```sh
  TAURI_SIGNING_PRIVATE_KEY=<scratch folder>/dry-run.key \
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD= \
  RELEASE_PUBLIC_KEY_FILE=<scratch folder>/dry-run.key.pub \
  ./scripts/release/build-macos.sh
  ```

  Keep the throwaway key out of the repository. Don't run `try-cask.sh` on your own Mac.

**A dry-run bundle moves real data if you open it.** This script marks every build it makes as a release, dry runs included, and only a marked bundle moves the data folder from before the rename ([ADR 0012](../adr/0012-rename-to-orc-notes.md#the-data-folder-move)). So opening the bundle a dry run built, in place under `target/` or after downloading the `release-bundle` artifact, on a Mac whose old data folder still holds a database moves that data, and the old CLI stops working there. Open a dry-run bundle only on a Mac without that data, or under a fresh user account.

`RELEASE_APP_NAME`, `RELEASE_CLI_PACKAGE`, `RELEASE_CLI_BIN`, `RELEASE_REPOSITORY`, and `RELEASE_OUT` override the names and the output folder, which must be under `target/` because the build deletes it first. Only a dry run of the app from before the rename needs them.

## The `release` environment

The release secrets live in a protected GitHub environment named `release`, so no job can use them without the owner's approval. Only the `build` and `publish` jobs name it, and GitHub asks for approval once per job: the owner approves each release twice, first before the key signs the build, then, after looking at the build, before the release and the cask are published. Dry runs never use it.

The owner creates it once, before adding the secrets:

1. In `Hexsis-LLC/orc-notes`, open **Settings > Environments > New environment**, name it `release`, and click **Configure environment**.
2. Under **Deployment protection rules**, tick **Required reviewers**, add yourself, and leave **Prevent self-review** unticked, since you both tag the release and approve it. Save the protection rules.
3. Under **Deployment branches and tags**, choose **Selected branches and tags**, click **Add deployment branch or tag rule**, choose **Tag**, and enter `v*`. Only release tags can then use the environment.
4. Leave **Environment secrets** empty for now; the next section adds them.

Required reviewers on an environment are free for public repositories; while the repository is private they need a paid GitHub plan, so the protection may only take effect once it's public, which happens before the first release anyway.

## Secrets

The owner adds each secret to the `release` environment, under **Settings > Environments > release > Environment secrets**, or with `gh secret set --env release`, which reads the value from standard input so it never lands in shell history. Never paste a secret into a chat, an issue, or a commit, and don't add these as repository secrets, which every job could read. The workflow's built-in `GITHUB_TOKEN` publishes the release, so it needs no secret.

| Secret | What it is | Used by |
| --- | --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | The updater's private key: the whole contents of the key file. | The build job, to sign the update archive. |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The password that key was made with. | The build job. |
| `HOMEBREW_TAP_TOKEN` | A fine-grained personal access token that can write `Hexsis-LLC/homebrew-tap`'s contents and nothing else. | The publish job, to push the cask. |

### Make the updater's key

Run this on your own Mac, in a checkout that has the desktop app, never on a shared machine or in a chat:

```sh
cd apps/desktop
pnpm tauri signer generate --write-keys ~/.tauri/orc-notes-updater.key
```

It asks for a password; choose a strong one. It writes the private key to `~/.tauri/orc-notes-updater.key` and the public key to `~/.tauri/orc-notes-updater.key.pub`.

1. Save the private key file and its password in your password manager. If either is lost, no installed copy of Orc Notes can ever update again: a new key needs every person to reinstall.
2. Add both as secrets:

   ```sh
   gh secret set TAURI_SIGNING_PRIVATE_KEY --repo Hexsis-LLC/orc-notes --env release < ~/.tauri/orc-notes-updater.key
   gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo Hexsis-LLC/orc-notes --env release
   ```

   The second command asks for the value; paste the password.
3. Give the agent the public key, the contents of `~/.tauri/orc-notes-updater.key.pub`, which isn't secret. It goes into `packaging/updater/update-key.pub`, which the app embeds.

### Make the tap token

1. On GitHub, open **Settings > Developer settings > Personal access tokens > Fine-grained tokens > Generate new token**.
2. Name it `orc-notes release: homebrew-tap`, set **Resource owner** to **Hexsis-LLC**, and choose an expiry; one year, with a reminder to rotate it, is a sensible default. If the organisation requires approval for fine-grained tokens, approve it under the organisation's **Settings > Personal access tokens > Pending requests**.
3. Under **Repository access**, choose **Only select repositories** and pick `Hexsis-LLC/homebrew-tap`.
4. Under **Permissions > Repository permissions**, set **Contents** to **Read and write**. Leave everything else at **No access**; **Metadata: Read-only** is added for you.
5. Generate it, copy it once, and add it:

   ```sh
   gh secret set HOMEBREW_TAP_TOKEN --repo Hexsis-LLC/orc-notes --env release
   ```

When it expires, the publish job's last step fails with "can't clone" or "can't push"; make a new token the same way, set the secret again, and rerun the publish job: the release it already published is left as it is.

## Before the first release

In order:

1. PRs #22 (the desktop app) and #38 (tracking health) have merged, then the rename track `rename-orc-notes`.
2. The owner has renamed the repository to `Hexsis-LLC/orc-notes`.
3. GitHub Actions can run in the organisation: billing and the spending limit allow macOS runners.
4. The owner has created the public tap repository `Hexsis-LLC/homebrew-tap`, for example with `gh repo create Hexsis-LLC/homebrew-tap --public --description "Homebrew tap for Hexsis software"`, with a README that says `brew install --cask hexsis-llc/tap/orc-notes`.
5. The owner has created the `release` environment and made the updater's key and added the three secrets to it; the public key is in `packaging/updater/update-key.pub` and the release track has switched the updater on.
6. Nothing secret is anywhere in the repository's history: the release track's secrets check has run over every branch and tag, and anything it found has been rotated.
7. The owner has made the repository public.
8. A dry run has passed on `main`.

## Cut a release

1. Set `version` in the root `Cargo.toml` to the new version, and update the lock file with `cargo update --workspace`, in a reviewed pull request, and merge it.
2. Tag the merge commit on `main` and push the tag:

   ```sh
   git tag v0.3.0 origin/main
   git push origin v0.3.0
   ```

3. Approve the `build` job when **Actions > Release** asks (**Review deployments > release > Approve and deploy**). When it finishes, download the `release-bundle` artifact if you want to look at it, then approve the `publish` job, which publishes the release and pushes the cask.
4. On a Mac without Orc Notes, or a fresh user account, run `brew install --cask hexsis-llc/tap/orc-notes`, open the app as [install.md](install.md) says, and run `orcnotes --version`.

If the publish job fails after the release published, for example on the tap, fix the cause and rerun the publish job: it finds the release already published with the same files, leaves it, and pushes the cask, which is safe to push again. If the build job fails, or the publish job fails before the release is published, nothing was published: delete any draft it left (`gh release delete v0.3.0 --yes`) and the tag (`git push origin :refs/tags/v0.3.0`), fix the cause, and tag again.

## Later: signing and notarisation

Releases will be signed with an Apple Developer ID and notarised later. That adds Apple's certificate and notarisation credentials as secrets, and replaces the ad-hoc identity (`-`) the build uses today, so the first-open steps in [install.md](install.md) go away.
