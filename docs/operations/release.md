# Release Orc Notes

How a release is built on GitHub's runners, approved by a person, checked, and published; the updater's key it signs with and the deploy key it updates the Homebrew tap with; the AUR account; and how to build and publish one by hand. Read this before you change `.github/workflows/release.yml`, `scripts/release/`, `crates/release-tools/`, or `packaging/`, and before you cut a release.

Each release is one bundle at one version (the desktop app, the `orcnotes` CLI, and the skill), published as one GitHub Release:

- for macOS, installed through the Homebrew cask `orc-notes` in `Hexsis-LLC/homebrew-tap` ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap));
- for Arch Linux on x86_64, from the version after 0.3.0, installed as the package `orc-notes-bin` from the PKGBUILD in `packaging/aur/orc-notes-bin/`, and from the AUR once the owner has an account there ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur), [ADR 0014](../adr/0014-linux-release.md));
- for Debian and Ubuntu, and Fedora and RHEL, on x86_64, from 0.4.0, as a `.deb` and an `.rpm` of the package `orc-notes`, attached to the release and installed with `apt` or `dnf` ([decision](../product-decisions.md#release-deb-and-rpm-packages-as-downloads-from-each-github-release), [ADR 0020](../adr/0020-deb-and-rpm-packages.md));
- for Windows 10 and 11 on x86_64, from 0.8.0, as an installer attached to the release ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux), [ADR 0032](../adr/0032-windows-release.md)).

The `release.yml` workflow builds a tag's files for macOS, Linux, and Windows on GitHub's runners and, once an owner approves, attaches them to the tag's draft release, publishes it, and updates the Homebrew tap. The draft is made, with its notes, from the terminal, and it's published only with every platform's files ([decision](../product-decisions.md#build-each-release-in-github-actions-approved-by-an-owner), [ADR 0013](../adr/0013-release-pipeline.md)). The same scripts also [build and publish by hand](#build-a-release-by-hand), as the fallback. `task check` runs in its own workflow ([setup.md](../development/setup.md#continuous-integration)). Releases are unsigned for now: [install.md](install.md) says what people see. The first release, [0.3.0](https://github.com/Hexsis-LLC/orc-notes/releases/tag/v0.3.0), was published for macOS on 2026-11-30.

## The parts

| Part                                                                         | What it does                                                                                                                                                                                                                                                                                                                                                                                                               |
| ---------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `.github/workflows/release.yml`                                              | Builds a tag's release for macOS, Linux, and Windows side by side, then, once an owner approves, signs the Mac's and the Windows update, attaches every platform's files to the tag's draft release, publishes it, and pushes its cask to the tap. Started by hand; a dry run publishes nothing.                                                                                                                           |
| `scripts/release/build-macos.sh`                                             | Builds the universal app with the CLI inside it, ad-hoc signed and marked as a release build, checks it, and writes the update's archive, the rendered cask, and a build record to `target/release-bundle/`. Never needs the updater's key.                                                                                                                                                                                |
| `scripts/release/sign-updates.sh`                                            | Signs that archive and the Windows installer with the updater's key, checks both signatures against the key the app embeds, and writes the signatures, `latest.json`, `SHA256SUMS`, and `SHA256SUMS-windows-x86_64`. Builds nothing.                                                                                                                                                                                       |
| `scripts/release/build-linux.sh`                                             | On Arch Linux: builds the app and the CLI, marked as a release build, checks them and the package's `depends`, and writes the Linux tarball, the `.deb` and the `.rpm` made from the same files, their checksum file, the rendered PKGBUILD and `.SRCINFO`, and a build record to `target/release-bundle-linux/`. Before the build record, it checks the `.deb` and the `.rpm` in containers with `try-linux-packages.sh`. |
| `scripts/release/build-linux-in-container.sh`                                | Runs `build-linux.sh` in an Arch Linux container pinned by digest, on any Linux x86_64 machine with Docker, as the workflow does.                                                                                                                                                                                                                                                                                          |
| `scripts/release/build-windows.sh`                                           | In Git Bash on Windows: builds the CLI and the app, checks them, and writes the installer, its checksum file, and a build record to `target/release-bundle-windows/`.                                                                                                                                                                                                                                                      |
| `scripts/release/try-windows-installer.sh`                                   | On GitHub's own runner only: installs that installer silently, makes an entry with its CLI, installs again while an `orcnotes.exe` runs, then as the updater does, which must leave PATH alone, then once more by hand, and uninstalls, checking the programs, the version, the `orcnotes://` links, a long PATH, that the running command finishes and the data stays. The workflow runs it on every Windows build.       |
| `scripts/release/try-linux-packages.sh`                                      | Installs the `.deb` and the `.rpm` in clean Docker containers of Debian 12 and 13, Ubuntu 22.04 and 24.04, Fedora 41 and the newest Fedora, and AlmaLinux 10, and checks each with `linux-package-check.sh`. `build-linux.sh` runs it on every build; it can also be run alone on a build's folder.                                                                                                                        |
| `scripts/release/linux-package-check.sh`                                     | Runs inside each container: installs the package with its own package manager, checks its libraries (`ldd -r`), its desktop file, `orcnotes --version` and `orcnotes update`'s advice, installs a copy one release higher over it, and removes it, keeping the data folder.                                                                                                                                                |
| `scripts/release/require-clean-build.sh`                                     | Fails when a build changed its own checkout, and prints what changed. The workflow runs it after every platform's build.                                                                                                                                                                                                                                                                                                   |
| `scripts/release/publish-macos.sh`, `publish-linux.sh`, `publish-windows.sh` | Each attaches one platform's files to the tag's draft release and checks each upload byte for byte, with the steps they share in `attach-files.sh`. With `--check`, each makes every check it can without the tag's release, and changes nothing.                                                                                                                                                                          |
| `scripts/release/publish-release.sh`                                         | Checks the tag's draft, which must hold every platform's files; with `--publish`, makes it the latest release. With `--before-approval` and `--before-signing`, checks that the release can be finished, and says what is left to do; with `--files`, makes the checks of the files on a build's folders. Needs no build folder but for `--files`.                                                                         |
| `scripts/release/update-tap.sh`                                              | Shows, or with `--push` commits and pushes, the published release's cask in the tap. With `--can-push`, checks that a push would be let in; with `--check`, shows what a dry run's cask would change. Uses the tap's deploy key in the workflow, and your `gh` login from the terminal. Needs no build folder.                                                                                                             |
| `scripts/release/newer-version.sh`                                           | Compares two versions as numbers, for `publish-release.sh` and `update-tap.sh`, which source it.                                                                                                                                                                                                                                                                                                                           |
| `scripts/release/update-aur.sh`                                              | Shows the published release's PKGBUILD and `.SRCINFO`; with `--write`, copies them into `packaging/aur/orc-notes-bin/`; with `--push`, commits and pushes them to the AUR. Needs no build folder.                                                                                                                                                                                                                          |
| `scripts/release/install-signer.sh`, `release-tools-in-container.sh`         | What the workflow's `sign and publish` job runs instead of a build ([Security](#security)).                                                                                                                                                                                                                                                                                                                                |
| `scripts/release/dry-run.sh`                                                 | On a Mac: builds with a throwaway key, then runs `try-cask.sh`. Publishes nothing.                                                                                                                                                                                                                                                                                                                                         |
| `scripts/release/try-cask.sh`                                                | Installs a dry run's cask from a throwaway local tap into a temporary app folder, checks where Homebrew put the app and the CLI link, and uninstalls it.                                                                                                                                                                                                                                                                   |
| `scripts/release/dry-run-linux.sh`                                           | On Arch Linux: builds everything the Linux release would, unmarked, checking the `.deb` and the `.rpm` in containers, and builds the Arch package from the local tarball with plain `makepkg`. Installs nothing on the machine and publishes nothing.                                                                                                                                                                      |
| `crates/release-tools`                                                       | The workspace version, the updater manifest (`latest.json`), the cask, the PKGBUILD and `.SRCINFO`, the `.deb` and the `.rpm` with their dependencies read from the binaries, and the update-signature check; it also tests the scripts above with stand-in `gh`, `brew`, `docker`, and build tools, and the workflow's security rules. All of it runs in `task check`.                                                    |
| `packaging/homebrew/orc-notes.rb.in`                                         | The cask template. Only `{{version}}` and `{{sha256}}` change per release; change anything else here, in a reviewed pull request, never in the tap.                                                                                                                                                                                                                                                                        |
| `packaging/updater/update-key.pub`                                           | The updater's public key, which the app embeds. Not secret.                                                                                                                                                                                                                                                                                                                                                                |
| `packaging/aur/PKGBUILD.in`, `packaging/aur/SRCINFO.in`                      | The AUR package's templates. As with the cask, only `{{version}}` and `{{sha256}}` change per release. Their `depends` is checked against the libraries the binaries link.                                                                                                                                                                                                                                                 |
| `packaging/aur/orc-notes-bin/`                                               | The newest release's rendered PKGBUILD and `.SRCINFO`, committed after each release, which people install from with `makepkg -si`.                                                                                                                                                                                                                                                                                         |
| `packaging/deb/control.in`, `packaging/deb/shlibs`                           | The `.deb`'s control template, where `{{version}}`, `{{release}}`, `{{installed_size}}`, and `{{depends}}` change per build, and the reviewed table of the Debian package each linked library comes from. The build refuses a library the table doesn't map and an entry no binary links. The `.rpm`'s metadata is in `crates/release-tools/src/linux_package.rs`, and it requires each linked library by its soname.      |
| `packaging/linux/com.hexsis.orcnotes.desktop`                                | The desktop file the package installs, which also registers the two link schemes the app opens.                                                                                                                                                                                                                                                                                                                            |

### What one release publishes

- `Orc.Notes_<version>_universal.app.tar.gz`: the app, Apple silicon and Intel in one bundle, which both the cask and the updater download;
- `Orc.Notes_<version>_universal.app.tar.gz.sig`: its update signature;
- `latest.json`: the updater's manifest, listing the archive and its signature for `darwin-aarch64` and `darwin-x86_64` (and their `-app` forms), and the Windows installer and its signature for `windows-x86_64`, which the app reads from `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/latest.json`;
- `SHA256SUMS`, for the Mac's archive, its signature, and `latest.json`;
- `Orc.Notes_<version>_linux_x86_64.tar.gz`: the Linux app and CLI, the desktop file, the icons, and the licence, under one folder, `orc-notes-<version>/`;
- `orc-notes_amd64.deb` and `orc-notes.x86_64.rpm`: the same app and CLI, the desktop file, the icons, and the licence, for Debian and Ubuntu and for Fedora and RHEL. Their names carry no version, so `releases/latest/download/<name>`, which `orcnotes update`'s advice names, always gives the newest release's;
- `SHA256SUMS-linux-x86_64`, for the tarball, the `.deb`, and the `.rpm`, beside the Mac's `SHA256SUMS`;
- `orc-notes_x64-setup.exe`: the Windows installer, with the app and the CLI. Its name carries no version either, for the same reason as the `.deb`'s;
- `orc-notes_x64-setup.exe.sig`: its update signature;
- `SHA256SUMS-windows-x86_64`, for the installer and its signature;
- in the tap, `Casks/orc-notes.rb` with the new version and the archive's SHA-256;
- and, in this repository, `packaging/aur/orc-notes-bin/` with the PKGBUILD and `.SRCINFO` for the Linux tarball's SHA-256.

`latest.json` lists no Linux key, so no Linux copy could ever find an update there: the package manager updates Orc Notes on Linux. Macs that run an older release read the same file, so its `darwin` entries keep their shape; `release-tools` pins them to what 0.8.0 published. The builds also write `orc-notes.rb` (the rendered cask), `aur/` (the rendered PKGBUILD and `.SRCINFO`), and `build-info` (the platform, the commit, whether the tree was clean, and whether it was a dry run) beside them. None of these is uploaded.

### What the scripts refuse

The workflow stops before it builds anything when it isn't started on a `v*` tag whose version is the workspace's, except for a dry run. After each platform's build, in a dry run too, `require-clean-build.sh` fails the job when the build changed its checkout: such a build can't be attached, so nobody is asked to approve it.

`build-macos.sh` stops, writing nothing to publish, when:

- the updater's key or its password is in the shell, as `TAURI_SIGNING_PRIVATE_KEY`, `ORCNOTES_UPDATER_KEY`, or either one's `_PASSWORD`: the build runs its dependencies' code, so it must never see them;
- for a release, not a dry run: the working tree has uncommitted changes, or the public key isn't `packaging/updater/update-key.pub`;
- the app's `productName` or the CLI's binary isn't the name the release expects;
- the app or the CLI inside it isn't universal, the app's ad-hoc signature doesn't verify, or the CLI reports another version;
- the cask template lacks a placeholder or holds an unknown one.

`sign-updates.sh` stops, writing nothing to publish, when:

- one of the workflow's secrets is empty, which is how GitHub passes a secret that isn't there, or, by hand, the private key or its password file is missing or unreadable;
- `TAURI_SIGNING_PRIVATE_KEY` or its password is set in the shell;
- the first folder isn't a Mac build of this checkout's version, or the second isn't a Windows build of the same commit;
- for a release: the Windows build isn't named, since installed apps on both read one `latest.json`. Only a dry run may leave it out;
- for a release: a build came from a changed tree, or the public key isn't `packaging/updater/update-key.pub`;
- for a dry run's build: the public key is `packaging/updater/update-key.pub`, since every installed app would accept what its key signs;
- a signature doesn't verify with the public key, which would leave every installed app unable to update.

`publish-release.sh` checks a draft with no build folder. It stops, publishing nothing, when:

- `gh` isn't logged in, or `Hexsis-LLC/orc-notes` is private, since installed apps couldn't download the release;
- the tag isn't on GitHub, or has no release;
- the draft lacks any platform's file, naming those it lacks and how to build and attach them, or holds one that isn't the release's. There is no way to publish without a platform's files;
- a file's digest isn't the one its platform's checksum file gives;
- the Mac's or the Windows update's signature doesn't verify with `packaging/updater/update-key.pub`, or `latest.json` doesn't name this version and give each platform its own file and signature.

- the draft holds a file whose upload broke off, which GitHub may list though nobody can download it. It names one command that deletes all that has to go: every signed file for a signed one, and only that file for a Linux one;
- a newer release is already published, since publishing would make the older one the latest. It names the newer release, and compares versions as numbers, so 0.12.0 is newer than 0.9.0. With `--publish` it checks this again right before it publishes.

On a release already published it changes nothing and succeeds.

With `--before-approval`, which `check the draft` runs, and `--before-signing`, which `sign and publish` runs, it only reads. It makes the checks of `gh`, the tag, the release, a newer one, and broken uploads, but not those of the files' contents. It also stops when:

- the draft has no notes, since approving the release publishes them;
- the draft holds a file that isn't the release's, or only some of the seven files one signing makes, naming the command that deletes them;
- the release is already published, or the draft holds any of the release's files: another build made them, and [a run publishes only the files it built](#a-new-run-on-a-draft-that-holds-files). `--before-approval` stops for this on every attempt, and `--before-signing` only on a run's first, since a rerun goes on with what the attempt before it attached.

`update-tap.sh` stops, pushing nothing, when:

- the checkout isn't at the tag's version, whose cask template it renders;
- the release isn't published, or `gh` isn't logged in;
- the tap can't be cloned or pushed to, saying what to check, or, from the terminal, doesn't exist, naming the command that creates it;
- the tap holds a newer version's cask, naming that version, since an older release never replaces a newer one;
- `HOMEBREW_TAP_DEPLOY_KEY` is set but empty, which is how GitHub passes a secret that isn't there;
- with the deploy key, GitHub's SSH host key isn't the one the script pins.

`build-linux.sh` stops, before building anything, when:

- `RELEASE_DRY_RUN` is anything but empty, for a release, or `1`, for a dry run;
- for a release: the working tree has uncommitted changes;
- `TRY_LINUX_IMAGES` is set for a release, since a release is checked on every supported system;
- it isn't on Linux x86_64 with pacman, or a tool or a system library the build needs is missing, naming the `sudo pacman -S --needed` command that installs it;
- Docker isn't on `PATH`, or its daemon can't be reached without `sudo`, naming the commands that install and start it and add the user to the `docker` group ([decision](../product-decisions.md#require-docker-to-build-the-deb-and-rpm));
- the desktop file doesn't pass `desktop-file-validate`, or a file the package needs is missing.

After building, it stops, writing nothing to publish, when:

- the CLI reports another version, or a binary isn't x86-64;
- the PKGBUILD's `depends` lacks a package that owns a library the binaries link or lists one they don't (beside the reviewed extras, `xdg-utils` and `hicolor-icon-theme`);
- the tarball holds other files than the package installs;
- a binary requires a glibc symbol version newer than 2.35, Ubuntu 22.04's, the oldest the `.deb` and the `.rpm` support, counting a `GLIBC_ABI_*` marker as the glibc release that introduced it, or strongly requires a glibc version name the build can't place, such as `GLIBC_PRIVATE`;
- the binaries link a library `packaging/deb/shlibs` doesn't map, or the table maps one they don't link;
- the `.deb` or the `.rpm` holds other files, modes, or bytes than the tarball's;
- the `.deb` or the `.rpm` fails its container check: the build then deletes the tarball, both packages, and the checksum file, and names the container and the step that failed.

`build-windows.sh` stops, before building anything, when:

- `RELEASE_OUT` isn't a folder under `target/`, since the build deletes it first;
- `RELEASE_DRY_RUN` is anything but empty, for a release, or `1`, for a dry run;
- for a release: the working tree has uncommitted changes;
- it isn't in Git Bash on Windows x86_64, or a tool is missing;
- Rust, Node.js, or pnpm isn't the version `.tool-versions` pins ([setup.md](../development/setup.md#build-on-windows)).

After building, it stops, writing nothing to publish, when:

- the CLI reports another version;
- the app or the CLI isn't x86-64, or needs the Visual C++ runtime, which a new Windows machine lacks;
- the app would open a console window beside its own;
- Tauri made no installer for this version, or made one without the CLI.

`try-windows-installer.sh` stops, changing nothing, anywhere but on one of GitHub's own Actions runners, because it installs for the user who runs it, replaces their PATH with a made-up one longer than NSIS can hold, and writes to their real data folder. It needs `GITHUB_ACTIONS=true` and, since that can be set on any machine, asks Windows whether the account is `runneradmin`, as on every Windows runner GitHub hosts. In the workflow, a check that fails fails the Windows job, so nothing is signed or attached.

`publish-macos.sh`, `publish-linux.sh`, and `publish-windows.sh` stop, uploading nothing, when:

- the build isn't that platform's, is a dry run, was built from a changed tree, or has no build record, or its checksum file doesn't give a file's digest;
- the tag isn't `v` plus the built version, or isn't on GitHub at the built commit;
- `gh` isn't logged in, or the repository is private;
- the tag has no release, naming the `gh release create` command that makes its draft;
- the release already holds one of the files with other bytes: for a draft they name `gh release delete-asset`; for a published release they say to release a new version.

They never create or edit a release, and never replace or delete a file. They upload only what's missing, then download each upload back and compare it with the build's, and a rerun with the same files changes nothing.

`update-aur.sh` stops, in every mode, unless the tag's release is published, holds the Linux tarball, and its `SHA256SUMS-linux-x86_64` gives the PKGBUILD's digest. Given a tag, it also stops when the checkout isn't at the tag's version, whose templates it renders. Given a build's folder whose digest differs, it gives the commands that render both files from the published digest. `--write` and `--push` also refuse to replace a newer version's files, and `--write` writes only into a checkout of Orc Notes. `--push` refuses without SSH access to the AUR, naming [the account setup](#set-up-the-aur-account).

## The updater's key

The updater only installs an update signed with the key whose public half the app embeds. The owner made the key on their Mac:

| File                                       | What it is                                                       |
| ------------------------------------------ | ---------------------------------------------------------------- |
| `~/.orcnotes-release/updater.key`          | The private key. Secret.                                         |
| `~/.orcnotes-release/updater.key.password` | Its password. Secret.                                            |
| `~/.orcnotes-release/updater.key.pub`      | The public key, committed as `packaging/updater/update-key.pub`. |

The workflow signs with a copy of both secrets, in the `release` environment:

| Secret                          | What it holds                     |
| ------------------------------- | --------------------------------- |
| `ORCNOTES_UPDATER_KEY`          | `~/.orcnotes-release/updater.key` |
| `ORCNOTES_UPDATER_KEY_PASSWORD` | `updater.key.password`, beside it |

Add them, or replace them, from the Mac that holds the files. `gh` reads each from the file, so neither is ever on a command line or on the screen, and GitHub never shows a secret again:

```sh
gh secret set ORCNOTES_UPDATER_KEY --repo Hexsis-LLC/orc-notes --env release < ~/.orcnotes-release/updater.key
gh secret set ORCNOTES_UPDATER_KEY_PASSWORD --repo Hexsis-LLC/orc-notes --env release < ~/.orcnotes-release/updater.key.password
gh secret list --repo Hexsis-LLC/orc-notes --env release
```

They are secrets of the environment only: never add them to the repository or the organisation, where any workflow could read them.

By hand, `sign-updates.sh` reads the private key and password from the owner's files, or from the files `ORCNOTES_UPDATER_KEY_FILE` and `ORCNOTES_UPDATER_KEY_PASSWORD_FILE` name. Either way only Tauri's signer gets them, in its environment, when it signs the finished files. Never print, paste, commit, or copy either: not into a chat, an issue, a log, or the repository.

Back up the private key and its password, together, somewhere only the owner can reach, such as a password manager: GitHub can't give a secret back. If either is lost, no installed copy of Orc Notes can update again: a new key needs every person to reinstall with Homebrew. For the same reason, a new secret must always be the same key: the signing job refuses any other, because its signature doesn't verify with `packaging/updater/update-key.pub`.

## The tap's deploy key

The workflow pushes the cask with an SSH deploy key of `Hexsis-LLC/homebrew-tap`, which can write to that repository and to nothing else. Its private half is the secret `HOMEBREW_TAP_DEPLOY_KEY` of the `release` environment; GitHub keeps the public half with the tap. From the terminal, `update-tap.sh` uses your `gh` login instead.

The orchestrator makes the key, with the owner's `gh` login, before the first release that needs it. The private half goes into the secret from its file, so it's never on a command line or on the screen, and no copy is kept:

```sh
folder=$(mktemp -d)
ssh-keygen -q -t ed25519 -N "" -C "Orc Notes release workflow" -f "$folder/key"
gh repo deploy-key add "$folder/key.pub" --repo Hexsis-LLC/homebrew-tap --title "Orc Notes release workflow" --allow-write
gh secret set HOMEBREW_TAP_DEPLOY_KEY --repo Hexsis-LLC/orc-notes --env release < "$folder/key"
rm -rf "$folder"
gh repo deploy-key list --repo Hexsis-LLC/homebrew-tap
gh secret list --repo Hexsis-LLC/orc-notes --env release
```

The first list must show the key as `read-write`, and the second must name the secret. If GitHub refuses the key, check in the organisation's settings that its repositories may have deploy keys. As with the updater's key, it's a secret of the environment only, never of the repository or the organisation.

Nothing people have installed depends on the key, so it can go at any time. Without one, a release stops at the check of the tap's key, before anything is signed.

**When anyone may have seen it,** whoever holds it can write to the tap, and Homebrew passes on what the tap holds. So the old key goes first:

1. Find its ID, and delete it:

   ```sh
   gh repo deploy-key list --repo Hexsis-LLC/homebrew-tap
   gh repo deploy-key delete <id> --repo Hexsis-LLC/homebrew-tap
   ```

2. List the tap's commits, each with the files it changed, and GitHub's own record of every push, and look through the pushes since the key was last known to be safe:

   ```sh
   folder=$(mktemp -d)
   gh repo clone Hexsis-LLC/homebrew-tap "$folder/tap"
   git -C "$folder/tap" log --all --stat --format='%n%h %cI %an: %s'
   gh api --paginate repos/Hexsis-LLC/homebrew-tap/activity --jq '.[] | [.timestamp, .activity_type, .ref, .before, .after] | @tsv'
   ```

   The record gives each push's time, kind, and branch, and the commits the branch was at before and after it. Go by those times: a commit's date proves as little as its author, since whoever makes the commit sets both. A commit that the workflow or `update-tap.sh` made is named `orc-notes <version>`, changes only `Casks/orc-notes.rb`, and was pushed just after that version was published. A force push, or a branch, that nobody can account for counts as use of the key, even when the commits it brought are gone from the clone. Then run `scripts/release/update-tap.sh v0.8.0` for the newest release, from its tag's checkout: it changes nothing, and says there is nothing to do when the tap's cask is that release's own.

3. Undo a commit nobody can account for with `git revert`, pushed with your own login and never forced, so that it stays on record. Whenever anything shows that the key was used, tell the owner at once, even when nothing is left to revert, since anyone who updated from the tap in between may have installed what it held.
4. Only then make the new key, as above.

**To replace it for any other reason,** make the new key first, as above, then delete the old one. Both have the same title, so tell them apart by their dates: the older one goes. On a terminal the plain list shows only how long ago each was added, so ask for the date:

```sh
gh repo deploy-key list --repo Hexsis-LLC/homebrew-tap --json id,title,createdAt
gh repo deploy-key delete <id> --repo Hexsis-LLC/homebrew-tap
```

`update-tap.sh` accepts only GitHub's own SSH host key, pinned in the script beside where it was taken from. If GitHub changes that key, the whole release stops at the check of the tap's key, before anything is signed, and a rerun stops there too: [When a rerun can't work](#when-a-rerun-cant-work) says how to finish it. Pushing the cask from the terminal, which uses HTTPS, helps only a release that is already published. The comment in the script says how to check the change and pin the new key for the next release.

## The workflow's dry run

A dry run tries every build, the signing, and the checks before publishing on GitHub's runners, from any branch:

```sh
gh workflow run release.yml --repo Hexsis-LLC/orc-notes --ref <branch> -f dry_run=true
gh run watch --repo Hexsis-LLC/orc-notes "$(gh run list --repo Hexsis-LLC/orc-notes --workflow release.yml --limit 1 --json databaseId --jq '.[0].databaseId')"
```

Its builds are unmarked, so its apps can never move real data. It signs with a throwaway key made in the run, uses no environment, so it needs no approval, and attaches, publishes, and pushes nothing. Before it ends it runs the three publish scripts with `--check` on the files, which makes the checks a release makes before it reads the draft: each platform's record, a clean tree, every file and digest, a `gh` login, and a public repository. The build may be a dry run's, and its commit is compared with the run's own checkout, not the tag. It then runs `publish-release.sh --files`, which makes the checks publishing makes on the files themselves (every platform's file, each digest, both signatures against the throwaway key, and `latest.json`), and `update-tap.sh --check`, which clones the public tap and shows what the cask would change there. The checks of the tag, the draft, and its notes, the upload and the comparison after it, publishing, and everything that needs the tap's key happen only in a release. Its files stay with the run as artifacts, where `gh run download` fetches them.

## The local dry run

A dry run builds and checks everything a release would, signs the update with a throwaway key it makes and deletes, then installs the cask from a throwaway local tap and uninstalls it. It needs no key, token, or login, never opens the app, and publishes nothing.

```sh
scripts/release/dry-run.sh
```

It needs both Rust targets (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`) and Homebrew. The release's files, but the archive, stay in `target/release-dry-run/`.

The install goes into a temporary `--appdir`, never `/Applications`. Homebrew has no folder option for a cask's `binary` link, so the CLI's link sits in `$(brew --prefix)/bin/orcnotes` until the uninstall; `try-cask.sh` refuses to start when Orc Notes is already installed through Homebrew, that link already exists, or the throwaway tap `orc-release/dry-run` is left from before, and on the way out, even after a failure or Ctrl-C, it uninstalls only its own cask, with Homebrew's autoremove off, untrusts it, and untaps, then fails, naming them, if any formula installed before it began is gone. It reports Gatekeeper's assessment of the installed app and the CLI's quarantine flag, but runs nothing from the quarantined install, which would put macOS's block message on the screen; it checks the CLI link points at an executable in the bundle instead.

**A dry run's bundle can't move real data.** Only a bundle `build-macos.sh` marks as a real release moves the data folder from before the rename ([ADR 0012](../adr/0012-rename-to-orc-notes.md#the-data-folder-move)), and it never marks a dry run's. A real release's bundle is marked, so open it only as the installed app. `dry-run.sh` deletes the bundle and the archive it built when it's done, and `try-cask.sh` points `HOMEBREW_CACHE` at its own temporary folder, so Homebrew's real cache is never written.

`RELEASE_APP_NAME`, `RELEASE_CLI_PACKAGE`, `RELEASE_CLI_BIN`, `RELEASE_REPOSITORY`, and `RELEASE_OUT` override the build's names and output folder, which must be under `target/` because the build deletes it first.

## The Linux dry run

On the owner's Arch machine, a dry run builds everything the Linux release would, unmarked, then builds the package from the local tarball with plain `makepkg`, with every `makepkg` folder and `HOME` in one temporary folder. Like every Linux build, it installs the `.deb` and the `.rpm` in clean containers and checks them first. It checks:

- that the `.deb` and the `.rpm` install, resolve every library, and give the right version, desktop file, and update advice in each container, and that a newer one installs over each and removing it keeps the data folder;
- that the package's runtime dependencies and `fakeroot` are installed, naming the `sudo pacman -S --needed` command when they aren't, since it installs nothing;
- the package's file list;
- the `.SRCINFO` against `makepkg --printsrcinfo`;
- the packaged `orcnotes --version`, run against temporary folders;
- that `pacman -Q` is the same before and after.

```sh
scripts/release/dry-run-linux.sh
```

It never runs `makepkg -i`, `pacman`, or `sudo`, installs nothing on the machine, never opens the app, and needs no key, token, or login. It needs Docker, usable without `sudo` ([setup.md](../development/setup.md#develop-on-linux)), and the network for the containers' images and their distributions' packages, which takes a few minutes. On the way out, even after a failure or Ctrl-C, it deletes the binaries, the tarball, the packages, and its temporary folder, so only the release's text files stay in `target/release-dry-run-linux/`. With `RELEASE_KEEP_PACKAGES=1` it keeps the unmarked `.deb` and `.rpm` there, to try on a real Debian, Ubuntu, or Fedora desktop:

```sh
RELEASE_KEEP_PACKAGES=1 scripts/release/dry-run-linux.sh
```

`scripts/release/try-linux-packages.sh <folder>` runs the container check alone on a build's folder. Each container is started with `docker run --rm`, mounts only a temporary folder, read-only, and is gone when its check ends. In a dry run, `TRY_LINUX_IMAGES`, a space-separated list of `<image>=<family>` (`debian`, `fedora`, or `almalinux`), replaces the images it checks, such as `TRY_LINUX_IMAGES="debian:12=debian" scripts/release/dry-run-linux.sh`. `build-linux.sh` refuses it for a release, which is always checked on every supported system.

A dry run's app is never marked, so it can't move real data even if it's installed. A real release's app moves the data folder from before the rename only when it is marked, isn't a debug build, and runs as `/usr/bin/orc-notes`, the path the package installs ([ADR 0014](../adr/0014-linux-release.md#the-tarball)).

## Security

### The `release` environment

What the workflow relies on, in GitHub's settings:

- **The `release` environment.** It holds the updater's key and its password, and the tap's deploy key. Each job that names it waits until one of the organisation's owners, its required reviewers, approves; administrators can't bypass that; and only tags matching `v*` can use it.
- **Two tag rulesets on `v*`.** Only the organisation's owners create such a tag, and nobody moves or deletes one.
- **A read-only token** by default, for every workflow.

### The workflow

What the workflow itself keeps to, which `crates/release-tools/tests/release_workflow.rs` and `release_containers.rs` check:

- **One job holds the keys.** Only `sign and publish` has the updater's key and the tap's, in the protected `release` environment, after an owner approves it on GitHub. It's one job because GitHub asks again for each job that names the environment. Each secret goes only to the steps that use it: the updater's key to the signing, and the tap's key to the check that it can write and to the push. No job that builds code or installs the project's dependencies has a secret, or a token that can write.
- **That job builds nothing.** It installs Node.js, and Tauri's CLI, which signs, from two npm packages checked against `apps/desktop/pnpm-lock.yaml`, with no package manager and no install script (`install-signer.sh`). `release-tools`, built in another job, runs there only in a container with no network, no write access, and none of the job's environment (`release-tools-in-container.sh`).
- **Only the permissions a job needs.** The workflow gives none by default. `sign and publish` has `contents: write`, to attach files to the draft and publish it. `check the draft` has it too, because GitHub shows a draft only to a token that can write. That job could therefore change a release, so it does nothing but check out the code, without leaving the token there, and run `publish-release.sh --before-approval`, which only reads. Every other job has `contents: read`, to check out the code.
- **No cache.** No job restores one, so nothing another run saved reaches what people install.
- **Pinned actions and images.** Each action is GitHub's own, or asdf's, pinned to a full commit SHA, and each container image the build and the signing job run in to its digest.
- **No value from the event or the ref in a command.** Each reaches its script through the environment.

**Only a person approves, on GitHub.** The workflow never approves its own run. An agent never approves one either, through the API, `gh`, or a browser, even though agents use the owner's `gh` login, which could: the approval is there so that a person decides each use of the keys, and each release ([decision](../product-decisions.md#build-each-release-in-github-actions-approved-by-an-owner)).

## Approve a release

Approving makes the release public within minutes: the run signs the updates, attaches the files, publishes the release, and updates the Homebrew tap, with nothing more to confirm. Installed apps then find it, and a published release's files never change.

The run waits at `sign and publish` once the draft's check and all three builds are green, and GitHub notifies the reviewers. An owner:

1. Opens the run, under [Actions › Release](https://github.com/Hexsis-LLC/orc-notes/actions/workflows/release.yml).
2. Checks that it's for the tag they mean to release, and that the tag is at the commit they expect.
3. Reads the release notes the orchestrator sent with the link, which go out as they are.
4. Clicks **Review deployments**, ticks **release**, and clicks **Approve and deploy**. **Reject** ends the run with nothing signed, attached, or published.

One approval covers one attempt: a rerun of a failed `sign and publish` asks again. A run nobody approves within 30 days fails.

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

## Set up the AUR account

Until the owner has an AUR account, `orc-notes-bin` isn't on the AUR: people install it with `makepkg -si` from `packaging/aur/orc-notes-bin/` ([install.md](install.md#arch-linux)), and nobody runs `update-aur.sh --push`. When the owner gives the go to publish it there:

1. The owner registers at [aur.archlinux.org](https://aur.archlinux.org/register) and adds the public half of an SSH key to the account's **My Account > SSH Public Key**.
2. On the machine that holds the key, check that it reaches the AUR:

   ```sh
   ssh aur@aur.archlinux.org help
   ```

3. Push the newest published release's files, from a checkout at its version:

   ```sh
   scripts/release/update-aur.sh <tag>
   scripts/release/update-aur.sh <tag> --push
   ```

   The first push creates the package `orc-notes-bin` on the AUR.

4. In a reviewed pull request, set `ON_AUR` in `crates/orcnotes-core/src/updates.rs` to `true`, so `orcnotes update` and Settings give `yay -Syu orc-notes-bin`, and update [install.md](install.md#arch-linux) to lead with `yay -S orc-notes-bin`. The next release ships it.

From then on each release pushes its PKGBUILD to the AUR after [Cut a release](#cut-a-release)'s last step.

## Cut a release

The orchestrator runs these from the terminal with the owner's go, on any machine with this repository and `gh` logged in. The `release` environment must hold [the updater's key](#the-updaters-key) and [the tap's deploy key](#the-taps-deploy-key). `0.8.0` stands for the version in the root `Cargo.toml`; each release first sets it, and updates the lock file with `cargo update --workspace`, in a reviewed pull request.

1. Push the tag at `main`'s commit:

   ```sh
   git switch main && git pull --ff-only
   git tag v0.8.0
   git push origin v0.8.0
   ```

   The tag can't be moved or deleted afterwards, so check first that CI's `task check` is green at that commit.

2. Make the draft release, with its finished and checked notes. The workflow publishes them as they are, and refuses a draft without any:

   ```sh
   gh release create v0.8.0 --repo Hexsis-LLC/orc-notes --draft --verify-tag --title "Orc Notes 0.8.0" --notes-file <notes file>
   ```

3. Start the workflow on the tag, and find its run:

   ```sh
   gh workflow run release.yml --repo Hexsis-LLC/orc-notes --ref v0.8.0
   gh run list --repo Hexsis-LLC/orc-notes --workflow release.yml --limit 1
   ```

   `check the draft` fails within a minute or so when the release couldn't be finished, such as when its notes are missing, and says what to do. Fix it while the builds go on, and rerun it once they finish, as [If a step fails](#if-a-step-fails) says; they're kept.

4. When the draft's check and the three builds are green, send an owner the run's link together with the finished release notes, say that approving makes the release public within minutes, and wait for them to [approve it](#approve-a-release). If the notes change afterwards, send them again before the approval.

5. Watch `sign and publish` finish. It checks the release again and the tap's key, signs, attaches every platform's files, publishes the release, and pushes the cask. Then check both from the tag's checkout; each command changes nothing and says there is nothing to do:

   ```sh
   git switch --detach v0.8.0
   scripts/release/publish-release.sh v0.8.0
   scripts/release/update-tap.sh v0.8.0
   ```

6. Write the release's PKGBUILD and `.SRCINFO` into a branch from `main`, and merge them in a reviewed pull request, as soon as the release is published:

   ```sh
   git switch -c release/aur-v0.8.0 origin/main
   scripts/release/update-aur.sh v0.8.0 --write
   ```

   They must be on `main` before anyone installs or updates the Linux release, because `makepkg -si`, and `orcnotes update`'s advice, build from `main`'s PKGBUILD. Once the package is on the AUR, also run `scripts/release/update-aur.sh v0.8.0 --push`.

7. Check the published release, headless and with test data. The orchestrator, or a delegate on the machine, runs these, opens nothing on the desktop, installs nothing on the machine, and records what each check showed in the session log. The owner runs none of them, and the release doesn't wait on them ([decision](../product-decisions.md#let-agents-run-every-check-headless-never-the-owner)).
   - In a temporary folder, download the release's files with `gh release download v0.8.0 --repo Hexsis-LLC/orc-notes`, and check each against `SHA256SUMS`, `SHA256SUMS-linux-x86_64`, and `SHA256SUMS-windows-x86_64` with `shasum -a 256 -c`.
   - Unpack the Mac's app archive and the Linux tarball there, and run each build's version check, `arch -arm64 orcnotes --version` on the Mac and `orcnotes --version` on Linux, with `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and, on Linux, the XDG folders set to temporary folders, as [setup.md](../development/setup.md#develop-on-linux) says. On the owner's Mac, run only its own half, Apple silicon, which `arch -arm64` makes sure of: running the Intel half, with `arch -x86_64` or with a plain `orcnotes` in a shell under Rosetta, makes macOS 27 show an "App Update Required" notice on their screen. Check the Intel half without running it:

     ```sh
     for binary in orcnotes orcnotes-desktop; do
       lipo -archs "Orc Notes.app/Contents/MacOS/$binary"
       vtool -arch x86_64 -show-build "Orc Notes.app/Contents/MacOS/$binary"
     done
     ```

     `lipo` must name both `x86_64` and `arm64`, and `vtool` must give a `minos`, or a `version` where it prints no `minos`, no newer than the oldest macOS [install.md](install.md) supports. If the Intel half needs a run, run it on a GitHub runner.

   - On the Mac, download the archive the tap's cask names with a separate, temporary Homebrew, which taps afresh, and compare its digest with the release's. The machine's own Homebrew reads its own copy of the tap, which can be from before the release, so its `brew fetch` can pass on the old version. In the temporary folder that holds `SHA256SUMS`, run:

     ```sh
     fresh=$(mktemp -d)
     mkdir "$fresh/home" "$fresh/cache" "$fresh/logs" "$fresh/temp"
     git clone --depth 1 https://github.com/Homebrew/brew "$fresh/brew"
     fresh_brew() {
       env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin HOME="$fresh/home" \
         HOMEBREW_CACHE="$fresh/cache" HOMEBREW_LOGS="$fresh/logs" HOMEBREW_TEMP="$fresh/temp" \
         HOMEBREW_NO_ANALYTICS=1 HOMEBREW_NO_AUTO_UPDATE=1 "$fresh/brew/bin/brew" "$@"
     }
     fresh_brew tap hexsis-llc/tap
     fresh_brew trust --cask hexsis-llc/tap/orc-notes
     fresh_brew fetch --cask hexsis-llc/tap/orc-notes
     digest=$(shasum -a 256 "$(fresh_brew --cache --cask hexsis-llc/tap/orc-notes)" | cut -d ' ' -f 1)
     grep "^$digest " SHA256SUMS
     rm -rf "$fresh"
     ```

     `grep` prints the archive's line, which names the new version. If it prints nothing, the tap's cask isn't this release's. It installs nothing, and the machine's own Homebrew, its cache, and its trusted taps stay as they are.

   - On the Arch machine, build the package from a temporary copy of `main`'s `packaging/aur/orc-notes-bin/` with plain `makepkg`, which downloads the published tarball, checks its digest, and installs nothing. The Linux build already installed the `.deb` and the `.rpm` in clean containers.

   The owner installs a release on their own machines when they choose, as [install.md](install.md) says; that's using it, not a check the release waits on.

### The first release the workflow publishes

Two things can't be tried before a real release, so watch both the first time:

- **Publishing with the job's own token.** GitHub refuses that token some edits of a release whose commit changes workflow files. If `Publish the release` fails for that, or for any other reason that isn't the files, the draft already holds every file, checked and signed. Finish it from the tag's checkout:

  ```sh
  git switch --detach v0.8.0
  scripts/release/publish-release.sh v0.8.0 --publish
  scripts/release/update-tap.sh v0.8.0 --push
  ```

- **The first push with the tap's deploy key.** The check before signing proves that the key is let in and may write, but not that GitHub takes the commit: a rule on the tap's default branch, for one, would refuse only the push itself. If that check fails, nothing is signed or attached yet, and [If a step fails](#if-a-step-fails) says what to do. If `Push the cask to the Homebrew tap` fails, the release is already published, and only the cask is left:

  ```sh
  git switch --detach v0.8.0
  scripts/release/update-tap.sh v0.8.0 --push
  ```

When the workflow has published a release and pushed its cask, delete this section.

### If a step fails

Fix the cause and, once no job of the run is still going, run the failed jobs again. The jobs that passed, and the files they built, are kept, and `sign and publish` asks for approval again:

```sh
gh run rerun <run id> --failed --repo Hexsis-LLC/orc-notes
```

Rerunning every job instead makes other builds. What a rerun does depends on how far the run came:

| The run stopped                                                   | What it left                            | What to do                                                                                                                                                                                                                                                     | What the rerun does                                                                                                     |
| ----------------------------------------------------------------- | --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| at `check the draft`                                              | the draft as it was                     | fix what it names, then rerun                                                                                                                                                                                                                                  | checks again, before an owner is asked                                                                                  |
| at the check of the tap's key, or at signing                      | the draft as it was                     | if a secret is wrong, set the [tap's](#the-taps-deploy-key) or the [updater's](#the-updaters-key) again, then rerun; if the cause is in the tag's own code, such as a changed host key, no rerun helps: see [When a rerun can't work](#when-a-rerun-cant-work) | signs, attaches, publishes, and pushes the cask                                                                         |
| while attaching, with only Linux files on the draft               | those files                             | rerun                                                                                                                                                                                                                                                          | signs, attaches the rest, publishes, and pushes the cask                                                                |
| while attaching, with some of the seven signed files on the draft | those files                             | from the tag's checkout, run `scripts/release/publish-release.sh v0.8.0`, which only reads and names the command that deletes them; run that command; then rerun                                                                                               | signs again, attaches, publishes, and pushes the cask; without the deletion it refuses before it signs                  |
| after attaching, with the release still a draft                   | a full draft                            | rerun, or publish from the terminal                                                                                                                                                                                                                            | doesn't sign: takes the attached signatures, compares every file with this run's builds, publishes, and pushes the cask |
| after publishing                                                  | the published release, without its cask | rerun, or push the cask from the terminal                                                                                                                                                                                                                      | never touches the published files; only pushes the cask                                                                 |

If GitHub lists a file whose upload broke off, a rerun refuses before it signs. So after any failure while attaching, run `publish-release.sh v0.8.0` before you ask an owner again: it finds that too, and names the command.

The seven signed files are the Mac's four and the Windows three. One signing makes them together, `latest.json` carries both signatures, and signing again makes others, so never replace only one platform's. Nobody's updater sees a draft.

A rerun runs the tag's own workflow and scripts, and GitHub allows one for 30 days. When that can't work, [finish the release another way](#when-a-rerun-cant-work).

- **`sign and publish` was cancelled:** GitHub's documentation doesn't say whether `--failed` includes a cancelled job, so rerun that job by its ID, which it does describe. The table holds as after a failure, and the builds are kept:

  ```sh
  gh run view <run id> --repo Hexsis-LLC/orc-notes --json jobs --jq '.jobs[] | select(.name == "sign and publish") | .databaseId'
  gh run rerun --job <job id> --repo Hexsis-LLC/orc-notes
  ```

- **A build fails:** nothing was attached. When the cause is outside the code, such as a mirror that's down, rerun. When a Linux container check fails, the log names the image and the step.
- **The build needs a new commit:** the tag can't be moved, so release the next patch version: delete the draft with `gh release delete v0.8.0 --repo Hexsis-LLC/orc-notes --yes`, merge the fix with the new version, and start again from step 1. The unused tag stays.
- **`publish-release.sh` refuses the draft:** it names each file and its fix. For the Mac's or the Windows files the fix always replaces both platforms': delete the ones the draft holds, then rerun `sign and publish`, or sign once and attach both by hand with `publish-windows.sh` and `publish-macos.sh`. For a release published before every release needed every platform's files, `publish-linux.sh` and `publish-windows.sh` still add theirs and change nothing else. By hand, those scripts say only that they can't download a file whose upload broke off: run `publish-release.sh v0.8.0`, which names the command that deletes it.
- **A newer release is already out:** the older one is never published over it, and its cask never replaces the newer one. Release its changes as a version after the newest. If the older release was already published, only its cask is refused, and nothing is left to do. If two tags were approved so close together that the older one still became the latest, make the newer one the latest again with `gh release edit v<newer> --repo Hexsis-LLC/orc-notes --latest`.
- **Only the cask's push fails:** the release is already public, and the Mac app's own updater works. Homebrew still installs the version before, so rerun or push it from the terminal soon. Pushing the same cask twice changes nothing.
- **Don't rebuild after publishing.** A rebuild makes other bytes. `update-tap.sh` and `update-aur.sh` take the digests from the published release, so neither needs one.

Never replace a published release's files: people may have installed it. Release a new version instead.

### When a rerun can't work

The tag can't be moved, so a cause in its own workflow or scripts stops every rerun at the same step, each after another approval. A changed SSH host key of GitHub's is one: `update-tap.sh` at the tag pins the old one. After 30 days GitHub allows no rerun at all; if that is the only obstacle, start a new run on the tag, which wants [a draft without files](#a-new-run-on-a-draft-that-holds-files).

Otherwise finish the release from the terminal, in the tag's checkout. It uses your `gh` login, over HTTPS, and never the tap's deploy key. What works depends on how far the release came, which `scripts/release/publish-release.sh v0.8.0` shows without changing anything:

- **It's published:** push the cask with `update-tap.sh v0.8.0 --push`.
- **It's a draft that holds every platform's files:** run `publish-release.sh v0.8.0 --publish`, then `update-tap.sh v0.8.0 --push`.
- **It's a draft that lacks any of them,** such as after a stop at the check of the tap's key, which leaves it empty: neither command helps yet, since the first refuses a draft without every file, and the second a release that isn't published. With the owner's go, either [build it by hand](#build-a-release-by-hand), or fix the cause and release the next patch version, as "The build needs a new commit" [above](#if-a-step-fails) describes.

### A new run on a draft that holds files

A run publishes only the files it built. When someone starts a new run on a tag whose draft already holds some of the release's files, or all seven signed ones, `check the draft` refuses it before an owner is asked, and so does a rerun of that check until the files are gone. Neither the draft's files nor the new build's are published: two builds of one commit needn't be the same byte for byte, so the new run can't show that the draft's files are its own. Either:

- rerun the earlier run that attached them, which publishes the draft's files;
- publish the draft's files from the terminal with `publish-release.sh v0.8.0 --publish`;
- or delete them with the command it names and rerun the new run's failed job, which publishes the new build's.

What proves that the published files belong to the tag:

- **The run starts on the tag**, which can't be moved, and builds from its commit.
- **The scripts that attach them** compare each build's record with the tag's commit on GitHub, refuse a changed tree, and compare each file on the draft with the build's byte for byte. On a rerun that takes the attached signatures, they compare the archive, the installer, and the Linux files with this run's own builds.
- **`publish-release.sh`** checks every digest, and both signatures against `packaging/updater/update-key.pub`, before it publishes. The signatures show that the updater's key signed the Mac's and the Windows files for the release. From the terminal it has no build to compare with, so that the files came from the tag's commit, the Linux ones above all, rests on the scripts that attached them.

## Build a release by hand

The fallback, when GitHub's runners can't build, or when [no rerun can finish](#when-a-rerun-cant-work) a release. Every step is a script the workflow also runs. In [Cut a release](#cut-a-release), it replaces steps 3 to 5, and starts from what steps 1 and 2 leave: the tag on GitHub, and its draft with notes and no files. In place of the workflow, with the owner's go for this release and no job of its run still going, build and attach each platform from a checkout of the tag with nothing uncommitted, then publish. Build Windows first: the Mac signs both updates together, so `sign-updates.sh` refuses to go on without the Windows build.

If a run already attached files, `scripts/release/publish-release.sh v0.8.0` names the signed ones to delete first. Leave out the Linux step when the draft holds all four Linux files: another build's bytes can differ, and `publish-linux.sh` refuses those.

- **Windows**, in Git Bash on a Windows PC ([setup.md](../development/setup.md#build-on-windows)):

  ```sh
  scripts/release/build-windows.sh
  ```

  Copy the whole folder it writes, `target/release-bundle-windows`, to the same place in the Mac's checkout. It holds the build record `sign-updates.sh` checks.

- **macOS, and signing both**, on the owner's Mac, which holds the updater's key. It needs both Rust targets (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`):

  ```sh
  scripts/release/build-macos.sh
  scripts/release/sign-updates.sh target/release-bundle target/release-bundle-windows
  scripts/release/publish-windows.sh target/release-bundle-windows v0.8.0
  scripts/release/publish-macos.sh target/release-bundle v0.8.0
  ```

- **Linux**, on the owner's Arch machine with Docker, or with `build-linux-in-container.sh` in place of `build-linux.sh` on another Linux x86_64 machine:

  ```sh
  scripts/release/build-linux.sh
  scripts/release/publish-linux.sh target/release-bundle-linux v0.8.0
  ```

Then check the draft, publish it, and push the cask, from the tag's checkout on any of these machines. Both use your `gh` login, and neither needs a build folder or the tap's key. The first and the third command change nothing: they show whether the next one can go ahead.

```sh
scripts/release/publish-release.sh v0.8.0
scripts/release/publish-release.sh v0.8.0 --publish
scripts/release/update-tap.sh v0.8.0
scripts/release/update-tap.sh v0.8.0 --push
```

## Later: signing and notarisation

Releases will be signed with an Apple Developer ID and notarised later. That replaces the ad-hoc identity (`-`) the build uses today and adds Apple's notarisation step, so the first-open steps in [install.md](install.md) go away.
