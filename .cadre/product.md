# Product

## Project context

- Classification: `greenfield`
- Evidence: Cadre was set up before any source code existed, and the first code was the CLI proof of concept (PR #4, `b566bba`). Later history is in Git, the [releases](https://github.com/Hexsis-LLC/orc-notes/releases), and `.cadre/archive/`.
- Code: the crates are `crates/orcnotes-core`, `crates/orcnotes` (the CLI), `crates/orcnotes-sync-client`, `crates/orcnotes-sync-server` (binary `orcnotes-sync`), `crates/release-tools`, and `apps/desktop/src-tauri`. The skill is in `skills/orcnotes/`, `packaging/` holds what each platform's package is made from, and `deploy/sync/` holds the sync service's deployment.

## Name and summary

**Orc Notes** ("ORC" abbreviates orchestrator, as in the orc from The Lord of the Rings; the owner renamed the product on 2026-11-29, [decision](../docs/product-decisions.md#rename-or-notes-to-orc-notes)) is a local desktop app and CLI where orchestrator agents keep track of everything they have committed to, so nothing slips. Agents record entries in sessions and move them through workflows whose statuses and transitions they define and evolve themselves. The desktop app is a live view for people, read-only but for deleting a workspace. The owner can opt in to sync between their own machines through a sync service they host themselves. Orc Notes is open source under MIT, copyright Hexsis Limited.

The full v1 definition is in [docs/product/overview.md](../docs/product/overview.md), its terms in [GLOSSARY.md](../GLOSSARY.md), and the decisions behind it in [docs/product-decisions.md](../docs/product-decisions.md). This file summarises them for Cadre; where they differ, those docs win.

## Users and problems

- **Orchestrator agents (primary users).** An orchestrator running 7 or 8 pieces of work at once lets some slip and forgets them: the work itself, a question it owes the user, a check, a test, research, or a prototype. With every commitment recorded in Orc Notes it sees that something has slipped and picks it back up, including after compaction or in a new agent conversation. Only the orchestrator writes; it records what its subagents did.
- **The people who run orchestrators (secondary users).** They want to see what their orchestrators are tracking, what changed recently, and what is waiting on them, without asking the orchestrator, and to copy a link to any of it into the agent chat.

## Outcomes and success measures

- An orchestrator can list everything it has left unfinished at any time, and notices slipped work by checking often.
- An orchestrator that loses its context, or a new agent resuming a session, rebuilds its working picture from Orc Notes alone, including the current instructions that apply to it.
- Agents shape workflows to how they and the user work, without the tool imposing a process.
- People see agents' changes in the desktop app as they happen, and any entry, version, session, or filtered view can be shared as an `orcnotes://` link both ways.
- Orc Notes works with no network connection. Its network traffic is the macOS and Windows apps checking for and downloading updates, which one setting turns off, and syncing with the owner's own sync service, only on a machine the owner connects ([decision](../docs/product-decisions.md#sync-only-between-the-owners-own-machines-opt-in)). A machine that isn't connected works offline exactly as before.

## Scope boundaries

In scope for v1:

- **Workspaces** (one per Git repository, shared by its worktrees, or named for work outside any repository), all in one SQLite database in the user's app-data folder. Agents create and rename them; only a person deletes one, at a terminal or in the app ([decision](../docs/product-decisions.md#let-only-a-person-delete-a-workspace)).
- **Sessions** that any agent can resume, each with a **Session log** and a record of its events, closed only deliberately. A session is stale after 14 idle days, or after the idle-after **Staleness rule** the agent declares, and starting or resuming another waits until each stale one is settled ([decision](../docs/product-decisions.md#treat-a-session-as-stale-after-14-idle-days-by-default)). A **Context check** holds the session's writes after 25 writes or 60 minutes of active time, so an agent whose context was compacted gets its rules back ([decision](../docs/product-decisions.md#recover-an-agents-context-after-compaction-in-any-harness)).
- **Entries** with a Markdown body, a **Human note** for people, a workflow and status, a **Next step**, "part of", "blocked by", and "related to" links, and a full version history that keeps the reason for each consequential change. An entry can carry a **Checklist**, whose items are ticked with evidence or waived with a reason, and a **Deadline**, and can be parked until a **Revisit time** or a **Wake trigger**. A finished entry can be reopened with a reason, or deleted. An entry can't finish while it holds open fog or an open checklist item, is blocked by an unfinished entry, or has unfinished children.
- Agent-defined **Workflows** with enforced transitions, four status groups, a "needs the human" flag, statuses and transitions that can require a reason, check-within **Staleness rules** on statuses, safe workflow migrations, a CLI-created baseline (or none, or a copy), and instructions stored in the database.
- **Instructions** in three layers: global, for every session; harness, for every session in one **Harness**, which each session records; and workspace. Global and harness instructions apply on all the owner's connected machines, unless one is scoped to a single machine ([decision](../docs/product-decisions.md#apply-global-and-harness-instructions-on-all-the-owners-machines)). Each has a cadence (session start, resume, or reopen, every N writes, or session close). The CLI adds the instructions that come due to its normal output, and each stays pending until the agent acknowledges it; a pending start or every-N instruction holds the session's writes.
- **Keeping track honest:** checkpoints the CLI runs for the agent, friction counted by key and brought to the user, **Retros** over a session (`orcnotes retro`), and the **Refusal log**, the refused commands kept on the machine that a retro reads ([decision](../docs/product-decisions.md#run-retros-on-sessions-continuously-and-build-what-they-find)).
- **Old work goes:** deleted work after 14 days, and an open session's old log lines and settled checkpoints after 30 days, never past its last retro; removed work goes from every machine and the sync service, up to a week later than that. A session with 200 entries finished over 7 days ago can't write until the agent deletes some or keeps them with a reason ([decisions](../docs/product-decisions.md#remove-deleted-work-for-good-after-14-days), [log lines](../docs/product-decisions.md#drop-old-log-lines-and-settled-checkpoints-after-30-days), [timing](../docs/product-decisions.md#send-a-removal-to-the-other-machines-at-most-once-a-week)).
- **Maps** (an entry's children and fog, or a session's top-level entries and fog, combined into the workspace map) and **Fog items**, each belonging to one session and attached to any entry or to the session's top level, and each ending by promotion into an entry or by dismissal with a reason, borrowed from wayfinder's idea without its process.
- The `orcnotes` CLI, strict for agents: every write names its session, and the CLI refuses ambiguous, silent, or unchecked changes and waits for a current, acknowledged skill. Readable text by default, `--json` everywhere, references, and skill install and refresh for Claude Code and Codex. It makes no update request of its own: on macOS and Windows `orcnotes update` hands the update to the app, and on Linux it refuses with the package manager's commands. On a connected machine it sends each write to the owner's sync service after it commits, within a time limit, and queues it when the service doesn't answer; an unreachable service is never silent and never a refusal ([decision](../docs/product-decisions.md#sync-from-the-app-and-the-cli)).
- The desktop app: workspace cards, a grouped list (default), map and optional Kanban views, activity feed, entry detail with versions and comparisons, a session overview and log, a Waiting on you section, filters, live updates, and management of the skill, versions, updates, and what closing the window does. On a connected machine it also holds a live connection to the sync service and shows other machines' work read-only. The one change to work a person makes in it is deleting a workspace.
- **Sync between the owner's own machines, opt-in** ([decision](../docs/product-decisions.md#sync-only-between-the-owners-own-machines-opt-in), [plan](../docs/product-decisions.md#build-sync-to-the-approved-plan)), built in phases by the `sync-service` track. [The overview](../docs/product/overview.md#sync) says how it works; in short:
  - The sync service, `orcnotes-sync`, is a Rust crate in this workspace that the owner hosts with Docker and Docker Compose, such as on Coolify or Dokploy, built from the repository; no image is published to a registry until the owner decides to, and there is no hosted Orc Notes service and no account ([decision](../docs/product-decisions.md#self-host-the-sync-service-with-docker-and-docker-compose)). It stores and relays operations and never runs the rules; the machines do.
  - Its small web UI signs in with the admin secret `ORCNOTES_SYNC_ADMIN_SECRET`, shows each machine's status and how to connect one, and shows machines and workspaces by name and count only, never any work.
  - Sign-in never locks ("No lock"): the defence is the secret, which must be at least 64 characters with no spaces at its ends; the right secret always signs in, and only wrong tries are rate-limited per address ([decision](../docs/product-decisions.md#give-each-machine-its-own-sync-token)).
  - Each machine has its own token: the owner adds it in the web UI and gets a one-time connect token, which the machine swaps for its machine token. The service stores only hashes, and removing a machine stops its token at once.
  - Each machine writes only its own work and shows the others' read-only, so no machine's write replaces another's. Global and harness instructions apply on all the owner's machines.
  - From 0.8.0, `orcnotes workspace link` joins a checkout to another machine's workspace for the same repository: a **Group** of **Parts**, one per machine, read as one list. An agent marks two entries for the same work with `entry merge`, and carries on another machine's entries with `entry adopt`. Two workspaces that both hold work join only with the owner's words. What the first release of linking leaves out comes later ([decision](../docs/product-decisions.md#ship-linking-first-in-a-smaller-form-in-080), [ADR 0031](../docs/adr/0031-shared-workspaces-from-parts.md)).
  - Deleting a workspace that isn't linked deletes it on every machine and the service. End-to-end encryption is later and optional.
- One bundle (app, CLI, skill) at one version, from one GitHub Release per version. Every build is x86_64 but the Mac's, which is universal ([install guide](../docs/operations/install.md)).
  - On macOS it installs through the Homebrew cask `orc-notes` from the Hexsis tap ([decision](../docs/product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)), and the app updates itself and the CLI inside it.
  - On Arch Linux it installs as the package `orc-notes-bin` ([decision](../docs/product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur)): from the repository's PKGBUILD with `makepkg -si` until the package is on the AUR, then with `yay -S orc-notes-bin`. On Debian, Ubuntu, Fedora, and RHEL it installs as the package `orc-notes`, a downloaded `.deb` or `.rpm` ([decision](../docs/product-decisions.md#release-deb-and-rpm-packages-as-downloads-from-each-github-release)). The package manager updates the app and the CLI together on all of them.
  - On Windows 10 and 11 it installs with `orc-notes_x64-setup.exe`, for the person who runs it, without an administrator ([decision](../docs/product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux)). From 0.9.0 the app updates itself and the CLI, as on macOS ([decision](../docs/product-decisions.md#update-orc-notes-from-the-app-on-windows)).
  - Releases have no Apple or Windows code signature for now. GitHub Actions builds each one from its tag, an owner approves signing its updates, and an agent publishes it from the terminal ([decision](../docs/product-decisions.md#build-each-release-in-github-actions-approved-by-an-owner)).

The orchestrator dogfoods Orc Notes, tracking its own work on it there and filing each finding as a GitHub issue labelled `dogfood`.

Out of scope for v1:

- Network features beyond updates and opt-in sync between the owner's own machines: accounts, a hosted service, team sharing, telemetry.
- Editing work, or notifications, in the desktop app; deleting a workspace is the one exception.
- An MCP server.
- Files written into repositories, or a per-repository rule.
- Wayfinder ticket types or processes.
- Running agents: Orc Notes records work; the orchestrator does it.

## Domain language

[GLOSSARY.md](../GLOSSARY.md) is authoritative: read it for every term, those for sync (Machine, Part, Group, Merge, Adopt) and for tracking health (Checkpoint, Friction, Retro, Refusal log, Context check) included. Avoid "board", "task", "ticket", and "kind" for these concepts.

## Settled targets

- **CLI response time:** with a release build and a workspace of 1,000 entries, a read (`entry list`, `entry show`) averages under 50 ms and a write (`entry add`, `entry status`) under 100 ms. The `cli-proof-of-concept` track set them, and `task bench` checks them; it measured 5.7 ms per read and 5.3 ms per write on 2026-11-29, and 7.7 ms per read and 6.7 ms per write with the strict checks of 0.2.0 the same day.

- **App rendering size:** the `desktop-app` track's NFR-005 set the reference workspace: 1,000 entries, 10,000 versions, and 20 sessions, one of them holding 200 top-level entries. `task bench` checks that each of the app's read commands averages under 50 ms against it. The hand-timed targets (the list in 1 s, a filter in 200 ms, the chain highlight) were accepted with the installed 0.3.0, not timed ([issue #46](https://github.com/Hexsis-LLC/orc-notes/issues/46)), so time them on a release build when a change could slow them.

## Open questions

None. The repository at github.com/Hexsis-LLC/orc-notes went public on 2026-11-30, before the 0.3.0 release, which settled the last one ([decision](../docs/product-decisions.md#host-or-notes-on-github)).
