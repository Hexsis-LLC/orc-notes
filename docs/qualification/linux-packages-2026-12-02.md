# Linux packages in containers, 2026-12-02

A dated record of the `.deb` and the `.rpm` installed and checked in clean containers of each supported distribution, by the Linux dry run on the owner's Arch machine (release-deb-rpm FR-010, AC-002 to AC-004, AC-010; [ADR 0020](../adr/0020-deb-and-rpm-packages.md)). It holds what ran and what each check found.

## How it ran

- **Build:** `RELEASE_KEEP_PACKAGES=1 scripts/release/dry-run-linux.sh` at commit `a3c5d87` of `feat/add-deb-rpm-packages`, twice, on Arch Linux (Omarchy, glibc 2.44) with the tools `.tool-versions` pins. Each run built the app and the CLI, unmarked, at version 0.3.2, then the tarball, the `.deb`, and the `.rpm` from the same staged files, and ran `scripts/release/try-linux-packages.sh` on them.
- **Containers:** each image ran `scripts/release/linux-package-check.sh` in a new `docker run --rm` container, as root inside it, with one temporary folder mounted read-only holding the two packages, the tarball's desktop file, the check, and copies of the packages one release higher. No app window opened, and nothing was installed on the host: `pacman -Q` was the same before both runs and after them.
- **Checks in each container:** `install` (the package manager installs the package and every dependency), `ldd` (`ldd -r` finds every library and symbol of both binaries), `version` (`orcnotes --version` as a user), `desktop-file` (`desktop-file-validate`, the reviewed file byte for byte, `Exec=orc-notes %u`, the `orcnotes://` handler), `update` (`orcnotes update` exits 1 with `UPDATES_FROM_PACKAGE_MANAGER` and the family's commands), `upgrade` (the package one release higher installs over it with the advice's own command, run on the local file), and `remove` (removing the package keeps `~/.local/share/com.hexsis.orcnotes`).

## Result

Every check passed in every container, in both runs. The installed version was `orcnotes 0.3.2`, release `0.3.2-1`, then `0.3.2-2` after the upgrade check.

| Image                             | Digest                                                                    | Family | Result       |
| --------------------------------- | ------------------------------------------------------------------------- | ------ | ------------ |
| `debian:12`                       | `sha256:1d04200c2ece1d4d75a2a6f8e11ebce7d86a2ae28b34bb2c9cbb3ee9f4953e75` | `.deb` | all 7 passed |
| `debian:13`                       | `sha256:3cda3ca472ce45507a5109c6a3907093e24d9ae67d55954c9a07a45665dafba2` | `.deb` | all 7 passed |
| `ubuntu:22.04`                    | `sha256:b000e69a50ff940390233025e7a337fb8469b509e2334fa4d018ac30f3e18cdb` | `.deb` | all 7 passed |
| `ubuntu:24.04`                    | `sha256:562111b88caa79c71391c0c4d3c2114a7d5c35915c20561fd893cb1e07929e6b` | `.deb` | all 7 passed |
| `fedora:41`                       | `sha256:f1a3fab47bcb3c3ddf3135d5ee7ba8b7b25f2e809a47440936212a3a50957f3d` | `.rpm` | all 7 passed |
| `fedora:latest` (45)              | `sha256:a7d72ba2745b100a3351087472e5ee7b2450af7cf331e7673007e3817612839c` | `.rpm` | all 7 passed |
| `almalinux:10`, with EPEL and CRB | `sha256:ccf217024b3d5e268cc208d1edb384a1edee6359370cf6ea1ecbc42254e57375` | `.rpm` | all 7 passed |

- **The weak glibc note:** on Debian 12 (glibc 2.36) and Ubuntu 22.04 (glibc 2.35), `ldd -r` notes that the app's weak reference to `GLIBC_2.39` isn't found. The reference is weak (`pidfd_spawnp`, `pidfd_getpid`), so the binary loads; the build's glibc floor counts only strong references, whose newest is `GLIBC_2.34`.
- **The `.deb`'s dependencies:** `libc6 (>= 2.34), libgcc-s1, libcairo2, libdbus-1-3, libgtk-3-0t64 | libgtk-3-0, libgdk-pixbuf-2.0-0, libglib2.0-0t64 | libglib2.0-0, libjavascriptcoregtk-4.1-0, libsoup-3.0-0, libwebkit2gtk-4.1-0, xdg-utils, hicolor-icon-theme`.
- **The `.rpm`'s requirements:** each linked library by soname (such as `libwebkit2gtk-4.1.so.0()(64bit)`), each strong symbol version (up to `libc.so.6(GLIBC_2.34)(64bit)`), `xdg-utils`, and `hicolor-icon-theme`. dnf on Fedora noted that it skipped the OpenPGP check for a package from the command line, and installed it.

## Reproducibility

The two runs at `a3c5d87` gave the same bytes:

| File                                  | SHA-256, both runs                                                 |
| ------------------------------------- | ------------------------------------------------------------------ |
| `Orc.Notes_0.3.2_linux_x86_64.tar.gz` | `4fc7941fb695db5d1670a38fd6df25af82ee6576723aebb9dbce11aff3827489` |
| `orc-notes_amd64.deb`                 | `0a34b2997e845e86925d58976682577e6b96516a3b7b4e51d1bdf8044820fb00` |
| `orc-notes.x86_64.rpm`                | `aa8b6d03ea5d365f9631e3e4a70e3f53aec6a3f661a4e82bb9465698badbae39` |

## Correction

Two earlier runs the same day, at `e684eaf`, passed every container check too, but gave different packages: the app binary differed, while the CLI and every other file matched. SvelteKit's version defaulted to the build's time, which lands in every front-end chunk and changes their hashed names. `a3c5d87` gives it a fixed name (`apps/desktop/svelte.config.js`), after which two front-end builds, and then the two runs above, were byte-identical. The tarball the Arch package installs had the same difference before the fix.

## Rerun after review round 1, 2026-12-02

Review round 1 of PR #88 changed the `.rpm` (it now owns `/usr/share/licenses/orc-notes`) and the container check (it installs and removes with `apt`, the advice's own command, where it used `apt-get`), so the dry run ran again. The evidence above stands as it was.

- **Build:** `RELEASE_KEEP_PACKAGES=1 scripts/release/dry-run-linux.sh`, started at `0481f69`. A docs-only commit, `e3a1e6c`, landed while it ran, so the build record names `e3a1e6c` (and `clean=false`, for the uncommitted Cadre journal); no file the build reads differs between the two.
- **Result:** every check passed in all seven containers, with the same image digests as above. On Debian 12 and Ubuntu 22.04 `ldd -r` again noted only the app's weak `GLIBC_2.39` reference. `pacman -Q` was the same before and after.
- **The `.rpm`'s licence folder:** `rpm -qlp` lists `/usr/share/licenses/orc-notes` beside its `LICENSE`, and on Fedora 41 `dnf remove orc-notes` removes the folder too.

| File                                  | SHA-256                                                            |
| ------------------------------------- | ------------------------------------------------------------------ |
| `Orc.Notes_0.3.2_linux_x86_64.tar.gz` | `d83095f7a2630773674be30ff001aa1d220ef96ac0e6ff7fc017594bf2d6db7d` |
| `orc-notes_amd64.deb`                 | `e6d21d643d812b36139d71facd38539c0125bac3289706d6ef96d166dc01644e` |
| `orc-notes.x86_64.rpm`                | `56578efca972107b196f4a9462bd89014b347159d05d5a6a5d48abaf34e7b873` |
