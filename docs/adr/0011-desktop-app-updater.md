---
status: accepted
---

# Build updates on Tauri's updater plugin and a core updates module, switched off until the release track

> Amended on 2026-11-30: the release source is no longer the one thing in Orc Notes that may reach the network. The owner decided that a connected machine also syncs with a service the owner hosts ([decision](../product-decisions.md#sync-only-between-the-owners-own-machines-opt-in)), through its own client from phase 2 of the `sync-service` track ([ADR 0016](0016-sync-transport.md)). The updater, its source, and its switch don't change.

> Amended on 2026-11-30: the updater is macOS-only. `tauri-plugin-updater` becomes a macOS-only dependency; on Linux the core reports that the system package manager delivers updates, the app runs no check and reaches no network, and `orcnotes update` and `orcnotes update checks` refuse with `UPDATES_FROM_PACKAGE_MANAGER` ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur), [ADR 0014](0014-linux-release.md)).

> Amended on 2026-12-25: a release is signed in GitHub Actions, in a job an owner approves and that builds nothing, not on the owner's Mac ([decision](../product-decisions.md#build-each-release-in-github-actions-approved-by-an-owner), [ADR 0013](0013-release-pipeline.md)).

> Amended on 2026-12-25: the updater runs on macOS and Windows, with the same endpoint, key, and timeouts. On Windows the plugin's install starts the installer and ends the app at once, so the app keeps the verified download and installs it when the person restarts. Linux still has none ([decision](../product-decisions.md#update-orc-notes-from-the-app-on-windows), [ADR 0032](0032-windows-release.md#updates)).

> Amended on 2026-11-30: the release track switched updates on. `ENABLED` is true; `UPDATER_PUBLIC_KEY` embeds `packaging/updater/update-key.pub` and `UPDATER_ENDPOINT` is `https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/latest.json`, both also in `tauri.conf.json`'s `plugins.updater`, which the plugin reads when it loads. `AppReleaseSource` asks the plugin's check, on a blocking thread; the app runs the automatic check at most once a day while checks are on; the commands `install_update` and `restart_app` download, verify, and install the update, then restart only when the person asks. A release is signed on the owner's Mac, not in CI ([ADR 0013](0013-release-pipeline.md)). `orcnotes update` hands the update to the app through `orcnotes://app/update` ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

> Amended on 2026-11-30: the app is now Orc Notes and the core `orcnotes_core`; `RELEASE_REPOSITORY` and `REPOSITORY_URL` point at `Hexsis-LLC/orc-notes`, the repository's name since the owner renamed it, and the release track switches updates on ([decision](../product-decisions.md#rename-or-notes-to-orc-notes), [ADR 0012](0012-rename-to-orc-notes.md)).

Each OR Notes release is one bundle (the desktop app, the CLI, and the skill at one version) from GitHub Releases, updated through the app's updater or `ornotes update` after a check at most once a day, with one setting that turns checks off ([decision](../product-decisions.md#ship-one-bundle-from-github-releases-macos-first)). The owner asked on 2026-11-29 for the Settings screen to show all of it now, "even though it's switched off in the background, in the backend" ([decision](../product-decisions.md#show-every-update-setting-built-and-switched-off)). Updates are the only network traffic OR Notes may make ([decision](../product-decisions.md#keep-or-notes-offline-only-and-open-source)), so the switch that keeps them off has to hold everywhere.

## The core updates module

`ornotes_core::updates` holds everything the CLI and the app share, so `ornotes update` reuses it later:

- **The settings file**, `<data folder>/settings.json`: the update-check switch (`check_for_updates`, on by default), when the last check finished, the newest release it found, and each newer release acknowledged, once per version. A missing file or field takes its default; a file that isn't valid JSON is refused, naming it, never overwritten. Writes go to a temporary file renamed over the old one.
- **The release source**: the `ReleaseSource` trait, the one thing in OR Notes that may reach the network, and `RELEASE_REPOSITORY`, `exaby73/or-notes`.
- **Version comparison** over `semver`, **the once-a-day schedule** (`is_due`), and **the per-version acknowledgement** (`needs_acknowledgement`, `acknowledge`).
- **The release switch**, `updates::ENABLED`, false. While it's false, `check` returns `Disabled` with a plain reason before it reads the settings or asks any source. A test runs a check with a source that counts how often it's asked, and asserts zero, in the core and through the app's command.
- **Placeholders, not values:** `UPDATER_ENDPOINT` and `UPDATER_PUBLIC_KEY` are named strings (`RELEASE_TRACK_SETS_…`) that nothing reads while the switch is off. No signing key or endpoint is invented here.

## The app's updater

The app depends on `tauri-plugin-updater` `~2.14.1` (Apache-2.0 OR MIT), the official Tauri plugin, which verifies each download's minisign signature against the release's public key before installing it. It adds 48 crates to `Cargo.lock`, all under permissive licences compatible with MIT: MIT, Apache-2.0, ISC, BSD-3-Clause, Zlib, CC0-1.0, and CDLA-Permissive-2.0 (the `webpki-root-certs` data). The app registers the plugin only `if ornotes_core::updates::ENABLED`, so today it never loads; the capability grants the webview no updater permission, and the Rust commands, not the webview, would drive it. `AppReleaseSource` is where the release track connects the plugin's check to the core's `ReleaseSource`.

## What the release track does

Sets `ENABLED` to true, fills in the endpoint and public key, adds the signing key to Releases CI, connects `AppReleaseSource` to the plugin, and adds `ornotes update` to the CLI on the same module. Until then, Settings shows every control, and the ones that need a release are disabled with the reason.

## Considered Options

- **Our own HTTP client and download code.** Rejected: signature checking and replacing a running app bundle are what the plugin already does, reviewed, for Tauri apps.
- **A build feature that leaves the plugin out.** Rejected for now: one constant in the core is simpler to see and to test, and keeps the CLI and the app on one switch. The release track may move to a feature if build size matters.
- **No updater code until the release track.** Rejected: the owner asked to see it built, and the core module has to exist for the CLI's follow-up.

Accepted on 2026-11-29 ([track](https://github.com/exaby73/or-notes/issues/17)).
