# Install Orc Notes

How people install, first open, update, and remove Orc Notes, on macOS, Arch Linux, Debian and Ubuntu, Fedora and RHEL, and Windows. On macOS Orc Notes installs through Homebrew ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)). On Arch Linux it installs as the package `orc-notes-bin`, from the PKGBUILD in this repository until the package is on the AUR ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur)). On Debian, Ubuntu, Fedora, and RHEL it installs as the package `orc-notes`, a `.deb` or an `.rpm` downloaded from the release ([decision](../product-decisions.md#release-deb-and-rpm-packages-as-downloads-from-each-github-release)). On Windows it installs with an installer downloaded from the release ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux)). Read this before you change the cask, the PKGBUILD, the `.deb` or the `.rpm`, the Windows installer, the release, or anything a person sees while installing.

The first release, [0.3.0](https://github.com/Hexsis-LLC/orc-notes/releases/tag/v0.3.0), was published for macOS on 2026-11-30. The Arch Linux package ships from 0.3.1, in the same release as the Mac build. The `.deb` and the `.rpm` ship from [0.4.0](https://github.com/Hexsis-LLC/orc-notes/releases/tag/v0.4.0), published on 2026-12-02. The Windows installer ships from 0.8.0.

## macOS

### Install

You need macOS 13 (Ventura) or later, on Apple silicon or Intel, and [Homebrew](https://brew.sh).

```sh
brew install --cask hexsis-llc/tap/orc-notes
```

- Homebrew taps `Hexsis-LLC/homebrew-tap` itself the first time. Naming the cask in full trusts that one cask from the tap, so Homebrew 6 and later need no `brew trust` first.
- The app goes into `/Applications/Orc Notes.app`.
- The `orcnotes` CLI stays inside the app, and Homebrew links it into its own `bin` folder, which is on your `PATH`: `$(brew --prefix)/bin/orcnotes` points at `/Applications/Orc Notes.app/Contents/MacOS/orcnotes`.

### Open it the first time

Orc Notes isn't signed with an Apple Developer ID or notarised by Apple yet, so macOS blocks it the first time you open it, and blocks the `orcnotes` CLI inside it too. You allow it once, in either of two ways.

#### Allow it in System Settings

1. Open **Orc Notes** from `/Applications` or Spotlight. macOS says it couldn't verify that Orc Notes is free of malware, with **Done** and **Move to Trash**. Click **Done**.
2. Straight away, open **System Settings > Privacy & Security** and scroll to **Security**. It says Orc Notes was blocked. Click **Open Anyway**.
3. Enter your password, then click **Open** in the message that follows.

From then on Orc Notes opens like any other app. If `orcnotes` is still blocked in Terminal after that, which nothing has confirmed yet, clear the quarantine flag as the next section says.

**Open Anyway** appears only right after macOS blocked an open of the app, and only while that app is still in `/Applications`: if it isn't there, open the app again first. It stays for about an hour. On macOS 15 and later, Control-clicking the app and choosing Open no longer gets past the block.

#### Or clear the quarantine flag in Terminal

This also unblocks `orcnotes` if it's still blocked after you allowed the app.

Homebrew marks everything it downloads as downloaded from the internet (the quarantine flag), and macOS checks quarantined apps and command-line tools before they first run. Until the app is allowed, running `orcnotes` stops with `Killed: 9`, or waits with no output while macOS shows its message. Clearing the flag from the app and the CLI inside it allows both at once:

```sh
xattr -dr com.apple.quarantine "/Applications/Orc Notes.app"
```

Do this only for a copy installed from the Hexsis tap.

### The window and the menu bar

- Orc Notes shows its icon in the menu bar. Its menu has **Show Orc Notes** and **Quit Orc Notes**.
- Closing the window, or ⌘W, asks whether to keep Orc Notes running in the menu bar, where it keeps watching for changes, or quit. While it keeps running, its Dock icon is hidden until the window shows again. Check **Don't ask again** to make your answer stick, and change it in **Settings › General**, which can also keep it running or quit without asking. If the menu bar item couldn't be shown, closing the window quits the app whatever the setting, so the window is never left where nothing can bring it back.
- ⌘Q always quits.

### Updates

- The app checks for a newer release by itself at most once a day and, from 0.10.0, at once when `orcnotes update` hands over to it. Its sidebar and Settings › Updates show when one is out. Settings has the switch that turns update checks off.
- In Settings, **Update app** downloads the release, checks its signature, and installs it, with the CLI inside the app, so both stay on one version. **Restart Orc Notes** then starts it.
- `orcnotes update` hands the update to the app.
- `brew upgrade` leaves Orc Notes alone, because the cask is marked as updating itself. If the app ever can't update itself, `brew upgrade --cask --greedy orc-notes` reinstalls the newest release from the tap and keeps your data.

### Remove

```sh
brew uninstall --cask orc-notes
```

This removes the app and the `orcnotes` link and keeps your data. `brew uninstall --zap --cask orc-notes` also deletes the data folder, `~/Library/Application Support/com.hexsis.orcnotes`, which holds every workspace's database, and the app's caches. Copies of the skill that the CLI installed into your coding agents' skill folders stay; remove them with `orcnotes skills remove --all` before you uninstall.

## Arch Linux

You need Arch Linux, or a distribution built on it such as Omarchy, on x86_64. `orc-notes-bin` installs the app and the CLI the release built; nothing is compiled on your machine.

### Install

Until `orc-notes-bin` is on the AUR, install it from the PKGBUILD in this repository. Run these from a new temporary folder:

```sh
cd "$(mktemp -d)"
git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git
cd orc-notes/packaging/aur/orc-notes-bin
makepkg -si
```

`makepkg -si` downloads the release's tarball from GitHub, checks its SHA-256 against the one in the PKGBUILD, installs the packages it depends on with pacman, asking for your password, and installs the package. Once the package is on the AUR, `yay -S orc-notes-bin` does the same.

The package installs:

- `/usr/bin/orc-notes`, the app, which your launcher lists as **Orc Notes**;
- `/usr/bin/orcnotes`, the CLI;
- `/usr/share/applications/com.hexsis.orcnotes.desktop`, which also opens `orcnotes://` links in the app;
- the icon, in `/usr/share/icons/hicolor/`;
- the licence, in `/usr/share/licenses/orc-notes-bin/`.

The package writes nothing into your home folder. The app keeps its data in `~/.local/share/com.hexsis.orcnotes`.

**If you installed the CLI from a checkout with `task install`, remove that copy.** It sits in `~/.local/bin`, which comes before `/usr/bin` on your `PATH`, so it hides the package's CLI. While it does, `orcnotes` refuses with `NOT_INSTALLED_CLI` and names the exact command that removes it, such as `rm ~/.local/bin/orcnotes`. Run that, and `command -v orcnotes` prints `/usr/bin/orcnotes`.

### The window and the tray icon

- Orc Notes shows its icon in your bar, if the bar shows tray icons over StatusNotifierItem, as Omarchy's does. Clicking the icon shows the window, and its menu has **Show Orc Notes** and **Quit Orc Notes**.
- Closing the window asks whether to keep Orc Notes running in the tray, where it keeps watching for changes, or quit. Check **Don't ask again** to make your answer stick, and change it in **Settings › General**, which can also keep it running or quit without asking. Where no bar shows the icon, closing the window quits the app whatever the setting, so the window is never left where nothing can bring it back.
- Launching Orc Notes again, or opening an `orcnotes://` link, shows the same window. There is only ever one.
- Ctrl+Q quits. The window keeps your system's title bar, and every shortcut uses Ctrl where macOS uses ⌘: Ctrl+L opens a reference, Ctrl+Shift+C copies a link, Ctrl+R refreshes, and Ctrl+, opens Settings. Alt+Left and Alt+Right go back and forward.

### If the window is blank or crashes as it opens

On some machines, such as laptops where an NVIDIA card drives the display, WebKitGTK's DMABUF renderer leaves the window blank or closes it as soon as it opens ([tauri-apps/tauri#10702](https://github.com/tauri-apps/tauri/issues/10702)). Orc Notes sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` for itself, so it opens on those machines. If you set that variable yourself, to any value, Orc Notes keeps yours.

### Updates

On Linux the app doesn't update itself and never checks for updates. Your package manager updates Orc Notes:

- once `orc-notes-bin` is on the AUR, with your system's updates, or `yay -Syu orc-notes-bin`;
- until then, by rebuilding from the newest PKGBUILD, with the same commands as the install.

`orcnotes update` refuses with `UPDATES_FROM_PACKAGE_MANAGER` and gives the commands, and Settings shows them with **Copy commands**.

### Remove

```sh
sudo pacman -R orc-notes-bin
```

This removes the app, the CLI, the desktop entry, and the icons, and keeps your data folder, `~/.local/share/com.hexsis.orcnotes`, which holds every workspace's database. Delete that folder yourself to remove your data too. Copies of the skill that the CLI installed into your coding agents' skill folders stay; remove them with `orcnotes skills remove --all` before you uninstall.

## Debian and Ubuntu

You need Debian 12 or later, or Ubuntu 22.04 LTS or later, or a distribution built on them such as Linux Mint, on x86_64. The package `orc-notes` installs the app and the CLI the release built; nothing is compiled on your machine.

### Install

Download the newest release's `.deb` and install it with apt, from a new temporary folder:

```sh
cd "$(mktemp -d)"
wget https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_amd64.deb
sudo apt install ./orc-notes_amd64.deb
```

apt installs the libraries Orc Notes needs, such as WebKitGTK 4.1, and asks for your password. It may print a notice that the download is "performed unsandboxed as root" because its own user can't read the temporary folder; the install is unaffected. The release's `SHA256SUMS-linux-x86_64` gives the `.deb`'s SHA-256, which `sha256sum orc-notes_amd64.deb` checks. The package isn't signed yet, and there's no apt repository: each release is a file you download ([decision](../product-decisions.md#release-deb-and-rpm-packages-as-downloads-from-each-github-release)).

The package installs:

- `/usr/bin/orc-notes`, the app, which your launcher lists as **Orc Notes**;
- `/usr/bin/orcnotes`, the CLI;
- `/usr/share/applications/com.hexsis.orcnotes.desktop`, which also opens `orcnotes://` links in the app;
- the icon, in `/usr/share/icons/hicolor/`;
- the licence, in `/usr/share/doc/orc-notes/copyright`.

It writes nothing into your home folder. The app keeps its data in `~/.local/share/com.hexsis.orcnotes`. If you installed the CLI from a checkout with `task install`, remove that copy, as [Arch Linux](#arch-linux) says.

### Updates

The app doesn't update itself and never checks for updates. Install the newest release's `.deb` with the same commands as the install; apt replaces the older version. `orcnotes update` refuses with `UPDATES_FROM_PACKAGE_MANAGER` and gives these commands, and Settings shows them with **Copy commands**.

### Remove

```sh
sudo apt remove orc-notes
```

This removes the app, the CLI, the desktop entry, and the icons, and keeps your data folder, `~/.local/share/com.hexsis.orcnotes`. Delete that folder yourself to remove your data too.

## Fedora and RHEL

You need Fedora 41 or later, or RHEL 10 or a rebuild of it, such as AlmaLinux 10 or Rocky Linux 10, on x86_64. RHEL 9 has no WebKitGTK 4.1, so Orc Notes doesn't install there. Fedora's Atomic variants, such as Silverblue, Kinoite, and Bazzite, install packages with rpm-ostree rather than dnf, and aren't supported yet: there `orcnotes update` points at the release page. The package `orc-notes` installs the app and the CLI the release built.

### Install

On RHEL 10 and its rebuilds, enable CRB and EPEL first, which carry WebKitGTK 4.1, as [EPEL's getting-started page](https://docs.fedoraproject.org/en-US/epel/getting-started/) says. On RHEL 10 itself, where Red Hat's repositories don't have `epel-release`:

```sh
sudo subscription-manager repos --enable "codeready-builder-for-rhel-10-$(arch)-rpms"
sudo dnf install https://dl.fedoraproject.org/pub/epel/epel-release-latest-10.noarch.rpm
```

On AlmaLinux 10 and Rocky Linux 10, which ship `epel-release` themselves:

```sh
sudo dnf install epel-release
sudo crb enable
```

Then, on Fedora or RHEL, install the newest release's `.rpm`:

```sh
sudo dnf install https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes.x86_64.rpm
```

dnf downloads the package, installs the libraries Orc Notes needs, and asks for your password. The package isn't signed yet, so dnf notes that it skipped the signature check for a package from the command line; the release's `SHA256SUMS-linux-x86_64` gives the `.rpm`'s SHA-256 for checking a downloaded copy with `sha256sum`. There's no dnf repository: each release is a file you download.

The package installs the same files as on Debian, with the licence in `/usr/share/licenses/orc-notes/LICENSE`. It writes nothing into your home folder.

### Updates

The app doesn't update itself and never checks for updates. Run the install command again; dnf replaces the older version with the newest release's. `orcnotes update` refuses with `UPDATES_FROM_PACKAGE_MANAGER` and gives the command, and Settings shows it with **Copy commands**.

### Remove

```sh
sudo dnf remove orc-notes
```

This removes the app, the CLI, the desktop entry, and the icons, and keeps your data folder, `~/.local/share/com.hexsis.orcnotes`.

## On every Linux system

The window, the tray icon, and the fix for a blank window are the same on every Linux system: [Arch Linux](#arch-linux)'s sections on them hold for Debian, Ubuntu, Fedora, and RHEL too. Copies of the skill that the CLI installed into your coding agents' skill folders stay when you remove the package; remove them with `orcnotes skills remove --all` first.

## Windows

You need Windows 10 or 11 on x86_64.

### Install

1. Download the newest release's [orc-notes_x64-setup.exe](https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_x64-setup.exe) and run it. It isn't signed yet, so your browser may ask whether to keep it, and Windows may say "Windows protected your PC": click **More info**, then **Run anyway**. The release's `SHA256SUMS-windows-x86_64` gives its SHA-256, which `Get-FileHash orc-notes_x64-setup.exe` in PowerShell prints.
2. Open a new terminal and run `orcnotes --version`. A program that was open before keeps the old `PATH`, so close the program your agent's terminal runs in, such as your editor, open it again, and start your agent from a new terminal.

The installer asks for no administrator. It installs, for you alone:

- the app and the CLI (`orcnotes.exe`), in `%LOCALAPPDATA%\Orc Notes`;
- that folder, on your own `PATH`, unless it's there already; nothing else in your `PATH` changes;
- **Orc Notes** in the Start menu and on the desktop;
- the app as what opens `orcnotes://` links.

The app keeps its data in `%APPDATA%\com.hexsis.orcnotes`.

**If a new terminal still doesn't find `orcnotes`** after you closed the program it runs in, such as your editor, and opened it again, the folder is missing from your `PATH`: the installer couldn't change it, or you installed 0.8.0, whose installer doesn't. Open **Edit environment variables for your account** from the Start menu, select **Path** in the upper list, click **Edit**, click **New**, enter `%LOCALAPPDATA%\Orc Notes`, and click **OK** in both windows. Then close that program and open it again once more. Settings' Versions group gives these steps too while the folder is missing, and so does `orcnotes`, run by its full path, when it refuses with `NOT_INSTALLED_CLI`.

### The window

Closing the window quits Orc Notes, because there's no tray icon to bring it back. Shortcuts use Ctrl, as on Linux, and F5 refreshes too.

### Updates

0.8.0 has no updater. To move on from it, close Orc Notes and your agents' terminals, download the [newest installer](https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_x64-setup.exe) and run it over the installed copy, once. On the page **Already Installed**, choose **Do not uninstall** and click **Next**: this updates the app and the CLI together and keeps your data. The page has **Uninstall before installing** selected, which runs 0.8.0's uninstaller first, and that can't remove an `orcnotes.exe` that's running. If you do choose it, leave **Delete the application data** unticked: ticking it deletes every workspace, for good.

Every later version updates itself:

- The app checks for a newer release by itself at most once a day and, from 0.10.0, at once when `orcnotes update` hands over to it. Settings has the switch that turns update checks off.
- In Settings, **Update app** downloads the release and checks its signature. **Restart Orc Notes** then installs it, with the CLI, and opens the app again.
- `orcnotes update` hands the update to the app.
- An update leaves your `PATH` alone: if you took the folder out, it stays out.

You don't need to stop your agents for that: a command that's running carries on. If another program holds `orcnotes.exe` or the app open for 30 seconds, the installer changes nothing and says so. Close the programs that use Orc Notes, open it again, and try again.

### Remove

Remove **Orc Notes** in Windows' **Settings > Apps > Installed apps**. Leave **Delete the application data** unticked: ticking it deletes `%APPDATA%\com.hexsis.orcnotes`, which holds every workspace, for good. The uninstaller also takes `%LOCALAPPDATA%\Orc Notes` out of your `PATH`; 0.8.0's doesn't. Copies of the skill that the CLI installed stay; run `orcnotes skills remove --all` before you uninstall to remove them.

## Install the skill

On any system, once Orc Notes is installed, install its skill for your coding agents, so they know how to use the CLI:

```sh
orcnotes skills install --all
```

0.10.0 and older take `orcnotes skills install`, and `orcnotes skills remove`, without a flag, and write Claude Code's copy only. Later versions write two:

- for Claude Code, `~/.claude/skills/orcnotes/SKILL.md`, or `skills/orcnotes/SKILL.md` in the folder `CLAUDE_CONFIG_DIR` names when that's set;
- for Codex, Antigravity, and Grok Build, which share one, `~/.agents/skills/orcnotes/SKILL.md`.

On Windows, `~` is your profile, `%USERPROFILE%`, whatever `HOME` says. To install it for one of them, name it, as in `orcnotes skills install --harness codex`; the names are `claude-code`, `codex`, `antigravity`, and `grok-build`. T3 Code runs agents as Claude Code or Codex, so install it for the one you use there. Settings' Versions group shows both copies, and can install, update, and remove each. No package installs the skill for you.

`orcnotes skills status` lists each agent's copy and says whether it's up to date, then any copy in another folder those agents read, which Orc Notes never changes. `orcnotes skills remove` takes the same flags as the install; Codex, Antigravity, and Grok Build share one copy, so it's removed for all three together.

**In Codex, name the skill.** Codex gives an agent only a skill's name and path until someone asks for it, so start with `$orcnotes` in your message, or have your repository's instructions say to use it. The setup prompt in the app's Add a project page can add that to your repository.
