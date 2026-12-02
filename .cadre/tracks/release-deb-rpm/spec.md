# Specification: Release Orc Notes as .deb and .rpm packages

- Track: `release-deb-rpm`
- Type: `feature`
- Revision: 3
- Status: proposed

## Goal and scope

Each GitHub Release gains a Debian/Ubuntu package (`.deb`) and a Fedora/RHEL package (`.rpm`) of Orc Notes, beside the macOS app and the Arch Linux tarball. Each package holds the desktop app and the `orcnotes` CLI at the release's version, as `orc-notes-bin` does on Arch, and is built from the same Linux build on the owner's Arch machine, from the same binaries, byte for byte, as the tarball.

The owner decided on 2026-11-30, relayed by the orchestrator:

- `.deb` and `.rpm` come after the Arch release, which shipped as 0.3.1 and closed on 2026-12-01.
- "Download first, own repos later": the packages are files attached to each GitHub Release, with their checksums. No apt or dnf repository, no signing key, no PPA or COPR yet.
- One package per format holds both the app and the CLI, as on Arch.

In scope:

- building both packages in the Linux release build, with their dependencies named exactly and checked against the binaries;
- telling the binaries which family of system they run on, so `orcnotes update`, Settings, the setup prompt, and every install advice give that system's commands;
- attaching both packages and their checksums to the release, in the dry run and in the release itself;
- the docs (`install.md`, `release.md`, `setup.md`), the owner's decisions, and an ADR;
- checking both packages in clean containers, which every Linux build runs, on the owner's Arch laptop;
- a final manual check on a real Debian, Ubuntu, or Fedora desktop, for the owner to make or waive.

Out of scope:

- an apt or dnf repository, signing keys, a PPA, COPR, Flathub, Snap, or AppImage;
- architectures other than x86_64;
- RHEL 9 and its rebuilds, which have no WebKitGTK 4.1, and openSUSE, whose package manager is zypper;
- cutting a release: the next release the owner cuts carries the packages, following the new steps in `release.md`;
- the README's install section for the two packages, which goes straight to `main` after the release that ships them, under the owner's README rule, in a separate brief;
- any change to the Arch package, its tarball's file list, or macOS.

## Functional Requirements

- FR-001: **The decisions and the ADR.** `docs/product-decisions.md` gains three entries, recorded with the `docs-governance` skill:
  - "Release .deb and .rpm packages as downloads from each GitHub Release", dated 2026-11-30, quoting the owner's three choices above, and the Maintainer the owner chose on 2026-12-01, "Hexsis Limited <no-reply@hexsis.com>";
  - "Require Docker to build the .deb and .rpm", dated 2026-12-01, quoting the owner's answer "Yes, require Docker": the Linux release build checks both packages in containers (FR-010), so the Linux build machine needs Docker, usable without `sudo`. It narrows "Docker for the server only" in the decision "Build the sync service in Rust, sharing the core", which gains a dated Changed note.
  - "Publish each release only with its Linux files", dated 2026-12-02, quoting the owner's answer "Always require Linux": `publish-release.sh --publish` publishes a release only when the Mac's files and all four Linux files are on the draft, so the `.deb`'s and the `.rpm`'s `latest/download` advice never points at a release without them. The earlier text that let the Mac publish alone gains a dated Changed note.

  Each links this track and says which earlier decisions it narrows, and those entries gain dated Changed notes. The agreement search covers every doc that says other Linux distributions come later or that Docker is for the sync service only. A new ADR, `docs/adr/0020-deb-and-rpm-packages.md`, records the choices in FR-002, FR-004, FR-005, FR-006, FR-007, and FR-010 with the options considered, and is listed in `docs/adr/README.md`; if `main` has taken 0020 by merge time, it is renumbered at the merge. ADR 0014 gains a dated amendment note linking it.
- FR-002: **How the packages are built.** `crates/release-tools` builds both packages from the folder `build-linux.sh` stages for the tarball, so the binaries, desktop file, icons, and licence are the tarball's bytes:
  - the `.deb` is written by release-tools itself (an `ar` archive of `debian-binary`, `control.tar.gz`, and `data.tar.gz`), and the `.rpm` with the `rpm` crate, so the build needs no `dpkg`, `rpmbuild`, Tauri bundle, or new tool on the Arch machine;
  - both are reproducible: the same commit gives the same bytes, with every file owned by root and timed at the commit's time;
  - neither runs a maintainer script; Debian's and Fedora's triggers refresh the desktop and icon caches;
  - the binaries are installed as built, never stripped.

  The ADR records why this beats Tauri's bundler, `cargo-deb` and `cargo-generate-rpm`, and nfpm.
- FR-003: **What each package installs.** Both packages are named `orc-notes`, version `<version>` and release `1` (`<version>-1` in Debian's form), for x86_64 (`amd64` in Debian's), with the maintainer `Hexsis Limited <no-reply@hexsis.com>` (the `.deb`'s `Maintainer`, the `.rpm`'s `Packager`, and `Hexsis Limited` as its `Vendor`). Each installs exactly:
  - `/usr/bin/orc-notes`, the app, and `/usr/bin/orcnotes`, the CLI;
  - `/usr/share/applications/com.hexsis.orcnotes.desktop`, the same file as the tarball's, with `Exec=orc-notes %u` and handlers for the two link schemes the app opens;
  - the icon as `com.hexsis.orcnotes.png` under `/usr/share/icons/hicolor/` at 32, 128, 256, and 512 pixels;
  - the licence: `/usr/share/doc/orc-notes/copyright` in the `.deb`, and `/usr/share/licenses/orc-notes/LICENSE`, marked as the licence, in the `.rpm`, which also owns the folder `/usr/share/licenses/orc-notes`, so removing it leaves no empty folder behind.

  They write nothing into a home folder. Removing a package keeps `~/.local/share/com.hexsis.orcnotes`.
- FR-004: **Dependencies, named exactly and proved.** The build reads every library both binaries link (`NEEDED`) and the glibc symbol versions they require, ignoring weak references:
  - the `.rpm` requires each linked library by its soname capability (such as `libwebkit2gtk-4.1.so.0()(64bit)`), each glibc symbol version it requires (such as `libc.so.6(GLIBC_2.34)(64bit)`), and the reviewed extras `xdg-utils` and `hicolor-icon-theme`, as rpm's own dependency generator would;
  - the `.deb` depends on the packages a reviewed table in `packaging/deb/` maps each linked soname to, with `t64` alternatives where Ubuntu 24.04 renamed a package (such as `libgtk-3-0t64 | libgtk-3-0`), `libc6 (>= <the newest glibc version required>)`, and the same reviewed extras;
  - the build refuses a linked soname the table doesn't map, and a table entry the binaries don't link, naming the soname and the file to change in a reviewed pull request;
  - the tray speaks StatusNotifierItem over D-Bus itself (`linux-ksni`), so the packages need `libdbus-1` (linked) and no appindicator library.
- FR-005: **The minimum systems.** The packages support Debian 12, Ubuntu 22.04 LTS, Fedora 41, and RHEL 10 and its rebuilds, such as AlmaLinux 10, with EPEL and CRB enabled, which carry WebKitGTK 4.1; each newer release of those is supported too. Fedora's Atomic variants (Silverblue, Kinoite, Bazzite), which install with rpm-ostree rather than dnf, aren't supported yet. The oldest glibc among them, Ubuntu 22.04's 2.35, is the floor: the build refuses binaries that require a newer glibc symbol version, naming the version, the symbol's library, and the floor. A strong `GLIBC_ABI_*` marker counts as the glibc version that introduced it (`GLIBC_ABI_DT_RELR` as 2.36), and a strong `GLIBC_*` name the build can't place is refused, naming it and the table to extend. Today's binaries require at most `GLIBC_2.34`; their one `GLIBC_2.39` reference is weak.
- FR-006: **The release's files.** Each release gains `orc-notes_amd64.deb` and `orc-notes.x86_64.rpm`. Their names carry no version, so `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/<name>` always gives the newest release's package, which the update advice in FR-007 relies on; the version is in each package's metadata. `SHA256SUMS-linux-x86_64` lists the tarball, the `.deb`, and the `.rpm`, one line each. The Mac's `SHA256SUMS` and `latest.json` don't change.
- FR-007: **Which package the binaries are in.** The binaries are the same in all three Linux packages, so the core decides at run time which family of system it runs on, by reading `/etc/os-release`, or `/usr/lib/os-release` when that is missing, and matching `ID`, then each word of `ID_LIKE`:
  - `arch` gives the Arch package, with today's advice: the PKGBUILD rebuild while `orc-notes-bin` isn't on the AUR, then `yay -Syu orc-notes-bin`;
  - `debian` or `ubuntu` gives the `.deb`, with the commands `cd "$(mktemp -d)"`, `wget https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_amd64.deb`, then `sudo apt install ./orc-notes_amd64.deb`;
  - `fedora` or `rhel` gives the `.rpm`, with `sudo dnf install https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes.x86_64.rpm`. Where `rhel` matched, rather than Fedora itself, `UPDATES_FROM_PACKAGE_MANAGER`'s message, not its `details.commands`, adds one sentence that EPEL and CRB must be enabled first, pointing at `install.md`;
  - a Fedora Atomic system, which has `/run/ostree-booted`, gets the release page, as below, since dnf doesn't install packages there;
  - anything else, or no readable file, gives the one command `xdg-open https://github.com/Hexsis-LLC/orc-notes/releases/latest`, and the message says to download the package for the system from that page.

  Every place that gives Linux advice takes it from the core's one function for the detected family: `orcnotes update` and `orcnotes update checks` (`UPDATES_FROM_PACKAGE_MANAGER`, its message and `details.commands`), Settings' commands and Copy, the app's update refusals, `NOT_INSTALLED_CLI`, `SKILL_NEWER_THAN_CLI` and the skill gate's advice, and the setup prompt's install step, whose Linux text (`setup_prompt::install_cli`, from `desktop-layout-linux` FR-025) names the detected family's package and commands in place of the Arch package's. `orcnotes update` still reads and writes nothing first. Debug builds read the file `ORCNOTES_TEST_OS_RELEASE` names in place of `/etc/os-release`, and check the file `ORCNOTES_TEST_OSTREE_BOOTED` names in place of `/run/ostree-booted`, so tests pin each family; release builds ignore both. The skill describes each family's commands.
- FR-008: **Building them in the release.** `scripts/release/build-linux.sh` builds the `.deb` and the `.rpm` after the tarball, from the same staged files, then runs FR-010's container check on them. It refuses, writing nothing to publish, when a check in FR-004 or FR-005 fails, a package's file list differs from FR-003's, or the container check fails. It writes both packages beside the tarball, adds them to `SHA256SUMS-linux-x86_64`, and records nothing new in `build-info`. Beyond the tools and Arch packages it needs today, it needs Docker (FR-001), and its preflight refuses before building anything when Docker isn't on `PATH` or its daemon can't be reached without `sudo`, naming the fix.
- FR-009: **Publishing them.** `scripts/release/publish-linux.sh` attaches the tarball, `orc-notes_amd64.deb`, `orc-notes.x86_64.rpm`, and `SHA256SUMS-linux-x86_64`, with today's rules: it checks that the checksum file gives each file's digest, never creates a release, never replaces or deletes a file, uploads only what's missing, checks each upload byte for byte, and changes nothing on a rerun. `publish-release.sh --publish` publishes only when the draft holds the Mac's files and all four Linux files, whose digests are the ones `SHA256SUMS-linux-x86_64` gives (the owner's "Always require Linux", 2026-12-02): a draft with the Mac's files alone, or with some of the Linux files, is refused, naming `publish-linux.sh` and the Linux build steps, and so is a Linux file whose digest disagrees. There is no flag or path that publishes without them. `publish-linux.sh` can still attach to a published release, but only for releases from before this rule. `update-aur.sh` keeps reading the tarball's digest from the three-line checksum file.
- FR-010: **Checking them in containers.** A new script, `scripts/release/try-linux-packages.sh <out dir>`, which `build-linux.sh` runs for every build, a release or a dry run, installs each package in clean containers with Docker on the owner's Arch machine: Debian 12, Debian 13, Ubuntu 22.04, Ubuntu 24.04, Fedora 41, the newest Fedora, and AlmaLinux 10 with EPEL and CRB. In each it checks that:
  - the package manager installs the package and pulls in every dependency, with the advice's own command run on the local file (`apt install ./…` or `dnf install …`), with nothing installed by hand first except what the check itself uses;
  - `orcnotes --version` prints the build's version;
  - `ldd -r` finds every library and symbol of both binaries;
  - `desktop-file-validate` accepts the installed desktop file, and its `Exec` and `MimeType` are FR-003's;
  - `orcnotes update` exits 1 with `UPDATES_FROM_PACKAGE_MANAGER` and that family's commands in `details.commands`;
  - after a command that creates the data folder, removing the package (`apt remove`, then `apt purge`, or `dnf remove`) keeps `~/.local/share/com.hexsis.orcnotes`;
  - the same package renamed to a higher version installs over it with the advice's install command, run on the local file.

  It runs each container with `--rm`, as root inside the container, with no host folder mounted but the packages, read-only, and never starts the app's window. It refuses, naming the fix, when Docker isn't on `PATH` or its daemon can't be reached without `sudo`. It can also be run alone on a build's folder. `TRY_LINUX_IMAGES` may replace its list of images only in a dry run: `build-linux.sh` refuses it for a release, so a release is always checked on every supported system. With `RELEASE_KEEP_PACKAGES=1`, `dry-run-linux.sh` keeps the dry run's two unmarked packages for the manual check.
- FR-011: **Docs.**
  - `docs/operations/install.md` gains "Debian and Ubuntu" and "Fedora and RHEL" sections beside "Arch Linux": the supported releases, the install commands, what each package installs, the tray and window notes shared with Arch, updates, and removal, which keeps the data folder. It gives RHEL 10 its own commands to enable CRB and EPEL (through `subscription-manager` and EPEL's own package, linking EPEL's getting-started page), and AlmaLinux's and Rocky Linux's, and says Fedora's Atomic variants aren't supported yet.
  - `docs/operations/release.md` gains the two packages in its parts, its published files, its refusals, the Linux dry run with its container check, and Cut a release.
  - `docs/development/setup.md` says the Linux release build and its dry run need Docker, run without `sudo`, and gives Arch's commands to install it and add the user to the `docker` group for the owner to run.
  - `README.md` doesn't change in this track (see Out of scope).
  - `docs/qualification/linux-packages-<date>.md` records the container run's evidence.
  - `docs/README.md` lists the new docs, and says what the changed ones now cover.

## Non-Functional Requirements

- NFR-001: **The owner's machine and data are never touched.** No test, build, dry run, or agent run reads or writes `~/.local/share/com.hexsis.orcnotes`, `~/.claude`, `~/.local/bin`, or `~/.local/share/applications`, runs `sudo`, `pacman`, `apt`, `dnf`, or `makepkg -i` on the host, installs any package on the host, or touches the installed `orc-notes-bin`. Packages are installed only inside containers. Nothing opens a window on the host or takes a screenshot; the app's GUI is never launched on the host.
- NFR-002: **No new network traffic.** The app and the CLI read the os-release file, a local file, and make no network request at run time. The container check reaches the network only for the containers' images and their distributions' packages.
- NFR-003: **macOS and Arch are unchanged.** On macOS every behaviour, refusal, file, and test result is as before; the app's bytes change only by the fixed SvelteKit version that makes builds reproducible, which changes no behaviour. On a system whose `ID` or `ID_LIKE` is `arch`, every advice is today's text, the tarball holds the same files, and the PKGBUILD and `.SRCINFO` templates don't change.
- NFR-004: **Strict and actionable.** Every new refusal, in the CLI or a script, names the file, package, or command that fixes it, in backticks, following `.cadre/patterns/actionable-refusals.md`. No script falls back silently; nothing skips a check because a tool is missing.
- NFR-005: **Nothing published is replaced.** No script replaces or deletes a release file, or rewrites the Mac's `SHA256SUMS`.
- NFR-006: **One version and one build.** The `.deb`, the `.rpm`, the tarball, the app, the CLI, and the skill share the workspace version, from one run of `build-linux.sh`, and the build refuses a mismatch. The packages' binaries are the tarball's, byte for byte.
- NFR-007: **Tested.** The core's detection, every family's advice, the `.deb` and `.rpm` writers, the dependency and glibc checks, and every script change have Given/When/Then tests in `task check`, with stand-ins for `docker`, `gh`, and the build tools, so no test reaches Docker, GitHub, or a package manager. `task check` passes on this machine, on the owner's Mac, and in CI: a test that reads an ELF binary either builds its own ELF fixture or runs on Linux only.

## Acceptance Criteria

- AC-001: The three register entries, their Changed notes on the narrowed decisions, ADR 0020, its index row, and ADR 0014's amendment note exist, and the agreement search finds no current doc still saying only macOS and Arch are released, or that Docker is for the sync service only.
- AC-002: A dry run on the owner's Arch machine writes `orc-notes_amd64.deb` and `orc-notes.x86_64.rpm` beside the tarball, and `SHA256SUMS-linux-x86_64` lists all three with their digests. The `.deb`'s `Maintainer` and the `.rpm`'s `Packager` are `Hexsis Limited <no-reply@hexsis.com>`.
- AC-003: Each package's file list is exactly FR-003's, and its `orc-notes` and `orcnotes` are byte for byte the tarball's.
- AC-004: Two builds of one commit give byte-identical packages.
- AC-005: The `.deb`'s `Depends` and the `.rpm`'s `Requires` are FR-004's, and tests show the build refuses an unmapped soname, a stale table entry, and a strong glibc symbol version above 2.35, each naming its fix.
- AC-006: With `ORCNOTES_TEST_OS_RELEASE` pointing at Arch, Omarchy (`ID_LIKE=arch`), Debian, Ubuntu, Linux Mint (`ID_LIKE="ubuntu debian"`), Fedora, AlmaLinux (`ID_LIKE="rhel centos fedora"`), an unknown system, and a missing file, `orcnotes update --json` refuses with `UPDATES_FROM_PACKAGE_MANAGER` and exactly that family's `details.commands`, and the message lists them; on AlmaLinux the message also says EPEL and CRB must be enabled, and on Fedora it doesn't. With `ORCNOTES_TEST_OSTREE_BOOTED` naming an existing file on Fedora, the commands are the release page's.
- AC-007: Settings' update commands, the app's update refusals, `NOT_INSTALLED_CLI`, `SKILL_NEWER_THAN_CLI`, the skill gate, and the setup prompt's install step give the detected family's commands, shown by tests for at least the Debian and Fedora families.
- AC-008: `publish-linux.sh`'s tests show it attaches all four Linux files, refuses before any upload when the checksum file doesn't give a file's digest or the release holds a Linux file with other bytes, uploads only what's missing, and changes nothing on a rerun.
- AC-009: `publish-release.sh --publish`'s tests show it refuses a draft with the Mac's files alone and one with a partial Linux set, each naming `publish-linux.sh` and the Linux build, refuses a Linux file whose digest disagrees with `SHA256SUMS-linux-x86_64`, and publishes a draft with the Mac's files and all four Linux files; a mutation of the guard fails those tests.
- AC-010: `try-linux-packages.sh` passed every FR-010 check in all seven containers on the owner's Arch machine, run by `build-linux.sh` in a dry run, and the qualification record gives each container's image digest, each check's result, and the version installed; after review round 1's changes to the packages and the check, a fresh dry run passed again, recorded in a dated section of the same record. Tests with a stand-in `docker` show `build-linux.sh` refuses before building when Docker is missing or unreachable, refuses `TRY_LINUX_IMAGES` for a release, and writes nothing to publish when a container check fails.
- AC-011: `install.md`, `release.md`, and `setup.md` describe the two packages and Docker as FR-011 says, the README is unchanged, and every link and anchor they touch resolves.
- AC-012: `task check` passes on this machine and in CI on the pull request, and on the owner's Mac (the orchestrator's run before merging), and the pull request to `main` is open and not merged.
- AC-013: The owner checks a package on a real Debian, Ubuntu, or Fedora desktop, or waives it: the install, the launcher entry and icon, the window, the tray icon, an `orcnotes://` link, Settings' update commands, `orcnotes --version`, and the removal keeping the data folder.

## Dependencies

- `release-arch-linux` (completed): this track builds on its Linux build, tarball, publish script, update delivery, and refusals, and keeps every one of its constraints that applies, listed in `dependency-context.json`.
- External: Docker on the owner's Arch machine, usable without `sudo` (checked on 2026-12-01: it is), and network access for the containers' images and packages. Phase 7 needs a real Debian, Ubuntu, or Fedora desktop, or the owner's waiver.
- `desktop-layout-linux` (in progress, not a declared dependency): its FR-025, already on `main` at `997933d`, made the setup prompt's install step follow the delivery through `setup_prompt::install_cli`, naming the Arch package. This track changes only that function's Linux text, to the detected family's (FR-007).

## Additional Information

- **Found on 2026-12-01, read-only, on the owner's Arch machine:**
  - Arch has glibc 2.44, WebKitGTK 2.54.1, and GTK 3.24.52.
  - The installed 0.3.1 binaries link `libgdk-3`, `libgdk_pixbuf-2.0`, `libcairo`, `libgobject-2.0`, `libglib-2.0`, `libdbus-1`, `libwebkit2gtk-4.1`, `libgtk-3`, `libsoup-3.0`, `libgio-2.0`, `libjavascriptcoregtk-4.1`, `libgcc_s`, `libm`, `libc`, and `ld-linux-x86-64`; the CLI links only the last four.
  - The app's strong glibc needs go up to `GLIBC_2.34`. `pidfd_spawnp` and `pidfd_getpid` need `GLIBC_2.39`, but their version entry is marked weak, so an older glibc still loads it.
- **Found in containers on 2026-12-01:**
  - Debian 12 has glibc 2.36, WebKitGTK 4.1 2.50.6, and `libgtk-3-0`.
  - Ubuntu 22.04 has glibc 2.35 and WebKitGTK 4.1 2.50.4.
  - Ubuntu 24.04 has glibc 2.39, and renamed `libgtk-3-0` and `libglib2.0-0` to their `t64` forms, which provide the old names.
  - Fedora 41 has glibc 2.40 and dnf5, and Fedora 45, the newest, glibc 2.44.
  - AlmaLinux 9 has no WebKitGTK 4.1 or libsoup 3, even with EPEL.
  - AlmaLinux 10 has neither in its base repositories, and both once EPEL and CRB are enabled.
- **Choices this spec makes, for the ADR:**
  - The family comes from os-release at run time. Build-time knowledge can't work, because the three packages share one build's binaries. Asking the package database (`dpkg-query -S`, `rpm -qf`) would spawn a program and still gives no answer where no package is installed, as `NOT_INSTALLED_CLI` and the setup prompt need. A marker file installed by each package has the same gap.
  - The asset names carry no version, so the advice can name `releases/latest/download/` and works for every later release; the binaries can't know the newest version, because Linux checks for nothing.
  - `wget` is in Debian's and Ubuntu's standard installs; `curl` isn't always. `dnf install` takes a URL directly and upgrades an installed package.
  - A `mktemp -d` folder keeps another local user from planting the file apt then installs as root. apt prints a harmless notice that its sandbox user can't read that folder.
- **Risks.**
  - A future Rust or C dependency may raise the strong glibc need above 2.35. FR-005's check stops that release's build, which then needs an older build host.
  - A dependency missing on one supported release would show only in that release's container; FR-010 runs them all.
  - Unsigned packages: apt and dnf install a local or downloaded package without a signature, as both do today for command-line packages, and the checksums are the only integrity check until signing comes.
- **The owner's answers, 2026-12-01, relayed by the orchestrator:**
  1. The README: the install section for the two packages goes to `main` after the release that ships them, not in this track's pull request, under the rule "Push README changes straight to main"; the orchestrator briefs it separately.
  2. Docker: "Yes, require Docker". Building the `.deb` and the `.rpm` requires Docker, recorded as an owner decision (FR-001), so `build-linux.sh` runs the container check for every build (FR-008, FR-010).
  3. The maintainer: "Hexsis Limited <no-reply@hexsis.com>" in both packages (FR-003).
  4. The ADR is numbered 0020, since `main` holds 0019 (`docs/adr/0019-typed-sync-operations.md`); if 0020 is taken by merge time, it is renumbered at the merge.
- **Review round 1 of PR #88 (2026-12-02),** relayed by the orchestrator, who approved this revision under the owner's standing approval: 1 High (tests that read the test binary as ELF fail on the Mac), 2 Medium (RHEL's own EPEL and CRB commands, and the message's sentence for RHEL-like systems; and M1 below), and 12 Low. Revision 2 adds them to the spec and plan.
- **M1, answered by the owner on 2026-12-02, relayed by the orchestrator:** "Always require Linux". A release published from the Mac alone would make every Debian and Fedora advice (`latest/download/…`) fail until the Linux files were attached, so `publish-release.sh --publish` now requires all four Linux files (FR-001, FR-009, AC-009); revision 3.
- **Docker in the build is network-bound.** Each Linux build pulls seven images and their distributions' packages, which takes minutes and needs the network. A distribution's broken mirror fails the build; the refusal names the container and the step, and the build is run again once the mirror recovers.
- **References:** ADRs 0012, 0014, and 0019 (numbering only); `docs/operations/{release,install}.md`; `scripts/release/{build-linux,dry-run-linux,publish-linux,publish-release,update-aur}.sh`; `crates/orcnotes-core/src/{updates,setup_prompt,skill}.rs`; `crates/orcnotes/src/{skill.rs,commands/update.rs,commands/skills.rs}`; `apps/desktop/src-tauri/src/{updater,commands,ipc}.rs`; `skills/orcnotes/SKILL.md`; Debian Policy's binary package and control-field chapters, the `deb(5)` format, and the RPM v4 package format.

## Dependent-track impact

- `release-arch-linux` (completed): its scripts gain the two packages; its Arch advice, tarball, and PKGBUILD are unchanged (NFR-003).
- `sync-service` (in progress): no shared files beyond the core's `updates.rs` advice, which its phases don't change. A merge of `main` into its branch picks this up.
- `desktop-layout-linux` (in progress): this track changes `setup_prompt::install_cli`'s Linux text and the Linux advice its Settings row shows; its layout work is untouched, and whichever merges second merges `main` first.
- Later releases each publish the two packages through the new release steps.

## Approval

Revision 1: the orchestrator approved digest `d445de61843aa47725acfa886dccc002d21633d8441c2ed0d5a4009a10a16d6d` on 2026-12-01 under the owner's standing approval, with the owner's answers of 2026-12-01 above.

Revision 2, 2026-12-02: review round 1 of PR #88, approved by the orchestrator under the owner's standing approval when it sent the findings.

Revision 3, 2026-12-02: the owner's answer to M1, "Always require Linux", in FR-001, FR-009, and AC-009, approved by the orchestrator under the owner's standing approval.
