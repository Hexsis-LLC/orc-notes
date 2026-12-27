<p align="center">
  <img src="apps/desktop/src-tauri/icons/128x128@2x.png" width="128" height="128" alt="The Orc Notes app icon: an orc peering over the note it holds">
</p>

<h1 align="center">Orc Notes</h1>

<p align="center">A local CLI and desktop app where AI orchestrator agents track their commitments.</p>

<p align="center">
  <a href="https://github.com/Hexsis-LLC/orc-notes/releases/latest"><img src="https://img.shields.io/github/v/release/Hexsis-LLC/orc-notes?label=release" alt="Latest release"></a>
  <a href="https://github.com/Hexsis-LLC/orc-notes/actions/workflows/check.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/Hexsis-LLC/orc-notes/check.yml?branch=main&label=task%20check" alt="task check on main"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Hexsis-LLC/orc-notes?label=licence" alt="Licence: MIT"></a>
  <a href="#install"><img src="https://img.shields.io/badge/platforms-macOS_%C2%B7_Arch_Linux_%C2%B7_Debian%2FUbuntu_%C2%B7_Fedora%2FRHEL_%C2%B7_Windows-555" alt="Platforms: macOS, Arch Linux, Debian and Ubuntu, Fedora and RHEL, Windows"></a>
</p>

Orc Notes is where your AI orchestrator agents keep track of everything they have committed to, so nothing slips. Agents write to it through the `orcnotes` CLI, and you watch what they track in a read-only desktop app. It runs on your Mac, your Linux machine (Arch, Debian, Ubuntu, Fedora, or RHEL), or your Windows PC, with no account and no cloud. To keep several machines in sync, you host a small sync service of your own: see [Sync between machines](#sync-between-machines).

## Why Orc Notes

It is for people who run an orchestrator: an agent, in a harness such as Claude Code, Codex, or T3 Code, that coordinates several pieces of work at once and hands parts of them to subagents. With that much going on, a piece of work, a question owed to you, or a check gets forgotten. Orc Notes makes the agent notice.

- **Entries in sessions.** Each commitment is an entry in the agent's session: the work, a question for you, something to check, test, or research. A session survives compaction and new agent conversations, so the agent picks up where it left off.
- **A next step on everything unfinished.** Every unfinished entry says what happens next and who takes it: the agent, a subagent, or you.
- **Checkpoints that catch what slipped.** Every so often, Orc Notes holds the agent's writes and lists what may have slipped since the last checkpoint. The agent settles each item before it carries on.
- **Waiting on you.** The app lists every entry that needs you in one place, each with the note the agent wrote for you.

## What it looks like

A workspace's entries, grouped by status, with what's waiting on you first:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/workspace-list-dark.png">
  <img src="docs/screenshots/workspace-list-light.png" alt="The Orc Notes app showing the entries of a demo web shop's workspace as a list: two questions waiting on you at the top, then the entries to do and in progress, such as adding retries to the payment webhook and migrating the orders table, each with its status, workflow, and session">
</picture>

An entry that needs you, with the note the agent wrote for you and its versions:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/entry-dark.png">
  <img src="docs/screenshots/entry-light.png" alt="An entry in the Orc Notes app asking you to pick an error-tracking service: the agent's note for you, with what it needs, why, three options, and its recommendation, beside the entry's status, workflow, session, and versions">
</picture>

The map of a session's entries, with what blocks what and the fog still to clear:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/map-dark.png">
  <img src="docs/screenshots/map-light.png" alt="The Orc Notes map of the demo shop's session: entries as cards on a dotted canvas, with arrows from the webhook retries, the orders migration, and the load tests to verifying the staging deploy, and from there to shipping checkout to production, with fog items beside them">
</picture>

## Install

### macOS

Orc Notes needs macOS 13 Ventura or later, on Apple silicon or Intel, and [Homebrew](https://brew.sh). Install it with:

```sh
brew install --cask hexsis-llc/tap/orc-notes
```

This puts **Orc Notes** in `/Applications` and the `orcnotes` CLI on your `PATH`.

<details>
<summary><b>Open it the first time</b></summary>

Releases aren't signed by Apple yet, so macOS blocks Orc Notes the first time you open it. Allow it once, in either of two ways:

- Open **Orc Notes** and click **Done**. Then, straight away, open **System Settings > Privacy & Security**, click **Open Anyway**, enter your password, and click **Open**.
- Or run this in Terminal, which also unblocks the `orcnotes` CLI:

  ```sh
  xattr -dr com.apple.quarantine "/Applications/Orc Notes.app"
  ```

[docs/operations/install.md](docs/operations/install.md) has the details, including what to do when **Open Anyway** doesn't appear.

</details>

### Linux

<details>
<summary><b>Arch Linux</b></summary>

Orc Notes installs on Arch Linux (x86_64) as the package `orc-notes-bin`. Until it's on the AUR, install it from the PKGBUILD in this repository:

```sh
cd "$(mktemp -d)"
git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git
cd orc-notes/packaging/aur/orc-notes-bin
makepkg -si
```

This puts **Orc Notes** in your launcher, its icon in your bar if the bar shows tray icons, and the `orcnotes` CLI at `/usr/bin/orcnotes`. [docs/operations/install.md](docs/operations/install.md#arch-linux) has the details: the tray icon, updates, and removing it.

</details>

<details>
<summary><b>Debian and Ubuntu</b></summary>

Orc Notes installs on Debian 12, Ubuntu 22.04, and later (x86_64) as the package `orc-notes`:

```sh
cd "$(mktemp -d)"
wget https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_amd64.deb
sudo apt install ./orc-notes_amd64.deb
```

This puts **Orc Notes** in your launcher, its icon in your bar if the bar shows tray icons, and the `orcnotes` CLI at `/usr/bin/orcnotes`. [docs/operations/install.md](docs/operations/install.md#debian-and-ubuntu) has the details: checking the download, updates, and removing it.

</details>

<details>
<summary><b>Fedora and RHEL</b></summary>

Orc Notes installs on Fedora 41 and later, and on RHEL 10 and its rebuilds with EPEL and CRB enabled (x86_64), as the package `orc-notes`:

```sh
sudo dnf install https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes.x86_64.rpm
```

This puts **Orc Notes** in your launcher, its icon in your bar if the bar shows tray icons, and the `orcnotes` CLI at `/usr/bin/orcnotes`. [docs/operations/install.md](docs/operations/install.md#fedora-and-rhel) has the details: EPEL and CRB on RHEL, checking the download, updates, and removing it.

</details>

### Windows

Orc Notes needs Windows 10 or 11 (x86_64).

1. Download [orc-notes_x64-setup.exe](https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_x64-setup.exe) and run it. It isn't signed yet, so Windows may say "Windows protected your PC": click **More info**, then **Run anyway**.
2. Open a new terminal, check that `orcnotes --version` answers, and start your agent from there. A program that was open during the install, such as your editor, doesn't find `orcnotes` until you close it completely and open it again.

This puts **Orc Notes** in your Start menu and on your desktop. [docs/operations/install.md](docs/operations/install.md#windows) has the details.

## Get started with an agent

Your agent uses Orc Notes, not you. On a fresh install, set up your first repository from the terminal: run these steps in order, yourself or through your agent.

1. Install the Orc Notes skill for Claude Code, Codex, Antigravity, and Grok Build, so the agent knows how to use the CLI:

   ```sh
   orcnotes skills install --all
   ```

   This writes two copies: one for Claude Code, at `~/.claude/skills/orcnotes/SKILL.md`, and one that Codex, Antigravity, and Grok Build share, at `~/.agents/skills/orcnotes/SKILL.md`. Claude Code loads it by itself. Codex shows the agent only the skill's name and path, so start your message with `$orcnotes` there. The agent reads the skill, then acknowledges it, and Orc Notes refuses writes until it does:

   ```sh
   orcnotes skills ack
   ```

2. In the repository you want to track, create its workspace:

   ```sh
   orcnotes init
   ```

3. Start a session, naming the harness the agent runs in: `claude-code`, `codex`, `antigravity`, `grok-build`, `t3-code`, or one the agent registered first with `orcnotes harness add <id> --name <display name>`:

   ```sh
   orcnotes session start my-work --harness claude-code
   ```

   From then on, the agent names the session on every write with `--session my-work`, and resumes it in a new conversation, and after every compaction, with `orcnotes session resume my-work --harness claude-code`, naming the harness it runs in then.

4. Open the Orc Notes app to watch. It updates live as the agent writes.

Orc Notes creates its database the first time a command needs it: `orcnotes skills ack`, in step 1. Until then, the app's views of work show **No Orc Notes database yet**, with these steps in order, while **Add a project** and **Settings** open as usual. **Add a project** gives you a prompt to copy to your agent for any repository, your first included. The prompt walks the agent through the same steps for that repository and harness.

## Update

On macOS, the app checks for a new release by itself at most once a day, and its sidebar and Settings › Updates show when one is out. **Update app** in Settings downloads and installs it, with the CLI inside the app, and **Restart Orc Notes** then starts the new version. To have the app download and install it from the terminal, run:

```sh
orcnotes update
```

`orcnotes update` has the app look for the newest release right away, unless it looked in the last five minutes and found nothing newer.

On macOS, `brew upgrade` leaves Orc Notes alone, because the app updates itself. If the app ever can't, reinstall the newest release with `brew upgrade --cask --greedy orc-notes`, which keeps your data.

On Linux the app doesn't update itself: your package manager does. `orcnotes update` and the app's Settings give the commands for your system:

- On Arch Linux, rebuild `orc-notes-bin` from the newest PKGBUILD, with the same commands as the install.
- On Debian and Ubuntu, install the newest release's `.deb` with the same commands as the install; apt replaces the older version.
- On Fedora and RHEL, run the install command again; dnf replaces the older version.

Version 0.8.0 on Windows can't update itself: download the [newest installer](https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_x64-setup.exe) and run it over the installed copy, once. Close Orc Notes and your agents' terminals first. On the page **Already Installed**, choose **Do not uninstall** and click **Next**. It updates the app and the CLI together and keeps your data. Later versions update as on macOS, except that **Restart Orc Notes** is what installs the update.

## Sync between machines

Sync keeps your machines, such as a Mac and a Linux box, up to date with each other within seconds. They sync through a small service you host yourself with Docker Compose: on Coolify, on Dokploy, or on any server with Docker. Its web UI, behind a secret you choose, shows your machines and gives each one its connect command. Nothing goes through Hexsis.

A machine connects to your service with `orcnotes sync connect <your address> --token <connect token>`, or in the app's Settings › Sync, which opens before Orc Notes is set up on that machine too, using the connect token the service's web UI gives for that machine. Connecting asks you to confirm the workspaces it shares. A machine connected in the app before its database exists, or while the database is at an older version, waits for the CLI to create or update it, since the app never does: sync starts once `orcnotes skills ack` creates it on a new machine, or once the next `orcnotes` command updates it.

Each connected machine sends its work to your service as operations, as soon as the CLI saves each write, and queues it when the service doesn't answer. The app's **Other machines** page shows each other machine's sessions, entries, and machine-level instructions and friction policies, each labelled with its machine and kept up to date as that machine works. **Sync now**, in Settings › Sync, or `orcnotes sync now`, sends what this machine has queued and fetches the other machines' work at once.

When you work on one repository from several machines, ask your agent to link them, or run `orcnotes workspace link <workspace> --reason <text>` in the repository on one of them. Every linked machine then shows them as one project, in the app and the CLI, with each entry marked with its machine. Each machine still changes only its own work, and an agent can merge entries that are the same work or carry on another machine's. `orcnotes workspace unlink` takes a machine out again.

> **Upgrade in this order.** Deploy the service from the release tag `v0.10.0` or a later one, before any machine runs 0.10.0: an older service refuses that machine's work, which then waits on the machine until you upgrade the service. When a new release comes out, upgrade the service before your machines, then every machine soon after, and link projects only once every machine runs 0.8.0 or later: an older one shows nothing new from the others until you update it.

### Deploy the sync service

You need a server with Docker, and a domain of your own with HTTPS: machines connect only over HTTPS. If Cloudflare serves your domain's DNS, make the service's record **DNS only** (grey cloud); a proxied record needs Always Use HTTPS off for it, so its Let's Encrypt certificate can be issued and renewed, and SSL/TLS set to Full (strict), and then the service counts connects by Cloudflare's address rather than yours ([guide](docs/operations/sync-service.md)). Make the secret you'll sign in with, on your own machine, and keep it:

```sh
openssl rand -hex 32
```

Then deploy it on the platform you use:

<details>
<summary><b>On Dokploy</b></summary>

1. Create a **Compose** service (not Stack) from `https://github.com/Hexsis-LLC/orc-notes`, at the release tag `v0.10.0` or a later one, with the compose path `./deploy/sync/docker-compose.yml`.
2. Under **Domains**, add your domain for the service `orcnotes-sync`, container port `8080`, with Let's Encrypt.
3. Under **Environment**, set `ORCNOTES_SYNC_ADMIN_SECRET` to your secret and `ORCNOTES_SYNC_PUBLIC_URL` to your address, such as `https://sync.example.com`.
4. Deploy.

</details>

<details>
<summary><b>On Coolify</b></summary>

1. Add a resource from `https://github.com/Hexsis-LLC/orc-notes`, at the release tag `v0.10.0` or a later one, with the **Docker Compose** build pack. Set **Base Directory** to `/deploy/sync` and **Docker Compose Location** to `/docker-compose.yml`.
2. Set the domain on the service `orcnotes-sync` with its port, such as `https://sync.example.com:8080`.
3. Set `ORCNOTES_SYNC_ADMIN_SECRET` to your secret and `ORCNOTES_SYNC_PUBLIC_URL` to your address, without the port.
4. Deploy.

</details>

<details>
<summary><b>With Docker Compose on your own server</b></summary>

Clone the repository, set the two variables, and run `docker compose -f deploy/sync/docker-compose.yml up -d --build` behind a reverse proxy that serves HTTPS and routes to the container's port 8080.

</details>

Then open your address, sign in with the secret, and add your machines. `https://<your address>/healthz` answers `ok` when the service is up.

[docs/operations/sync-service.md](docs/operations/sync-service.md) has the rest: every setting, checking the live stream through your proxy, backups and restoring them, upgrading, and what to do when the service won't start.

## Privacy

Orc Notes works offline. It has no accounts and no telemetry, and nothing about your work leaves your machine unless you connect it to your own sync service. On macOS and Windows it uses the network for updates: it checks for one by itself at most once a day, and checks or downloads when you press **Check now** or **Update app** or run `orcnotes update`. You can turn all of that off in the app's Settings or with `orcnotes update checks off`. On Linux it never checks for updates.

<details>
<summary><b>What a connected machine sends to your sync service</b></summary>

Beyond that, Orc Notes reaches only the sync service you host, and only once you connect a machine to it; nothing goes through Hexsis. Every request to the service sends the version of Orc Notes and the machine's clock time, which the service uses to flag a clock that's off. Connecting sends the one-time connect token; after that, each request sends this machine's own token.

A connected machine sends its work as operations: a snapshot of each of its workspaces when it first connects to the service, then each write the CLI makes. From 0.10.0, once every machine runs it, a machine also sends a full copy of a workspace again after many changes, or when it removes old deleted work, and the service then drops the changes that copy replaces. A workspace's operations carry what Orc Notes records in it, such as its name, its Git remote URL for a workspace made in a repository, sessions, entries, log, and history. They also carry where the workspace lives on your machine, its repository's root or, for a workspace outside any repository, the folder it was made in, so your other machines can show it; the service relays it to your other machines and never shows it in its web UI.

The machine also shares its own global and harness instructions, its global friction policies, and the harnesses its agents registered, and tells the service which operations it has applied. It fetches the other machines' operations from the service, keeps a live connection to it while the app runs, and asks it for every machine's status for `orcnotes sync status`. `orcnotes sync disconnect` stops it all, and reaches no network itself.

</details>

Your data stays in `~/Library/Application Support/com.hexsis.orcnotes` on macOS, in `~/.local/share/com.hexsis.orcnotes` on Linux, and in `%APPDATA%\com.hexsis.orcnotes` on Windows.

Work your agent deletes can be restored for 14 days, then it's removed for good. In a session still in use, log lines go after 30 days, once the agent has looked back over them in a retro. On a machine that syncs, both can take up to a week longer, and backups hold the removed text until they age out: for about 30 more days on the machine, and in the sync service's nightly backups, of which it keeps the newest 7 unless you set another number. A machine that syncs removes nothing while its sync is paused, or until every other machine runs 0.10.0 or later.

## Uninstall

On macOS, to remove the app and the CLI and keep your data:

```sh
brew uninstall --cask orc-notes
```

**Warning:** adding `--zap` also deletes your data folder, with every workspace's entries and history. It can't be undone.

```sh
brew uninstall --zap --cask orc-notes
```

On Linux, removing the package removes the app and the CLI and keeps your data folder:

- On Arch Linux: `sudo pacman -R orc-notes-bin`
- On Debian and Ubuntu: `sudo apt remove orc-notes`
- On Fedora and RHEL: `sudo dnf remove orc-notes`

On Windows, remove **Orc Notes** in **Settings > Apps > Installed apps**, and leave **Delete the application data** unticked: ticking it deletes every note, for good. This also takes `%LOCALAPPDATA%\Orc Notes` out of your `PATH`.

To remove the skill from Claude Code, Codex, Antigravity, and Grok Build too, run `orcnotes skills remove --all` before you uninstall.

## Contributing

Start at [docs/README.md](docs/README.md), the index of the project's docs. To set up a machine, follow [docs/development/setup.md](docs/development/setup.md), then:

```sh
task setup   # install the pinned tools and agent skills
task check   # run every check; CI runs it on every push
```

Agents working in this repository start from [AGENTS.md](AGENTS.md). Changes are delivered through Cadre and reviewed by a separate agent, as AGENTS.md says.

## Licence

MIT, copyright Hexsis Limited. See [LICENSE](LICENSE).
