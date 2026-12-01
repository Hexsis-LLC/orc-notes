# Orc Notes

Orc Notes is where your AI orchestrator agents keep track of everything they have committed to, so nothing slips. Agents write to it through the `orcnotes` CLI, and you watch what they track in a read-only desktop app. It runs on your Mac or your Arch Linux machine, with no account and no cloud.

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

3. Start a session, naming the harness the agent runs in: `claude-code`, `codex`, or `t3-code`:

   ```sh
   orcnotes session start my-work --harness claude-code
   ```

   From then on, the agent names the session on every write with `--session my-work`, and resumes it in a new conversation with `orcnotes session resume my-work`.

4. Open the Orc Notes app to watch. It updates live as the agent writes.

## Update

On macOS, the app checks for a new release at most once a day, installs it, and asks you to restart. The CLI inside the app updates with it. To hand an update to the app from the terminal, run:

```sh
orcnotes update
```

On macOS, `brew upgrade` leaves Orc Notes alone, because the app updates itself. If the app ever can't, reinstall the newest release with `brew upgrade --cask --greedy orc-notes`, which keeps your data.

On Linux the app doesn't update itself: your package manager does. `orcnotes update` and the app's Settings give the commands.

## Sync between machines

Sync is coming. It keeps your machines, such as a Mac and a Linux box, up to date with each other within seconds, through a small sync service you host yourself with Docker Compose, on Coolify, Dokploy, or any server. The service has a web UI, behind a secret you set, that shows your machines and gives each one its connect command. Nothing goes through Hexsis.

The service itself is ready to deploy from `main`: [docs/operations/sync-service.md](docs/operations/sync-service.md) covers deploying it, backing it up, restoring, and upgrading. Orc Notes itself can't connect to it yet; `orcnotes sync connect` and the app's Settings › Sync come in a later release, and until then nothing leaves your machine.

## Coming from OR Notes

Orc Notes was called OR Notes before 0.3.0. The first `orcnotes` command, or the first start of the app, moves your data and keeps a backup of the old folder. [docs/operations/rename-from-or-notes.md](docs/operations/rename-from-or-notes.md) covers the rest: removing the old install, renaming environment variables, and going back.

## Privacy

Orc Notes works offline. It has no accounts and no telemetry, and nothing about your work leaves your machine. On macOS its only network use is the update check, at most once a day, which you can turn off in the app's Settings or with `orcnotes update checks off`. On Linux it uses no network at all.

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

On Arch Linux, `sudo pacman -R orc-notes-bin` removes the app and the CLI and keeps your data folder.

To remove the skill from Claude Code too, run `orcnotes skills remove` before you uninstall.

## Contributing

Start at [docs/README.md](docs/README.md), the index of the project's docs. To set up a machine, follow [docs/development/setup.md](docs/development/setup.md), then:

```sh
task setup   # install the pinned tools and agent skills
task check   # run every check before you push
```

Agents working in this repository start from [AGENTS.md](AGENTS.md). Changes are delivered through Cadre and reviewed by a separate agent, as AGENTS.md says.

## Licence

MIT, copyright Hexsis Limited. See [LICENSE](LICENSE).
