---
status: accepted
---

# Release Orc Notes as a .deb and an .rpm built from the Linux build

> Amended on 2026-12-25: GitHub Actions makes the Linux build, in an Arch Linux container, and checks both packages in the same containers as before; "the Arch machine" below is now that container, or the owner's machine as the fallback ([decision](../product-decisions.md#build-each-release-in-github-actions-approved-by-an-owner), [ADR 0013](0013-release-pipeline.md)).

> Amended on 2026-12-25: the Windows installer's name carries no version either, for the same reason, and a release is published only with it and its checksum file too ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux), [ADR 0032](0032-windows-release.md)).

On 2026-11-30 the owner decided that Orc Notes ships for Debian and Ubuntu as a `.deb` and for Fedora and RHEL as an `.rpm`, each holding the app and the CLI, as files attached to each GitHub Release with their checksums, with no package repository or signing key yet ([decision](../product-decisions.md#release-deb-and-rpm-packages-as-downloads-from-each-github-release)). On 2026-12-01 the owner decided that every Linux build checks both packages in containers, so the build needs Docker ([decision](../product-decisions.md#require-docker-to-build-the-deb-and-rpm)). Installed copies and published releases depend on the choices below, so they are hard to reverse. The Cadre track `release-deb-rpm` builds them.

## How the packages are built

- **From the tarball's staged files, by `release-tools`.** `scripts/release/build-linux.sh` already stages exactly the files the Arch package installs ([ADR 0014](0014-linux-release.md#the-tarball)). After it archives the tarball, `release-tools deb` and `release-tools rpm` package the same staged files, so the three Linux packages carry the same binaries, byte for byte, from one build.
  - The `.deb` is written by `release-tools` itself: an `ar` archive of `debian-binary`, `control.tar.gz` (the `control` file and `md5sums`), and `data.tar.gz`, as `deb(5)` describes.
  - The `.rpm` is written with the `rpm` crate (Apache-2.0 OR MIT), a pure Rust library for building and reading RPMs.

  So the Arch machine needs no `dpkg`, `rpmbuild`, or other new tool to build them, and `task check` tests both writers by reading their output back.

- **Reproducible.** Every file is owned by root and timed at the commit's time, in a fixed order, so the same commit gives the same bytes. The binaries must carry no build time either: SvelteKit's version, which defaulted to the build's time and landed in every front-end chunk, is a fixed name (`apps/desktop/svelte.config.js`), so two builds of one commit give the same app, tarball, and packages.
- **As built.** The binaries aren't stripped, as on Arch. Neither package runs a maintainer script: Debian's and Fedora's own triggers refresh the desktop, MIME, and icon caches, as pacman's hooks do on Arch.
- **What they install.** Both are named `orc-notes`, at the workspace version with release `1`, for x86_64, with the maintainer `Hexsis Limited <no-reply@hexsis.com>`. Each installs `/usr/bin/orc-notes`, `/usr/bin/orcnotes`, `com.hexsis.orcnotes.desktop`, the `com.hexsis.orcnotes` icon at 32, 128, 256, and 512 pixels, and the licence, where each distribution keeps it: `/usr/share/doc/orc-notes/copyright` in the `.deb`, and `/usr/share/licenses/orc-notes/LICENSE` in the `.rpm`.

## Dependencies, proved from the binaries

As on Arch, the build reads each binary's `NEEDED` libraries and the glibc symbol versions it requires, ignoring a version entry marked weak, which an older glibc still loads.

- **The `.rpm`** requires each linked library by its soname capability, such as `libwebkit2gtk-4.1.so.0()(64bit)`, and each glibc symbol version, such as `libc.so.6(GLIBC_2.34)(64bit)`, as rpm's own dependency generator does. These hold on every RPM distribution, whatever it names the package that provides them.
- **The `.deb`** depends on packages, and the build can't ask Debian's package database from Arch. So a reviewed table in `packaging/deb/` maps each soname to the package that provides it, with an alternative where Ubuntu 24.04 renamed one in its 64-bit time transition (`libgtk-3-0t64 | libgtk-3-0`). The build refuses a linked soname the table doesn't map, and a table entry no binary links, so a new library or a stale entry is caught at build time. `libc6` gets a minimum version, the newest glibc symbol version required.
- **Reviewed extras.** Both add `xdg-utils` and `hicolor-icon-theme`, which the app uses at run time without linking, as the PKGBUILD does. The tray speaks StatusNotifierItem over D-Bus itself (`linux-ksni`), so the packages need `libdbus-1`, which the app links, and no appindicator library.
- **A glibc floor.** The oldest supported system is Ubuntu 22.04, with glibc 2.35. The build refuses binaries that require a newer glibc symbol version, naming the version and its library. The Arch machine builds against the newest glibc, so this check is what keeps a release installable on the oldest supported system. A `GLIBC_ABI_*` marker counts as the glibc release that introduced it (`GLIBC_ABI_DT_RELR` as 2.36, the x86 TLS and PLT markers as 2.43), and a strong `GLIBC_*` name the build can't place, such as `GLIBC_PRIVATE`, is refused, naming the table to extend.

The supported systems are Debian 12, Ubuntu 22.04, Fedora 41, and RHEL 10 and its rebuilds with EPEL and CRB, and their newer releases. RHEL 9 has no WebKitGTK 4.1, even with EPEL.

## The release's files

- **Names without a version.** The release gains `orc-notes_amd64.deb` and `orc-notes.x86_64.rpm`. The binaries can't know the newest release, because Linux checks for nothing, so the update advice must name a URL that always gives it: `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/<name>` works only for a name that doesn't change. Each package's metadata carries its version.
- **One Linux checksum file.** `SHA256SUMS-linux-x86_64` lists the tarball, the `.deb`, and the `.rpm`. The Mac's `SHA256SUMS` and `latest.json` don't change, and `publish-release.sh --publish` publishes only when all four Linux files are on the draft, so the `latest/download` advice always finds them ([decision](../product-decisions.md#publish-each-release-only-with-its-linux-files)).

## Which package the binaries are in

The three Linux packages carry the same binaries, so the binaries decide at run time which commands to give. The core reads `/etc/os-release`, or `/usr/lib/os-release` when it is missing, and matches `ID`, then each word of `ID_LIKE`:

- `arch` gives the Arch package's commands, which are unchanged;
- `debian` or `ubuntu` gives the `.deb`'s: download it with `wget` into a new temporary folder, then `sudo apt install ./orc-notes_amd64.deb`;
- `fedora` or `rhel` gives the `.rpm`'s: `sudo dnf install` with the package's URL; where `rhel` matched, as on AlmaLinux and Rocky Linux, `orcnotes update`'s message adds that EPEL and CRB must be enabled first;
- a system booted from an OSTree image (`/run/ostree-booted`), such as Fedora's Atomic variants, gets the release page, since dnf doesn't install packages there;
- anything else gives the release page.

`orcnotes update`, Settings, the app's refusals, `NOT_INSTALLED_CLI`, the skill's advice, and the setup prompt take the commands from that one function in the core.

## Checked in containers on every build

`scripts/release/try-linux-packages.sh` installs each package in clean containers of every supported distribution's oldest and newest release, with Docker, and checks that the package manager pulls in every dependency, that `ldd -r` resolves every library and symbol, that the desktop file validates, that `orcnotes --version` and `orcnotes update`'s advice are right, that a newer package installs over it, and that removing it keeps the data folder. `build-linux.sh` runs it for every build, a release or a dry run, before it writes anything to publish, and refuses to start without Docker. The packages are installed only inside the containers, never on the build machine.

## Considered Options

- **Tauri's bundler (`tauri bundle --bundles deb,rpm`).** Rejected. It names the desktop file after the product name (`Orc Notes.desktop`) and the icons and the desktop file's `Icon=` after the binary's name, not `com.hexsis.orcnotes`, which the window's Wayland app ID needs ([ADR 0014](0014-linux-release.md#the-package)) ([source](https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-bundler/src/bundle/linux/freedesktop/mod.rs)). The CLI would go in as an extra file, its default dependencies include `libappindicator3-1` for the tray, which `linux-ksni` doesn't use ([Tauri's Debian guide](https://v2.tauri.app/distribute/debian/)), and its dependency lists are kept by hand. ADR 0014 rejected its `.deb` for the AUR for the same layout reasons.
- **`cargo-deb` and `cargo-generate-rpm`.** Rejected. Each is a Cargo subcommand installed with `cargo install`, outside asdf, that builds from one crate's metadata. Their automatic dependencies need Debian's `dpkg` tools or rpm's generators, which the Arch build machine doesn't have ([cargo-deb](https://github.com/kornelski/cargo-deb)).
- **nfpm.** Rejected. One configuration makes both formats, but it is a new tool to pin and keep, and its dependencies are listed by hand, unchecked against the binaries.
- **Building on each distribution, or in an older container.** Rejected for now. It would build the binaries more than once, so the packages would no longer carry the tarball's checked bytes, and it would need the Rust and Node toolchains inside each container. The glibc floor check gives the same guarantee for today's binaries; if a dependency ever raises the need above the floor, the build stops and this choice is revisited.
- **Telling the package at build time.** Rejected: one build's binaries go into three packages.
- **Asking the package database (`dpkg-query -S`, `rpm -qf`), or a marker file each package installs.** Rejected. Either would answer only where a package is installed, but `NOT_INSTALLED_CLI` and the setup prompt need the commands where none is, and the database needs another program run. A system's os-release file says which commands work there.
- **Versioned file names, as the tarball's.** Rejected: the advice would have to know the newest version.
- **An apt or dnf repository, or signed packages.** Not now: the owner chose downloads first and own repositories later.

Accepted on 2026-12-01 ([decision](../product-decisions.md#release-deb-and-rpm-packages-as-downloads-from-each-github-release), [decision](../product-decisions.md#require-docker-to-build-the-deb-and-rpm)).
