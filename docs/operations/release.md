# Release Orc Notes

How a release is built, checked, and published from the owner's Mac, the owner's Arch Linux machine, and a Windows machine, the updater's key it signs with, the AUR account, and what must be true before the first one. Read this before you change `scripts/release/`, `crates/release-tools/`, or `packaging/`, and before you cut a release.

Each release is one bundle at one version (the desktop app, the `orcnotes` CLI, and the skill), published as one GitHub Release:

- for macOS, installed through the Homebrew cask `orc-notes` in `Hexsis-LLC/homebrew-tap` ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap));
- for Arch Linux on x86_64, from the version after 0.3.0, installed as the package `orc-notes-bin` from the PKGBUILD in `packaging/aur/orc-notes-bin/`, and from the AUR once the owner has an account there ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur), [ADR 0014](../adr/0014-linux-release.md));
- for Debian and Ubuntu, and Fedora and RHEL, on x86_64, from 0.4.0, as a `.deb` and an `.rpm` of the package `orc-notes`, attached to the release and installed with `apt` or `dnf` ([decision](../product-decisions.md#release-deb-and-rpm-packages-as-downloads-from-each-github-release), [ADR 0020](../adr/0020-deb-and-rpm-packages.md));
- for Windows 10 and 11 on x86_64, from 0.8.0, as an installer attached to the release ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux), [ADR 0032](../adr/0032-windows-release.md)).

CI runs `task check` on pull requests and on pushes to `main` ([setup.md](../development/setup.md#continuous-integration)); releases don't use it. The owner's Mac builds the Mac files and makes the draft release, the owner's Arch machine builds the Linux files and a Windows machine builds the installer, each attached to it, and only then does the Mac publish it: every release is published with its Linux and Windows files ([decision](../product-decisions.md#publish-each-release-only-with-its-linux-files)). The owner's own `gh` login uploads everything and pushes the cask. Releases are unsigned for now: [install.md](install.md) says what people see. The first release, [0.3.0](https://github.com/Hexsis-LLC/orc-notes/releases/tag/v0.3.0), was published for macOS on 2026-11-30.

## The parts

| Part                                                    | What it does                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `scripts/release/build-macos.sh`                        | Builds the universal app with the CLI inside it, ad-hoc signed and marked as a release build, signs the update with the owner's key, checks everything, and writes the release's files and a build record to `target/release-bundle/`.                                                                                                                                                                                                   |
| `scripts/release/publish-release.sh`                    | Uploads the build as a draft GitHub Release; with `--publish`, checks the draft's files, which must include the four Linux files and the two Windows files, and makes it the latest release.                                                                                                                                                                                                                                             |
| `scripts/release/update-tap.sh`                         | Shows, or with `--push` commits and pushes, the rendered cask in the tap.                                                                                                                                                                                                                                                                                                                                                                |
| `scripts/release/dry-run.sh`                            | Builds with a throwaway key, then runs `try-cask.sh`. Publishes nothing.                                                                                                                                                                                                                                                                                                                                                                 |
| `scripts/release/try-cask.sh`                           | Installs a dry run's cask from a throwaway local tap into a temporary app folder, checks where Homebrew put the app and the CLI link, and uninstalls it.                                                                                                                                                                                                                                                                                 |
| `scripts/release/build-linux.sh`                        | On the owner's Arch machine: builds the app and the CLI, marked as a release build, checks them and the package's `depends`, and writes the Linux tarball, the `.deb` and the `.rpm` made from the same files, their checksum file, the rendered PKGBUILD and `.SRCINFO`, and a build record to `target/release-bundle-linux/`. Before the build record, it checks the `.deb` and the `.rpm` in containers with `try-linux-packages.sh`. |
| `scripts/release/try-linux-packages.sh`                 | Installs the `.deb` and the `.rpm` in clean Docker containers of Debian 12 and 13, Ubuntu 22.04 and 24.04, Fedora 41 and the newest Fedora, and AlmaLinux 10, and checks each with `linux-package-check.sh`. `build-linux.sh` runs it on every build; it can also be run alone on a build's folder.                                                                                                                                      |
| `scripts/release/linux-package-check.sh`                | Runs inside each container: installs the package with its own package manager, checks its libraries (`ldd -r`), its desktop file, `orcnotes --version` and `orcnotes update`'s advice, installs a copy one release higher over it, and removes it, keeping the data folder.                                                                                                                                                              |
| `scripts/release/publish-linux.sh`                      | Attaches the Linux tarball, the `.deb`, the `.rpm`, and `SHA256SUMS-linux-x86_64` to the tag's draft release, and checks each upload byte for byte. It can also attach to a published release, but only for releases from before every release required its Linux files.                                                                                                                                                                 |
| `scripts/release/build-windows.sh`                      | In Git Bash on Windows x86_64: builds the app and the CLI into one installer, checks them, and writes it, its checksum file, and a build record to `target/release-bundle-windows/`. `RELEASE_DRY_RUN=1` makes a dry run, which `publish-windows.sh` refuses. It installs nothing on the machine and publishes nothing.                                                                                                                  |
| `scripts/release/publish-windows.sh`                    | Attaches the installer and `SHA256SUMS-windows-x86_64` to the tag's release, as `publish-linux.sh` does. It needs no Windows.                                                                                                                                                                                                                                                                                                            |
| `scripts/release/attach-files.sh`                       | The steps `publish-linux.sh` and `publish-windows.sh` share. Neither a person nor an agent runs it by itself.                                                                                                                                                                                                                                                                                                                            |
| `scripts/release/update-aur.sh`                         | Shows the rendered PKGBUILD and `.SRCINFO`; with `--write`, copies them into `packaging/aur/orc-notes-bin/`; with `--push`, commits and pushes them to the AUR.                                                                                                                                                                                                                                                                          |
| `scripts/release/dry-run-linux.sh`                      | Builds everything the Linux release would, unmarked, checking the `.deb` and the `.rpm` in containers, and builds the Arch package from the local tarball with plain `makepkg`. Installs nothing on the machine and publishes nothing.                                                                                                                                                                                                   |
| `crates/release-tools`                                  | The workspace version, the updater manifest (`latest.json`), the cask, the PKGBUILD and `.SRCINFO`, the `.deb` and the `.rpm` with their dependencies read from the binaries, and the update-signature check; it also tests the scripts above with stand-in `gh`, `brew`, `docker`, and build tools. All of it runs in `task check`.                                                                                                     |
| `packaging/homebrew/orc-notes.rb.in`                    | The cask template. Only `{{version}}` and `{{sha256}}` change per release; change anything else here, in a reviewed pull request, never in the tap.                                                                                                                                                                                                                                                                                      |
| `packaging/updater/update-key.pub`                      | The updater's public key, which the app embeds. Not secret.                                                                                                                                                                                                                                                                                                                                                                              |
| `packaging/aur/PKGBUILD.in`, `packaging/aur/SRCINFO.in` | The AUR package's templates. As with the cask, only `{{version}}` and `{{sha256}}` change per release. Their `depends` is checked against the libraries the binaries link.                                                                                                                                                                                                                                                               |
| `packaging/aur/orc-notes-bin/`                          | The newest release's rendered PKGBUILD and `.SRCINFO`, committed after each release, which people install from with `makepkg -si`.                                                                                                                                                                                                                                                                                                       |
| `packaging/deb/control.in`, `packaging/deb/shlibs`      | The `.deb`'s control template, where `{{version}}`, `{{release}}`, `{{installed_size}}`, and `{{depends}}` change per build, and the reviewed table of the Debian package each linked library comes from. The build refuses a library the table doesn't map and an entry no binary links. The `.rpm`'s metadata is in `crates/release-tools/src/linux_package.rs`, and it requires each linked library by its soname.                    |
| `packaging/linux/com.hexsis.orcnotes.desktop`           | The desktop file the package installs, which also registers the two link schemes the app opens.                                                                                                                                                                                                                                                                                                                                          |

### What one release publishes

- `Orc.Notes_<version>_universal.app.tar.gz`: the app, Apple silicon and Intel in one bundle, which both the cask and the updater download;
- `Orc.Notes_<version>_universal.app.tar.gz.sig`: its update signature;
- `latest.json`: the updater's manifest, listing the archive and signature for `darwin-aarch64` and `darwin-x86_64` (and their `-app` forms), which the app reads from `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/latest.json`;
- `SHA256SUMS`, for the Mac's files;
- `Orc.Notes_<version>_linux_x86_64.tar.gz`: the Linux app and CLI, the desktop file, the icons, and the licence, under one folder, `orc-notes-<version>/`;
- `orc-notes_amd64.deb` and `orc-notes.x86_64.rpm`: the same app and CLI, the desktop file, the icons, and the licence, for Debian and Ubuntu and for Fedora and RHEL. Their names carry no version, so `releases/latest/download/<name>`, which `orcnotes update`'s advice names, always gives the newest release's;
- `SHA256SUMS-linux-x86_64`, for the tarball, the `.deb`, and the `.rpm`, beside the Mac's `SHA256SUMS`, which is never rewritten;
- `orc-notes_x64-setup.exe`: the Windows installer, with the app and the CLI. Its name carries no version either, for the same reason as the `.deb`'s;
- `SHA256SUMS-windows-x86_64`, for the installer;
- in the tap, `Casks/orc-notes.rb` with the new version and the archive's SHA-256;
- and, in this repository, `packaging/aur/orc-notes-bin/` with the PKGBUILD and `.SRCINFO` for the Linux tarball's SHA-256.

`latest.json` lists only the `darwin` keys, so no Linux copy could ever find an update there: on Linux the package manager updates Orc Notes, and on Windows the person runs the newest installer. The builds also write `orc-notes.rb` (the rendered cask), `aur/` (the rendered PKGBUILD and `.SRCINFO`), and `build-info` (the platform, the commit, whether the tree was clean, and whether it was a dry run) beside them. None of these is uploaded.

### What the scripts refuse

`build-macos.sh` stops, writing nothing to publish, when:

- `TAURI_SIGNING_PRIVATE_KEY` or its password is set in the shell (name the key's files instead, below);
- the updater's private key or its password file is missing or unreadable;
- for a release, not a dry run: the working tree has uncommitted changes, or the public key isn't `packaging/updater/update-key.pub`;
- the app's `productName` or the CLI's binary isn't the name the release expects;
- the app or the CLI inside it isn't universal, the app's ad-hoc signature doesn't verify, or the CLI reports another version;
- the update signature doesn't verify with the public key, which would leave every installed app unable to update;
- the cask template lacks a placeholder or holds an unknown one.

`publish-release.sh` stops, uploading nothing, when the build is a dry run, was built from a changed tree, or has no build record; when the tag isn't `v` plus the built version; when `gh` isn't logged in; when `Hexsis-LLC/orc-notes` is private, since installed apps couldn't download the release; when the tag isn't on GitHub, or points at another commit than the build; when a draft for the tag holds other files; or when the tag's release is already published with other files. `--publish` stops when there's no draft, or the draft lacks a file, holds an extra one, or has other `SHA256SUMS`. The draft must also hold the four Linux files and the two Windows files: a draft lacking any of them, the Mac's files alone included, is refused, naming the ones it lacks and the scripts that build and attach them, and so is a tarball, `.deb`, `.rpm`, or installer whose digest isn't the one its checksum file gives. There is no way to publish without them. A rerun on a published release still compares only `SHA256SUMS`.

`update-tap.sh` stops when the cask still holds a placeholder, `gh` isn't logged in, or the tap doesn't exist, naming the command that creates it.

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

`publish-linux.sh` stops, uploading nothing, when:

- the build isn't a Linux build, is a dry run, was built from a changed tree, or has no build record, or its checksum file doesn't give the tarball's, the `.deb`'s, or the `.rpm`'s digest;
- the tag isn't `v` plus the built version, or isn't on GitHub at the built commit;
- `gh` isn't logged in, or the repository is private;
- the tag has no release, naming the Mac's `publish-release.sh`, which makes it;
- the release already holds a Linux file with other bytes: for a draft it names `gh release delete-asset`; for a published release it says to release a new version.

It never creates or edits a release, and never replaces or deletes a file. It uploads only what's missing, then downloads each upload back and compares it with the build's, and a rerun with the same files changes nothing.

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

`publish-windows.sh` stops as `publish-linux.sh` does, for a Windows build and its two files. Both take their steps from `attach-files.sh`.

`update-aur.sh` stops, in every mode, unless the tag's release is published, holds the Linux tarball, and its `SHA256SUMS-linux-x86_64` gives the PKGBUILD's digest. When the digest differs, it gives the commands that render both files from the published digest. `--write` and `--push` also refuse to replace a newer version's files, and `--write` writes only into a checkout of Orc Notes. `--push` refuses without SSH access to the AUR, naming [the account setup](#set-up-the-aur-account).

## The updater's key

The updater only installs an update signed with the key whose public half the app embeds. The owner made the key on their Mac:

| File                                       | What it is                                                       |
| ------------------------------------------ | ---------------------------------------------------------------- |
| `~/.orcnotes-release/updater.key`          | The private key. Secret.                                         |
| `~/.orcnotes-release/updater.key.password` | Its password. Secret.                                            |
| `~/.orcnotes-release/updater.key.pub`      | The public key, committed as `packaging/updater/update-key.pub`. |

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

## Set up the AUR account

Until the owner has an AUR account, `orc-notes-bin` isn't on the AUR: people install it with `makepkg -si` from `packaging/aur/orc-notes-bin/` ([install.md](install.md#arch-linux)), and nobody runs `update-aur.sh --push`. When the owner gives the go to publish it there:

1. The owner registers at [aur.archlinux.org](https://aur.archlinux.org/register) and adds the public half of an SSH key to the account's **My Account > SSH Public Key**.
2. On the Arch machine, check that the key reaches the AUR:

   ```sh
   ssh aur@aur.archlinux.org help
   ```

3. Push the newest published release's files, from its Linux build:

   ```sh
   scripts/release/update-aur.sh target/release-bundle-linux
   scripts/release/update-aur.sh target/release-bundle-linux --push
   ```

   The first push creates the package `orc-notes-bin` on the AUR.

4. In a reviewed pull request, set `ON_AUR` in `crates/orcnotes-core/src/updates.rs` to `true`, so `orcnotes update` and Settings give `yay -Syu orc-notes-bin`, and update [install.md](install.md#arch-linux) to lead with `yay -S orc-notes-bin`. The next release ships it.

From then on each release pushes its PKGBUILD to the AUR after [Cut a release](#cut-a-release)'s last step.

## Cut a release

The orchestrator runs these with the owner's go: the Mac's steps on the owner's Mac, and the Linux steps on the owner's Arch machine, each from a checkout of the tag with nothing uncommitted. `0.4.0` stands for the version in the root `Cargo.toml`; each release first sets it, and updates the lock file with `cargo update --workspace`, in a reviewed pull request.

1. On the Mac, tag the commit and push the tag:

   ```sh
   git switch main && git pull --ff-only
   git tag v0.4.0
   git push origin v0.4.0
   ```

2. On the Mac, build, and upload a draft:

   ```sh
   scripts/release/build-macos.sh
   scripts/release/publish-release.sh target/release-bundle v0.4.0
   ```

3. On the Arch machine, build at the tag, which checks the `.deb` and the `.rpm` in containers and needs Docker, and attach the Linux files to the draft:

   ```sh
   git fetch origin --tags && git switch --detach v0.4.0
   scripts/release/build-linux.sh
   scripts/release/publish-linux.sh target/release-bundle-linux v0.4.0
   ```

   On Windows x86_64, in Git Bash, build the installer at the tag and attach it too:

   ```sh
   git fetch origin --tags && git switch --detach v0.4.0
   scripts/release/build-windows.sh
   scripts/release/publish-windows.sh target/release-bundle-windows v0.4.0
   ```

4. On the Mac, once step 3 has attached the Linux and the Windows files, look at the draft on GitHub, then publish it. `--publish` checks the Mac's files, the four Linux files, and the two Windows files, and refuses while any is missing:

   ```sh
   scripts/release/publish-release.sh target/release-bundle v0.4.0 --publish
   ```

5. On the Mac, push the cask:

   ```sh
   scripts/release/update-tap.sh target/release-bundle/orc-notes.rb
   scripts/release/update-tap.sh target/release-bundle/orc-notes.rb --push
   ```

6. On the Arch machine, write the release's PKGBUILD and `.SRCINFO` into a branch from `main`, and merge them in a reviewed pull request:

   ```sh
   git switch -c release/aur-v0.4.0 origin/main
   scripts/release/update-aur.sh target/release-bundle-linux --write
   ```

   They must be on `main` before anyone installs or updates the Linux release, because `makepkg -si`, and `orcnotes update`'s advice, build from `main`'s PKGBUILD. Once the package is on the AUR, also run `scripts/release/update-aur.sh target/release-bundle-linux --push`.

7. Check the published release, headless and with test data. The orchestrator, or a delegate on the machine, runs these, opens nothing on the desktop, installs nothing on the machine, and records what each check showed in the session log. The owner runs none of them, and the release doesn't wait on them ([decision](../product-decisions.md#let-agents-run-every-check-headless-never-the-owner)).
   - In a temporary folder, download the release's files with `gh release download v0.4.0 --repo Hexsis-LLC/orc-notes`, and check each against `SHA256SUMS`, `SHA256SUMS-linux-x86_64`, and `SHA256SUMS-windows-x86_64` with `shasum -a 256 -c`.
   - Unpack the Mac's app archive and the Linux tarball there, and run each build's `orcnotes --version` with `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and, on Linux, the XDG folders set to temporary folders, as [setup.md](../development/setup.md#develop-on-linux) says.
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

   - On the Arch machine, build the package from a temporary copy of `main`'s `packaging/aur/orc-notes-bin/` with plain `makepkg`, which downloads the published tarball, checks its digest, and installs nothing. The build already installed the `.deb` and the `.rpm` in clean containers in step 3.

   The owner installs a release on their own machines when they choose, as [install.md](install.md) says; that's using it, not a check the release waits on.

### If a step fails

- **The build fails:** nothing was published; fix the cause and build again. The tag can stay.
- **The upload fails, or the draft is wrong:** delete the draft with `gh release delete v0.4.0 --repo Hexsis-LLC/orc-notes --yes` (the tag stays), fix the cause, and upload again. Nobody's updater sees a draft.
- **The Linux build fails:** nothing was attached. When a container check fails, the build names the image and the step. A distribution's mirror that's down fails the install step: wait, then run step 3 again. If the fix needs a new commit, merge it to `main`, then delete the draft and the tag and start again from step 1, as [The build needs a new commit](#if-a-step-fails) below says; the same tag is made again at the new commit. Otherwise, fix the cause on the Arch machine (for example, a missing pacman package) and run step 3 again; the tag and the draft stay.
- **A Linux upload fails, or the draft holds a wrong Linux file:** run `publish-linux.sh` again, which uploads only what's missing. If it refuses a draft's Linux file, delete that file with the `gh release delete-asset` command it gives, and run it again.
- **The Windows build or its upload fails:** as for Linux: nothing half-made is attached; fix the cause and run the script that failed again.
- **The build needs a new commit:** delete the draft, then the tag (`git push origin :refs/tags/v0.4.0` and `git tag -d v0.4.0`), and start again from step 1. On the Arch machine, delete the tag too, with `git tag -d v0.4.0`.
- **The Linux or Windows files aren't attached yet:** the draft waits for them. `--publish` refuses until step 3 has attached all six; nobody's updater sees a draft meanwhile. For a release published before every release required its Linux files, `publish-linux.sh` still adds them to the published release and changes nothing else.
- **The tap push fails:** fix the cause and push again; the published release stays as it is, and pushing the same cask twice changes nothing.
- **Don't rebuild after publishing.** A rebuild makes a new archive with a new digest, which `update-tap.sh` refuses, since the cask must name the published archive. If `target/release-bundle/orc-notes.rb` is from another build, render it from the published release with the command the refusal gives, which reads the digest from the release's `SHA256SUMS`. The same holds on Linux: `update-aur.sh` refuses a PKGBUILD from another build, and its refusal gives the commands that render it from the published `SHA256SUMS-linux-x86_64`.

Never replace a published release's files: people may have installed it. Release a new version instead.

## Later: signing and notarisation

Releases will be signed with an Apple Developer ID and notarised later. That replaces the ad-hoc identity (`-`) the build uses today and adds Apple's notarisation step, so the first-open steps in [install.md](install.md) go away.
