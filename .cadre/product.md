# Product

## Project context

- Classification: `greenfield`
- Evidence: Cadre was set up before any source code existed: the agent-workflow setup (`0d69015`), the Cadre harness (`3eb43e0`), the recorded product definition (`2b796ad`), and the 2026-11-29 decisions on the front end, issue tracker, licence, instructions, and the first build (`ce5b6b2`). The first source code is the CLI proof of concept, merged in PR #4 (`b566bba`): the Cargo workspace with the core and CLI crates, and the skill. The strict CLI (version 0.2.0) followed in PR #27 (`b8e2837`), the desktop app in PR #22, tracking health (0.3.0) in PR #38, and the rename to Orc Notes in PR #44 (`298084d`) with its follow-up, PR #52 (`0aa66cd`). The Homebrew release came in PR #50 (`74ae0df`), the build of the first release, 0.3.0, and the Arch Linux release in PRs #55, #56, #60, #61, #62, and #67 (`7189e5c`), with the first Linux release, 0.3.1, in PRs #72 and #73 (`937073a`, `bfa5ed9`). The CI workflow came in PR #70 (`c21044d`), and phase 1 of the sync service in PR #68 (`de70ef7`). Today the crates are `crates/orcnotes-core`, `crates/orcnotes`, `apps/desktop/src-tauri`, `crates/release-tools` (the release's version, manifest, cask, PKGBUILD, and signature tools, and the tests of the repository's scripts), and `crates/orcnotes-sync-server` (the sync service, binary `orcnotes-sync`). The skill is in `skills/orcnotes/`; `packaging/` holds the Homebrew cask's template, the AUR package's PKGBUILD and `.SRCINFO` templates with the released `orc-notes-bin/` files, the Linux desktop file, and the updater's public key; `deploy/sync/` holds the sync service's `Dockerfile` and `docker-compose.yml`; and `.github/workflows/check.yml` is the CI workflow.

## Name and summary

**Orc Notes** ("ORC" abbreviates orchestrator, as in the orc from The Lord of the Rings; the owner renamed the product on 2026-11-29, [decision](../docs/product-decisions.md#rename-or-notes-to-orc-notes)) is a local desktop app and CLI where orchestrator agents keep track of everything they have committed to, so nothing slips. Agents record entries in sessions and move them through workflows whose statuses and transitions they define and evolve themselves. The desktop app is a live, read-only view for people. The owner can opt in to sync between their own machines through a sync service they host themselves. Orc Notes is open source under MIT, copyright Hexsis Limited.

The full v1 definition is in [docs/product/overview.md](../docs/product/overview.md), its terms in [GLOSSARY.md](../GLOSSARY.md), and the decisions behind it in [docs/product-decisions.md](../docs/product-decisions.md). This file summarises them for Cadre; where they differ, those docs win.

## Users and problems

- **Orchestrator agents (primary users).** An orchestrator running 7 or 8 pieces of work at once lets some slip and forgets them: the work itself, a question it owes the user, a check, a test, research, or a prototype. With every commitment recorded in Orc Notes it sees that something has slipped and picks it back up, including after compaction or in a new agent conversation. Only the orchestrator writes; it records what its subagents did.
- **The people who run orchestrators (secondary users).** They want to see what their orchestrators are tracking, what changed recently, and what is waiting on them, without asking the orchestrator, and to copy a link to any of it into the agent chat.

## Outcomes and success measures

- An orchestrator can list everything it has left unfinished at any time, and notices slipped work by checking often.
- An orchestrator that loses its context, or a new agent resuming a session, rebuilds its working picture from Orc Notes alone, including the current instructions that apply to it.
- Agents shape workflows to how they and the user work, without the tool imposing a process.
- People see agents' changes in the desktop app as they happen, and any entry, version, session, or filtered view can be shared as an `orcnotes://` link both ways.
- Orc Notes works with no network connection. Its network traffic is the macOS app checking for and downloading updates, and, from phase 2 of the `sync-service` track, syncing with the owner's own sync service, only on a machine the owner connects ([decision](../docs/product-decisions.md#sync-only-between-the-owners-own-machines-opt-in)). A machine that isn't connected works offline exactly as before: on Linux it makes no network traffic, and on macOS only the update check.

## Scope boundaries

In scope for v1:

- **Workspaces** (one per Git repository, shared by its worktrees, or named for work outside any repository), all in one SQLite database in the user's app-data folder.
- **Sessions** that any agent can resume, each with a **Session log** and a record of its events, closed only deliberately. An idle-after **Staleness rule** the agent declares marks a session stale, and starting or resuming another waits until each stale one is closed or kept with a reason; the agent proposes the cleanup to the user.
- **Entries** with a Markdown body, a **Human note** for people, a workflow and status, "part of", "blocked by", and "related to" links, and a full version history that keeps the reason for each consequential change; restorable deletion of finished entries only. An entry can't finish while it holds open fog, is blocked by an unfinished entry, or has unfinished children.
- Agent-defined **Workflows** with enforced transitions, four status groups, a "needs the human" flag, statuses and transitions that can require a reason, check-within **Staleness rules** on statuses, safe workflow migrations, a CLI-created baseline (or none, or a copy), and instructions stored in the database.
- **Instructions** in three layers: global, for every session on the machine; harness, for every session in one **Harness**, which each session records; and workspace. Each has a cadence (session start, resume, or reopen, every N writes, or session close). The CLI adds the instructions that come due to its normal output, and each stays pending until the agent acknowledges it; a pending start or every-N instruction holds the session's writes.
- **Maps** (an entry's children and fog, or a session's top-level entries and fog, combined into the workspace map) and **Fog items**, each belonging to one session and attached to any entry or to the session's top level, and each ending by promotion into an entry or by dismissal with a reason, borrowed from wayfinder's idea without its process.
- The `orcnotes` CLI, strict for agents: every write names its session, and the CLI refuses ambiguous, silent, or unchecked changes and waits for a current, acknowledged skill. Readable text by default, `--json` everywhere, references, and skill install and refresh for Claude Code and Codex. It makes no update request of its own: on macOS it reads the app's daily update check and `orcnotes update` hands the update to the app, and on Linux `orcnotes update` refuses with `UPDATES_FROM_PACKAGE_MANAGER`. From phase 2 of `sync-service`, a CLI on a connected machine sends each write to the owner's sync service after it commits, within a time limit, says whether it was sent or queued, and queues it when the service doesn't answer; an unreachable service is never silent and never a refusal ([decision](../docs/product-decisions.md#sync-from-the-app-and-the-cli)).
- The desktop app: workspace cards, a grouped list (default), map and optional Kanban views, activity feed, entry detail with versions and comparisons, a Waiting on you section, filters, live updates, and management of skills, versions, and updates. From phase 2 of `sync-service`, on a connected machine, it also holds a live connection to the sync service, applies other machines' changes through a separate sync worker, and connects and disconnects from Settings › Sync; people still change no work in it.
- **Sync between the owner's own machines, opt-in** ([decision](../docs/product-decisions.md#sync-only-between-the-owners-own-machines-opt-in), [plan](../docs/product-decisions.md#build-sync-to-the-approved-plan)), built in phases by the `sync-service` track:
  - The sync service, `orcnotes-sync`, is a Rust crate in this workspace that the owner hosts with Docker and Docker Compose, such as on Coolify or Dokploy, built from the repository; no image is published to a registry until the owner decides to, and there is no hosted Orc Notes service and no account ([decision](../docs/product-decisions.md#self-host-the-sync-service-with-docker-and-docker-compose)). It stores and relays operations and never runs the rules; the machines do.
  - Its small web UI signs in with the admin secret `ORCNOTES_SYNC_ADMIN_SECRET`, shows each machine's status and how to connect one, and shows machines and workspaces by name and count only, never any work.
  - Sign-in never locks ("No lock"): the defence is the secret, which must be at least 64 characters; the right secret always signs in, and only wrong tries are rate-limited per address ([decision](../docs/product-decisions.md#give-each-machine-its-own-sync-token)).
  - Each machine has its own token: the owner adds it in the web UI and gets a one-time connect token, which the machine swaps for its machine token. The service stores only hashes, and removing a machine stops its token at once.
  - The CLI and the app are the service's clients from phase 2. A synced workspace gets a portable ID that each machine links to its checkout, and the plan's twenty decisions and five rules say what syncs and how conflicts settle. End-to-end encryption is later and optional.
- One bundle (app, CLI, skill) at one version, from one GitHub Release per version for macOS and Arch Linux (x86_64). Windows and other Linux distributions come later.
  - On macOS it installs through the Homebrew cask `orc-notes` from the Hexsis tap ([decision](../docs/product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)), and the app updates itself and the CLI inside it.
  - On Arch Linux it installs as the package `orc-notes-bin` ([decision](../docs/product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur)): from the repository's PKGBUILD with `makepkg -si` until the package is on the AUR, which waits for the owner's AUR account, then with `yay -S orc-notes-bin`. The app's updater is off on Linux, so the system package manager updates the app and the CLI together, and `orcnotes update` refuses with the commands that update the package. The app shows a tray icon, and closing its window hides it there, or quits where no bar hosts the icon.
  - Releases are unsigned for now, and each is built on the owner's own machines, the Mac build on the Mac and the Linux build on the Arch machine, and uploaded with `gh`. CI runs `task check` and builds and publishes nothing ([decision](../docs/product-decisions.md#run-task-check-in-ci-on-every-pull-request)).

The first build was a proof of concept: the CLI and its skill for Claude Code, completed in the `cli-proof-of-concept` track. The `strict-cli` track then made the CLI as strict as possible for agents (version 0.2.0, database schema version 4). The `desktop-app` track built the read-only app, `tracking-health` brought 0.3.0, and `rename-orc-notes` renamed everything to Orc Notes, with a one-time move of the data folder from before the rename ([ADR 0012](../docs/adr/0012-rename-to-orc-notes.md)). The orchestrator dogfoods it, tracking its own work on Orc Notes in Orc Notes and filing each finding as a GitHub issue labelled `dogfood`. The `release-homebrew` track published the first release, [0.3.0](https://github.com/Hexsis-LLC/orc-notes/releases/tag/v0.3.0), through Homebrew on 2026-11-30, after the owner made the repository public that day. The owner installed it and accepted it, which also closed the desktop app's and the rename's last checks. The `release-arch-linux` track built the Linux release: [0.3.1](https://github.com/Hexsis-LLC/orc-notes/releases/tag/v0.3.1), published on 2026-11-30 with both platforms' builds, is the first for Arch Linux, installed from the repository's PKGBUILD until the package is on the AUR; the track's final checks are still open. The `sync-service` track builds opt-in sync between the owner's own machines in phases: phase 1, the service and its deployment, merged in PR #68 and waits for the owner's check on Coolify or Dokploy.

Out of scope for v1:

- Network features beyond updates and opt-in sync between the owner's own machines: accounts, a hosted service, team sharing, telemetry.
- Editing work, or notifications, in the desktop app.
- An MCP server.
- Files written into repositories, or a per-repository rule.
- Wayfinder ticket types or processes.
- Running agents: Orc Notes records work; the orchestrator does it.

## Domain language

[GLOSSARY.md](../GLOSSARY.md) is authoritative: Orchestrator, Subagent, Harness, Workspace, Session, Entry, Version, Workflow, Status, Status group, Transition, Baseline, Instructions, Cadence, Acknowledgement, Staleness rule, Human note, Session log, Link, Map, Fog item, Reference, and, for sync, Machine, Sync service, Operation, and Sync conflict. Avoid "board", "task", "ticket", and "kind" for these concepts.

## Settled targets

- **CLI response time:** with a release build and a workspace of 1,000 entries, a read (`entry list`, `entry show`) averages under 50 ms and a write (`entry add`, `entry status`) under 100 ms. The `cli-proof-of-concept` track set them, and `task bench` checks them; it measured 5.7 ms per read and 5.3 ms per write on 2026-11-29, and 7.7 ms per read and 6.7 ms per write with the strict checks of 0.2.0 the same day.

- **App rendering size:** the `desktop-app` track's NFR-005 set the reference workspace: 1,000 entries, 10,000 versions, and 20 sessions, one of them holding 200 top-level entries. `task bench` checks that each of the app's read commands averages under 50 ms against it. The hand-timed targets (the list in 1 s, a filter in 200 ms, the chain highlight) were accepted with the installed 0.3.0, not timed ([issue #46](https://github.com/Hexsis-LLC/orc-notes/issues/46)), so time them on a release build when a change could slow them.

## Open questions

None. The repository at github.com/Hexsis-LLC/orc-notes went public on 2026-11-30, before the 0.3.0 release, which settled the last one ([decision](../docs/product-decisions.md#host-or-notes-on-github)).
