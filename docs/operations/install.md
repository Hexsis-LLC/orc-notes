# Install Orc Notes on macOS

How people install, first open, update, and remove Orc Notes. Orc Notes installs only through Homebrew ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)). Read this before you change the cask, the release, or anything a person sees while installing.

The first release, [0.3.0](https://github.com/Hexsis-LLC/orc-notes/releases/tag/v0.3.0), was published on 2026-11-30.

## Install

You need macOS 13 (Ventura) or later, on Apple silicon or Intel, and [Homebrew](https://brew.sh).

```sh
brew install --cask hexsis-llc/tap/orc-notes
```

- Homebrew taps `Hexsis-LLC/homebrew-tap` itself the first time. Naming the cask in full trusts that one cask from the tap, so Homebrew 6 and later need no `brew trust` first.
- The app goes into `/Applications/Orc Notes.app`.
- The `orcnotes` CLI stays inside the app, and Homebrew links it into its own `bin` folder, which is on your `PATH`: `$(brew --prefix)/bin/orcnotes` points at `/Applications/Orc Notes.app/Contents/MacOS/orcnotes`.

## Open it the first time

Orc Notes isn't signed with an Apple Developer ID or notarised by Apple yet, so macOS blocks it the first time you open it, and blocks the `orcnotes` CLI inside it too. You allow it once, in either of two ways.

### Allow it in System Settings

1. Open **Orc Notes** from `/Applications` or Spotlight. macOS says it couldn't verify that Orc Notes is free of malware, with **Done** and **Move to Trash**. Click **Done**.
2. Straight away, open **System Settings > Privacy & Security** and scroll to **Security**. It says Orc Notes was blocked. Click **Open Anyway**.
3. Enter your password, then click **Open** in the message that follows.

From then on Orc Notes opens like any other app. If `orcnotes` is still blocked in Terminal after that, which nothing has confirmed yet, clear the quarantine flag as the next section says.

**Open Anyway** appears only right after macOS blocked an open of the app, and only while that app is still in `/Applications`: if it isn't there, open the app again first. It stays for about an hour. On macOS 15 and later, Control-clicking the app and choosing Open no longer gets past the block.

### Or clear the quarantine flag in Terminal

This also unblocks `orcnotes` if it's still blocked after you allowed the app.

Homebrew marks everything it downloads as downloaded from the internet (the quarantine flag), and macOS checks quarantined apps and command-line tools before they first run. Until the app is allowed, running `orcnotes` stops with `Killed: 9`, or waits with no output while macOS shows its message. Clearing the flag from the app and the CLI inside it allows both at once:

```sh
xattr -dr com.apple.quarantine "/Applications/Orc Notes.app"
```

Do this only for a copy installed from the Hexsis tap.

## Updates

- The app checks for a newer release at most once a day and updates itself, with the CLI inside it, so both stay on one version. Settings has the switch that turns update checks off.
- `orcnotes update` hands the update to the app.
- `brew upgrade` leaves Orc Notes alone, because the cask is marked as updating itself. If the app ever can't update itself, `brew upgrade --cask --greedy orc-notes` reinstalls the newest release from the tap and keeps your data.

## Remove

```sh
brew uninstall --cask orc-notes
```

This removes the app and the `orcnotes` link and keeps your data. `brew uninstall --zap --cask orc-notes` also deletes the data folder, `~/Library/Application Support/com.hexsis.orcnotes`, which holds every workspace's database, and the app's caches. Copies of the skill that the CLI installed into your coding agents' skill folders stay; remove them with `orcnotes skills remove` before you uninstall.
