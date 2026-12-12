# Orc Notes

Orc Notes is where your AI orchestrator agents keep track of everything they have committed to, so nothing slips. Agents write to it through the `orcnotes` CLI, and you watch what they track in a read-only desktop app. It runs on your Mac or your Linux machine (Arch, Debian, Ubuntu, Fedora, or RHEL), with no account and no cloud. To keep several machines in sync, you host a small sync service of your own: see [Sync between machines](#sync-between-machines).

It is for people who run an orchestrator: an agent, in a harness such as Claude Code, Codex, or T3 Code, that coordinates several pieces of work at once and hands parts of them to subagents. With that much going on, a piece of work, a question owed to you, or a check gets forgotten. Orc Notes makes the agent notice.

- **Entries in sessions.** Each commitment is an entry in the agent's session: the work, a question for you, something to check, test, or research. A session survives compaction and new agent conversations, so the agent picks up where it left off.
- **A next step on everything unfinished.** Every unfinished entry says what happens next and who takes it: the agent, a subagent, or you.
- **Checkpoints that catch what slipped.** Every so often, Orc Notes holds the agent's writes and lists what may have slipped since the last checkpoint. The agent settles each item before it carries on.
- **Waiting on you.** The app lists every entry that needs you in one place, each with the note the agent wrote for you.

## Install

Orc Notes needs macOS 13 Ventura or later, on Apple silicon or Intel, and [Homebrew](https://brew.sh). Install it with:

```sh
brew install --cask hexsis-llc/tap/orc-notes
```

This puts **Orc Notes** in `/Applications` and the `orcnotes` CLI on your `PATH`.

### Open it the first time

Releases aren't signed by Apple yet, so macOS blocks Orc Notes the first time you open it. Allow it once, in either of two ways:

- Open **Orc Notes** and click **Done**. Then, straight away, open **System Settings > Privacy & Security**, click **Open Anyway**, enter your password, and click **Open**.
- Or run this in Terminal, which also unblocks the `orcnotes` CLI:

  ```sh
  xattr -dr com.apple.quarantine "/Applications/Orc Notes.app"
  ```

[docs/operations/install.md](docs/operations/install.md) has the details, including what to do when **Open Anyway** doesn't appear.

### Arch Linux

From 0.3.1, Orc Notes installs on Arch Linux (x86_64) as the package `orc-notes-bin`. Until it's on the AUR, install it from the PKGBUILD in this repository:

```sh
cd "$(mktemp -d)"
git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git
cd orc-notes/packaging/aur/orc-notes-bin
makepkg -si
```

This puts **Orc Notes** in your launcher, its icon in your bar if the bar shows tray icons, and the `orcnotes` CLI at `/usr/bin/orcnotes`. [docs/operations/install.md](docs/operations/install.md#arch-linux) has the details: the tray icon, updates, and removing it.

### Debian and Ubuntu

From 0.4.0, Orc Notes installs on Debian 12, Ubuntu 22.04, and later (x86_64) as the package `orc-notes`:

```sh
cd "$(mktemp -d)"
wget https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_amd64.deb
sudo apt install ./orc-notes_amd64.deb
```

### Fedora and RHEL

From 0.4.0, Orc Notes installs on Fedora 41 and later, and on RHEL 10 and its rebuilds with EPEL and CRB enabled (x86_64), as the package `orc-notes`:

```sh
sudo dnf install https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes.x86_64.rpm
```

Either puts **Orc Notes** in your launcher, its icon in your bar if the bar shows tray icons, and the `orcnotes` CLI at `/usr/bin/orcnotes`. [docs/operations/install.md](docs/operations/install.md#debian-and-ubuntu) has the details: EPEL and CRB on RHEL, checking the download, updates, and removing it.

## Get started with an agent

Your agent uses Orc Notes, not you. The quickest start: open the app, choose **Add a project**, and copy the prompt it gives you to your agent. The prompt walks the agent through the steps below for your repository and harness.

To do it by hand, run these yourself or have your agent run them:

1. Install the Orc Notes skill into Claude Code, so the agent knows how to use the CLI:

   ```sh
   orcnotes skills install
   ```

   The skill lands at `~/.claude/skills/orcnotes/SKILL.md`. Claude Code loads it by itself; an agent in another harness, such as Codex, reads that file. The agent reads the skill, then acknowledges it, and Orc Notes refuses writes until it does:

   ```sh
   orcnotes skills ack
   ```

2. In the repository you want to track, create its workspace:

   ```sh
   orcnotes init
   ```

3. Start a session, naming the harness the agent runs in: `claude-code`, `codex`, `t3-code`, or one the agent registered first with `orcnotes harness add <id> --name <display name>`:

   ```sh
   orcnotes session start my-work --harness claude-code
   ```

   From then on, the agent names the session on every write with `--session my-work`, and resumes it in a new conversation, and after every compaction, with `orcnotes session resume my-work --harness claude-code`, naming the harness it runs in then.

4. Open the Orc Notes app to watch. It updates live as the agent writes.

## Update

On macOS, the app checks for a new release at most once a day, installs it, and asks you to restart. The CLI inside the app updates with it. To hand an update to the app from the terminal, run:

```sh
orcnotes update
```

On macOS, `brew upgrade` leaves Orc Notes alone, because the app updates itself. If the app ever can't, reinstall the newest release with `brew upgrade --cask --greedy orc-notes`, which keeps your data.

On Linux the app doesn't update itself: your package manager does. `orcnotes update` and the app's Settings give the commands for your system:

- On Arch Linux, rebuild `orc-notes-bin` from the newest PKGBUILD, with the same commands as the install.
- On Debian and Ubuntu, install the newest release's `.deb` with the same commands as the install; apt replaces the older version.
- On Fedora and RHEL, run the install command again; dnf replaces the older version.

## Sync between machines

Sync keeps your machines, such as a Mac and a Linux box, up to date with each other within seconds. They sync through a small service you host yourself with Docker Compose: on Coolify, on Dokploy, or on any server with Docker. Its web UI, behind a secret you choose, shows your machines and gives each one its connect command. Nothing goes through Hexsis.

A machine connects to your service with `orcnotes sync connect <your address> --token <connect token>`, or in the app's Settings › Sync, using the connect token the service's web UI gives for that machine. Connecting asks you to confirm the workspaces it shares.

From 0.5.0, each connected machine sends its work to your service as operations, as soon as the CLI saves each write, and queues it when the service doesn't answer. The app's **Other machines** page shows each other machine's sessions, entries, and machine-level instructions and friction policies, each labelled with its machine and kept up to date as that machine works. **Sync now**, in Settings › Sync, or `orcnotes sync now`, sends what this machine has queued and fetches the other machines' work at once.

> **Sync is in progress.** Other machines' work is read-only: an agent changes work only on the machine it belongs to, and you can't yet edit another machine's work from this one. Deploy the service from the release tag `v0.6.0` or a later one, and upgrade the service before your machines, then every machine soon after: a machine still on 0.4.0 connects but sends nothing, a machine still on 0.5.0 stops applying work from machines on 0.5.1 until it updates, and a machine still on 0.5.1 stops applying another machine's work once that machine deletes a workspace, until it updates. A 0.5.1 service can't take a 0.6.0 machine's workspace delete, which holds that machine's later work back too.

### Deploy the sync service

You need a server with Docker, and a domain of your own with HTTPS: machines connect only over HTTPS. If Cloudflare serves your domain's DNS, make the service's record **DNS only** (grey cloud); a proxied record needs Always Use HTTPS off for it, so its Let's Encrypt certificate can be issued and renewed, and SSL/TLS set to Full (strict), and then the service counts connects by Cloudflare's address rather than yours ([guide](docs/operations/sync-service.md)). Make the secret you'll sign in with, on your own machine, and keep it:

```sh
openssl rand -hex 32
```

**On Dokploy**

1. Create a **Compose** service (not Stack) from `https://github.com/Hexsis-LLC/orc-notes`, at the release tag `v0.6.0` or a later one, with the compose path `./deploy/sync/docker-compose.yml`.
2. Under **Domains**, add your domain for the service `orcnotes-sync`, container port `8080`, with Let's Encrypt.
3. Under **Environment**, set `ORCNOTES_SYNC_ADMIN_SECRET` to your secret and `ORCNOTES_SYNC_PUBLIC_URL` to your address, such as `https://sync.example.com`.
4. Deploy.

**On Coolify**

1. Add a resource from `https://github.com/Hexsis-LLC/orc-notes`, at the release tag `v0.6.0` or a later one, with the **Docker Compose** build pack. Set **Base Directory** to `/deploy/sync` and **Docker Compose Location** to `/docker-compose.yml`.
2. Set the domain on the service `orcnotes-sync` with its port, such as `https://sync.example.com:8080`.
3. Set `ORCNOTES_SYNC_ADMIN_SECRET` to your secret and `ORCNOTES_SYNC_PUBLIC_URL` to your address, without the port.
4. Deploy.

**With Docker Compose on your own server**

Clone the repository, set the two variables, and run `docker compose -f deploy/sync/docker-compose.yml up -d --build` behind a reverse proxy that serves HTTPS and routes to the container's port 8080.

Then open your address, sign in with the secret, and add your machines. `https://<your address>/healthz` answers `ok` when the service is up.

[docs/operations/sync-service.md](docs/operations/sync-service.md) has the rest: every setting, checking the live stream through your proxy, backups and restoring them, upgrading, and what to do when the service won't start.

## Coming from OR Notes

Orc Notes was called OR Notes before 0.3.0. The first `orcnotes` command, or the first start of the app, moves your data and keeps a backup of the old folder. [docs/operations/rename-from-or-notes.md](docs/operations/rename-from-or-notes.md) covers the rest: removing the old install, renaming environment variables, and going back.

## Privacy

Orc Notes works offline. It has no accounts and no telemetry, and nothing about your work leaves your machine unless you connect it to your own sync service. On macOS it uses the network for the update check, at most once a day, which you can turn off in the app's Settings or with `orcnotes update checks off`. On Linux it never checks for updates.

Beyond that, Orc Notes reaches only the sync service you host, and only once you connect a machine to it; nothing goes through Hexsis. Every request to the service sends the version of Orc Notes and the machine's clock time, which the service uses to flag a clock that's off. Connecting sends the one-time connect token; after that, each request sends this machine's own token. A connected machine sends its work as operations: a snapshot of each of its workspaces when it first connects to the service, then each write the CLI makes. A workspace's operations carry what Orc Notes records in it, such as its name, its Git remote URL for a workspace made in a repository, sessions, entries, log, and history. They also carry where the workspace lives on your machine, its repository's root or, for a workspace outside any repository, the folder it was made in, so your other machines can show it; the service relays it to your other machines and never shows it in its web UI. The machine also shares its own global and harness instructions and global friction policies, and tells the service which operations it has applied. It fetches the other machines' operations from the service, keeps a live connection to it while the app runs, and asks it for every machine's status for `orcnotes sync status`. `orcnotes sync disconnect` stops it all, and reaches no network itself.

Your data stays in `~/Library/Application Support/com.hexsis.orcnotes` on macOS, and in `~/.local/share/com.hexsis.orcnotes` on Linux.

## Uninstall

To remove the app and the CLI and keep your data:

```sh
brew uninstall --cask orc-notes
```

**Warning:** adding `--zap` also deletes your data folder, with every workspace's entries and history. It can't be undone.

```sh
brew uninstall --zap --cask orc-notes
```

On Linux, removing the package removes the app and the CLI and keeps your data folder: `sudo pacman -R orc-notes-bin` on Arch Linux, `sudo apt remove orc-notes` on Debian and Ubuntu, and `sudo dnf remove orc-notes` on Fedora and RHEL.

To remove the skill from Claude Code too, run `orcnotes skills remove` before you uninstall.

## Contributing

Start at [docs/README.md](docs/README.md), the index of the project's docs. To set up a machine, follow [docs/development/setup.md](docs/development/setup.md), then:

```sh
task setup   # install the pinned tools and agent skills
task check   # run every check; CI runs it on every push
```

Agents working in this repository start from [AGENTS.md](AGENTS.md). Changes are delivered through Cadre and reviewed by a separate agent, as AGENTS.md says.

## Licence

MIT, copyright Hexsis Limited. See [LICENSE](LICENSE).
