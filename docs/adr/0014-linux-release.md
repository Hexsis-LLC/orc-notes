---
status: accepted
---

# Release Orc Notes for Linux as a tarball and an AUR `-bin` package

> Amended on 2026-12-01: the same Linux build also ships as a `.deb` for Debian and Ubuntu and an `.rpm` for Fedora and RHEL, packaged from the tarball's staged files with the same binaries, and checked in containers on every build. `SHA256SUMS-linux-x86_64` lists all three, and on Linux the update advice follows the system's os-release file, so Arch keeps the commands below ([decision](../product-decisions.md#release-deb-and-rpm-packages-as-downloads-from-each-github-release), [ADR 0020](0020-deb-and-rpm-packages.md)).

> Amended on 2026-12-02: a release is published only once its Linux files are attached: `publish-release.sh --publish` requires all four Linux files, and attaching to a published release is only for releases from before this rule ([decision](../product-decisions.md#publish-each-release-only-with-its-linux-files)).

> Amended on 2026-12-12: while a bar hosts the tray icon, closing the window no longer always hides it there. It follows the close behaviour the person chooses in Settings › General: by default it asks whether to keep Orc Notes running in the tray or quit, and it can be set to do either without asking. Where no StatusNotifierItem host is registered, closing still quits whatever the setting, checked at each close as before. macOS now shows the same menu, Show Orc Notes and Quit Orc Notes, from a menu bar item ([decision](../product-decisions.md#ask-whether-closing-the-window-keeps-orc-notes-running), [ADR 0007](0007-desktop-app-read-only-boundary.md)).

> Amended on 2026-12-25: GitHub Actions makes the Linux build, with the same `build-linux.sh`, in an Arch Linux container pinned by digest (`build-linux-in-container.sh`), and attaches it with `publish-linux.sh` to the draft `gh release create` made. The owner's Arch machine is the fallback. `update-aur.sh` renders the PKGBUILD from the published release's digest, so it needs no build folder ([decision](../product-decisions.md#build-each-release-in-github-actions-approved-by-an-owner), [ADR 0013](0013-release-pipeline.md)).

> Amended on 2026-12-25: what this record says of the app on Linux also holds on Windows where the app has no updater, no app menu, and Ctrl in ⌘'s place. Windows has no tray icon, so closing quits there. A release now also waits for its Windows files ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux), [ADR 0032](0032-windows-release.md)).

> Amended on 2026-12-25: Windows has an updater from the release after 0.8.0, so the note above holds there no more on that point. `latest.json` gains a `windows-x86_64` key beside the `darwin` ones, and still none for Linux ([decision](../product-decisions.md#update-orc-notes-from-the-app-on-windows), [ADR 0032](0032-windows-release.md#updates)).

On 2026-11-30 the owner decided that Orc Notes ships for Arch Linux (x86_64) as the AUR package `orc-notes-bin`, with the app, the CLI, and the skill at one version. The package is built from a tarball attached to the same GitHub Release as the macOS build, made on the owner's Arch machine and uploaded with `gh`. On Linux the system package manager updates Orc Notes, and the app's updater is off. On Linux the app shows a tray icon, and closing its window hides it there ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur)). Installed copies and published releases depend on the choices below, so they are hard to reverse. The Cadre track `release-arch-linux` builds them.

## The tarball

- **Built by hand from `tauri build --no-bundle`.** `scripts/release/build-linux.sh` builds the app's binary with Tauri and no Linux bundle, builds the CLI with Cargo, and archives exactly the files the package installs, as `Orc.Notes_<version>_linux_x86_64.tar.gz`. It has one top folder, `orc-notes-<version>/`, holding:
  - `orc-notes`, the app;
  - `orcnotes`, the CLI;
  - `com.hexsis.orcnotes.desktop`;
  - `icons/<size>/` at 32, 128, 256, and 512 pixels;
  - `LICENSE`.

  The skill is inside both binaries, as on macOS.

- **The release mark on Linux.** As on macOS, only a build the release script marks (`ORCNOTES_RELEASE_BUILD=1`, read at build time through `release_mark!()`) may move the data folder from before the rename. On Linux the app must also not be a debug build and must run as `/usr/bin/orc-notes`, the path the package installs, in place of macOS's `.app/Contents/MacOS/` ([ADR 0012](0012-rename-to-orc-notes.md#the-data-folder-move)). A dry run is never marked.
- **`depends` proved from the binaries.** The PKGBUILD's `depends` is reviewed in its template. The build checks it against the packages that own every library both binaries link directly, by reading their `NEEDED` entries and asking `pacman -Qo`. It fails on a missing or extra package. A short list of reviewed extras covers what is used at runtime rather than linked: `xdg-utils`, which opens links and folders, and `hicolor-icon-theme`, which holds the icon folders. The tray speaks StatusNotifierItem over the session bus itself, so it needs no tray library.

## The release's files

- **A Linux checksum file beside the Mac's.** The release gains `Orc.Notes_<version>_linux_x86_64.tar.gz` and `SHA256SUMS-linux-x86_64`. The Mac build's `SHA256SUMS` is never rewritten. A published release's files never change, and `publish-release.sh` still uses `SHA256SUMS` alone to recognise a release it already published.
- **Attached, never created or replaced.** `scripts/release/publish-linux.sh` adds the two files to the release the Mac flow made for the tag, draft or published. It refuses a release that holds Linux files with other bytes, and checks each upload byte for byte. `publish-release.sh --publish` accepts exactly these two extra files.
- **`latest.json` stays macOS-only.** It lists only the four `darwin` keys, so no Linux copy could ever find an update there.

## The package

- **`orc-notes-bin`, from a PKGBUILD kept in the repository.** `packaging/aur/PKGBUILD.in` is the template, where only `{{version}}` and `{{sha256}}` change. `release-tools` renders the PKGBUILD and the `.SRCINFO`, and after each release the pair is committed to `packaging/aur/orc-notes-bin/`. The package installs:
  - `/usr/bin/orc-notes` and `/usr/bin/orcnotes`;
  - the desktop file;
  - the icons under `/usr/share/icons/hicolor/`;
  - the licence.

  Its `options=('!strip' '!debug')` installs the binaries byte for byte as built. It has no install script and writes nothing into a home folder. Until the owner has an AUR account, the owner installs with `makepkg -si`, and no maintainer line is set.

- **A reverse-DNS desktop file and icon.** Both are named `com.hexsis.orcnotes`, so on Wayland the compositor and the launcher match the window's app ID to its name and icon. GTK 3 takes the app ID from the program name, which is the binary's name unless the app sets it, so on Linux `main` sets the program name to `com.hexsis.orcnotes` before GTK starts. Tauri's `enableGTKAppId` was tried: it registers the identifier on the session bus, but leaves the window's app ID at the binary's name, so the app doesn't use it. The desktop file registers `x-scheme-handler/orcnotes` and `x-scheme-handler/ornotes`, the two schemes the app opens. The app never registers a scheme at runtime.

## The app on Linux

- **No updater.** `tauri-plugin-updater` is a macOS-only dependency. On Linux the core reports that the system package manager delivers updates, so the app runs no check and reaches no network. `orcnotes update` and `orcnotes update checks` refuse with `UPDATES_FROM_PACKAGE_MANAGER`. Its commands come from one constant in the core that says whether the package is on the AUR: until it is, a rebuild from the newest PKGBUILD; once it is, `yay -Syu orc-notes-bin`.
- **WebKit's data in a folder of its own.** On Linux, Tauri puts a webview's data (local storage, caches) in the app-data folder unless it is given one, and that is the Orc Notes data folder, `~/.local/share/com.hexsis.orcnotes`. The window's config's `dataDirectory` resolves relative to `~/.local/share/<window label>`, so it can't name a folder inside the data folder. The app therefore builds its main window itself, from its config (`create: false`), and gives it `<data folder>/webview` on Linux. The data folder holds only Orc Notes' own files beside `orcnotes.db`, which keeps it clean for backups and for removal, and a debug build run with `ORCNOTES_DATA_DIR` keeps WebKit's files in that folder too. macOS's WKWebView keeps its own data store and takes no folder.
- **WebKitGTK's DMABUF renderer off, unless the person says otherwise.** On the owner's machine, with NVIDIA driving the display, WebKitGTK's DMABUF renderer crashes the window as soon as it maps (Wayland Error 71). The owner decided the app handles it itself ("App sets it itself"). On Linux, `main` sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` as its first step, before any thread starts, because setting a variable isn't thread-safe, and before GTK or WebKit start. If the variable is already set, to any value, even `0`, the app keeps it. The variable is set in the app's own environment, so a program the app starts, such as `xdg-open` for a link or the file manager for the data folder, inherits it; that comes with the owner's decision, and it only matters to programs that use WebKitGTK. The rule is a pure function, `webkit::dmabuf_default`, which tests check without changing the test process's environment. Setting it in the desktop file would miss the app started from a terminal; leaving it to each person's session would leave the app crashing on machines like the owner's.
- **One instance.** On Linux the app uses Tauri's single-instance plugin with its deep-link feature. A second launch, from the launcher or through an `orcnotes://` link, passes its arguments to the running app, which shows its window and opens the link. On macOS the system already does this through Apple events.
- **A tray icon, and closing hides to it while a bar hosts it.** On Linux there is no Dock to bring back a hidden window. So the app shows a tray icon through Tauri's tray support, with Show and Quit. Since Tauri 2.13 the tray speaks StatusNotifierItem itself, through Tauri's `linux-ksni` feature, so a click on the icon reaches the app and shows the window. The bar opens the menu on a right click. Tauri's default Linux tray, libappindicator, delivers no click. Closing the window hides it there only while a StatusNotifierItem host is registered on the session bus. Without one, closing quits. The app checks this each time the window closes, so the window never becomes unreachable. Without a session bus there is no tray at all, and the app still starts.

## Considered Options

- **Tauri's `.deb` or AppImage, repacked for the AUR.** Rejected: an AppImage brings its own libraries and its own updater path, and a `.deb` carries Debian's layout and metadata. The hand-made tarball holds exactly the reviewed files, and the PKGBUILD installs them where Arch expects them.
- **A source package (`orc-notes`) built on the user's machine.** Rejected for now: it would need Rust, Node.js, and pnpm on every machine that installs it, and builds that drift from the release's. A `-bin` package installs the exact binaries the release checked.
- **One `SHA256SUMS` for every platform.** Rejected: the Linux build is attached after the Mac draft and may be attached to a published release. Rewriting `SHA256SUMS` would change a published file and break the Mac publish's rerun check.
- **Adding `linux-x86_64` to `latest.json` and keeping the updater on.** Rejected: the owner wants Linux updates to come with system updates, and the updater on Linux supports only AppImage.
- **Quitting on close everywhere on Linux.** Rejected after the owner pointed out that Omarchy's bar shows tray icons. Kept as the fallback where no bar hosts the icon.
- **Listing `depends` by hand only.** Rejected: an Arch soname change or a new linked library would go unnoticed until someone's install failed. Checking `depends` against the binaries finds both at build time.

Accepted on 2026-11-30 ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur)).
