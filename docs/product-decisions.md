# Product Decisions

The owner's decisions about Orc Notes (formerly OR Notes), one entry each. A changed decision gets a dated note, not a rewrite. Questions the owner has not decided yet are under [Open](#open).

## Let the owner decide the tech stack and agents own the engineering

Accepted on 2026-11-26. exaby73 chooses languages, frameworks, hosting, and third-party services. Agents make every engineering decision inside that stack, including structure, libraries, interfaces, and tests, and record the ones that are hard to reverse as ADRs in `docs/adr/`.

Changed on 2026-11-30: the sync service adds no hosting provider, because the owner hosts it on their own server, so the rule needs nothing more for it. Publishing its image to a registry, or any third-party service later, still needs the owner ([decision](#self-host-the-sync-service-with-docker-and-docker-compose), [plan](#build-sync-to-the-approved-plan)).

## Keep OR Notes offline-only and open source

Accepted on 2026-11-26. OR Notes runs entirely on the user's machine: it makes no network calls at runtime, with no accounts, sync service, telemetry, or auto-update check. Its source is public under an open-source licence, chosen before the first public release (see [Open](#open)).

Changed on 2026-11-28: OR Notes may now check for and download updates to the app, the CLI, and its skill, and nothing else. No workspace data and no telemetry ever leave the machine, and one setting turns update checks off. The licence is now decided: [License OR Notes under MIT](#license-or-notes-under-mit). This narrows "no network calls at runtime"; see [Ship one bundle from GitHub Releases, macOS first](#ship-one-bundle-from-github-releases-macos-first).

Changed on 2026-11-29: the source isn't public yet. The repository stays private until it goes public before the first release ([decision](#host-or-notes-on-github)).

Changed on 2026-11-29: an HTTP library among OR Notes's dependencies is allowed; what's forbidden is a network request, apart from the update checks and downloads above. Tauri depends on an HTTP client for its Android and iOS builds, which put one into `Cargo.lock` and failed the CLI's test that no HTTP client crate appears there. The owner decided: "The offline check doesn't need to exist as long as we are just not doing any network requests, which we aren't. That's fine. We don't have to have strict rules that an HTTP library can't be in the dependencies." The test is removed; the desktop app's content security policy, capabilities, and ESLint ban on network APIs still guard against requests ([ADR 0007](adr/0007-desktop-app-read-only-boundary.md), [issue #17](https://github.com/exaby73/or-notes/issues/17)).

Changed on 2026-11-30: the source is public. The owner made the repository public on 2026-11-30, before the 0.3.0 release ([decision](#host-or-notes-on-github)).

Changed on 2026-11-30: workspace data may now leave a machine, but only for opt-in sync between the owner's own machines, through a sync service the owner hosts. A machine sends its work only once the owner connects it; without that, Orc Notes works offline exactly as before. There is still no hosted Orc Notes service, no account, and no telemetry. This narrows "No workspace data … ever leave the machine" and "makes no network calls at runtime" above ([decision](#sync-only-between-the-owners-own-machines-opt-in)).

## Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite

Accepted on 2026-11-26. One Rust core library owns the domain and storage, a local SQLite database. A Rust CLI, the interface agents call, and a Tauri 2 desktop app with a React and TypeScript front end, the board people and agents watch, both build on that core. exaby73 asked for the recommended stack and approved this one with the setup plan: it gives agents a single fast-starting CLI binary, keeps the desktop app small, and lets the CLI and the app share one implementation of every rule.

Changed on 2026-11-28: the desktop app is a read-only view for people, not a board agents watch ([decision](#keep-the-desktop-app-read-only-for-work)), and the stack itself is unchanged. The history is stored in the same SQLite database ([ADR 0001](adr/0001-sqlite-for-workspace-data-and-history.md)).

Changed on 2026-11-29: the desktop app's front end is Svelte 5 with SvelteKit and TypeScript, not React. exaby73 chose it. Agents writing Svelte use Svelte's official MCP server and AI tooling, which is developer tooling only: OR Notes itself still offers agents no MCP server ([decision](#give-agents-a-cli-and-nothing-else)) and makes no network calls beyond updates. The rest of the stack is unchanged.

Changed on 2026-11-29: the stack is unchanged by the rename to Orc Notes; the app's bundle identifier becomes `com.hexsis.orcnotes` ([decision](#rename-or-notes-to-orc-notes)). Releases are built with GitHub Actions and installed with Homebrew ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

Changed on 2026-11-30: releases are built on the owner's Mac with the project's scripts, not with GitHub Actions; the stack is otherwise unchanged ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

Changed on 2026-11-30: a third program joins the CLI and the app: the sync service, a Rust crate in the same Cargo workspace that shares the core, over its own SQLite database, run with Docker and Docker Compose. Docker joins the stack for the server only ([decision](#build-the-sync-service-in-rust-sharing-the-core), [ADR 0017](adr/0017-sync-service-stores-and-relays.md)).

Changed on 2026-12-01: Docker also checks the Linux release's `.deb` and `.rpm` in containers on the Linux build machine, so it's no longer for the server only ([decision](#require-docker-to-build-the-deb-and-rpm)).

Changed on 2026-12-25: releases are built with GitHub Actions again, by the project's own scripts; the stack is otherwise unchanged ([decision](#build-each-release-in-github-actions-approved-by-an-owner)).

## Keep agent skills up to date in every pull request

Accepted on 2026-11-26. `skills-lock.json` lists the agent skills this repository uses, and `task setup` installs the latest version of each. When an update changes `skills-lock.json`, the agent commits it in the pull request it is working on, so skills never fall behind. [manage-agent-skills.md](development/manage-agent-skills.md) says how.

## Deliver work through Cadre

Accepted on 2026-11-26. Agents deliver every change through Cadre's workflow in `.cadre/`, which `.cadre/workflow.md` defines: a track, with its spec, plan, phases, and review, for a feature or a bug; quick for one bounded change; and Wisp for exploration that changes nothing. The issue tracker ([issue-tracker.md](agents/issue-tracker.md)) stays where work is asked for, triaged, and closed: a track names the issue it delivers, and the change that delivers it closes it. Cadre's approvals add to the repository's own rules and replace none of them. Only Cadre's commands change `.cadre/`.

## Review every pull request with a separate agent

Accepted on 2026-11-26. A pull request merges only after a separate agent reviews it, in rounds, until a round finds nothing High or Medium, and the head that merges is the head that was reviewed. [review.md](agents/review.md) says how.

Changed on 2026-12-25: a review only reads. The owner said, relayed by the orchestrator: "Can you make sure that reviews just review and stop running tests?" The owner wants reviews to be short. So a reviewer reads the diff and reasons about it, and runs no tests, builds, or trials: the builder and CI run the tests ([decision](#run-the-affected-checks-before-a-push-and-let-ci-run-task-check)). [review.md](agents/review.md) says how agents carry this out, which they may change.

## Let the orchestrator approve routine changes

Accepted on 2026-11-26. The orchestrator, the agent that coordinates delivery for the owner, approves these without asking:

1. **ID-only digest changes:** a re-prepared approval, such as a Cadre proposal, whose content is unchanged and whose digest, IDs, or hashes alone differ.
2. **Review remediation within spec:** fixes for review findings that stay inside the approved spec.
3. **Quick fixes with no visible change:** a quick change's approval for a bug, test, or tooling fix that changes nothing a person sees.
4. **Simple, obvious questions:** a safe answer, a choice that follows an existing decision, and copy that follows an approved pattern.

Everything else still goes to the owner: real trade-offs, new scope, money, privacy and data, notices, first looks at new visible behaviour, reversing a decision in this register, and the stack or services.

Changed on 2026-11-29: the orchestrator also approves a fifth kind of change. **5. CLI and skill improvements found while dogfooding:** fixes and improvements to the CLI and its skill that serve existing decisions, such as clearer output, new flags, helper commands, and bug fixes. Each has a `dogfood` issue ([decision](#build-a-cli-proof-of-concept-and-dogfood-it)), and the owner gets a digest of them. New product behaviour still goes to the owner, and so does a breaking change to the CLI's commands, flags, or JSON output.

Changed on 2026-11-29: standing rule 5 also covers strictness. The orchestrator approves new refusals, newly required `--reason` flags, and new error codes that serve [Make the CLI as strict as possible for agents](#make-the-cli-as-strict-as-possible-for-agents), unless they reverse a decision in this register.

## Track an orchestrator's commitments, not documentation

Accepted on 2026-11-28. OR Notes exists so an orchestrator agent never loses track of what it has committed to: the work, the questions it owes the user, and what it must check, test, research, or prototype. An orchestrator running 7 or 8 pieces of work at once let some slip and forgot them; with every commitment in OR Notes it sees one has slipped and picks it back up. OR Notes is not a place for documentation, which stays with Cadre and docs-governance. Only the orchestrator writes to it, recording what its subagents did. [overview.md](product/overview.md) describes the product.

Changed on 2026-12-03: "Only the orchestrator writes to it" holds for work. A person may delete a whole workspace, from the CLI at a terminal or from the app, and no agent can ([decision](#let-only-a-person-delete-a-workspace)).

## Scope workspaces to repositories and keep data out of them

Accepted on 2026-11-28. A **Workspace** belongs to one Git repository and is shared by all of its worktrees, with an override for work outside any repository. All workspaces share one SQLite database in the user's app-data folder. OR Notes writes no files into a repository, isn't Git-based, adds no rule to a repository's `AGENTS.md`, and has no team sharing, so nobody working in a repository is pushed into using it. The OR Notes skill, not a repository rule, tells agents to use it, and installing the skill per project stays supported ([decision](#install-and-update-the-skill-from-the-cli)).

Changed on 2026-11-30: a synced workspace gets a portable ID, and each machine links it to its own checkout with `orcnotes workspace link`. Orc Notes still writes no files into repositories and still has no team sharing: sync is only between the owner's own machines ([decision](#sync-only-between-the-owners-own-machines-opt-in), [plan](#build-sync-to-the-approved-plan)).

Changed on 2026-12-01: Orc Notes also keeps a marked block in the harnesses' user-level instruction files, `~/.claude/CLAUDE.md` and `~/.codex/AGENTS.md`, never in a repository: the owner chose "User-level only". It still writes no files into a repository and adds no rule to a repository's `AGENTS.md` ([decision](#recover-an-agents-context-after-compaction-in-any-harness)).

Changed on 2026-12-02: the owner removed the block before any release wrote one, so Orc Notes writes into no instruction file at all ([decision](#recover-an-agents-context-after-compaction-in-any-harness)).

Changed on 2026-12-04: a workspace's name can now change, through `orcnotes workspace rename`, while its repository can't. On its machine, a name the workspace had before stays reserved for it, and answers with a pointer to the current name ([decision](#let-agents-rename-a-workspace)).

Changed on 2026-12-04: a workspace for work outside any repository now keeps the folder it was made in, in its own machine's database, never in the folder, so the app can show where it lives ([decision](#show-where-each-workspace-lives-on-every-machine)).

Changed on 2026-12-12: a checkout can join another machine's workspace for the same repository with `orcnotes workspace link`, and leave it with `orcnotes workspace unlink` ([decision](#share-a-workspace-per-checkout-with-workspace-link)); and two workspaces for one repository, one made on each machine, can merge into one, with the owner's words ([decision](#merge-two-workspaces-for-one-repository-with-the-owners-words)). There is still no team sharing: only the owner's own machines link a workspace.

Changed on 2026-12-14: confirmed for the skill: Orc Notes' skill copies stay out of repositories too. The CLI writes only the user-level copies, and checks the per-project copies others made ([decision](#install-the-orc-notes-skill-for-each-managed-harness), Q3).

Changed on 2026-12-23: two workspaces for one repository no longer merge into one. They join as a group, each machine writing its own part, and the join can be undone ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)).

## Let agents define and evolve their own workflows

Accepted on 2026-11-28. Agents define each **Workflow**, its statuses, and the transitions between them, and reshape them as they learn how the user, their subagents, and the project work; the CLI moves existing entries to match. OR Notes enforces the transitions agents define and maps every status to a **Status group**. A new workspace starts from the CLI's baseline, from nothing, or from another workspace's workflows and instructions, and CLI updates never change an existing workspace. The agent's own instructions live in the database beside a reference generated from the live workflows, so an agent always reads how the workspace works today, not what the skill's examples said. OR Notes has no built-in threshold for stale work: the skill tells agents to check often and lets each decide what stale means.

Changed on 2026-11-29: a workspace's instructions are now one of three layers, beside global and harness instructions, and the CLI prints each instruction when its cadence comes due ([decision](#give-each-session-harness-aware-instructions)).

Changed on 2026-11-29: agents now declare their own staleness rules and the CLI enforces them; built-in thresholds stay rejected ([decision](#enforce-the-staleness-rules-agents-declare)).

Changed on 2026-11-29: drift, friction, and checkpoints bring built-in defaults (3 log lines, 3 occurrences, and 10 writes and 20 minutes), which the agent changes for a workspace only on the user's word, recorded with `--user-said` ([drift](#refuse-writes-to-an-entry-whose-next-step-has-drifted), [checkpoints](#run-checkpoints-for-the-agent-and-settle-each-item), [friction](#track-friction-and-bring-it-to-the-user)). This narrows "OR Notes has no built-in threshold for stale work"; staleness rules still have no default. It also narrows "CLI updates never change an existing workspace": these defaults and the new rules apply to existing workspaces once the CLI is updated, but the CLI still changes no workspace's workflows or instructions. The baseline's instruction to list unfinished entries and open fog every 10 writes is left out only of new workspaces, and the agent removes it from older ones. The owner accepted both narrowings when approving those decisions.

Changed on 2026-12-01: asked whether the migration to schema 7 may add the baseline's new reopen transitions to existing workspaces, the owner chose "Allow, baseline-only", relayed by the orchestrator. So a `work`, `question`, or `check` workflow that still matches the baseline gains them, and a customised one is left alone; `orcnotes entry reopen` on it gives the command that adds one. This narrows "the CLI still changes no workspace's workflows or instructions" to that one migration. Orc Notes still enforces the transitions agents define: `entry reopen` moves an entry only along one ([decision](#run-retros-on-sessions-continuously-and-build-what-they-find)).

Changed on 2026-12-25: sessions get a default staleness rule, 14 idle days, where the agent sets none; statuses still have none ([decision](#treat-a-session-as-stale-after-14-idle-days-by-default)).

## Organise work into resumable orchestration sessions

Accepted on 2026-11-28. Every **Entry** belongs to one **Session**, an orchestration session that any agent can resume, so one orchestrator's work is never confused with another's. A session closes only when an agent deliberately closes it, and not while it holds any **Fog items** or unfinished entries, those in a status outside the done group. Before closing, an agent moves each unfinished entry to another session or abandons it by moving it to a done-group status such as "dropped", and turns each fog item into an entry, moves it to another session, or removes it. A fog item moves with the entry it's attached to; moved to another session on its own, it goes to that session's top level or to an entry there that the agent names. Agents judge which sessions are stale; the skill tells an agent to look for them when a new agent conversation starts and to ask the user whether to clean them up. Cleaning up closes a session, which stays readable and can be reopened; deleting one is a separate command.

Changed on 2026-11-29: each session also keeps a **Session log**, and resuming a session shows where it stands, including its most recent log lines and the entries waiting on the human ([decision](#keep-the-orchestrators-log-in-or-notes)).

Changed on 2026-11-29: a fog item is now dismissed with a reason instead of removed ([decision](#end-fog-by-promoting-or-dismissing-it)); stale sessions follow the idle-after rule an agent declares for the workspace ([decision](#enforce-the-staleness-rules-agents-declare)); and reopening, deleting, and restoring a session each need a reason ([decision](#require-a-reason-for-every-consequential-change)).

Changed on 2026-11-29: closing a session is also refused while a checkpoint item or a friction key is pending in it ([checkpoints](#run-checkpoints-for-the-agent-and-settle-each-item), [friction](#track-friction-and-bring-it-to-the-user)).

Changed on 2026-11-30: on a connected machine, a session belongs to the machine its orchestrator runs on, and moves to another machine only with `orcnotes session resume <name> --reason` there; the old machine's queued writes to it become sync conflicts ([plan](#build-sync-to-the-approved-plan)).

Changed on 2026-12-01: a session that hasn't been resumed for 40 writes or 60 minutes has its writes held until `orcnotes session resume`, so an agent whose context was compacted re-reads where it stands ([decision](#recover-an-agents-context-after-compaction-in-any-harness)).

Changed on 2026-12-02: the hold now comes after 25 session writes or 60 minutes of active writing since the session's latest start, resume, reopen, or context check, and `orcnotes session check` clears it as well as `session resume` ([decision](#recover-an-agents-context-after-compaction-in-any-harness)).

Changed on 2026-12-23: a session no longer moves to another machine. An agent there continues its work in a new session, linked to the old one, with the unfinished entries as new entries under new IDs, so no queued write becomes a sync conflict ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)).

Changed on 2026-12-25: a session is stale after 14 idle days unless the agent sets another rule, and the agent asks the owner before it deletes one ([decision](#treat-a-session-as-stale-after-14-idle-days-by-default)). A deleted session goes for good after 14 days, built on 2026-12-26 ([decision](#remove-deleted-work-for-good-after-14-days)).

## Version every change to an entry

Accepted on 2026-11-28. An entry's body is Markdown that agents rewrite freely, and every change to an entry is kept as a **Version**, so agents can read any past version, compare two, and ask what changed since a point. A deleted entry is hidden, kept in history, and restorable. The history is stored in SQLite ([ADR 0001](adr/0001-sqlite-for-workspace-data-and-history.md)); agents never handle versions or storage directly.

Changed on 2026-11-29: every version can carry the reason for its change ([decision](#require-a-reason-for-every-consequential-change)), an entry can carry a versioned human note ([decision](#add-human-notes-to-entries)), and only a finished entry with no live children, unfinished dependents, or open fog can be deleted ([decision](#make-the-cli-as-strict-as-possible-for-agents)).

Changed on 2026-11-30: on a connected machine, each machine rebuilds every version by replaying the operations in the sync service's order, so version numbers follow that order, and a version written before the machine has applied every earlier operation is marked not yet final. `changes --since` and `log --since` select by when this machine received a change ([plan](#build-sync-to-the-approved-plan)).

Changed on 2026-12-25: a deleted entry stays hidden and restorable for 14 days, then goes for good with its versions, on every machine and the sync service. Built on 2026-12-26 ([decision](#remove-deleted-work-for-good-after-14-days)).

Changed on 2026-12-27: the end of the first sentence of the note of 2026-11-30 no longer holds. No version is marked not yet final: every version is final at once, since each machine writes only its own work ([ADR 0031](adr/0031-shared-workspaces-from-parts.md)).

## Borrow wayfinder's map and fog without its workflow

Accepted on 2026-11-28. Entries link as "part of", "blocked by", and "related to". Any entry with children is a **Map**, a session's top-level entries and fog form that session's map, and the **workspace map** combines every session's map. A map can hold **Fog items**, known unknowns not yet turned into entries. Like every entry, every fog item belongs to one session, and it attaches either to an entry with children or to its session's top level. This borrows the idea of wayfinder's map and fog of war and nothing else: no ticket types, steps, or process, so an agent can work the wayfinder way or any other.

Changed on 2026-11-29: any entry can hold fog items, not only an entry with children. An entry with fog shows as a small map of its own, and the fog sits beside it until an agent promotes it into a child entry of that entry. Everything else about fog stays: it belongs to a session, moves with its entry, blocks closing its session, and, moved to another session on its own, goes to that session's top level or to an entry there that the agent names. The owner decided this from dogfooding ([issue #10](https://github.com/exaby73/or-notes/issues/10)).

Changed on 2026-11-29: an entry can't be finished while it holds fog items ([decision](#refuse-to-finish-an-entry-that-holds-fog)).

Changed on 2026-11-29: a fog item ends by promotion or by dismissal with a reason, never by removal ([decision](#end-fog-by-promoting-or-dismissing-it)).

Changed on 2026-11-29: `ornotes map` gives each entry with children a roll-up over its live descendants: how many wait on the human, how much open fog sits on it and them, and how many are finished out of the total. Deleted entries and dismissed fog don't count. The owner approved it with the decisions of 2026-11-29 ([decision](#give-every-unfinished-entry-a-next-step)).

## Give agents a CLI and nothing else

Accepted on 2026-11-28. Agents use OR Notes only through the `ornotes` CLI, which prints readable text by default and JSON on request. v1 has no MCP server. The CLI keeps no state between calls and never needs the desktop app running. Its settings, including the update-check switch it shares with the desktop app, and the time of its last update check live in the app-data folder.

Changed on 2026-11-29: the CLI becomes `orcnotes` when the rename lands ([decision](#rename-or-notes-to-orc-notes)).

Changed on 2026-11-29: the CLI no longer checks for updates itself. The desktop app checks, at most once a day, and the CLI reads the app's last check from the shared settings file; `orcnotes update` hands off to the app ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)). This narrows "the time of its last update check" above.

Changed on 2026-11-30: on Linux, `orcnotes update` and `orcnotes update checks` refuse with `UPDATES_FROM_PACKAGE_MANAGER` and give the commands that update the package, because the Linux app has no updater and checks for nothing; on macOS `orcnotes update` still hands off to the app ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-11-30: a CLI on a connected machine sends each write to the owner's sync service after it commits, time-bounded, and queues it when the service doesn't answer; it also catches up before a command when no app holds the live connection. The CLI still keeps no state between calls and never needs the desktop app running: the queue is in the database ([decision](#sync-from-the-app-and-the-cli)).

Changed on 2026-12-25: on Windows, `orcnotes update` and `orcnotes update checks` refuse with `UPDATES_FROM_INSTALLER` and give the installer's link, because the Windows app has no updater and checks for nothing ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

Changed on 2026-12-25: from the release after 0.8.0, `orcnotes update` and `orcnotes update checks` do on Windows what they do on macOS, and `UPDATES_FROM_INSTALLER` is gone ([decision](#update-orc-notes-from-the-app-on-windows)).

Changed on 2026-12-26: from 0.10.0, `orcnotes update` no longer trusts an old check. When the app's last check found nothing newer and is more than five minutes old, the command hands over to the app, which looks for the newest release at once; a more recent one is still refused with `NO_CHANGE`. The CLI still makes no request of its own ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

## Keep the desktop app read-only for work

Accepted on 2026-11-28. In v1 the desktop app shows, live, what orchestrators are tracking, and lets people copy links; it changes no session or entry and sends no notifications. It may manage OR Notes itself: its skill, the CLI and app versions, and updates. This may change in a later version.

Changed on 2026-11-29: the app also shows instructions, read-only, and changes none ([decision](#show-instructions-in-the-desktop-app-read-only)); "live" means every change shows with no refresh, with a manual refresh only as a fallback ([decision](#keep-the-desktop-app-live-with-a-manual-refresh)).

Changed on 2026-11-30: on a connected machine, the app applies other machines' changes to the database through a separate sync worker, holds a live connection to the owner's sync service, and connects and disconnects from Settings › Sync. People still change no work in it ([decision](#sync-from-the-app-and-the-cli), [ADR 0007](adr/0007-desktop-app-read-only-boundary.md)).

Changed on 2026-12-01: connecting from Settings › Sync may renumber instructions, once, after listing each one: a one-time exception tied to connecting ([decision](#let-the-app-renumber-instructions-when-it-connects)).

Changed on 2026-12-03: the app may delete a whole workspace, from Settings › Workspaces after the person types its name, a second exception after connecting; it still changes no session, entry, or instruction ([decision](#let-only-a-person-delete-a-workspace)).

Changed on 2026-12-14: the app's Settings may install, update, and remove Orc Notes' skill copy in each managed harness's skill folder, the shared `~/.agents/skills/` included, as managing "its skill". Removing the shared copy asks the person to confirm first, since it removes the skill for Codex, Antigravity, and Grok Build together. The app still writes only Orc Notes' own file ([decision](#install-the-orc-notes-skill-for-each-managed-harness), Q8).

## Install and update the skill from the CLI

Accepted on 2026-11-28. The CLI writes the OR Notes skill into the global skill folders of Claude Code and Codex, refreshes it after the CLI is upgraded, and warns when a copy installed inside a project is older. The skill is also published from this repository, for anyone who installs it per project.

Changed on 2026-11-29: the CLI no longer warns. It refuses writes while the skill is missing, failed to refresh, would be downgraded, or is older inside the project, and after a refresh it waits for `ornotes skills ack` ([decision](#gate-writes-on-a-current-acknowledged-skill)).

Changed on 2026-11-29: the skill becomes `orcnotes`, installed into an `orcnotes` folder, when the rename lands, and the CLI refuses while an old `ornotes` copy is left ([decision](#rename-or-notes-to-orc-notes)).

Changed on 2026-12-01: `orcnotes skills install` also writes a marked block into Claude Code's and Codex's user-level instruction files and adds Orc Notes' hooks to their user settings, and `orcnotes skills remove` takes both out ([decision](#recover-an-agents-context-after-compaction-in-any-harness)).

Changed on 2026-12-02: the owner removed the block and the hooks before any release wrote them, so `orcnotes skills install` writes only the skill again ([decision](#recover-an-agents-context-after-compaction-in-any-harness)).

Changed on 2026-12-14: the CLI is to install the skill for four managed harnesses: Claude Code into its own folder, and Codex, Antigravity, and Grok Build into the shared `~/.agents/skills/`, which all three read. `orcnotes skills install` and `orcnotes skills remove` will require `--harness <harness>` or `--all`, which breaks the bare `orcnotes skills install`; the change ships in a minor version. An upgrade refreshes every copy Orc Notes installed, and installs none it didn't. Removing for one harness is refused while the shared folder serves another, and uninstalling Orc Notes leaves the copies. The CLI writes no per-project copy. The Cadre track `harness-agent-skills` builds it; until then, the CLI writes only Claude Code's copy ([decision](#install-the-orc-notes-skill-for-each-managed-harness), Q1, Q2, Q3, Q4, Q6, Q7).

## Ship one bundle from GitHub Releases, macOS first

Accepted on 2026-11-28. Each release is one bundle at one version: the desktop app, the CLI it puts on the user's PATH, and the skill. It updates from GitHub Releases, through the app's updater or `ornotes update`, after a check at most once a day. The first release is for macOS, and v1 has no install without the app. The repository must be public before the first release, so the updater can reach its releases.

Changed on 2026-11-29: a newer release found by the update check needs one acknowledgement per version, instead of a notice ([decision](#gate-writes-on-a-current-acknowledged-skill)).

Changed on 2026-11-29: the owner said "Brew only, app self-updates": the bundle installs through Homebrew, and the app updates itself. How the Homebrew release works is decided in [pull request #44](https://github.com/Hexsis-LLC/or-notes/pull/44), still open. The owner tests only Homebrew releases ([decision](#test-the-desktop-app-only-through-a-homebrew-release)).

Changed on 2026-11-29: the bundle installs only through the Homebrew cask `orc-notes` from the Hexsis tap, which puts the CLI on the user's PATH by linking it from inside the app; releases are unsigned for now; and `orcnotes update` hands off to the app's updater ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

Changed on 2026-11-30: the bundle also ships for Linux x86_64, for Arch Linux, as the AUR package `orc-notes-bin`, built from a tarball attached to the same GitHub Release as the macOS build. On Linux the app doesn't update itself: the system package manager updates the app and the CLI together, so they stay at one version ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-11-30: the Linux build also ships as a `.deb` for Debian and Ubuntu and an `.rpm` for Fedora and RHEL, attached to the same GitHub Release ([decision](#release-deb-and-rpm-packages-as-downloads-from-each-github-release)).

Changed on 2026-12-11: the owner no longer tests Homebrew releases, or any other; agents check each release headless ([decision](#let-agents-run-every-check-headless-never-the-owner)).

Changed on 2026-12-25: from 0.8.0 the bundle also ships for Windows x86_64, as an installer attached to the same GitHub Release. The app doesn't update itself there: the person runs the newest installer, which updates the app and the CLI together ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

Changed on 2026-12-25: from the release after 0.8.0 the app updates itself on Windows too, with the CLI, by downloading and running the newest installer ([decision](#update-orc-notes-from-the-app-on-windows)).

Changed on 2026-12-26: "a check at most once a day" is the app's automatic check. From 0.10.0, `orcnotes update` has the app look at once when its last check is more than five minutes old ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

## License OR Notes under MIT

Accepted on 2026-11-28. OR Notes is released under the MIT licence, whose text is in [LICENSE](../LICENSE).

Changed on 2026-11-29: the copyright holder is Hexsis Limited; the licence stays MIT ([decision](#move-or-notes-to-hexsis-and-make-hexsis-limited-its-copyright-holder)).

## Host OR Notes on GitHub

Accepted on 2026-11-27. The owner hosts OR Notes at [github.com/exaby73/or-notes](https://github.com/exaby73/or-notes), private until the first release. The repository must be public before that release ([decision](#ship-one-bundle-from-github-releases-macos-first)). This narrows "Its source is public" in [Keep OR Notes offline-only and open source](#keep-or-notes-offline-only-and-open-source): the source becomes public by the first release. When it goes public, and whether the issue tracker moves to GitHub Issues, are still [open](#open).

Changed on 2026-11-29: the issue tracker moved to this repository's GitHub Issues ([decision](#track-issues-in-github-issues)). Only when the repository goes public is still open.

Changed on 2026-11-29: the repository moved to the Hexsis-LLC organisation, at [github.com/Hexsis-LLC/or-notes](https://github.com/Hexsis-LLC/or-notes) ([decision](#move-or-notes-to-hexsis-and-make-hexsis-limited-its-copyright-holder)).

Changed on 2026-11-29: the repository becomes `Hexsis-LLC/orc-notes` with the rename ([decision](#rename-or-notes-to-orc-notes)), and the owner makes it public before the first release, after checking its history for secrets ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

Changed on 2026-11-30: the owner renamed the repository to [Hexsis-LLC/orc-notes](https://github.com/Hexsis-LLC/orc-notes); GitHub redirects the old address ([decision](#rename-or-notes-to-orc-notes)).

Changed on 2026-11-30: the owner made the repository public on 2026-11-30, before the [0.3.0 release](https://github.com/Hexsis-LLC/orc-notes/releases/tag/v0.3.0) the same day. This settles when it goes public, the last question this decision left [open](#open).

## Track issues in GitHub Issues

Accepted on 2026-11-29. Issues live in GitHub Issues at [exaby73/or-notes](https://github.com/exaby73/or-notes/issues), not in local markdown under `.scratch/`. Agents file, triage, and close them with the `gh` CLI, using the triage labels in [triage-labels.md](agents/triage-labels.md). [issue-tracker.md](agents/issue-tracker.md) says how.

Changed on 2026-11-29: the issues move with the repository to `Hexsis-LLC/orc-notes` when the rename lands ([decision](#rename-or-notes-to-orc-notes)).

## Give each session harness-aware instructions

Accepted on 2026-11-29. Each **Session** records the **Harness** its agent runs in, such as T3 Code, Claude Code, or Codex. Besides each workspace's instructions, the user's machine holds **global instructions**, for every session, and **harness instructions**, for every session in one harness, in the same local SQLite database. Each instruction has a cadence: on session start or resume, every N writes, or on session close. The CLI adds the instructions that are due to its normal output, so the agent can't miss them. They hold chores that don't belong in a repository rule; the owner's example is unlinking merged pull requests from the thread in T3 Code. This extends the workspace instructions in [Let agents define and evolve their own workflows](#let-agents-define-and-evolve-their-own-workflows) and keeps OR Notes out of repositories ([decision](#scope-workspaces-to-repositories-and-keep-data-out-of-them)). [overview.md](product/overview.md#instructions) describes them.

Changed on 2026-11-29: due instructions are pending until the agent acknowledges each one ([decision](#have-agents-acknowledge-due-instructions)), and harness names come from a closed set ([decision](#make-every-write-explicit)).

Changed on 2026-11-29: the orchestrator's interim instructions that stand in for the decisions of 2026-11-29 on next steps, drift, follow-ups, checkpoints, and friction (global i12, i13, and i15, and workspace i16, in its own database) can be removed once OR Notes 0.3.0 ships. For each one, the orchestrator names the mechanism that replaces it ([next steps](#give-every-unfinished-entry-a-next-step), [drift](#refuse-writes-to-an-entry-whose-next-step-has-drifted), [follow-ups](#turn-promises-in-the-log-into-follow-up-entries), [checkpoints](#run-checkpoints-for-the-agent-and-settle-each-item), or [friction](#track-friction-and-bring-it-to-the-user)), shows from its own database that the mechanism has done its work at least once, gets the user's agreement, and removes the instruction with a reason naming the mechanism. An instruction that no mechanism replaces stays, and the orchestrator records why.

Changed on 2026-11-29: a cadence can also be `every:<N>/<duration>`, such as `every:10/30m`: due at the first write when at least N writes and at least the duration have passed since it last came due in the session, the same combined cadence checkpoints use ([decision](#run-checkpoints-for-the-agent-and-settle-each-item)). `every:<N>` keeps its meaning ([issue #33](https://github.com/exaby73/or-notes/issues/33)).

Changed on 2026-11-29: an `every:<N>/<duration>` instruction's duration now counts from its latest acknowledgement in the session, whether by `instructions ack` or by a write carrying it out with `--for`, and its writes from when it last came due. Before it first comes due in a session, both count from the later of the session's latest start and the instruction's addition or latest cadence edit, so an instruction added or edited mid-session waits its full cadence. The orchestrator decided it under standing rule 5, from review of [PR #38](https://github.com/Hexsis-LLC/or-notes/pull/38) and [issue #43](https://github.com/Hexsis-LLC/or-notes/issues/43).

Changed on 2026-12-01: `every:<N>` now counts N session writes from the instruction's latest acknowledgement in the session, not from multiples of the session's write count; the owner chose "Count from the ack" ([decision](#have-agents-acknowledge-due-instructions)).

Changed on 2026-12-12: a session's harness is a built-in or registered one, and `session resume` requires `--harness`, so the harness a session records, and the harness instructions it gets, follow the harness it runs in after every resume ([decision](#show-each-sessions-overview-in-the-app-and-let-agents-register-harnesses)).

## Build a CLI proof of concept and dogfood it

Accepted on 2026-11-29. The first build is a proof of concept: the `ornotes` CLI and its skill for Claude Code. The desktop app follows in the next track. From then on, the orchestrator tracks its own work on OR Notes in OR Notes. It records the friction, bugs, missing features, and instructions the owner keeps repeating, and turns them into improvements. Each finding becomes a GitHub issue labelled `dogfood` ([decision](#track-issues-in-github-issues)), and the orchestrator may approve the ones that serve existing decisions ([decision](#let-the-orchestrator-approve-routine-changes)). The proof of concept isn't a release: v1 still ships as one bundle with the desktop app ([decision](#ship-one-bundle-from-github-releases-macos-first)), and its skill still installs for Claude Code and Codex ([decision](#install-and-update-the-skill-from-the-cli)).

## Refuse to finish an entry that holds fog

Accepted on 2026-11-29. An entry can't be finished while it holds open **Fog items**: OR Notes refuses any change that would put an entry holding fog into a done-group status, whether it moves the entry or reshapes its workflow, the same way it refuses to close a session that holds fog. The refusal names each fog item and says to promote, move, or remove it. Because a finished entry can't hold fog, fog can't be attached to one either. This adds to [Borrow wayfinder's map and fog without its workflow](#borrow-wayfinders-map-and-fog-without-its-workflow). The owner decided this after fog sat unresolved for hours on an entry marked done while dogfooding ([issue #20](https://github.com/exaby73/or-notes/issues/20)).

Changed on 2026-11-29: only open fog counts, and the refusal says to promote, move, or dismiss each fog item, since removing fog is replaced by dismissing it ([decision](#end-fog-by-promoting-or-dismissing-it)). Finishing an entry is also refused while it is blocked by an unfinished entry or has unfinished children ([decision](#make-the-cli-as-strict-as-possible-for-agents)).

Changed on 2026-12-01: an entry with an open checklist item can't finish either, by any path, `dropped` included; tick each item with evidence or waive it with a reason ([decision](#run-retros-on-sessions-continuously-and-build-what-they-find)).

## Keep the orchestrator's log in OR Notes

Accepted on 2026-11-29. OR Notes is meant to be an orchestrator's only log, so an orchestrator keeps no checkpoint file beside it, such as notes in `.scratch/` kept to survive compaction. Each **Session** keeps a **Session log**: a chronological, append-only journal whose lines each have their text, time, and session, and can name related entries. It holds decisions, approvals, merges, and other events that aren't one entry's state; an entry's own progress stays in the entry, whose body remains an editable note. The log records what happened in the orchestration, not documentation: owner decisions still go in a repository's decision register ([decision](#track-an-orchestrators-commitments-not-documentation)). Resuming a session is the "where am I" summary: besides its unfinished entries, fog, and recent versions, it shows the session's most recent log lines and its entries waiting on the human, with no separate command. The CLI's contract only grows for this: new commands and JSON fields, and no existing field or flag changes. The owner decided this from dogfooding ([issue #19](https://github.com/exaby73/or-notes/issues/19)). [overview.md](product/overview.md#workspaces-and-sessions) describes it.

Changed on 2026-11-29: the desktop app shows each session's log to people, in a read-only Log tab on the session ([decision](#show-each-sessions-log-in-the-desktop-app)).

Changed on 2026-11-29: `ornotes session show <name>` prints the same summary as resuming the session, for re-reading it, without recording a resume, changing the harness, or making any instruction pending again. Resuming still starts each agent conversation and follows compaction. This narrows "with no separate command" ([issue #32](https://github.com/exaby73/or-notes/issues/32)).

Changed on 2026-11-29: resuming a session also shows each unfinished and waiting entry's next step, each log line's follow-ups, the open checkpoint's pending items, and the pending friction keys, and a log line can create follow-up entries in the same command ([follow-ups](#turn-promises-in-the-log-into-follow-up-entries), [checkpoints](#run-checkpoints-for-the-agent-and-settle-each-item)). The "checkpoint file" this decision rules out is a file kept beside OR Notes, not a **Checkpoint**, which OR Notes runs itself.

Changed on 2026-12-25: the log is no longer append-only for good. Lines are still never edited, but a session still in use drops its old ones after 30 days ([decision](#drop-old-log-lines-and-settled-checkpoints-after-30-days)), and a deleted session's log goes with it after 14 days ([decision](#remove-deleted-work-for-good-after-14-days)). Both were built on 2026-12-26.

## Manage all project tooling with asdf

Accepted on 2026-11-29. Every tool needed to work on OR Notes comes through asdf, pinned in `.tool-versions` at the repository root: the Rust toolchain, Task, and everything `Taskfile.yml` and the scripts need, including Node.js, which runs `npx skills`, and pnpm for the desktop app. A fresh machine with only asdf, Git, and basic system tools must be able to set up, build, and test the project: `scripts/bootstrap.sh` installs the pinned tools, then `task setup` and `task check` run. [setup.md](development/setup.md) lists each pinned tool and says how.

Changed on 2026-11-30: GitHub CLI no longer comes through asdf; each machine installs it outside asdf ([decision](#install-github-cli-outside-asdf)).

Changed on 2026-12-01: Docker, which the Linux release build needs, comes from outside asdf too ([decision](#require-docker-to-build-the-deb-and-rpm)).

Changed on 2026-12-25: asdf doesn't run on Windows, so a machine that builds Orc Notes there installs the versions `.tool-versions` pins by hand, and `scripts/release/build-windows.sh` refuses any other version ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

Changed on 2026-12-25: two jobs of the release workflow don't use asdf: the Windows build, where asdf doesn't run, and the signing job, which installs as little as it can. Both take each tool at the version `.tool-versions` pins ([decision](#build-each-release-in-github-actions-approved-by-an-owner)).

## Make the CLI as strict as possible for agents

Accepted on 2026-11-29. The `ornotes` CLI is for agents, so it is as strict as possible: wherever it could refuse, require, or record explicitly, it doesn't warn, print a notice, fall back to a default, or silently forgive. A command that would do nothing is refused, an input that names something that doesn't exist is refused, and every consequential change records why. The desktop app is for people, so experience comes first there ([decision](#keep-the-desktop-app-read-only-for-work)). A strictness audit found 46 lenient behaviours, which [issue #26](https://github.com/exaby73/or-notes/issues/26) tracks, and the decisions below settle the ones that needed the owner. This extends standing rule 5 in [Let the orchestrator approve routine changes](#let-the-orchestrator-approve-routine-changes).

Changed on 2026-11-30: not reversed by sync. The CLI gains the sync-conflict hold, the machine checks, `SYNC_UPDATE_REQUIRED`, and a line on every write saying whether its change was sent or queued. An unreachable sync service is never silent and never a refusal ([plan](#build-sync-to-the-approved-plan)).

Changed on 2026-12-01: a refused command still changes no work, but it now writes one row to a machine-local refusal log, which `orcnotes retro` reads. Asked whether to allow that, the owner chose "Allow the refusal log", relayed by the orchestrator. The log keeps the code, the command's name without its arguments, the session named, and the time, keeps its newest 10,000 rows, never syncs, and never refuses ([decision](#run-retros-on-sessions-continuously-and-build-what-they-find)).

Changed on 2026-12-03: one command is for people only. `orcnotes workspace delete` goes ahead only at a terminal with the workspace's name typed, and refuses an agent with `HUMAN_ONLY`, telling it to ask the user ([decision](#let-only-a-person-delete-a-workspace)).

Changed on 2026-12-05: an exact repeat of a write succeeds and changes nothing, instead of being refused. When a checkpoint or the context check refused part of a batch, re-running the batch failed on the writes that had already applied, so the agent had to work out by hand which had landed ([issue #141](https://github.com/Hexsis-LLC/orc-notes/issues/141)). The owner called it a bug and left the approach to the agents, and the orchestrator chose this one. `entry edit`, `entry next`, `entry status`, `entry workflow`, `entry move`, `entry human-note set`, `fog edit`, and `fog move` given exactly the state their entry or fog item is already in exit 0, say nothing changed, and give `changed: false`. Such a repeat writes nothing: no version, no write counted, no staleness clock restarted, no checkpoint item settled, no instruction acknowledged, and no drift cleared. The exception is an overdue entry: there a repeat that would resolve it counts as a check, as `entry touch` does, writing a version that changes only `touched` and restarting the clock, so it never exits 0 and leaves the entry overdue. A repeat is judged on the subject's state, so a reason isn't compared: a repeat with a different reason writes nothing and keeps the old one, while a check on an overdue entry records the new reason on its version. A check, too, carries out no instruction, so with `--for` it is refused with `NO_CHANGE`. A write with any other value changes things as before. `entry touch` is never a repeat, since each touch says the agent checked the entry and restarts its clock. A repeat stays refused with `NO_CHANGE` where it would hide a mistake: with `--for`, since it carries out no instruction; for a settings change made on the user's word, a reopen, a `session keep`, and an acknowledgement. This narrows "A command that would do nothing is refused" above.

Changed on 2026-12-28: a command that only reads, and refused `--session` until now, accepts it when it names a session that exists, and reads as it would without it. A read that uses the flag to choose what it prints goes on doing so. A name no session has is still refused, and so is `--session` on a command that neither reads nor acts in a session. This narrows "silently forgive" above, since the CLI still checks the name. Built on 2026-12-29 ([decision](#take-the-recommended-options-for-agent-paper-cuts)).

## Have agents acknowledge due instructions

Accepted on 2026-11-29. An instruction that comes due is pending for the session until the agent acknowledges it with `ornotes instructions ack <id>`, optionally with a note. While any is pending, the session's writes are refused and the refusal lists them; reads still work. Closing a session is refused until every close instruction that applies to it is acknowledged, so no instruction appears after the session has closed. Reopening a session counts as a start. This changes how the CLI delivers instructions in [Give each session harness-aware instructions](#give-each-session-harness-aware-instructions) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-11-29: a refused close stores the close instructions it was refused over as pending, and these hold only the session's next close and any edit or removal of that instruction, not the session's other writes. The agent can do what they ask, then acknowledge them and close. This narrows "While any is pending, the session's writes are refused" for stored close instructions only. The orchestrator decided it under standing rule 4, from review of [PR #27](https://github.com/exaby73/or-notes/pull/27).

Changed on 2026-11-29: a close instruction can be acknowledged only while it is pending, that is, once a refused close stored it. Acknowledging one right after the session starts, or after a close refused for another reason, is refused with a pointer to `ornotes session close`, so every close instruction is seen at a close before it is acknowledged. The orchestrator accepted it under standing rule 2, from review of [PR #27](https://github.com/exaby73/or-notes/pull/27).

Changed on 2026-11-29: `ornotes instructions ack` takes several instruction IDs in one call, with one shared note. If any named instruction isn't pending, the whole call is refused and acknowledges none. No form acknowledges every pending instruction at once ([issue #31](https://github.com/exaby73/or-notes/issues/31)).

Changed on 2026-11-29: a session write that carries out pending instructions can name them with `--for <instruction>`, and then acknowledges them in the same command, recording what it wrote as the evidence. It passes the pending check only when it names every pending start and write instruction of the session, and a refused write acknowledges none ([issue #34](https://github.com/exaby73/or-notes/issues/34)).

Changed on 2026-12-01: an `every:<N>` or `every:<N>/<duration>` instruction counts its writes and its duration from its latest acknowledgement in the session, by `instructions ack` or by a write with `--for`, and never comes due on the write that acknowledges it ([issue #43](https://github.com/Hexsis-LLC/orc-notes/issues/43)). Asked how `every:<N>` should count, the owner chose "Count from the ack", relayed by the orchestrator ([decision](#run-retros-on-sessions-continuously-and-build-what-they-find)).

## Enforce the staleness rules agents declare

Accepted on 2026-11-29. Agents declare when their work goes stale, and the CLI enforces their rules: a status can carry a check-within rule (for example `workflow status set question asked --check-within 1d`), and a workspace an idle-after rule for its sessions. Built-in thresholds stay rejected: every rule is the agent's own. `entry list --overdue` lists entries past their rule, a session's writes are refused while it holds an overdue entry until each is moved or touched with a note, and starting or resuming a session is refused while another session is stale until each is closed or kept with a reason. This narrows "OR Notes has no built-in threshold for stale work" in [Let agents define and evolve their own workflows](#let-agents-define-and-evolve-their-own-workflows) and "agents judge which sessions are stale" in [Organise work into resumable orchestration sessions](#organise-work-into-resumable-orchestration-sessions) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-11-29: "Built-in thresholds stay rejected" now holds for staleness rules only: drift, friction, and checkpoints have built-in defaults, which the agent changes only on the user's word ([drift](#refuse-writes-to-an-entry-whose-next-step-has-drifted), [checkpoints](#run-checkpoints-for-the-agent-and-settle-each-item), [friction](#track-friction-and-bring-it-to-the-user)). The owner accepted this narrowing. A pending friction key or checkpoint item now refuses a session's writes before an overdue entry does, and giving an overdue entry a new next step with `ornotes entry next` clears it, as touching it does.

Changed on 2026-11-30: on a connected machine, only this machine's stale sessions refuse `session start` and `session resume`. Another machine's sessions show labelled with their machine and last contact, and `session keep` or `session close` on them is refused with `SESSION_ON_OTHER_MACHINE`, because that machine may be working offline ([plan](#build-sync-to-the-approved-plan)).

Changed on 2026-12-01: an entry given a revisit time with `--revisit` isn't overdue until that time, and from then its rule counts from the revisit time; the time is the agent's own, with no built-in limit ([decision](#run-retros-on-sessions-continuously-and-build-what-they-find)).

Changed on 2026-12-14: a parked entry isn't overdue, whether a revisit time or a wake trigger parks it. Once its trigger finishes, its rule counts from the latest of its last check, its passed revisit time, and when the trigger finished. A park by `entry next` or `entry status` requires `--reason` ([decision](#park-entries-until-another-entry-finishes-and-give-them-deadlines)).

Changed on 2026-12-25: "Built-in thresholds stay rejected: every rule is the agent's own" has one exception: a session with no idle-after rule of its own is stale after 14 idle days ([decision](#treat-a-session-as-stale-after-14-idle-days-by-default)).

## Require a reason for every consequential change

Accepted on 2026-11-29. A status or a transition can require a reason, and the baseline requires one for every move to `dropped` and for reopening `done`. A reason is also always required to delete an entry, to remove a link, to move an entry or a fog item to another session, to reopen, delete, or restore a session, to dismiss a fog item, to remove an instruction, and for a workflow change that moves entries. Every reason is kept in history: on the entry's version, the workflow change, the session's events, the fog item's events, or the instruction's history ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-11-29: restoring a deleted entry also requires a reason, kept on the version the restore writes, so history records why an entry came back as well as why it left. The orchestrator decided it under standing rule 5, from review of [PR #27](https://github.com/exaby73/or-notes/pull/27).

Changed on 2026-12-03: deleting a workspace takes no `--reason`, because the person's typed name is its confirmation, and nothing of the workspace is kept to hold one ([decision](#let-only-a-person-delete-a-workspace)).

Changed on 2026-12-04: renaming a workspace also requires a reason, kept with the rename in the workspace's history ([decision](#let-agents-rename-a-workspace)).

Changed on 2026-12-25: a reason is kept as long as what it belongs to, so the reasons of a deleted entry or session go with it, 14 days after the delete. Built on 2026-12-26 ([decision](#remove-deleted-work-for-good-after-14-days)).

## Make every write explicit

Accepted on 2026-11-29. Nothing an agent writes depends on a default or on the environment. `entry add` requires `--status`. Every session write requires `--session`; the `ORNOTES_SESSION` environment variable is removed, and the output of every write names the session it acted in. Harness names come from a closed set, `claude-code`, `codex`, and `t3-code`, which grows only on purpose ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-12-12: the set is no longer closed. `claude-code`, `codex`, and `t3-code` stay built in, and an agent registers any other harness once with `orcnotes harness add <id> --name <display name>`, which syncs to the owner's other machines. An unregistered harness is still refused ([decision](#show-each-sessions-overview-in-the-app-and-let-agents-register-harnesses)).

## Gate writes on a current, acknowledged skill

Accepted on 2026-11-29. The CLI refuses writes while its skill isn't in order: missing (unless a current copy is installed in the project), failed to refresh, or about to be downgraded by an older CLI. An older copy installed inside the project also refuses writes. After the CLI refreshes the skill, the agent rereads it and acknowledges that with `ornotes skills ack`, and writes wait until it does; a newer release needs one acknowledgement per version. None of this ever blocks offline use. A build that isn't the installed CLI refuses to run unless `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` point it at other folders. This changes [Install and update the skill from the CLI](#install-and-update-the-skill-from-the-cli) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-12-01: a build that isn't the installed CLI also needs `CODEX_HOME` set, since `orcnotes skills install` now writes into Codex's folder too ([decision](#recover-an-agents-context-after-compaction-in-any-harness)).

Changed on 2026-12-02: with the block and the hooks removed, a build that isn't the installed CLI again needs only `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` ([decision](#recover-an-agents-context-after-compaction-in-any-harness)).

Changed on 2026-12-14: the gate is to cover every copy a managed harness can load. A session write is refused until a folder that the session's own harness reads holds a current copy (for `t3-code`, Claude Code's folder or the shared one). A stale `orcnotes` copy in another skill folder a managed harness reads, or in a per-project folder, refuses writes. A build that isn't the installed CLI will also need `HOME` set to a folder other than the account's home, because the shared folder has no variable of its own. The Cadre track `harness-agent-skills` builds it ([decision](#install-the-orc-notes-skill-for-each-managed-harness), Q5, Q9).

Clarified on 2026-12-27: which folders a build that isn't the installed CLI needs, on Windows too, is in that decision's note of the same day ([decision](#install-the-orc-notes-skill-for-each-managed-harness)).

## End fog by promoting or dismissing it

Accepted on 2026-11-29. A fog item ends in one of two ways: promoted into an entry, or dismissed with `ornotes fog dismiss <fog> --reason <text>`, which replaces removing it. A dismissed fog item is kept in history, no longer blocks finishing an entry or closing a session, and the CLI always shows it to agents. The desktop app hides dismissed fog by default behind a toggle, in the desktop-app track ([issue #17](https://github.com/exaby73/or-notes/issues/17)). This changes [Borrow wayfinder's map and fog without its workflow](#borrow-wayfinders-map-and-fog-without-its-workflow) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

## Add human notes to entries

Accepted on 2026-11-29. An entry can carry a **Human note**: a separate, versioned field beside the agent's body, written for a person who may know little about the project. It uses ASD-STE100 Simplified Technical English with enough context, in the style of Matt Pocock's Wait What skill: what the entry is, why it needs the human, the options, and the agent's recommendation, in the glossary's terms. The agent's body stays fully self-contained and never relies on the human note. Moving an entry into any status that needs the human, on every path that can do it, is refused unless the same command writes the human note, and while an entry is in such a status, editing its body is refused unless the same command also rewrites the note. Any other entry may get one; agents lean towards a note on larger or more central entries and skip small stepping-stone entries, and write one when a person asks through a deep link. Agents see a human note only when they ask for it: the CLI's normal views leave it out. The desktop app shows it to people, in the desktop-app track ([issue #17](https://github.com/exaby73/or-notes/issues/17)) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-11-29: a new human note must follow a fixed shape. The owner found that real notes read badly in the desktop app: the orchestrator wrote each one as one line, so its bold labels ran together in one paragraph, and the notes left out the concrete ask and how to answer. In the owner's words, a note must say "what's needed from me, why it's needed from me", with context and proper formatting. So every new note is Markdown with these level-2 headings, in this order, each with text under it: `## What this is`, `## What I need from you`, `## Why it needs you`, `## Options`, `## My recommendation`, and `## How to answer`. Other headings and Markdown can go between them. Every path that writes a note refuses one that doesn't follow the shape with the new code `HUMAN_NOTE_INVALID`, names the missing, out-of-order, repeated, or empty headings, shows the template, and changes nothing. Notes stored before this change stay as they are: only new writes are checked. The orchestrator decided it under standing rule 5, as a strictness fix that serves [Make the CLI as strict as possible for agents](#make-the-cli-as-strict-as-possible-for-agents).

Changed on 2026-12-14: on an entry in a status that needs the human, `orcnotes entry edit <entry> --append <text> --human-note-unchanged` appends to the body without rewriting the note, and the version records that the agent kept it unchanged. Every other body change of such an entry still rewrites the note ([decision](#take-the-recommended-options-for-agent-friction)).

## Show instructions in the desktop app, read-only

Accepted on 2026-11-29. The owner asked: "In the desktop app view, I don't see the global instructions… where do those live? Did we not build those, or is that a follow-up? Did we decide not to put that in the desktop app because I never said that?" Asked where they should show and whether the app may change them, the owner answered "Machine + workspace" and "Read-only in v1". So the desktop app shows **Instructions**, which its first view list left out by oversight, not by decision. A machine-level Instructions screen in the navigation shows the global instructions and the harness instructions, grouped by **Harness**. Each workspace has an Instructions tab showing its own instructions and the reference generated from its live **Workflows**: each workflow's statuses with their status groups and needing-the-human marks, and its transitions. Each instruction shows its text, its **Cadence**, and its ID, with a copy-link to its `ornotes://` reference ([ADR 0009](adr/0009-desktop-app-deep-links-and-routes.md)). In v1 the app changes no instruction: a person asks an agent to change one, which keeps [Keep the desktop app read-only for work](#keep-the-desktop-app-read-only-for-work). Showing which instructions are pending acknowledgement for a session waits for the strict CLI ([issue #26](https://github.com/exaby73/or-notes/issues/26)). The owner decided this for the desktop app track ([issue #17](https://github.com/exaby73/or-notes/issues/17)).

## Keep the desktop app live, with a manual refresh

Accepted on 2026-11-29. The owner said: "I do want the desktop app to be live… without a need for refresh… we should have a manual refresh button, maybe somewhere in the top toolbar…" So every new entry and every change shows in the desktop app with no refresh. As a fallback, a refresh button in the top toolbar and `⌘R` re-read everything the current view shows and give brief, quiet feedback that the refresh ran. The refresh never replaces the live updates, which keep running ([ADR 0008](adr/0008-desktop-app-live-updates.md)). The owner decided this for the desktop app track ([issue #17](https://github.com/exaby73/or-notes/issues/17)).

Changed on 2026-11-30: on Linux the refresh shortcut is Ctrl+R in place of ⌘R, and it still never reloads the webview ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-12-13: the toolbar's time of the last update, and its exact time on hover, show in the person's local time zone, as every time in the app does ([decision](#show-every-time-in-the-persons-local-time-zone)).

Changed on 2026-12-25: on Windows the refresh shortcuts are Ctrl+R and F5, and neither reloads the webview ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

## Design the desktop app functionally, with strict alignment

Accepted on 2026-11-29. The owner said: "for the desktop app, we really should use the impeccable scale… I do not want fancy design. I want functional design that looks good, and I'm very, very pedantic on good alignment and good UI principles… minimal but not minimal in the extremities… Maybe some nice gradients, or I don't know if I want really neon colors or not. Probably want more prototypes… I don't want you to go through impeccable like 'give the user a design direction'…" So the desktop app is functional, clean, and uncluttered: minimal, but not stark. The owner is pedantic about alignment and UI principles, so the design keeps one spacing scale, shared edges and baselines, columns that line up across rows, and tabular numerals. The `impeccable` skill's design rules and craft floor guide the work, without its direction interview. Prototypes come first: the owner reviews prototype treatments, and the one the owner picks, with the owner's comments, becomes the design brief. The owner decided this for the desktop app track ([issue #17](https://github.com/exaby73/or-notes/issues/17)).

## Design the desktop app with treatment A, quiet neutral

Accepted on 2026-11-29. Of three prototype treatments, the owner picked treatment A, "quiet neutral", with an approving review on the second round of prototypes and the comment "Quiet neutral is the way to go." It's the brief that [Design the desktop app functionally, with strict alignment](#design-the-desktop-app-functionally-with-strict-alignment) asked for: warm greys with one vermilion accent, used only for what needs the human and for focus; Hanken Grotesk for the interface and Fragment Mono for IDs, paths, and references, both bundled; hairline rules and no shadows; and one spacing scale. The prototypes are kept in [design/prototypes/quiet-neutral](design/prototypes/quiet-neutral/README.md), and [design/desktop-app.md](design/desktop-app.md#visual-design) records the values. The owner decided this for the desktop app track ([issue #17](https://github.com/exaby73/or-notes/issues/17)).

Changed on 2026-11-29: the window drops macOS's title bar and puts the traffic lights in the sidebar, as the prototypes show ([decision](#hide-the-desktop-apps-title-bar-and-put-the-traffic-lights-in-the-app)).

Changed on 2026-11-30: the dropped title bar and the traffic lights in the sidebar hold for macOS. On Linux the window keeps the system's decorations ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-12-25: on Windows, as on Linux, the window keeps the system's decorations ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

## Approve the desktop app's first built look

Accepted on 2026-11-29. The owner approved the built app's first look, reviewing screenshots of the workspace list, the workspace shell, the Sessions menu, a session's Log tab, and the design system, in light and dark, as the track's first-look check asked before the views were built. The approval covers two departures from the [treatment A](#design-the-desktop-app-with-treatment-a-quiet-neutral) prototypes: the sessions in a menu at the header's right, and 16/24 card padding on the spacing scale ([design](design/desktop-app.md#visual-design)). The owner's own words weren't recorded: the orchestrator relayed the approval that day.

Changed on 2026-11-29: the approval first covered a third departure, macOS's standard title bar, which the owner reversed the same day ([decision](#hide-the-desktop-apps-title-bar-and-put-the-traffic-lights-in-the-app)).

## Show each session's log in the desktop app

Accepted on 2026-11-29. Asked "should the desktop app show each session's log?", the owner chose "Yes, on the session": each session has a Log tab showing its **Session log**, newest first, with the entries each line names linked to their detail. It is read-only, like the rest of the app ([decision](#keep-the-desktop-app-read-only-for-work)), and updates live ([decision](#keep-the-desktop-app-live-with-a-manual-refresh)). This adds the people's view to [Keep the orchestrator's log in OR Notes](#keep-the-orchestrators-log-in-or-notes). The owner decided this for the desktop app track ([issue #17](https://github.com/exaby73/or-notes/issues/17)).

## Hide the desktop app's title bar and put the traffic lights in the app

Accepted on 2026-11-29. The owner asked: "can we get rid of the title bar and have the traffic lights in the app itself, like every single other Mac app? The title bar is kind of ugly." The window has no title bar. macOS's traffic lights sit in the sidebar's top band, level with the toolbar, as the [treatment A](#design-the-desktop-app-with-treatment-a-quiet-neutral) prototypes show, and the toolbar and that band drag the window, with a double click zooming it. This reverses the standard title bar the owner approved as a departure from the prototypes when reviewing the built app's first look earlier that day ([decision](#approve-the-desktop-apps-first-built-look)). Dragging and zooming need two window permissions, which [ADR 0007](adr/0007-desktop-app-read-only-boundary.md) now allows because they move or zoom the window and nothing else ([track](https://github.com/exaby73/or-notes/issues/17)).

Changed on 2026-11-29: after running the app, the owner said: "The positioning of the traffic lights is not good. It seems like there's too little padding on top. Please fix that according to Apple guidelines on how this should be working and how other apps do it. I want it to look like a native macOS app." The window now has a unified title bar and toolbar, as Finder, Notes, and Mail do, so macOS places the lights itself in its 52 pt band instead of at a hand-picked offset, and the app's toolbar and the sidebar's top band match that height ([design](design/desktop-app.md#the-window)).

Changed on 2026-11-30: this holds for macOS. On Linux the window keeps the system's decorations and has no in-window menu bar ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-12-01: in a window narrower than 720 px the sidebar becomes a drawer, so while it's closed the traffic lights sit at the toolbar's leading edge, which leaves room for them, as Finder's toolbar does with its sidebar hidden. With the sidebar shown, they stay in its top band ([decision](#make-the-desktop-app-responsive-down-to-phone-width)).

Changed on 2026-12-25: on Windows, as on Linux, the window keeps the system's decorations ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

## Make the map a canvas that pans and zooms

Accepted on 2026-11-29. The owner asked: "In the map view, I want it to work like a canvas. I want to be able to pan and scroll like Figma, similar to how Glass Page does it. You can look at Glass Page's code if you want, since it's also Svelte, but I want there to be scrolling, panning, zooming in, and all that jazz." The workspace map, a session's map, and an entry's own map pan with two fingers, a drag on empty canvas, Space and a drag, and the arrow keys, and zoom between 10% and 400% with a pinch, Cmd and the wheel, Cmd +, Cmd −, and Cmd 0, and Shift 1 to fit. A zoom control in the corner shows the percentage. A map opens fitted, or centred on the entry a link names, and remembers its pan and zoom on this machine, outside any reference. Glass Page was studied for the approach only; OR Notes has its own implementation ([design](design/desktop-app.md#the-map-canvas), [track](https://github.com/exaby73/or-notes/issues/17)).

Changed on 2026-11-30: on Linux, Ctrl takes Cmd's place: Ctrl and the wheel zoom, as do Ctrl +, Ctrl −, and Ctrl 0 ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-12-25: on Windows, as on Linux, Ctrl takes Cmd's place ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

## Open an entry over its place, and come back to it

Accepted on 2026-11-29. After trying the app, the owner said: "On the 'Waiting for you' page from the sidebar, it shows me notes but doesn't allow me to click into that note to go to that specific task in the map in that specific workspace. Kind of seems like an oversight there. I would really want to see it navigate to the map to that task itself and also be able to then go back and look at the position of that task in the map." And: "If I click into something in the map and then I click back out, you should show an animation where the page kind of shrinks into the map item. When you click on the map item, it kind of spawns into the full screen. … the main functional thing that I want with this animation is that it should essentially show the user where they are. It's a visual indicator of what you just opened or where you're coming back from." And: "Also add a small highlight, similar to how in Glass Page, when you open a thread in Glass Page and then you go back, it highlights a thread. It serves the same purpose, but if reduce motion is on, then it still highlights even if the animation doesn't play."

So every Waiting on you item, on its page and on the workspace list, opens its entry by way of the entry's card on the map, centred on it: Back returns to the map with the card highlighted, and Back again to the item, highlighted. Back is ⌘[, the toolbar's back control, or Esc on an entry. Entry detail has Show on map. Opening a card, row, or item grows the new page out of it, and going back shrinks the page into it, in about 220 ms; the place you come back to is highlighted for 1.5 s and announced. With reduced motion, pages switch instantly and the highlight still shows, still. Glass Page was studied for the approach only ([design](design/desktop-app.md#getting-back-to-a-place), [track](https://github.com/exaby73/or-notes/issues/17)).

Changed on 2026-11-30: on Linux, Back is Alt+Left or Ctrl+[ in place of ⌘[, besides the toolbar's back control and Esc on an entry ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-12-25: on Windows, Back is Alt+Left or Ctrl+[, as on Linux ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

## Show every update setting, built and switched off

Accepted on 2026-11-29. After trying the app, the owner said: "There's an item called 'About and Settings.' That's extremely weird. Just have it say 'Settings.'" And: "The settings should include all the things that we decided on, which are the update, skill updates, CLI updates, desktop updates, all of those things. Those are not there right now. I understand that right now it's not a published product, so updates can't really happen, but I would like to see that implemented here, even though it's switched off in the background, in the backend."

So the sidebar item is Settings. Settings shows updates, with the update-check switch the CLI shares; the app's, the CLI's, and the skill's versions with their update actions; and About. The update code is built in the core and the app, behind one release switch that's off: while it's off, nothing reaches the network, and every action that needs a release is disabled with the reason. The release track turns it on, and the CLI's `ornotes update` follows on the same core module ([design](design/desktop-app.md#settings), [ADR 0011](adr/0011-desktop-app-updater.md), [track](https://github.com/exaby73/or-notes/issues/17)).

Changed on 2026-11-30: the CLI this decision names is now `orcnotes`, and the repository the updates read follows the rename to `Hexsis-LLC/orc-notes` ([decision](#rename-or-notes-to-orc-notes)).

Changed on 2026-11-30: the updates are switched on, with the updater key the owner made: the app checks at most once a day while update checks are on, Update app installs the newest release and asks the person to restart, the CLI inside the app updates with it, and `orcnotes update` hands the update to the app. Settings gives a reason only while update checks are turned off ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap), [ADR 0011](adr/0011-desktop-app-updater.md)).

Changed on 2026-11-30: on Linux, Settings shows no update-check switch, Check now, or Update app, because the Linux app has no updater; its Updates group shows the commands that update the package, with Copy ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-12-25: on Windows, Settings shows no update-check switch, Check now, or Update app either; its Updates group has a button that downloads the newest installer ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

Changed on 2026-12-25: from the release after 0.8.0, Settings on Windows shows macOS's rows: the switch, Check now, and Update app, which downloads the update and installs it when the person restarts ([decision](#update-orc-notes-from-the-app-on-windows)).

## Hide the map's key, ring the canvas only for the keyboard, and dot its background

Accepted on 2026-11-29. Using the live app, the owner said: "The key should be hideable, collapsible, and shouldn't show by default." And: "When I press Shift-Tab … the entire map view has a border, and then it never goes away. If I click inside the canvas map, then it doesn't go away. If I click on the sidebar, it does go away until I click back onto the map, and then it comes back again. The focus never is removed." And: "For the background of the map, can you add a dotted kind of view so that there's a bit of texture there, and we kind of understand where we are in space?"

So the map's key is closed by default, behind a Key button beside the zoom control, and remembered on this machine. The canvas shows a quiet 2 px inner focus ring only after keyboard input, never after a click, and so does every container that takes focus. The canvas has a subtle dot grid that moves and scales with pan and zoom ([design](design/desktop-app.md#the-map-canvas), [track](https://github.com/exaby73/or-notes/issues/17)).

## Go back and forward like a Mac app, and show where you are as a lineage

Accepted on 2026-11-29. The owner said: "There is no back button. I think that's very important, right? If I'm clicking into an item on the map or on the list, or whatever it is, how do I go back? And this is especially important when these items have nested maps within them. If I click into the nested map and I want to go one map back, I can't find that. Also, if there are nested maps, don't we have a proper way to show that you are inside a nested folder? I like the way that T3 Code does lineages. … I don't want to copy T3 Code, but the concept of a lineage where you can click into it and then click back, and also the breadcrumbs updating based on where you are, I like that idea."

So back and forward lead the toolbar, as in Finder, Notes, and Safari: ⌘[ and ⌘], the trackpad's two-finger swipe, tooltips naming where they go, and a return to exactly where you were, the map's pan and zoom and the list's scroll, shrinking into the item you left and highlighting it. The breadcrumb is a lineage, the workspace, the view, each parent in the "part of" chain, and the current entry or map, and every crumb but the last goes up a level, with the place you came from highlighted. A long trail folds its middle into a "…" menu. An entry's own map names its entry with a map glyph, and a card that opens a map says so before you click. The app menu gains Settings… (⌘,), and About OR Notes opens Settings at About ([design](design/desktop-app.md#getting-back-to-a-place), [track](https://github.com/exaby73/or-notes/issues/17)).

Changed on 2026-11-30: on Linux the shortcuts use Ctrl in place of ⌘, and back and forward are Alt+Left and Alt+Right as well as Ctrl+[ and Ctrl+] ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-12-25: on Windows the shortcuts are Linux's ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

## Surface what waits on you inside a nested map

Accepted on 2026-11-29. The owner said: "In the desktop track on the map, it shows 'In Progress.' When I click into there, I see a 'Waiting on Me' task. Now, if I did not click into that, how would I know that that task was waiting on me without going to the 'Waiting on Me' panel? I think it's quite important that we surface this information from nested maps."

So every card and row of an entry with entries inside, on the workspace map, entry maps, the list, and Kanban, and every crumb of a lineage, rolls up what's inside it at any depth beside its own status: above all, how many wait on you, in the accent, listing each with a link straight to it; then, quietly, done of total, open fog, and whether some are blocked. Deleted entries and entries of deleted sessions are left out, so the counts match what the views show, and the core computes it for the reads the app already makes ([design](design/desktop-app.md#getting-back-to-a-place), [track](https://github.com/exaby73/or-notes/issues/17)).

## Apply the map's feedback to the list too, where it fits

Accepted on 2026-11-29. The owner said: "Anything that I'm talking about maps right now should be applied to the list view as well. I just prefer the map, which is why I'm testing that first. At least the things that do apply to the list view should apply there. Don't force something in there that doesn't really make sense."

So the list, and Kanban where it fits, gets what the map gets for getting around: Waiting on you and roll-up links go through the view the workspace opens in, landing on the entry's row; back and forward restore the list's scroll and filters; a parent's children are a level of the list you can step into and back out of, with a lineage breadcrumb; rows grow into what they open and take the return highlight; and parent rows show their roll-up. What belongs to a canvas stays on the map: pan and zoom, the zoom control, Fit, the key, and the dot grid ([design](design/desktop-app.md#getting-back-to-a-place), [track](https://github.com/exaby73/or-notes/issues/17)).

## Confirm actions that show nothing with a small toast

Accepted on 2026-11-29. The owner said: "When doing an action like copying a link, either using the keyboard shortcut or clicking the button, there should be a small toast message in the corner (bottom corner, probably), saying 'Link copied' or something like that, so that the user has feedback that something has happened. This applies to any action where there's no feedback. We should have feedback, and if there's no natural feedback, then it should have a small toast message."

So one toast system confirms every action with no result of its own on screen: copying a link, refreshing ("Up to date"), the skill and update actions in Settings, and any failure, such as a reference that can't open. Actions whose result is plain, such as navigating or toggling a filter, get none ([design](design/desktop-app.md#toasts), [track](https://github.com/exaby73/or-notes/issues/17)).

## Give every unfinished entry a next step

Accepted on 2026-11-29. Every unfinished **Entry** carries one short **Next step** and who takes it: the agent, a subagent, or the human. `entry add` and `fog promote` require it, and so does every change into an unfinished status; finishing an entry clears it. `ornotes entry next` changes it. `session resume`, `entry list`, and the desktop app show it, so a body that has gone out of date no longer hides what happens next. Reshaping a workflow keeps each moved entry's next step and needs none.

The owner decided this and the four decisions after it on 2026-11-29, after a day of dogfooding OR Notes 0.2.0 in which entry bodies went hours out of date, promises lived only in log lines, a check that nothing had slipped answered "nothing slipped" while things had, and the same shell-quoting error came back several times without being raised. The principle behind all five: OR Notes makes the agent recognise these things and bring them to the user, and doesn't rely on the agent remembering. Each works offline and by rule, as a refusal or a requirement, never a warning ([decision](#make-the-cli-as-strict-as-possible-for-agents)). The owner approved them with the `tracking-health` track, with five smaller changes noted on the decisions they change. They change the CLI's commands and refusals, so the CLI, the core, and the skill go to 0.3.0 together.

Changed on 2026-12-01: a next step owned by the human needs a status that needs the human, so "Waiting on you" shows it; every command that sets `--next-by human` elsewhere is refused ([issue #54](https://github.com/Hexsis-LLC/orc-notes/issues/54), [decision](#run-retros-on-sessions-continuously-and-build-what-they-find)).

## Refuse writes to an entry whose next step has drifted

Accepted on 2026-11-29. Once the **Session log** names an entry a set number of times after its next step last changed, the entry is drifting: every write to it is refused with `ENTRY_DRIFTING`, naming the lines that counted, until the same command changes its next step or finishes it. A log line naming it is refused too, so an agent can't keep talking about an entry without updating it. The default is 3 lines. The agent changes it for a workspace only on the user's word, and the CLI records those words with `--user-said`. This narrows "OR Notes has no built-in threshold for stale work" in [Let agents define and evolve their own workflows](#let-agents-define-and-evolve-their-own-workflows) and "Built-in thresholds stay rejected" in [Enforce the staleness rules agents declare](#enforce-the-staleness-rules-agents-declare): drift has a built-in default, and it applies to existing workspaces once the CLI is updated. Staleness rules still have no default.

Changed on 2026-12-14: `orcnotes entry next <entry> --still-current --note <why>` confirms that the entry's next step is still right. It is recorded as a version with the note as its reason and restarts the drift count, so the entry drifts again once 3 more lines name it. A repeat with no line counted since still clears nothing ([decision](#take-the-recommended-options-for-agent-friction)).

Changed on 2026-12-28: not narrowed. Checkpoints stop asking about a next step because a log line named its entry, and drift goes on counting those lines ([decision](#take-the-recommended-options-for-agent-paper-cuts)).

## Turn promises in the log into follow-up entries

Accepted on 2026-11-29. A log line that defers, promises, or hands off something creates each thing it promises as a **Follow-up** in the same command: `ornotes log add <text> --follow-up <title>`, repeatable, makes one entry per follow-up, each with its own next step, related to the entries the line names. The line and its follow-ups are written together or not at all, and the log and `session resume` show each line's follow-ups. OR Notes can't read a promise from text, so the skill tells agents to give every such line a follow-up, and each checkpoint raises every new line without one ([decision](#run-checkpoints-for-the-agent-and-settle-each-item)). A follow-up is related to the line's entries, not part of them, so it never blocks finishing them.

Changed on 2026-12-14: a line can declare at write time that it promises nothing, with `orcnotes log add <text> --no-promise`, and checkpoints raise no item for that line. A line with neither `--no-promise` nor a follow-up is still raised ([decision](#take-the-recommended-options-for-agent-friction)).

Changed on 2026-12-28: a checkpoint skips a line when an unfinished entry it names got or confirmed its next step at or after that line, since that entry already tracks the work. It still raises every other line with neither `--no-promise` nor a follow-up. Built on 2026-12-28 ([decision](#take-the-recommended-options-for-agent-paper-cuts)).

## Run checkpoints for the agent and settle each item

Accepted on 2026-11-29. OR Notes runs each **Checkpoint** for the agent instead of asking the agent to check its own work. A checkpoint computes what may have slipped in the session since the last one: overdue and drifting entries, unfinished entries with no next step, entries a log line named but nobody updated, next steps that may be out of date, open fog, log lines that created no follow-up, and one question about friction. Each becomes a pending item, and the session's writes are refused with `CHECKPOINT_PENDING` until the agent settles every item, each named explicitly; no command settles a whole checkpoint at once. Some items settle only by the write that clears them, such as changing a next step. A checkpoint comes due after 10 session writes and at least 20 minutes since the last one was settled, whichever comes later, and `ornotes checkpoint run` opens one at once. "Check that nothing slipped" means running a checkpoint and settling every item, never a bare answer.

The checkpoint replaces the baseline's workspace instruction to list unfinished entries and open fog every 10 writes ([issue #33](https://github.com/exaby73/or-notes/issues/33)). A new workspace's baseline no longer adds it, and the skill tells the agent to remove it from an existing workspace. The defaults change for a workspace only on the user's word, recorded with `--user-said`. This narrows the same two lines as [Refuse writes to an entry whose next step has drifted](#refuse-writes-to-an-entry-whose-next-step-has-drifted), and "CLI updates never change an existing workspace" in [Let agents define and evolve their own workflows](#let-agents-define-and-evolve-their-own-workflows): the checkpoint and its defaults apply to existing workspaces once the CLI is updated, but the CLI still changes no workspace's workflows or instructions.

Changed on 2026-12-01: a checkpoint also raises `human_step_misplaced`, `blocker_finished`, and `revisit_due` for entries, in that order after `next_step_missing`, and one `checklist_open` item for each entry with open checklist items. An entry parked with a revisit time raises no `next_step_stale` item until that time ([decision](#run-retros-on-sessions-continuously-and-build-what-they-find)).

Changed on 2026-12-14: a checkpoint also raises `deadline_near` from the workspace's deadline warning, 2 days by default, before an entry's deadline, and `deadline_passed` once it has passed, each once per deadline and beside the entry's other items. An entry parked on a wake trigger raises no `next_step_stale` item while the trigger is unfinished, and `blocker_finished` once it finishes. The deadline warning changes only on the user's words, recorded with `--user-said` ([decision](#park-entries-until-another-entry-finishes-and-give-them-deadlines)).

Changed on 2026-12-14: while a checkpoint is open, `log add` goes through when the line declares its promise, with `--follow-up` or `--no-promise`, and meets every other hold as before; an undeclared line stays held. Checkpoints raise no item for a line written with `--no-promise` ([decision](#take-the-recommended-options-for-agent-friction)).

Changed on 2026-12-25: a session still in use drops its settled checkpoints after 30 days, built on 2026-12-26 ([decision](#drop-old-log-lines-and-settled-checkpoints-after-30-days)).

Changed on 2026-12-28: a checkpoint asks whether a next step may be out of date only when the entry itself changed since the step was set or confirmed, not when a log line named the entry. The answer "still right" needs a short note and is remembered, so the question isn't asked again until something changes. A log line whose promise an unfinished entry already tracks raises no item. Built on 2026-12-28 ([decision](#take-the-recommended-options-for-agent-paper-cuts)).

## Track friction and bring it to the user

Accepted on 2026-11-29. The agent records each piece of **Friction** it meets with `ornotes friction add <kind> --key <key>`: a command that failed and was retried, a command far slower than expected, a warning left unaddressed, a shell-quoting error, a step of the process it had to work around, or a missing tool or flag. The key names the cause, not the instance, so repeats count together, and the kinds are a closed set that grows on purpose. When a key's occurrences in a workspace reach a threshold, 3 by default, it becomes pending and holds the session's writes with `FRICTION_PENDING` until the agent settles it as the user's **Friction policy** allows: surface it to the user with a proposal (the default), fix it or file an issue, or add an instruction for the agent itself. Dismissing it with a reason is always allowed. Only the user's words set a policy, globally or for a workspace, for one kind or every kind, or change the threshold, and the CLI records them with `--user-said`. OR Notes doesn't record the CLI's own refusals as friction, because a refused command changes nothing; that is left for a later decision. This narrows the same two lines as [Refuse writes to an entry whose next step has drifted](#refuse-writes-to-an-entry-whose-next-step-has-drifted).

Changed on 2026-12-01: the CLI's own refusals are now kept, not as friction, in a machine-local refusal log that `orcnotes retro` reports; the agent still decides what is friction ([decision](#run-retros-on-sessions-continuously-and-build-what-they-find)).

## Give the app bundle real metadata and an icon the owner picks

Accepted on 2026-11-29. The owner asked: "can you configure the metadata of the application bundle, so the icon, the label, etc.?" So the bundle is named "OR Notes" with the identifier `com.exaby73.ornotes`; its version strings come from the Cargo workspace's version, so they can't drift; its copyright reads "© 2026 exaby73. MIT License.", as `LICENSE` says; and it's filed under developer tools, still for macOS 13.0 and later with the `ornotes://` scheme ([design](design/desktop-app.md#the-bundle)). The app icon is visible identity, so the owner picks it from three concepts in the quiet neutral treatment before it's built, replacing the blank placeholder.

Changed on 2026-11-29: the copyright reads "© 2026 Hexsis Limited. MIT License." ([decision](#move-or-notes-to-hexsis-and-make-hexsis-limited-its-copyright-holder)).

Changed on 2026-11-29: the owner picked concept C, Lookout ([decision](#use-concept-c-lookout-as-the-orc-notes-mascot-and-app-icon)).

## Move OR Notes to Hexsis and make Hexsis Limited its copyright holder

Accepted on 2026-11-29. The project moves to the Hexsis-LLC GitHub organisation, at `github.com/Hexsis-LLC/or-notes`, and its copyright holder becomes Hexsis Limited, the UK entity. The owner said: "Let's do the copyright to Hexsis Limited." `LICENSE` reads "Copyright (c) 2026 Hexsis Limited" and the app bundle's copyright "© 2026 Hexsis Limited. MIT License."; the licence stays MIT ([decision](#license-or-notes-under-mit)). The old repository address redirects; the references that still name `exaby73/or-notes` change with the rename track.

Changed on 2026-11-30: the rename track changes the references that still name `exaby73/or-notes` or `Hexsis-LLC/or-notes` once the owner renames the repository to `Hexsis-LLC/orc-notes` ([decision](#rename-or-notes-to-orc-notes)).

## Use concept C, Lookout, as the Orc Notes mascot and app icon

Accepted on 2026-11-29. Of three branding concepts for Orc Notes, the owner picked concept C, Lookout: "Oh, definitely this one." Its mark, an orc peering over the note it holds with one vermilion dot on it, is the mascot and the macOS app icon, with the "Orc Notes" wordmark in Hanken Grotesk ([brand](design/brand/README.md)). It replaces the blank placeholder icon. The app keeps the name "OR Notes" until the rename track.

Changed on 2026-11-30: the app now carries the name Orc Notes, with the bundle identifier `com.hexsis.orcnotes` ([decision](#rename-or-notes-to-orc-notes)).

## Add a project by copying a setup prompt to an agent

Accepted on 2026-11-29. The owner said: "I want the app to have a section where I can add a new project. Essentially, what that is is literally just a prompt I can copy-paste to any agent. That prompt will have all the information that the agent needs in order to set up Orc Notes in that repository for that machine." So an Add a project page, from a `+` beside the sidebar's Workspaces heading, a button on the Workspaces page, and the empty state, shows that prompt with Copy prompt. Its choices (the harness, the repository, the session, and whether the agent adds a short rule to the repository's `AGENTS.md` or `CLAUDE.md`) only tailor the text, which the core writes so the CLI can print the same one later. The app stays read-only for work: it writes nothing and runs nothing ([ADR 0007](adr/0007-desktop-app-read-only-boundary.md), [design](design/desktop-app.md#routes)).

## Test the desktop app only through a Homebrew release

Accepted on 2026-11-29. The owner said: "I will use the app once the brew install version comes in. … After that, all testing will be done through a release in brew. I will not be testing the local dev versions." Asked how OR Notes is distributed, the owner answered "Brew only, app self-updates" ([decision](#ship-one-bundle-from-github-releases-macos-first)). So the desktop app's track-level check, AC-030, which runs the app against the owner's real dogfood workspace, and NFR-005's three hand-timed targets, none of which was met on a local build, run on the first Homebrew release, not on a local build ([issue #46](https://github.com/Hexsis-LLC/or-notes/issues/46)). No agent installs a local build into `/Applications` or registers one with Launch Services for the owner to test.

Changed on 2026-11-30: on Linux, the owner tests the installed `orc-notes-bin` package, built from the repository's PKGBUILD with `makepkg -si` until the package is on the AUR ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-12-11: the owner tests no release, on macOS or on Linux, and no check waits for them to. AC-030's run against the dogfood workspace and NFR-005's hand-timed targets are the agents' to run, headless and with test data ([decision](#let-agents-run-every-check-headless-never-the-owner)).

## Rename OR Notes to Orc Notes

Accepted on 2026-11-29. The product becomes **Orc Notes**, as in the orc from The Lord of the Rings; "ORC" also abbreviates orchestrator. The owner decided every name at once:

- the CLI is `orcnotes`, references use the `orcnotes://` scheme, and the app's bundle identifier is `com.hexsis.orcnotes`;
- the Homebrew cask is `orc-notes` ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap));
- the repository becomes `Hexsis-LLC/orc-notes`; it already moved to the Hexsis-LLC organisation;
- the copyright holder stays Hexsis Limited and the licence MIT;
- environment variables, crate and package names, the skill's name and the folder it installs into, the docs, the glossary, `AGENTS.md`, and the issue-tracker docs follow the new name.

The existing data folder moves once, automatically, from the old identifier's folder (`com.exaby73.ornotes`) to the new one's, keeping a backup and saying clearly that it moved; the tests of that move never touch real data. An old `ornotes://` link, an old `ornotes` binary, or an old `ornotes` skill left on a machine is handled in strict style: the CLI refuses with advice that works. The Cadre track `rename-orc-notes` carries this out after pull requests #22 (the desktop app) and #38 (tracking health) merge, and holds the compatibility details for the owner's approval. Until it lands, the code, the CLI, and the docs still say OR Notes and `ornotes`, and the decisions above keep their titles; each gets a dated Changed note, not a rewrite. The first release, 0.3.0, ships as Orc Notes ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

Changed on 2026-11-29: the owner approved the rename's compatibility details as the track `rename-orc-notes` designed them. The CLI refuses, with advice that works: any old `ORNOTES_*` environment variable, on every command, before it finds the data folder (`ENV_VAR_RENAMED`); an `ornotes://` reference, giving the same command with `orcnotes://` (`REFERENCE_SCHEME_RENAMED`); and, for writes, an `ornotes` executable on the PATH or an `ornotes` skill copy that OR Notes wrote, naming the exact command that removes each (`LEGACY_INSTALL_FOUND`). The desktop app, being for people, still opens an `ornotes://` link and says quietly that links now start `orcnotes://`. The data folder's move keeps the old folder, renamed, as the backup, and leaves a plain file at the old path so an old `ornotes` binary stops instead of starting a second, empty database. Text agents stored, such as entry bodies and log lines, keeps whatever names it was written with.

## Release Orc Notes unsigned through our own Homebrew tap

Accepted on 2026-11-29. Orc Notes installs only through Homebrew, from the Hexsis tap `Hexsis-LLC/homebrew-tap`: `brew install --cask hexsis-llc/tap/orc-notes`. The cask installs the app into `/Applications` and links the `orcnotes` CLI from inside the app bundle (its `binary` stanza), and is marked `auto_updates true`, because the app updates itself, and the CLI inside it, with Tauri's updater, which this release switches on. `orcnotes update` hands off to the app's updater, which delivers the CLI inside the bundle; this replaces the separate CLI-side updater the desktop-app track left for later.

Releases are **unsigned for now**: no Developer ID signature and no notarisation, which come later. [operations/install.md](operations/install.md) says what people see the first time they open the app and how to allow it.

A GitHub Actions workflow builds each release when a `v*` tag is pushed: a universal macOS app (Apple silicon and Intel) built on a macOS runner with the tools `.tool-versions` pins, its update signed with Tauri's updater key from a repository secret, published as a GitHub Release with the updater's manifest, and the tap's cask updated with the new version and digest. The owner adds the secrets; [operations/release.md](operations/release.md) names each one and says how to create it, and the updater's private key is made on the owner's machine and never shared in chat. The repository must be public before the first release; the owner makes it public, after a check that no secret is anywhere in its history. The first release is 0.3.0, as Orc Notes, after the rename ([decision](#rename-or-notes-to-orc-notes)). The Cadre track `release-homebrew` carries this out.

Changed on 2026-11-29: the owner answered the release track's open choices. After `orcnotes update` hands off, the app's updater installs the update and then asks the person to restart; it never restarts the app by itself. Only the app reaches the network: the CLI reads the app's last update check from the shared settings file and makes no request of its own. The cask's `zap` deletes the data folder, which holds every workspace's database, only on `brew uninstall --zap`. The release secrets live in a protected GitHub environment, `release`, with the owner as required reviewer, so each release needs the owner's approval, once before the build is signed and once before anything is published ([operations/release.md](operations/release.md#the-release-environment)). The secrets check uses gitleaks, installed through asdf. Going public makes everything public, as the owner intends: "Yes, all of it public": issues, pull requests, review comments, and Cadre records.

Changed on 2026-11-30: the owner changed how releases are built and published, relayed by the orchestrator. On CI: "Ignore GitHub CI... Upload the build from CLI releases." So there is no GitHub Actions workflow, no protected `release` environment, and no GitHub secret: each release is built on the owner's Mac with `scripts/release/build-macos.sh`, uploaded with `gh release create` as a draft and then published, and the cask is pushed to the tap from the same Mac with the owner's own `gh` login. The owner approves a release by giving the go for those commands, which replaces the environment's two approvals above. On the tap `Hexsis-LLC/homebrew-tap`, public: "Yes, you create it"; the orchestrator creates it at release time. The updater ships switched on, with a key the owner made on their Mac in `~/.orcnotes-release/`: the build reads the private key and its password from there, and only the public key is committed, as `packaging/updater/update-key.pub` ([operations/release.md](operations/release.md), [ADR 0013](adr/0013-release-pipeline.md)). The first release is 0.3.0.

Changed on 2026-11-30: "installs only through Homebrew" now holds for macOS. Linux installs through the AUR package `orc-notes-bin`, and its build is attached to the release the Mac build creates, from the owner's Arch machine, with the same local `gh` upload and no CI ([decision](#release-orc-notes-for-arch-linux-through-the-aur)).

Changed on 2026-11-30: "Only the app reaches the network: the CLI … makes no request of its own" still holds for updates. A CLI on a connected machine also sends its writes to the owner's sync service ([decision](#sync-from-the-app-and-the-cli)).

Changed on 2026-11-30: "Ignore GitHub CI" now holds for releases only. A workflow runs `task check` on every pull request, and builds and publishes nothing ([decision](#run-task-check-in-ci-on-every-pull-request)).

Changed on 2026-12-25: "Ignore GitHub CI... Upload the build from CLI releases" no longer holds for releases. A GitHub Actions workflow, started from the terminal on a release's tag, builds every platform's files and attaches them to the tag's draft release. The updater's key is also a secret of a protected `release` environment, which an owner approves once per release. Publishing, and pushing the cask, still happen from the terminal ([decision](#build-each-release-in-github-actions-approved-by-an-owner)).

Changed on 2026-12-30: "Publishing, and pushing the cask, still happen from the terminal" no longer holds. Once an owner approves the release, the workflow publishes it and pushes the cask too. The terminal stays the fallback ([decision](#build-each-release-in-github-actions-approved-by-an-owner)).

Changed on 2026-12-26: from 0.10.0, `orcnotes update` has the app look for the newest release at once, unless the app looked in the last five minutes and found nothing newer. Until then it said "up to date" from the app's daily check, however old, though a newer release was out. On including it in 0.10.0, asked "Should it also include a small update fix? … The fix makes the app look right away", the owner answered "Add the update fix (Recommended)" ([issue #370](https://github.com/Hexsis-LLC/orc-notes/issues/370)). The rest holds: only the app reaches the network, its automatic check stays at most once a day, and only the person restarts the app.

## Install GitHub CLI outside asdf

Accepted on 2026-11-30. The owner said: "Remove GitHub CLI from the tool versions. I think that's something that we can keep as a machine dependency, and remove it from ASDF, please. Right now, my global GH CLI does not work because ASDF is picking it up." asdf's `gh` shim, which `scripts/bootstrap.sh` put first on `PATH` through the `github-cli` plugin, shadowed the owner's own `gh` in every folder outside this repository, where it failed with "No version is set for command gh". So GitHub CLI is a machine prerequisite beside asdf and Git: `.tool-versions` no longer pins it, and each machine installs it outside asdf, from [cli.github.com](https://cli.github.com) or with its package manager. `scripts/bootstrap.sh` checks no `gh` version, and refuses when `gh` isn't on `PATH`, or when it still resolves to asdf's shim. This makes an exception to [Manage all project tooling with asdf](#manage-all-project-tooling-with-asdf); [setup.md](development/setup.md) says how.

## Push README changes straight to main

Accepted on 2026-11-30. The owner said: "Push direct to main on README stuff." So changes to the root `README.md` are pushed straight to `main` on `Hexsis-LLC/orc-notes`, which has no branch protection, with no pull request; every other change still goes through a pull request and its review ([decision](#review-every-pull-request-with-a-separate-agent)).

## Release Orc Notes for Arch Linux through the AUR

Accepted on 2026-11-30. The owner said: "Also start on a Linux release as well. Specifically, I want to run this on my Omarchy (Arch) machine." Omarchy is Arch Linux with Hyprland. Asked how it should install, what it should hold, and how it is built, the owner chose, relayed by the orchestrator:

- **"AUR package".** An `orc-notes-bin` AUR package, built from a tarball attached to the same GitHub Release as the macOS build, installs with `yay -S orc-notes-bin` and updates with normal system updates. The app's own updater is off on Linux: it checks for nothing and reaches no network. `orcnotes update` refuses and gives the commands that update the package. The owner said: "I don't have an AUR account yet", so until the package is on the AUR the owner installs it from the PKGBUILD kept in this repository with `makepkg -si`, and publishing to the AUR waits for the account.
- **"CLI and app together".** One bundle at one version, as on macOS: the Tauri desktop app, the `orcnotes` CLI on `PATH` at `/usr/bin/orcnotes`, and the skill. Linux x86_64 only.
- **Builds stay local.** Releases are built locally and uploaded with `gh`, with no GitHub Actions, as the owner decided for the macOS release ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)). The Linux build is made on the owner's Arch machine and attached to the release the Mac build creates.

Asked whether closing the window should quit the app on Linux, the owner said: "It has a status bar (via Dbus)". So on Linux Orc Notes shows a tray icon in the bar, through the StatusNotifierItem protocol, with Show and Quit; closing the window hides it to the icon, and clicking the icon, launching the app again, or opening an `orcnotes://` link shows it. Where no bar hosts the icon, closing quits, so the window never becomes unreachable.

The orchestrator decided the rest under the owner's standing rules: the package is named `orc-notes-bin`; Linux ships in the next version after 0.3.0, which is already released for macOS, with the Mac build in the same release; and until the package is on the AUR, `orcnotes update`'s advice rebuilds from the newest PKGBUILD, then becomes `yay -Syu orc-notes-bin`. The Cadre track `release-arch-linux` carries this out ([spec](../.cadre/archive/release-arch-linux/spec.md), [ADR 0014](adr/0014-linux-release.md)). This narrows "installs only through Homebrew" in [Release Orc Notes unsigned through our own Homebrew tap](#release-orc-notes-unsigned-through-our-own-homebrew-tap) to macOS, and "the app updates itself" in [Ship one bundle from GitHub Releases, macOS first](#ship-one-bundle-from-github-releases-macos-first) to macOS.

Changed on 2026-11-30: the owner answered two questions from building the app on Linux, relayed by the orchestrator. On WebKitGTK's DMABUF renderer, which crashes the window on the owner's machine (Wayland Error 71, with NVIDIA driving the display): "App sets it itself". So on Linux the app sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` before GTK or WebKit start, unless the person set the variable, whose value, even `0`, it keeps. On the tray icon, which then sent the app no click on Linux: "Menu is fine". With Tauri 2.13's StatusNotifierItem tray (`linux-ksni`), a click does reach the app, so a click on the icon shows the window, and its menu has Show and Quit ([ADR 0014](adr/0014-linux-release.md)).

Changed on 2026-11-30: Linux isn't Arch only any more. The same Linux build also ships as a `.deb` for Debian and Ubuntu and an `.rpm` for Fedora and RHEL, attached to each release, and `orcnotes update` gives the update commands of the system it runs on ([decision](#release-deb-and-rpm-packages-as-downloads-from-each-github-release)).

Changed on 2026-12-02: a release is published only once its Linux files are attached; the Mac no longer publishes first and lets the Linux build attach afterwards ([decision](#publish-each-release-only-with-its-linux-files)).

Changed on 2026-12-12: closing the window no longer always hides it to the tray icon. By default it asks whether to keep Orc Notes running in the tray or quit, and a setting in Settings › General can make either the answer. Where no bar shows the icon, closing still quits ([decision](#ask-whether-closing-the-window-keeps-orc-notes-running)).

Changed on 2026-12-25: "Builds stay local" no longer holds. GitHub Actions builds the Linux files, in an Arch Linux container, and the owner's Arch machine is the fallback ([decision](#build-each-release-in-github-actions-approved-by-an-owner)).

## Sync only between the owner's own machines, opt-in

Accepted on 2026-11-30. Data may leave a machine, but only for opt-in sync between the owner's own machines. There's no hosted Orc Notes service and no account. The owner chose: "Yes, record it (Recommended)". So a machine sends its work nowhere until the owner connects it to their own sync service, and a disconnected machine works offline exactly as before. No telemetry, ever. This narrows [Keep OR Notes offline-only and open source](#keep-or-notes-offline-only-and-open-source). The Cadre track `sync-service` carries it out ([spec](../.cadre/tracks/sync-service/spec.md)).

Changed on 2026-12-01: connecting a machine shares every workspace it has, once, with a snapshot of each ([Share every workspace when a machine connects](#share-every-workspace-when-a-machine-connects)).

## Self-host the sync service with Docker and Docker Compose

Accepted on 2026-11-30. The owner said: "I do not like a separate app... If there needs to be a service to deploy, let's do that. In the spirit of open source, let's keep it self-hostable via Docker and Docker Compose (compose for easy Coolify and Dokploy deployments). It can be a simple service with a small web UI protected by a secret in an env var which allows you to see machine statuses and instructions on how to connect to that service + the Orc Notes app having a way to connect to this sync service." So the sync service, `orcnotes-sync`, ships as a `Dockerfile` and a `docker-compose.yml` in this repository, which Coolify and Dokploy build from the repository; its web UI signs in with `ORCNOTES_SYNC_ADMIN_SECRET` and shows each machine's status and how to connect one; and the app connects to it from Settings. The image isn't published to a registry until the owner decides to. No hosting provider is added: the owner runs it on their own server ([ADR 0017](adr/0017-sync-service-stores-and-relays.md), [operations/sync-service.md](operations/sync-service.md)).

## Build the sync service in Rust, sharing the core

Accepted on 2026-11-30. Server stack: "Rust, sharing the core". The service is a Rust crate in this repository's Cargo workspace, `orcnotes-sync-server`, built on axum and tokio, with SQLite through rusqlite and a server-rendered web UI with no front-end build. It shares the core's operation types, so the format is defined once, and leaves the rules to the machines ([ADR 0017](adr/0017-sync-service-stores-and-relays.md)). It stays out of the CLI's and the app's dependency graphs.

## Sync from the app and the CLI

Accepted on 2026-11-30. Who talks to the service: "App and CLI". Each write sends its change at once, best-effort; a change that can't be sent is queued. The app keeps a live connection. So every `orcnotes` write on a connected machine commits locally first, then sends its operation within a short time limit, and queues it when the service doesn't answer, saying which; the app holds a live stream from the service and sends anything queued ([ADR 0016](adr/0016-sync-transport.md)). This changes [Give agents a CLI and nothing else](#give-agents-a-cli-and-nothing-else) and [Keep the desktop app read-only for work](#keep-the-desktop-app-read-only-for-work).

## Give each machine its own sync token

Accepted on 2026-11-30. Machine auth: "Per-machine tokens". The owner adds a machine in the web UI and gets a one-time connect token, which the machine swaps for its own machine token. The service stores only hashes, shows each token once, and removing a machine stops its token at once ([ADR 0018](adr/0018-sync-machine-tokens-and-admin-secret.md)).

Changed on 2026-11-30: sign-in to the sync service's web UI never locks. Review of [PR #68](https://github.com/Hexsis-LLC/orc-notes/pull/68) found that the approved plan's lock on everyone after twenty wrong tries in an hour would let anyone keep the owner out of the web UI, the only place a leaked machine can be removed, and that a lock per address instead can be dodged by spoofing the forwarded address or rotating IPv6 addresses. Asked, relayed by the orchestrator, whether sign-in should lock everyone, lock per address, or not lock at all, resting on the admin secret's strength, the owner answered: "No lock". So the service refuses an admin secret shorter than 64 characters, which `openssl rand -hex 32` makes, 256 random bits; rate limits per address bound guessing traffic; and wrong tries are kept only as a count per day ([ADR 0018](adr/0018-sync-machine-tokens-and-admin-secret.md)).

## Build sync to the approved plan

Accepted on 2026-11-30. The owner said of the sync plan, version 4: "Audit any other sort of data that might need syncing that I've missed, and include it in the plan. I do like the way that the plan looks, so consider it approved. I trust you that you will use the same kind of rules, the same kind of setup for all the other data as well. I don't think that needs a second approval, so audit all the kind of data that needs approval and then build it." So the plan's design is approved, with these twenty decisions, as it recommended:

1. The service stores and relays operations and shares the core's types; the machines run the rules ([ADR 0017](adr/0017-sync-service-stores-and-relays.md)).
2. Workspaces link explicitly with `orcnotes workspace link`, suggested by Git remote; an unlinked checkout of a synced workspace refuses writes with `WORKSPACE_NOT_LINKED`; an existing local workspace for the checkout stays separate until the owner chooses, and merging is later.
3. Short IDs come from slots 1 to 9 that the service hands out and frees on removal, for `e`, `f`, and `i` ([ADR 0015](adr/0015-sync-operations-and-ids.md)).
4. Global and harness instructions and global friction policies stay per machine and apply only there; other machines see them read-only, labelled.
5. `--runs-on` accepts name-only machines, added with `orcnotes machine add <name> --reason`, with no token or slot.
6. A session moves to another machine only with `orcnotes session resume <name> --reason` there.
7. `--next-by subagent` requires `--runs-on` once more than one machine is connected.
8. End-to-end encryption is later and optional, and stays the owner's decision.
9. The web UI shows machines and workspaces by name and count only, never any work.
10. The CLI catches up before a command, within 1.5 seconds, when no app holds the live connection.
11. Coolify or Dokploy build the image from the repository at a release tag; a registry waits for the owner.
12. A removed machine's CLI refuses writes with `SYNC_MACHINE_REMOVED` until it disconnects or connects again.
13. The service keeps every operation for now.
14. The build goes in phases: the service, identity and the operations, a read-only view of the other machines, then measurement, then two-way sync for session work and for shared configuration.
15. Another machine's stale sessions don't hold `session start` or `session resume` here; `session keep` or `close` on them is refused with `SESSION_ON_OTHER_MACHINE`.
16. `changes --since` and `log --since` select by when this machine received a change, showing when it was written.
17. Version numbers of writes the service hasn't confirmed may change after a reorder, and `entry history` marks them not final.
18. Editing or removing an instruction pending in another machine's session is allowed; that acknowledgement becomes moot.
19. Concurrent threshold or policy changes on different words from the user are a sync conflict, redone only with fresh `--user-said` words; identical changes are a no-op.
20. A session's next write gets a `notice:` when another machine's change moves or regroups its entries, changes a threshold or rule it counts against, or edits or removes an instruction pending in it. It is never a refusal.

Every kind of data follows five rules: shared configuration syncs and is checked again on replay; a session's work syncs and belongs to its session; holds are judged once, by the machine that wrote; history and counts are rebuilt by replay, never sent; and what belongs to a machine stays on it. The Cadre track `sync-service` carries it out in phases ([spec](../.cadre/tracks/sync-service/spec.md), ADRs [0015](adr/0015-sync-operations-and-ids.md), [0016](adr/0016-sync-transport.md), [0017](adr/0017-sync-service-stores-and-relays.md), and [0018](adr/0018-sync-machine-tokens-and-admin-secret.md)).

Changed on 2026-12-03: decision 13, "the service keeps every operation for now", has one exception. When a workspace is deleted, the service erases every operation it stores for it, as the owner chose ("Erase it there too"), keeping in place only erased operations, which hold IDs and sequence numbers, and scrubbed operations, which keep their change to a machine's global rows, along with a tombstone, so every machine learns of the delete. Its nightly backups age out ("Let them age out") ([decision](#let-only-a-person-delete-a-workspace)).

Changed on 2026-12-04: decision 4 no longer holds for instructions. Global and harness instructions apply on all the owner's machines, and an instruction may be scoped to one machine ([Apply global and harness instructions on all the owner's machines](#apply-global-and-harness-instructions-on-all-the-owners-machines)). Global friction policies still stay per machine. Other machines' work also shows in the app's main views, read-only ([Show every machine's work in the main views, read-only](#show-every-machines-work-in-the-main-views-read-only)).

Changed on 2026-12-04: a workspace's location on its machine, its repository's root or its folder, now goes to the other machines in `workspace.locate`, so they can show where it lives; the rest of what belongs to a machine still stays on it ([decision](#show-where-each-workspace-lives-on-every-machine)).

Changed on 2026-12-12: decision 2's "merging is later" is reversed: the owner chose to build merging now, by agents with the owner's words, backed up on every machine ([decision](#merge-two-workspaces-for-one-repository-with-the-owners-words)). A checkout still joins another machine's workspace only with `orcnotes workspace link`, which now requires `--reason`, and can leave it again with `orcnotes workspace unlink` ([decision](#share-a-workspace-per-checkout-with-workspace-link)). Decision 14's measurement is done, and two-way sync follows it ([decision](#accept-syncs-measurements-and-keep-each-commands-network-time-in-one-budget)). Decision 10 narrows: the catch-up before a command and the send after it now share one 1.5 seconds, timed from the command's first network step, rather than the catch-up having 1.5 seconds of its own ([decision](#accept-syncs-measurements-and-keep-each-commands-network-time-in-one-budget), the `sync-service` spec's FR-038). Decision 19 widens: agents settle every other sync conflict, and only a conflict over the owner's words needs them, for dropping it as for applying it again: `sync settle --drop` needs fresh `--user-said` too, where decision 19 asked for the owner's words only on a redo ([decision](#let-agents-settle-sync-conflicts-except-over-the-owners-words), FR-044).

Changed on 2026-12-23: the owner approved rebuilding shared workspaces from parts, each written by one machine ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)). Decision 2: two workspaces for one repository join as a group instead of merging. Decision 6: a session no longer moves; its work continues in a new session on the other machine. Decision 19: two threshold changes made apart are no conflict to settle; the later one applies and the other is shown. The rule that shared configuration syncs and is checked again on replay no longer holds for workflows, which belong to each machine and are adopted on request.

Changed on 2026-12-25: decision 13, "the service keeps every operation for now", ends: the service may forget the changes a newer full copy from the same machine replaces ([decision](#let-the-service-forget-changes-a-newer-full-copy-replaces)).

## Run task check in CI on every pull request

Accepted on 2026-11-30. The owner said, relayed by the orchestrator: "Move all the CI runs on labels to the following label: `egr-ubuntu-24.04` … This is a self-hosted runner. It's a Linux machine with 2 vCPUs and 8 GB of RAM each. Currently, 5 runners run in parallel." Asked whether to add a workflow that runs `task check` on every pull request there, the owner chose "Yes, task check on PRs (Recommended)". So `.github/workflows/check.yml` runs `task check` on every pull request and on each push to `main`, on runners labelled `egr-ubuntu-24.04`, with no secrets and read-only access to the repository. Every CI job runs on that label, not on GitHub's hosted runners ([pull request #70](https://github.com/Hexsis-LLC/orc-notes/pull/70)).

The check runs on Linux only, and doesn't replace running `task check` on a Mac before pushing, which stays a manual step. Releases still don't use CI: they're built on the owner's machines and uploaded with `gh`. This narrows "Ignore GitHub CI" in [Release Orc Notes unsigned through our own Homebrew tap](#release-orc-notes-unsigned-through-our-own-homebrew-tap) to releases. [setup.md](development/setup.md#continuous-integration) says what the workflow runs.

Changed on 2026-11-30: `Hexsis-LLC/orc-notes` is public, and the self-hosted runners take only private repositories, so the first run waited with no runner. Asked how CI should run for this public repository, the owner chose, relayed by the orchestrator: "GitHub-hosted for this repo (Recommended)". So the workflow runs on GitHub's hosted runners (`ubuntu-24.04`), which are free for public repositories, and a pull request from a fork never reaches the owner's machines. "Every CI job runs on that label" now holds for the owner's private repositories; `egr-ubuntu-24.04` stays private-only.

Changed on 2026-12-04: running `task check` on a Mac before each push is no longer required. Before a push, run the checks the change affects; CI's `task check` is the full run, and a pull request merges only when it's green at its head ([decision](#run-the-affected-checks-before-a-push-and-let-ci-run-task-check)).

Changed on 2026-12-25: "Releases still don't use CI" no longer holds. A second workflow, `.github/workflows/release.yml`, builds each release, and unlike this one it has secrets, in one job an owner approves. `check.yml` itself still has none and builds nothing people install ([decision](#build-each-release-in-github-actions-approved-by-an-owner)).

Changed on 2026-12-25: "The check runs on Linux only" no longer holds. It also runs the core's, the CLI's, and the sync client's Rust tests on Windows, on GitHub's `windows-2025` runners, and `task check` needs them ([issue #352](https://github.com/Hexsis-LLC/orc-notes/issues/352)). That replaces "a CI job that runs the tests on Windows" under Left for later in [Release Orc Notes for Windows](#release-orc-notes-for-windows-alongside-macos-and-linux).

## Make the desktop app responsive down to phone width

Accepted on 2026-12-01. An agent testing 0.3.1 on the owner's Omarchy laptop found the app's views overlapping and clipping at every width below full screen, and the owner had seen the poor responsiveness too. Asked for a minimum window width and a narrow layout for the home view, the owner said, relayed by the orchestrator: "Can't we just do some responsive design and let it go down to a mobile width?" and "Just build a responsive layout."

So every view of the desktop app works from a window 360 px wide, a phone width, up to wide screens, on macOS and on Linux, and the window can be made that narrow. Below 720 px the sidebar becomes an off-canvas drawer, opened from a Menu button at the toolbar's start that shows the Waiting on you count. Keyboard use, focus order, and every shortcut work in every layout. The app is still a desktop app driven by pointer and keyboard: it gains no touch-sized targets and no mobile build.

The orchestrator decided the rest under the owner's standing rules:

- 360 px is the narrowest common phone width in CSS pixels, and below it a control row and its gutters leave no room for a title.
- A drawer, not an icon rail, keeps the sidebar's named items readable, since every workspace shares one icon.
- 720 px keeps the sidebar in half of the owner's 1512 px screen.
- Automated layout tests run in headless Chromium with Playwright inside `task check`.

The Cadre track `desktop-layout-linux` carries this out ([spec](../.cadre/archive/desktop-layout-linux/spec.md), [design](design/desktop-app.md#spacing-and-alignment)). This narrows "the traffic lights sit in the sidebar's top band" in [Hide the desktop app's title bar and put the traffic lights in the app](#hide-the-desktop-apps-title-bar-and-put-the-traffic-lights-in-the-app) to windows wide enough to show the sidebar.

## Share every workspace when a machine connects

Accepted on 2026-12-01. Asked how a workspace made before a machine connects should join sync, the owner chose "Share all on connect": "Connecting a machine sends a snapshot of every workspace it has." So connecting records a snapshot of each workspace on the machine, once per sync service (across a pause, [decision](#treat-disconnecting-as-a-pause)), with its entries, sessions, log, and history, to send ahead of the operations that follow, which then have a starting point on the owner's other machines. A workspace made while the machine is connected records its own creation instead. Because this sends every workspace's work, `orcnotes sync connect` is refused with `SYNC_SHARE_UNCONFIRMED`, naming the workspaces, until `--share-workspaces` says the user agreed, and Settings › Sync names them before its Connect and share. Global and harness instructions and global friction policies apply only on their own machine; connecting shares them too, once, under the same confirmation, for other machines to show read-only, labelled (decision 4 of [Build sync to the approved plan](#build-sync-to-the-approved-plan)). This narrows [Sync only between the owner's own machines, opt-in](#sync-only-between-the-owners-own-machines-opt-in) ([ADR 0019](adr/0019-typed-sync-operations.md), [PR #77](https://github.com/Hexsis-LLC/orc-notes/pull/77)).

Changed on 2026-12-03: a shared workspace can be deleted, by a person, and deleting it deletes it everywhere ([decision](#let-only-a-person-delete-a-workspace)).

Changed on 2026-12-04: global and harness instructions no longer apply only on their own machine. They apply on all the owner's machines, and the shared copy is what the other machines apply, from 0.5.1 ([Apply global and harness instructions on all the owner's machines](#apply-global-and-harness-instructions-on-all-the-owners-machines)). Global friction policies still apply only on their own machine.

Changed on 2026-12-12: a machine connecting again under a new identity doesn't send a snapshot of a linked workspace, whether it first shared the workspace or links it; it records its link again, and the workspace keeps its owning machine, the identity that first shared it ([decision](#share-a-workspace-per-checkout-with-workspace-link), the `sync-service` spec's FR-041). Connecting to another service shares each workspace there as a snapshot only from its owning machine, linked or not; a machine that links a workspace another machine first shared waits for that snapshot, then records its link there. When the old service no longer listed the owning machine, the linking machine whose link comes first in the old service's order among the machines it still listed shares the workspace instead, keeping its global ID, and becomes its owning machine, so a workspace whose owning identity is gone is never left with no machine to share it.

Changed on 2026-12-13: machines' last reads of the old service's machines can differ, so the new service's order decides a linked workspace's owning machine there: the first snapshot of it the new service numbers makes its machine the owning machine, every later one applies as nothing, logged, and a machine waiting for one takes the first one numbered, whichever machine sent it. A machine that shares it there refuses writes to it with `WORKSPACE_NOT_LINKED` until its catch-up reaches a snapshot of it; when that snapshot is another machine's, the machine takes it at its place in the order, keeping its checkout, records its link, and its own snapshot then applies as nothing. Every snapshot that replaces a workspace there first backs up the machine's database into `orcnotes.db.backup-replace-<time>`, never sent, and logs how many of the workspace's rows with a global ID, checkpoints included, and how many of the operations its history rows carry the snapshot lacks, and how many checkpoint items settled there it holds unsettled, which come back pending for their session to settle again, so no write only the losing machine held vanishes silently (rounds 1 to 3 of [PR #215](https://github.com/Hexsis-LLC/orc-notes/pull/215)'s review). A machine that holds the workspace resolves a reference qualified with its former owning machine by the workspace's global ID, so references handed out before the move keep resolving (round 3 of [PR #206](https://github.com/Hexsis-LLC/orc-notes/pull/206)'s review, [issue #213](https://github.com/Hexsis-LLC/orc-notes/issues/213), the `sync-service` spec's FR-041). Linking machines that all read the old list before the owning machine was removed still all wait, which [issue #216](https://github.com/Hexsis-LLC/orc-notes/issues/216) tracks.

Changed on 2026-12-17: a machine that stayed on a service keeps the writes it made there while another machine was away. Asked what happens to them when the machine that was away comes back and shares, the owner chose to keep them: "Keep them: before sharing, the returning machine first catches up on what it missed on that service, so its share carries the pc's writes too; a clash on the same item becomes an ordinary sync conflict agents settle." So a machine connecting afresh to a service it was on before records its shares only once it has caught up there, and refuses writes to those workspaces with `WORKSPACE_NOT_LINKED` until then. A write of a machine that stayed that no longer fits what the returning machine wrote away is a sync conflict at its place in that service's order, which the share carries, so every machine that takes the share holds the same conflict and the writes it holds, and an agent settles it. A write the service numbers after the returning machine caught up but before its share is shared again with the workspace, so no machine loses it ([PR #268](https://github.com/Hexsis-LLC/orc-notes/pull/268), [issue #266](https://github.com/Hexsis-LLC/orc-notes/issues/266)).

Changed on 2026-12-17: a later share of the same switch keeps its writes too. Round 4 of [PR #268](https://github.com/Hexsis-LLC/orc-notes/pull/268)'s review found that when a machine that stayed writes after its service removed the machine that went away, and both then come back to a service they were on before and share there, the one numbered second lost its write to all but the backup the replacement takes. Asked, the owner chose: "Keep these too: the later share's rows the first lacks become ordinary sync conflicts for agents to settle, so nothing vanishes into only a backup." So a share the service numbers after another machine's share of the same switch still applies as nothing, but what it holds that the workspace lacks, or holds differently by a change it records, is an ordinary sync conflict at its place in the service's order, with the code `WORKSPACE_SHARED_FIRST`. Every machine holding the workspace lists it, a copy included, and the agent of the machine that shared it settles it: `--redo` adds those rows and `--drop` lets them go. A row both shares hold alike is no conflict. A machine whose catch-up reaches the other machine's share before it records its own still records its own then, from the workspace as it held it, so its writes are raised the same way.

Changed on 2026-12-21: a first move to another service keeps a waiting machine's writes the same way. Round 15 of [PR #268](https://github.com/Hexsis-LLC/orc-notes/pull/268)'s review found that on a first move to another service, a machine that waits for the owning machine's snapshot, and wrote on the old service after that machine's last fetch there, lost those writes to all but the backup the replacement takes. Asked whether they should become a sync conflict or stay backup-only, the owner chose "Conflict, like a return": "The writes the snapshot lacks become a WORKSPACE_SHARED_FIRST conflict on every machine; the agent redoes or drops them. Same rule as a return, nothing disappears silently. FR-041 and AC-036 change through Cadre. The machine settles before its next move (Settle first)." So a first move follows the same rule as a return: what the owning machine's snapshot lacks of this machine's writes is a `WORKSPACE_SHARED_FIRST` conflict on every machine, a copy included, not backup-only, which this machine's agent settles with `--redo` or `--drop`, and this machine's next connect to another service is refused with `SYNC_CONFLICT_PENDING` until it does. The backup and the logged counts are still made. This changes the `sync-service` spec's FR-041, which kept none of it as a sync conflict.

Changed on 2026-12-22: a machine the admin removes and adds again to the same service keeps what it wrote in between the same way. Asked which of 13 open sync issues to fix before 0.7.0, the owner chose "Fix the four (Recommended)": "Two pull requests, at most two review rounds each. The other nine wait until after 0.7.0, and the release notes list the known gaps. #285's lost writes would show up as a conflict, the rule you already chose for moves between services." The four are [#271](https://github.com/Hexsis-LLC/orc-notes/issues/271), [#275](https://github.com/Hexsis-LLC/orc-notes/issues/275), [#277](https://github.com/Hexsis-LLC/orc-notes/issues/277) and [#285](https://github.com/Hexsis-LLC/orc-notes/issues/285). So what the machine wrote in a linked workspace after it left sync, which stayed on it alone, is a `WORKSPACE_SHARED_FIRST` conflict on every machine, a copy included, once it joins that service again, and its agent settles it there with `--redo` or `--drop` ([how leaving works](#treat-disconnecting-as-a-pause), [ADR 0028](adr/0028-two-way-replay.md)). A machine that wrote nothing in between raises none.

Changed on 2026-12-23: the owner's answers of 2026-12-17, 2026-12-21 and 2026-12-22 above about conflicts after a return or a change of service are no longer needed, because nothing gets replaced: a machine that comes back or changes service sends its own part whole, and no other machine's work is in it ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)). The notes of 2026-12-12 and 2026-12-13, on which machine shares a linked workspace on another service, go with them. Connecting still shares every workspace the machine has.

## Accept the sync service's deploy check with two parts waived

Accepted on 2026-12-01. The deploy check of the sync service's phase 1 (the Cadre track `sync-service`, T1.8, AC-011) checked the service on Dokploy at `https://orc.ex3.dev`, but not a five-minute hold of the live stream or the refusal of a removed machine. Asked whether to accept it, the owner chose "Accept as passed": "Record the deploy check as passed with those two parts waived on your say; the automated tests cover the removal refusal." So T1.8 counts as passed, with those two parts waived rather than checked; the refusal after removal is covered by tests that start the service in process. The track's learning records the waiver, since Cadre's execution record of a completed task can't be amended ([PR #77](https://github.com/Hexsis-LLC/orc-notes/pull/77)).

## Let the app renumber instructions when it connects

Accepted on 2026-12-01. Connecting a machine gives some of its instructions new numbers, once, so its global and harness instructions never share a number with synced ones ([ADR 0003](adr/0003-references-and-ids.md)). Asked whether the app's Connect may do that, though the app changes no instruction otherwise, the owner chose "Allow it, shown first", relayed by the orchestrator. So Settings › Sync lists every instruction connecting will renumber, old number to new, beside the workspaces it will share, and Connect and share does exactly that, once, refused if it would do anything else. An old number then answers with a pointer to the new one (`INSTRUCTION_RENUMBERED`). It's a one-time exception to [Keep the desktop app read-only for work](#keep-the-desktop-app-read-only-for-work), tied to connecting; the app still changes no work ([ADR 0007](adr/0007-desktop-app-read-only-boundary.md), [PR #77](https://github.com/Hexsis-LLC/orc-notes/pull/77)).

## Treat disconnecting as a pause

Accepted on 2026-12-02. Asked what disconnecting a machine from its sync service should mean for the writes it makes afterwards, the owner chose "A pause": "The machine keeps recording its writes while disconnected and sends them all when it reconnects to the same service, like going offline. It keeps its slot and identity." So `orcnotes sync disconnect` and Settings › Sync's Disconnect forget the machine's token but keep the connection they paused. The machine keeps writing as itself, numbering in its slot, and records every write in its outbox. Connecting again to the same service as the same machine keeps them, to send in phase 3, and shares nothing twice.

The rest was decided by the orchestrator under the owner's standing rules:

- **Removed and added again:** the admin's re-added machine has a new identity, so connecting as it sends the paused machine's unsent writes as the new machine, counted from 1. Each machine counts its own operations (`machine_seq`).
- **Another service:** connecting to a different service is a fresh first connect. It shares every workspace there, and drops the writes still unsent to the old service, since the new snapshots already carry what they did.

This narrows [Share every workspace when a machine connects](#share-every-workspace-when-a-machine-connects), whose "once per sync service" now holds across a pause ([ADR 0015](adr/0015-sync-operations-and-ids.md), [PR #77](https://github.com/Hexsis-LLC/orc-notes/pull/77)).

Changed on 2026-12-03: a removed machine leaves rather than pauses, as the orchestrator ruled under decision 12 of [Build sync to the approved plan](#build-sync-to-the-approved-plan), that a removed machine's CLI refuses writes: "Disconnecting a removed connection means leaving, not a pause, and re-adding it is a fresh first connect, with a full snapshot and a new identity." The service frees a removed machine's slot, so a removed machine that kept numbering in it could take the same short IDs as the next machine given that slot ([issue #83](https://github.com/Hexsis-LLC/orc-notes/issues/83)). So disconnecting a connection the service removed keeps no paused connection: the machine records nothing and numbers as one that never connected. Connecting after that, or connecting a paused machine the admin removed and added again, is a fresh first connect: it drops every unsent write, forgets what it shared and its counts, shares every workspace and its own instructions again with full snapshots, and its new identity counts from 1. This replaces the bullet "Removed and added again" above; what the service already had needs no new say before it's shared again.

Changed on 2026-12-03: connecting to another service also forgets what this machine shared with every service, as the orchestrator decided for [issue #84](https://github.com/Hexsis-LLC/orc-notes/issues/84). Before, a machine that went from one service to another and back kept counting the first service as shared with, so the return shared nothing, and the writes the other connect had dropped never reached it. Now every connect but the same machine's return to the same service is a fresh first connect: it drops the unsent writes, forgets every service's shares, and shares everything again. Each machine's count of its operations goes back to the last one it sent, so a return as the same machine follows on with no gap and no repeat. The first service's other machines then receive a newer snapshot of a workspace they already hold a copy of; it replaces their copy (built with phase 3's read-only copies, which a machine keeps per other machine).

Changed on 2026-12-03: "Refuse the switch" narrows this. While a `workspace.delete` waits unsent, connecting to another service, leaving a removed connection, and connecting again under a new identity are refused with `SYNC_DELETE_UNSENT`, unless the person abandons the deletes with `--abandon-deletes` ([decision](#let-only-a-person-delete-a-workspace)).

Changed on 2026-12-12: a fresh connect, under a new identity or to another service, is also refused with `SYNC_LINKED_UNSENT` while a write to a linked workspace waits unsent, the machine's own linked workspaces included, unless a person abandons those writes with `--abandon-unsent` at a terminal; an agent is refused with `HUMAN_ONLY` ([decision](#share-a-workspace-per-checkout-with-workspace-link), the `sync-service` spec's FR-041).

Changed on 2026-12-16: connecting to another service is also refused with `SYNC_CONFLICT_PENDING` while this machine holds a sync conflict it could settle, as the owner chose ("Settle first"): "Connecting to another service is refused while this machine holds a conflict it could settle, so the agent settles it on the old service first. Leftover copies of other machines' conflicts stay listed, marked as from the earlier service, hold nothing, and can't be settled." In the orchestrator's reading of it, this applies to a paused machine, and the switch also waits until its sent writes have come back from the old service ([decision](#let-agents-settle-sync-conflicts-except-over-the-owners-words), rounds 1 to 3 of [#251](https://github.com/Hexsis-LLC/orc-notes/pull/251)'s review, M3, M-A, L-6).

Changed on 2026-12-22: a machine that leaves sync still records nothing to send, but it keeps each linked workspace as it was when it left, so that on joining the same service again what it wrote there since becomes a sync conflict rather than staying on it alone ([decision](#share-every-workspace-when-a-machine-connects), the owner's "Fix the four (Recommended)"; [#285](https://github.com/Hexsis-LLC/orc-notes/issues/285)). This narrows the 2026-12-03 note on removed machines above, by which a linked workspace's writes after leaving were never shared, since that workspace gets no new snapshot. The owning machine, back under a new identity, also goes on naming the identity that first shared the workspace as its owning machine, as every other machine does ([#275](https://github.com/Hexsis-LLC/orc-notes/issues/275)).

Changed on 2026-12-23: the notes of 2026-12-12, 2026-12-16 and 2026-12-22 above, on linked workspaces, are no longer needed: a machine that leaves goes on writing its own part and sends it whole when it connects afresh, so there is no conflict to settle first ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)). Disconnecting is still a pause, and a waiting `workspace.delete` still refuses the switch.

## Release .deb and .rpm packages as downloads from each GitHub Release

Accepted on 2026-11-30. After the Arch Linux release, Orc Notes ships for Debian and Ubuntu as a `.deb` and for Fedora and RHEL as an `.rpm`. The owner chose, relayed by the orchestrator:

- **After Arch.** The two packages come after the Arch Linux release, which shipped as 0.3.1.
- **"Download first, own repos later".** Each package is a file attached to every GitHub Release, with its checksum. There's no apt or dnf repository, no signing key, and no PPA or COPR yet.
- **One package per format.** Each holds both the desktop app and the `orcnotes` CLI at one version, as `orc-notes-bin` does on Arch.

The orchestrator decided the rest under the owner's standing rules: each package is built from the same Linux build as the Arch tarball, from the same binaries, on the owner's Arch machine; it is named `orc-notes`; the app's updater stays off on Linux; and `orcnotes update`, Settings, and the setup prompt give the update commands of the system they run on, which they tell from its os-release file. The supported systems are Debian 12, Ubuntu 22.04, Fedora 41, and RHEL 10 with EPEL and CRB, and their newer releases. The Cadre track `release-deb-rpm` carries this out ([spec](../.cadre/archive/release-deb-rpm/spec.md), [ADR 0020](adr/0020-deb-and-rpm-packages.md)). This widens the Linux release in [Release Orc Notes for Arch Linux through the AUR](#release-orc-notes-for-arch-linux-through-the-aur) beyond Arch Linux, and the platforms in [Ship one bundle from GitHub Releases, macOS first](#ship-one-bundle-from-github-releases-macos-first).

Changed on 2026-12-01: asked who maintains the packages, the owner chose "Hexsis Limited <no-reply@hexsis.com>", relayed by the orchestrator. It is the `.deb`'s `Maintainer` and the `.rpm`'s `Packager`.

Changed on 2026-12-02: every release is published with its `.deb` and `.rpm`, so their `latest/download` advice always finds them ([decision](#publish-each-release-only-with-its-linux-files)).

Changed on 2026-12-25: the Linux build the packages come from is made by GitHub Actions in an Arch Linux container, not on the owner's Arch machine ([decision](#build-each-release-in-github-actions-approved-by-an-owner)).

## Require Docker to build the .deb and .rpm

Accepted on 2026-12-01. Asked whether the Linux release may need Docker to check the `.deb` and `.rpm`, the owner chose "Yes, require Docker", relayed by the orchestrator, so that every release is installed and checked on each distribution before it ships. So every Linux build, a release or a dry run, installs both packages in clean containers of each supported distribution and checks them before it writes anything to publish, and refuses to start without Docker. The Linux build machine needs Docker, usable without `sudo`, installed outside asdf like GitHub CLI. `task check` and CI still don't need Docker. The Cadre track `release-deb-rpm` carries this out ([spec](../.cadre/archive/release-deb-rpm/spec.md), [ADR 0020](adr/0020-deb-and-rpm-packages.md)). This narrows "Docker joins the stack for the server only" in [Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite](#build-or-notes-as-a-tauri-desktop-app-and-a-rust-cli-over-sqlite) and makes a second exception to [Manage all project tooling with asdf](#manage-all-project-tooling-with-asdf).

Changed on 2026-12-25: the release workflow is a Linux build, so it uses Docker, which GitHub's runners have, and checks both packages as before. "CI still doesn't need Docker" now holds for `task check` only ([decision](#build-each-release-in-github-actions-approved-by-an-owner)).

## Publish each release only with its Linux files

Accepted on 2026-12-02. Asked whether a release may be published from the Mac before its Linux files are attached, which would leave the `.deb`'s and the `.rpm`'s update advice (`releases/latest/download/…`) failing until they were, the owner chose "Always require Linux", relayed by the orchestrator. So `publish-release.sh --publish` publishes a release only when its draft holds the Mac's files and all four Linux files (the tarball, the `.deb`, the `.rpm`, and `SHA256SUMS-linux-x86_64`), each with the digest its checksum file gives; there is no Mac-only path, and the draft waits for the Linux build. `publish-linux.sh` can still attach to a published release, but only for releases from before this rule. The Cadre track `release-deb-rpm` carries this out ([spec](../.cadre/archive/release-deb-rpm/spec.md), [ADR 0020](adr/0020-deb-and-rpm-packages.md)). This narrows [Release Orc Notes for Arch Linux through the AUR](#release-orc-notes-for-arch-linux-through-the-aur), whose Linux files could be attached after the Mac had published.

Changed on 2026-12-25: a release is published only with its Windows files too: the draft must also hold `orc-notes_x64-setup.exe` and `SHA256SUMS-windows-x86_64`, and the installer's digest must be the one that file gives, because the Windows update advice names `releases/latest/download/orc-notes_x64-setup.exe` ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

Changed on 2026-12-25: the draft must also hold `orc-notes_x64-setup.exe.sig`, the Windows update's signature, and `latest.json` must name both platforms' updates ([decision](#update-orc-notes-from-the-app-on-windows)).

Changed on 2026-12-25: the release workflow attaches the Mac's, the Linux, and the Windows files together, so the draft no longer waits for the owner's Arch machine. `publish-release.sh --publish` still refuses a draft that lacks any of them, and now checks the draft itself, with no build folder ([decision](#build-each-release-in-github-actions-approved-by-an-owner)).

## Run retros on sessions continuously and build what they find

Accepted on 2026-12-01. The owner asked the orchestrator to look back at its own session and said: "Do a retro on this session to find issues that Orc Notes can solve and slippages that should have been caught by Orc Notes. Propose and build features and fixes in Orc Notes to ensure that the experience is better. I want you to keep doing this sort of retro on the sessions while you're working, so that we can continuously improve how agents work with Orc Notes and keep agents on track."

So the orchestrator runs retros on its sessions as it works, and Orc Notes gains what the first retro found it lacked. The Cadre track `retro-findings` builds it ([spec](../.cadre/archive/retro-findings/spec.md)):

- **Checklists.** The orchestrator reported "all nine checks passed" from its own notes while ten of about 19 checks never ran. An entry can now carry a checklist whose items are ticked with evidence or waived with a reason, and the entry can't finish while one is open.
- **Reopening.** A check closed too early needed a new entry, because `check` had no way back from `done`. The baseline workflows gain a reopen transition, and `orcnotes entry reopen` moves a finished entry back along its workflow's transitions with a reason.
- **A human's next step.** A next step owned by the human sat on a `doing` entry twice, so "Waiting on you" missed it ([issue #54](https://github.com/Hexsis-LLC/orc-notes/issues/54)). The CLI now refuses `--next-by human` unless the entry is in a status that needs the human.
- **Revisit times and finished blockers.** Entries waiting on outside events were flagged at every checkpoint. An entry can be parked until a revisit time, and a finished blocker raises its blocked entry at the next checkpoint ([issue #64](https://github.com/Hexsis-LLC/orc-notes/issues/64)).
- **Holds, cadences, and acknowledgements.** A repeated refusal under the same hold prints one line, an instruction counts from its acknowledgement ([issue #43](https://github.com/Hexsis-LLC/orc-notes/issues/43)), and `instructions ack` keeps taking several IDs ([issue #31](https://github.com/Hexsis-LLC/orc-notes/issues/31)).
- **Mixed link loops.** A child blocked by its own parent deadlocked twice; a link that closes a loop over "part of" and "blocked by" together is refused ([issue #66](https://github.com/Hexsis-LLC/orc-notes/issues/66)).
- **Retros.** `orcnotes retro` reports what happened in a session since its last recorded retro, `orcnotes retro record` records one with links to what it produced, and a machine-local refusal log keeps each CLI refusal for it.

Asked three questions while the track was planned, the owner chose, relayed by the orchestrator: "Allow the refusal log" ([decision](#make-the-cli-as-strict-as-possible-for-agents)), "Count from the ack" ([decision](#have-agents-acknowledge-due-instructions)), and "Allow, baseline-only" ([decision](#let-agents-define-and-evolve-their-own-workflows)). The new refusals are a breaking change, so the next release after this track is 0.4.0; the track itself sets no version, which each release sets in its own pull request ([release.md](operations/release.md)).

## Recover an agent's context after compaction, in any harness

Accepted on 2026-12-01. After a harness compacts an agent's context, Orc Notes re-injected nothing: only the skill asked for `orcnotes session resume`, and the orchestrator forgot after a compaction that day, then broke three start rules. The owner said: "I especially want you to look at what happens after compaction... Orc Notes does not re-inject that context, so I think that's also a gap", and "I want this to be harness agnostic."

So Orc Notes recovers an agent's context in three layers, built by the Cadre track `retro-findings` ([spec](../.cadre/archive/retro-findings/spec.md)):

- **A context check in the CLI**, in every harness and with no setup: after 40 session writes or 60 minutes since the session last resumed, its writes are held until `orcnotes session resume`. These defaults come from the owner's own database and change only on the user's word, like the other thresholds.
- **A marked block in the harnesses' instruction files.** Asked how Orc Notes should reach the files harnesses load, the owner chose "Marked block in the files". Asked where the block goes, they chose "User-level only", which replaces the first answer as far as repository files go: `orcnotes skills install` keeps the block only in `~/.claude/CLAUDE.md` and `~/.codex/AGENTS.md` (or `AGENTS.override.md` where Codex reads that first), with each workspace's sessions and start instructions listed by repository path, and nothing in any repository changes. Orc Notes changes only the lines between its markers and refuses to write over a block edited by hand.
- **Harness hooks.** Asked whether `orcnotes skills install` should add hooks to Claude Code, the owner chose "Yes, install the hook", and approved hooks for other harnesses with "Other harnesses get theirs as they gain hooks". So it adds Claude Code's `SessionStart` and `PreCompact` hooks and Codex's `SessionStart` hook, which run `orcnotes session context` to re-inject the session after compaction. Codex runs a hook only once the user trusts it.

This narrows [Scope workspaces to repositories and keep data out of them](#scope-workspaces-to-repositories-and-keep-data-out-of-them) and [Install and update the skill from the CLI](#install-and-update-the-skill-from-the-cli): Orc Notes writes into the harnesses' user-level files, never into a repository.

Changed on 2026-12-02: the owner simplified it to the context check alone, removing the block, the hooks, and `orcnotes session context` before any release shipped them. They said: "Let's simplify. Let's remove hooks. Keep this only as it would work... it works for any harness, and we don't rely on a hooks API that might change." Of the session resume the check asked for, they said: "instead of calling it session resume... maybe it's acknowledge. The forced resume becomes a forced acknowledge, and then the acknowledge prints out saying, 'Hey, make sure that you have these things in your context.'", listing each instruction by "the first five words of each instruction", then "go and get all the instructions again and put it in your context." Of the instruction block: "Remove it too". Of the design the orchestrator wrote up from this: "Yes, build it". So the choices "Marked block in the files", "User-level only", and "Yes, install the hook" no longer apply, and the narrowing above is lifted: Orc Notes writes into no harness file.

The context check now comes due after 25 session writes or 60 minutes of active writing since the session's latest start, resume, reopen, or check, where a wait of more than 5 minutes between two writes counts as 5 minutes. Its refusal names `orcnotes session check --session <name>`, which prints the session's state and each standing instruction's ID and first five words; the agent clears it with `--have-all`, `--missing <ids>` (printing those in full), or `--reload` (printing all in full), and `session resume` still clears it. Answering counts as no write and makes no instruction pending ([ADR 0022](adr/0022-compaction-recovery.md), [spec](../.cadre/archive/retro-findings/spec.md)).

Changed on 2026-12-02: print first, then answer. `--have-all` is refused until a plain `orcnotes session check` has printed the list since the session's last write, so an agent can't confirm instructions it hasn't just read; `--missing` and `--reload` print the text themselves. The orchestrator proposed it after PR #87's second review, and the owner confirmed: "Keep the stricter --have-all rule".

Changed on 2026-12-14: the context check's refusal prints the list a plain `orcnotes session check` prints and counts as that print, so `--have-all` answers it next. `--have-all` is still refused unless a print came after the session's last write ([decision](#take-the-recommended-options-for-agent-friction)).

Changed on 2026-12-28: `--have-all` needs proof. `orcnotes session check` and the `CONTEXT_CHECK` refusal name two of the listed instructions, and `--have-all` must give each one's last words. An agent that can't give them reads every instruction again with `--reload`. `--missing` stays as it is, for an agent that knows which ones it lacks and asks for those instead. Built on 2026-12-29 ([decision](#take-the-recommended-options-for-agent-paper-cuts)).

## Start sync's phase 3 with two parts of phase 2's check not checked

Accepted on 2026-12-03. Phase 2's manual check of sync (the Cadre track `sync-service`, T2.6, AC-013) found both of the owner's machines, the MacBook Pro in slot 1 and Omarchy in slot 2, Live on 0.4.0 through the service at `https://orc.ex3.dev`, itself on 0.4.0: `orcnotes sync status` showed it on both machines, and the Mac app's Settings › Sync showed both Live. Both were connected from the CLI, after the owner approved each one's share lists. Two parts the owner checks weren't checked: connecting and disconnecting from Settings › Sync, and the web UI's Machines page. A third, the orchestrator's to read, wasn't in the evidence either: the schema 6 migration's backup and the replay test. Told the owner's two were left, the owner said: "Well, start that. What are we waiting for?", relayed by the orchestrator. So T2.6 is recorded as passed on what was checked, with those parts not checked, deferred on the owner's instruction to start phase 3; they are never counted as checked. Phase 3's manual check, T3.10, carries them: the owner's two, and the orchestrator reading the migration's backup and the replay test. Until a person checks them, the in-process tests of the app's sync worker (`apps/desktop/src-tauri/tests/sync.rs`) and of the web UI (`crates/orcnotes-sync-server/tests/web.rs`) are what covers them. The track's learning records the deferral, as it did [T1.8's waiver](#accept-the-sync-services-deploy-check-with-two-parts-waived).

Changed on 2026-12-11: the owner checks neither part. T3.10 and every later manual check of sync are the agents' to run, headless and with test data, through the sync service started in process ([decision](#let-agents-run-every-check-headless-never-the-owner)).

## Let only a person delete a workspace

Accepted on 2026-12-03. No command deleted a workspace, so a leftover one was shared when a machine connected: on the owner's Omarchy laptop a test workspace, probably made by an agent that ran `orcnotes init` in a temporary repository against the real data folder, had to be shared with the real work ([issue #96](https://github.com/Hexsis-LLC/orc-notes/issues/96)). The owner said, relayed by the orchestrator: "Connect, then work on deletion (human only via CLI or App; agent can still create". Asked the questions the Cadre track `workspace-delete` raised, the owner chose:

1. How the CLI tells a person from an agent: "Terminal + typed name".
2. A workspace already on the sync service: "Wait for sync phase 3". Asked "should deleting a workspace also erase it from the sync service?": "Erase it there too".
3. Backup and undo: "No backup".
4. Where the app offers it: "Settings › Workspaces".
5. Connecting to another service while a delete waits unsent for the old one: "Refuse the switch".
6. The sync service's nightly backups after an erase: "Let them age out".

Reviewing the track's plan, the owner chose "Fix, then one more review" after its third round and "Fix, light check, merge" after its fourth.

So only a person deletes a workspace: `orcnotes workspace delete <name>` goes ahead only at a terminal, where the person types the workspace's name, and refuses an agent with `HUMAN_ONLY`; the desktop app offers Delete… in Settings › Workspaces, with the same typed name. Agents can still create workspaces with `orcnotes init`. Orc Notes makes no backup first, and there is no undo. Deleting a shared workspace deletes it everywhere: the machine it belongs to records a `workspace.delete`, the sync service erases every operation it stores for the workspace, keeping only erased operations and a tombstone, and every other machine removes its read-only copy. The nightly backups of the service age out. Deleting everywhere waits for phase 3 of `sync-service`, and no release carries the delete until it is built.

The orchestrator decided the rest under the owner's standing rules:

- A checkout of a deleted workspace is refused with `WORKSPACE_DELETED`, which tells the agent to ask the user before `orcnotes init`; `init` itself is unchanged.
- The track gates on `sync-service` phase 3 in its plan, rather than with a Cadre dependency.
- A delete queued on a machine the admin then removes is kept: leaving the removed connection, or connecting again under a new identity, is refused with `SYNC_DELETE_UNSENT` until the person abandons it with `--abandon-deletes`, which, like the delete, only a person at a terminal can do.
- Operations that change the machine's global rows, written in one of the workspace's sessions, are kept in a scrubbed form as the machine's global history, holding only the acting session's ID and name.
- A shared workspace that a live workspace was copied from is refused with `WORKSPACE_COPY_SOURCE`, and the service erases a workspace only for the machine that first sent it, until `sync-service` phase 4 settles copies and ownership. Changed on 2026-12-26: the refusal ends once a full copy of the workspace made from it has replaced its creation, since a machine that reads the copy no longer needs the workspace it was made from ([ADR 0023](adr/0023-let-only-a-person-delete-a-workspace.md)).
- A machine refuses to delete a workspace it first shared under an earlier identity, one the admin removed before re-adding the machine, with `WORKSPACE_ON_OTHER_MACHINE`, since the service still holds that identity as the owner. A `sync_state` key per identity, `identity:<machine id>`, names the service each of the machine's identities belongs to, so a switch of service never trips the check.
- Before the merge, the owner checks deleting everywhere on this Mac: the app and a second CLI, each with its own temporary folders, against a sync service on loopback.

[ADR 0023](adr/0023-let-only-a-person-delete-a-workspace.md) records the design, and the track's [spec](../.cadre/archive/workspace-delete/spec.md) the rest.

Changed on 2026-12-11: the owner doesn't check deleting everywhere before the merge. The agents ran that check, AC-018, headless and with test data, against a sync service on loopback ([decision](#let-agents-run-every-check-headless-never-the-owner)).

Changed on 2026-12-12: a person on any machine that links a shared workspace can delete it, not only on the machine it belongs to, and the delete still erases it everywhere, from every linking machine's database too ([decision](#let-any-linked-machine-rename-and-delete-a-shared-workspace)). A machine that doesn't link it is still refused with `WORKSPACE_ON_OTHER_MACHINE`.

Changed on 2026-12-27: what the note of 2026-12-12 says of any linked machine isn't built yet. While a workspace is linked, deleting it is refused with `WORKSPACE_LINKED` until it's unlinked ([decision](#let-any-linked-machine-rename-and-delete-a-shared-workspace)).

## Show where each workspace lives, on every machine

Accepted on 2026-12-04. Looking at the app's Workspaces page in 0.5.0, the owner said: "The no repository does not make sense. If it has a repository, then it's a path, so I would expect that you would have a path for the QuantiFire Security Pack thing as well. … I would also want to know where the workspace lives, on which machines, if it's on one machine or multiple machines. Maybe it's collapsible so that you're not listing down a hundred machines, theoretically. Finally, make sure that the actual notes, human-needed notes, the entries are tied to a specific machine, since that's how it should work. I believe that's already in, but just verify it." ([issue #113](https://github.com/Hexsis-LLC/orc-notes/issues/113)).

So every workspace has a location on the machine that holds it: its repository's root, or, for a workspace outside any repository, the folder it was made in, which `orcnotes init --workspace` records, and which an older such workspace gets the next time an agent starts or resumes a session in it from a folder outside any repository. Each workspace card shows its location and, on a connected machine, the machines it's on, collapsed by default: the machine that holds it, and every other machine that holds a workspace for the same Git remote, each with its location.

Showing another machine's location means sending it, so a connected machine sends its workspaces' locations to the owner's own sync service and the owner's other machines, in the operation `workspace.locate`. On #113 the owner asked for exactly that, "where the workspace lives, on which machines", with each machine's path, so the orchestrator took those words as the owner's decision to sync paths rather than asking again. This narrows "what belongs to a machine stays on it" in [Build sync to the approved plan](#build-sync-to-the-approved-plan), for workspace locations alone. The sync service's web UI still shows no work and no path. The Cadre track `workspace-locations` builds it ([spec](../.cadre/tracks/workspace-locations/spec.md), [ADR 0019](adr/0019-typed-sync-operations.md)).

## Run the affected checks before a push and let CI run task check

Accepted on 2026-12-04. The owner said, relayed by the orchestrator: "Stop running task check locally. It doesn't matter. It's going to run in CI anyway, so only run affected tests locally and let the CI run the full task check. You don't need to be running the entire 15-minute test run for every small little change you're doing, and then spend hours and hours doing a small hotfix or a small feature."

So:

- Before you push, run the tests the change affects, plus lint and format for the files you touched.
- CI runs the full `task check` on every push to a pull request and to `main`.
- A pull request merges only when CI's `task check` is green at its head.

`task check` still runs every check locally when someone wants a full run. CI checks Linux only, so code that builds only on macOS is checked before merge by the affected tests run on a Mac. This narrows [Run task check in CI on every pull request](#run-task-check-in-ci-on-every-pull-request), which kept a full `task check` on a Mac before every push.

Changed on 2026-12-25: CI builds and tests nothing on Windows, so an agent on a Windows machine builds and tests a change to the Windows code before it merges ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

Changed on 2026-12-25: CI also runs the core's, the CLI's, and the sync client's Rust tests on Windows, and `task check` needs them. An agent on a Windows machine still builds and tests a Windows change those jobs don't cover before it merges, such as one to the desktop app, the installer and its `hooks.nsh`, or the release scripts.

Changed on 2026-12-29: when the Mac is too busy to run a change's tests before a push, GitHub may run them instead. Asked "Before each push, builders run the tests a change affects on your Mac. When the Mac is too busy for that, may they push and let GitHub run those tests instead? Nothing would merge until GitHub's checks pass, the same as now.", the owner chose the recommended "Use GitHub", relayed by the orchestrator.

The orchestrator, not the owner, decided how it works:

- The Mac is too busy when its one-minute load average stays above 15 for ten minutes.
- Lint, format, and `scripts/check-names.sh` still run before the push.
- Whoever pushes names the test suites that didn't run.

A pull request still merges only when CI's `task check` is green at its head. CI runs nothing on macOS, so tests that run only there still run on a Mac before the merge, as above.

## Let agents rename a workspace

Accepted on 2026-12-04. The owner said, relayed by the orchestrator: "Add rename workspace as a feature for agents". So an agent renames a workspace with `orcnotes workspace rename <new-name> --reason <text> --session <name>`, a session write, unlike `workspace delete`, which only a person runs. Asked whether a person can also rename a workspace in the app, the owner chose "Agents only (Recommended)": the app follows a rename and makes none, and its read-only boundary keeps its two exceptions, connecting and deleting ([decision](#keep-the-desktop-app-read-only-for-work)).

The orchestrator decided the rest under the owner's standing rules:

- **A pointer, not an alias.** The CLI refuses a name the workspace had before, its **Former name**, with `WORKSPACE_RENAMED`, naming the current one and the exact command to use instead, wherever it looks a workspace up by name: `--workspace`, `orcnotes://` references, `workspace link`, and `init --from`. The app opens the same place under the current name, with a toast. Nothing resolves a former name silently. This follows `INSTRUCTION_RENUMBERED` and `REFERENCE_SCHEME_RENAMED` ([ADR 0003](adr/0003-references-and-ids.md)).
- **Former names stay reserved.** On the machine, no other workspace can take a former name, so an old reference never names another workspace. The workspace itself can take one back.
- **A reason, kept.** `--reason` is required and kept with the rename, at most 2,000 characters, so a rename is never sent in parts.
- **Whose workspace it is.** Another machine's workspace is refused with `WORKSPACE_ON_OTHER_MACHINE`, and so is a workspace this machine first shared under an earlier identity on the current service, until the `sync-service` track's phase 4 decides who owns it. The sync service takes a workspace's name only from the machine that first sent its operations.
- **Schema 8.** A new table keeps every rename. Replay brings a snapshot from an older schema to the current one on arrival, so machines on either side of the bump catch up once both are updated, and the track keeps schema 8 on an integration branch until copies are proven across the bump.

The Cadre track `workspace-rename` carries it out ([spec](../.cadre/archive/workspace-rename/spec.md), [ADR 0024](adr/0024-rename-a-workspace-with-former-names.md), [issue #106](https://github.com/Hexsis-LLC/orc-notes/issues/106)).

Changed on 2026-12-12: an agent on any machine that links a shared workspace can rename it, not only on its owning machine, and the sync service takes the name from any of them ([decision](#let-any-linked-machine-rename-and-delete-a-shared-workspace)). "Whose workspace it is" above now refuses only a machine that doesn't link it.

Changed on 2026-12-23: a machine that shares the workspace renames it by writing its own part, which the sync service already takes, so the service no longer takes one machine's rename of another's workspace; only a delete needs that of it ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)). The owner's decision stands: any machine that shares the workspace can rename it or, a person only, delete it.

Changed on 2026-12-27: what the notes of 2026-12-12 and 2026-12-23 say of any linked machine isn't built yet. While a workspace is linked, renaming it is refused with `WORKSPACE_LINKED` until it's unlinked ([decision](#let-any-linked-machine-rename-and-delete-a-shared-workspace)).

## Show every machine's work in the main views, read-only

Accepted on 2026-12-04. The owner said, relayed by the orchestrator ([#115](https://github.com/Hexsis-LLC/orc-notes/issues/115)): "I also want to see all workspaces from all machines in the Workspaces tab and be able to use that workspace and copy links and everything from any machine. It should tell me which workspace or which agent is working on here, and it should have a sync between them. Other agents should be able to see the synced workspace, know which session from which machine owns an entry, etc. Right now, it's difficult for me to work with you. I'm right now working on the AI Share workspace, but from my Mac while the agent is running on my Linux. I'm using T3 code, so I want to look at Orc Notes on my Mac, copy references, and look at the map from AI Share, which is Glasspage, and send it to the agent that's running on my Linux (but I'm copying it from my Mac app)."

So, from 0.5.1 (the Cadre track `sync-service`, phase 4, [spec](../.cadre/tracks/sync-service/spec.md)):

- The app shows every machine's workspaces in its Workspaces tab and opens another machine's workspace in the same views as one of its own: entries, human notes, maps, sessions, logs, activity, Waiting on you. Each is labelled with its machine and read-only, from this machine's read-only copy of that machine.
- A reference may name the machine that owns its workspace, `orcnotes://<machine>@<workspace>/…`, so one copied on any machine opens the same thing on every machine, the owning one included ([ADR 0025](adr/0025-read-other-machines-work-and-qualify-references.md)). Every reference from before keeps its meaning.
- Agents read other machines' work with `--machine`, and every entry names the session, harness, and machine that own it. Agents still write only to their own machine's work, until two-way sync.

Changed on 2026-12-12: "Agents still write only to their own machine's work, until two-way sync" ends with 0.7.0. A workspace linked on this machine is written here too, by agents on every machine that links it, and the app shows it as this machine's, labelled with the machines it's shared with; a workspace not linked here stays read-only, from its owning machine's copy ([decision](#share-a-workspace-per-checkout-with-workspace-link), [decision](#ship-shared-workspaces-as-070-upgrading-the-service-and-every-machine-together)).

Changed on 2026-12-23: the 2026-12-12 note above no longer holds. In a shared workspace each machine writes only its own part, and the app shows one list put together from every machine's part, each entry marked with its machine ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)).

Changed on 2026-12-23: 0.7.0 ships without shared workspaces, so in it agents still write only to their own machine's work ([decision](#ship-070-without-shared-workspaces)).

Changed on 2026-12-26: "Every reference from before keeps its meaning" has one exception, a link in the text of another machine's work, in the app. Asked which machine's entry a link there opens when it names no machine, the owner chose the recommended "The machine whose work you're reading", whose text was "A link in the PC's note opens the PC's entry, which is what the agent there meant. Links you paste or open from elsewhere work as today.", and said, relayed by the orchestrator: "I like your suggestion for the reading machine thing." So the link opens on the machine that owns the text it's in, even where one page shows several machines' work. When that machine has no workspace of that name, the link opens as it did before ([issue #325](https://github.com/Hexsis-LLC/orc-notes/issues/325), [ADR 0025](adr/0025-read-other-machines-work-and-qualify-references.md)).

## Apply global and harness instructions on all the owner's machines

Accepted on 2026-12-04. On Omarchy, an orchestrator's session didn't see the owner's harness instruction `i50`, made on the MacBook; the owner said "I expected you to see these global instructions and this may be a bug." Asked whether global and harness instructions should apply on every connected machine or stay per machine, the owner chose "Apply on all my machines" ([#116](https://github.com/Hexsis-LLC/orc-notes/issues/116)), and then said: "It should apply on all machines running T3 code because the instruction is harness-specific, and there could be a harness-plus-machine-specific instruction as well. There is a combination there. An instruction should be able to be machine-specific, harness-specific, or a combination of machine- and harness-specific. Most instructions, I believe, would be either a machine-specific one or a [harness]-specific one, with it very rarely being a combination one." (The transcript says "HANA", speech-to-text for "harness".)

So an instruction's scope is global (every session on every connected machine), harness (that harness's sessions on every machine), machine (every session on one machine), or, rarely, machine and harness. Workspace instructions don't change. An instruction changes only on the machine that made it; pending state and acknowledgements stay with each session. Existing global and harness instructions keep their layer, and so apply on every machine. Global friction policies still apply only on their own machine.

Asked how instruction numbers stay unique across machines, the owner chose "Number by machine slot": each machine's global, harness, and machine instructions take numbers ending in its slot followed by 0, the upgrade moves the numbers that don't fit, with pointers from the old ones, and every command keeps taking a plain `i<N>`. Asked when, the owner said "Everything in 0.5.1."

This reverses part of decision 4 of [Build sync to the approved plan](#build-sync-to-the-approved-plan). It's built in phase 5 of the Cadre track `sync-service` ([spec](../.cadre/tracks/sync-service/spec.md)); until it ships, other machines' instructions are only read.

## Let agents run every check headless, never the owner

Accepted on 2026-12-11. The owner said, relayed by the orchestrator: "Stop asking me to do handoff checks from now on. Release it." So:

- The owner runs no hands-on, manual, or post-release check. That covers Cadre's User Manual Verification tasks, each phase's and the track-level one, and every acceptance criterion a spec marks "(manual, the owner…)", as in the open tracks `sync-service`, `workspace-delete`, `workspace-rename`, `desktop-layout-linux`, and `release-deb-rpm`.
- Agents run each of those checks themselves, headless and with test data: through the CLI, the sync service started in process, headless Playwright, or a delegate on one of the owner's linked machines that opens nothing on the desktop. They record each check's evidence where the check lives: the track's execution record, the pull request, the session log, or a dated record in `docs/qualification/`.
- A release doesn't wait on the owner's checks. [release.md](operations/release.md#cut-a-release) says how the agents check a published release.

A part that no agent can reach headless is recorded as not checked, never as passed, as T2.6's were in [Start sync's phase 3 with two parts of phase 2's check not checked](#start-syncs-phase-3-with-two-parts-of-phase-2s-check-not-checked). The open tracks' specs and plans still name the owner for these checks until a Cadre refresh or revise brings them into line; until then, read each as the agents' check.

## Ask whether closing the window keeps Orc Notes running

Accepted on 2026-12-12. The owner said, relayed by the orchestrator: "I want a setting on Linux and Mac since they have a menu bar controller. When the window is closed, it will ask me whether I want to exit the app completely or just exit the window and leave it open in the menu bar. Do that, and also add a setting for it in the settings that I can go and change." ([issue #192](https://github.com/Hexsis-LLC/orc-notes/issues/192))

So closing the window follows a close behaviour set on each machine: **Ask every time**, **Keep running in the menu bar** (the tray on Linux), or **Quit**. Asking shows the app's own prompt, Keep running or Quit, with Don't ask again, which makes the answer the setting. Settings › General changes it. Quitting itself (⌘Q, Ctrl+Q, Quit Orc Notes in the menu bar item's or the tray's menu, and the restart after an update) always quits without asking.

The orchestrator decided the rest under the owner's standing rules:

- **Ask is the default.** The setting lives in `window.json` in the data folder, which only the desktop app reads and writes. A missing or damaged file reads as asking, so a bad file never hides the window or quits the app unasked.
- **Never stranded.** The window is kept running only where something brings it back: on macOS while the menu bar item exists, and on Linux only while a bar shows the tray icon, checked at each close. Elsewhere closing quits, whatever the setting, as before.
- **A menu bar item on macOS.** macOS gets the Linux tray's item, with Show Orc Notes and Quit Orc Notes, drawn as a template image of the mark (`docs/design/brand/menu-bar.svg`), so macOS colours it for light and dark menu bars.
- **No Dock icon while the window is hidden.** Keeping Orc Notes running hides its Dock icon, so it lives in the menu bar alone, as the owner asked; showing the window again from anywhere brings the Dock icon back.
- **Settings › General comes first,** above Updates, with this one row.

The Cadre track `close-to-menu-bar` carries this out ([spec](../.cadre/archive/close-to-menu-bar/spec.md), [ADR 0007](adr/0007-desktop-app-read-only-boundary.md), [ADR 0014](adr/0014-linux-release.md)). Writing `window.json` is Orc Notes managing itself, like its update switch, not a change to work, so it keeps to [Keep the desktop app read-only for work](#keep-the-desktop-app-read-only-for-work). This changes [Release Orc Notes for Arch Linux through the AUR](#release-orc-notes-for-arch-linux-through-the-aur), where closing the window always hid it to the tray icon.

Changed on 2026-12-25: on Windows closing the window quits, because the app has no tray icon there to bring it back. Settings shows no General group, and the prompt never shows ([decision](#release-orc-notes-for-windows-alongside-macos-and-linux)).

## Share a workspace per checkout with workspace link

Accepted on 2026-12-12. Asked how the owner's machines should share a workspace both write, the owner decided, relayed by the orchestrator: "**Sharing is per checkout:** a checkout joins another machine's workspace with `orcnotes workspace link` (the original plan). Fix #193 accordingly. Unlinked workspaces stay exactly as today: read-only copies and `WORKSPACE_ON_OTHER_MACHINE`." Asked whether a checkout can leave a shared workspace, the owner answered: "Build unlink now."

So `orcnotes workspace link <workspace> [--machine <name>] --reason <text>`, in a checkout on a connected machine, joins it to another machine's workspace for the same Git remote ([issue #193](https://github.com/Hexsis-LLC/orc-notes/issues/193)). The workspace moves from that machine's read-only copy into this machine's database, and from then on agents on every machine that links it write it, a **Linked workspace**. Every other machine reads it in its owning machine's read-only copy, as today, and a workspace nobody links stays exactly as it is in 0.6.0. `orcnotes workspace unlink --reason <text> [--name <new-name>]` takes a linked checkout back to a separate workspace of its own, a fork, holding what the shared workspace held at the unlink, and leaves the shared workspace to the machines that still link it.

The orchestrator decided the rest under the owner's standing rules: `workspace link` requires `--reason`, since the command has never worked and the CLI stays strict; and `--abandon-unsent`, which drops a linked workspace's unsent writes when a machine connects again under a new identity, is a person's, at a terminal, like `--abandon-deletes`, so an agent is refused with `HUMAN_ONLY`. The Cadre track `sync-service` builds it in phases 6 and 7 ([spec](../.cadre/tracks/sync-service/spec.md), [ADR 0027](adr/0027-shared-workspaces.md)). This changes [Scope workspaces to repositories and keep data out of them](#scope-workspaces-to-repositories-and-keep-data-out-of-them) and [Show every machine's work in the main views, read-only](#show-every-machines-work-in-the-main-views-read-only).

Changed on 2026-12-23: linking no longer moves the other machine's workspace into this machine's database. Each machine keeps its own part, and the parts are joined when read. Unlinking stays, but the machine that leaves keeps only its own work, not a fork of everything the shared workspace held ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)). Sharing is still per checkout, and unlinked workspaces still stay as they are.

Changed on 2026-12-25: linking doesn't need both workspaces to have recorded the same Git remote. It reads the checkout's remote as it is now, and links when the remotes match or only one is known. When both are known and differ, it needs the owner's words ([decision](#ship-linking-first-in-a-smaller-form-in-080)).

## Merge two workspaces for one repository, with the owner's words

Accepted on 2026-12-12. The owner decided, relayed by the orchestrator: "**Build merging now:** merging two existing workspaces for the same repository, one made on each machine, is in scope for phases 6–7." The orchestrator had recommended "later", and asked for a careful design: what merges, how clashes are settled, and that a merge is explicit and reversible, or at least backed up. Asked who may merge, the owner answered: "Agents, with your words." Asked whether a merge backed up on every machine, with no command to undo it, is enough, the owner answered: "Backups are enough."

So `orcnotes workspace merge <workspace> --machine <name> --session <s> --reason <text> --user-said <the owner's words>` merges the checkout's own workspace into another machine's workspace for the same Git remote, which is then linked here. An agent runs it, only with the owner's words, kept with the merge; `--dry-run` shows everything it would do and writes nothing; any clash refuses the whole merge, naming the flag that settles it. Every machine backs its database up before it applies a merge, and no command undoes one. This reverses "merging is later" in decision 2 of [Build sync to the approved plan](#build-sync-to-the-approved-plan). The Cadre track `sync-service` builds it in phase 7 ([spec](../.cadre/tracks/sync-service/spec.md)).

Superseded on 2026-12-23 by [Rebuild shared workspaces from parts, each written by one machine](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine): two workspaces join as a group instead, which can be undone. Agents still need the owner's words when both sides have work.

## Let any linked machine rename and delete a shared workspace

Accepted on 2026-12-12. The owner decided, relayed by the orchestrator: "**Rename and delete:** any linked machine can rename a shared workspace (agents) and delete it (a person only, as today). A delete erases it everywhere."

So an agent on any machine that links a workspace renames it with `orcnotes workspace rename`, as on its owning machine, and a person on any of them deletes it, at a terminal or from Settings › Workspaces, and the delete erases it from every machine's database and copy and from the sync service. A machine that doesn't link it is still refused with `WORKSPACE_ON_OTHER_MACHINE`. The sync service learns which machines link a workspace from the operations it stores. This widens [Let agents rename a workspace](#let-agents-rename-a-workspace) and [Let only a person delete a workspace](#let-only-a-person-delete-a-workspace) to every linked machine. The Cadre track `sync-service` builds it in phase 7 ([spec](../.cadre/tracks/sync-service/spec.md), [ADR 0027](adr/0027-shared-workspaces.md)).

Changed on 2026-12-27: this isn't built yet. While a workspace is linked, renaming or deleting it is refused with `WORKSPACE_LINKED`, on every machine, until it's unlinked. Phases 10 and 12 of the Cadre track `sync-service` would lift that ([plan](../.cadre/tracks/sync-service/plan.md)), and the owner paused them on 2026-12-27. The decision stands.

## Let agents settle sync conflicts, except over the owner's words

Accepted on 2026-12-12. The owner decided, relayed by the orchestrator: "**Conflicts:** agents settle ordinary sync conflicts. Only a conflict over something the owner said, such as a threshold or a friction policy, needs the owner's words, and only those reach Waiting on you."

So an agent settles a sync conflict with `orcnotes sync settle <id> --redo … | --drop --reason <text>`, and the conflict ends on every machine. A conflict over an operation recorded with the owner's words (`--user-said`), such as a threshold, a workspace friction policy, or a merge, needs fresh `--user-said` to settle, and only those conflicts show in Waiting on you. This follows decision 19 of [Build sync to the approved plan](#build-sync-to-the-approved-plan). The Cadre track `sync-service` builds it in phases 6 and 7 ([spec](../.cadre/tracks/sync-service/spec.md), [ADR 0028](adr/0028-two-way-replay.md)).

Changed on 2026-12-16: on a switch to another sync service, the owner chose "Settle first": "Connecting to another service is refused while this machine holds a conflict it could settle, so the agent settles it on the old service first. Leftover copies of other machines' conflicts stay listed, marked as from the earlier service, hold nothing, and can't be settled." The connect is refused with `SYNC_CONFLICT_PENDING`, naming the conflicts and the commands that settle each; there's no flag past a conflict this machine could settle. In the orchestrator's reading of "Settle first": the switch also waits until this machine's sent writes have come back from the old service, since a conflict they meet there shows only then; when the old service is gone, the agent settles what it holds while paused, and a person connects with `--abandon-unsent`, typing the old service's address, which goes ahead without them. A machine the old service removed can't send a settle there, so it connects without settling, as one that left sync does. "Stay listed" covers the conflicts this machine holds in its own and linked workspaces: a conflict in a read-only copy goes with the copy at the switch, and the machine that owns the workspace still lists it (rounds 2 and 3 of [#251](https://github.com/Hexsis-LLC/orc-notes/pull/251)'s review, M-A, L4, L5, L-1, L-6). Every other conflict a switch finds, its own provisional ones included, has no `sc<N>` there, so the new service's numbers never collide with it, and doesn't hold its session (rounds 1 and 2 of [#251](https://github.com/Hexsis-LLC/orc-notes/pull/251)'s review; [ADR 0028](adr/0028-two-way-replay.md)).

Changed on 2026-12-23: only a shared workspace's name and thresholds can clash. The later one applies, the other is shown, and nothing is left to settle; when one was set in the owner's words, the owner is told too ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)). The "Settle first" note of 2026-12-16 is no longer needed, because a change of service replaces nothing.

## Accept sync's measurements, and keep each command's network time in one budget

Accepted on 2026-12-12. The measurements phase 3 of the Cadre track `sync-service` waited on were run headless with test data on the owner's behalf (T3.10, [PR #203](https://github.com/Hexsis-LLC/orc-notes/pull/203)), and the orchestrator judged them acceptable:

- a write shows on the other machine's app within 128 to 169 ms (the spec's NFR-004 asks for one second);
- a day of 729 operations catches up in 5.4 s through the app, or 2.3 s through `sync now`;
- a refused connection adds about 9 ms to a write;
- a service that accepts the connection and never answers adds 1.51 to 1.53 s, 9 to 26 ms over NFR-004's 1.5 s ([issue #202](https://github.com/Hexsis-LLC/orc-notes/issues/202)).

The owner then said, relayed by the orchestrator: "**Measure first:** done." So decision 14 of [Build sync to the approved plan](#build-sync-to-the-approved-plan) has its measurement, and two-way sync is built. To fix the overshoot, every network step a command takes, the catch-up before it and the send after it, counts against one budget of 1.5 seconds per command ([spec](../.cadre/tracks/sync-service/spec.md), FR-038).

## Ship shared workspaces as 0.7.0, upgrading the service and every machine together

Accepted on 2026-12-12. The owner decided, relayed by the orchestrator: "**Release:** phases 6 and 7 ship together as 0.7.0. The service and both machines upgrade together, and copies of other machines fold into one database where linked."

So neither phase of two-way sync reaches a release alone. Only a 0.7.0 machine records the new operations; the release notes say to upgrade the sync service first, then every machine, and a 0.6.0 machine stops at the first operation it can't read, saying to update. Because the service deploys from `main`, every change to it before 0.7.0 keeps answering 0.6.0 machines as before. A workspace linked on a machine leaves its read-only copy for that machine's database; every other workspace stays in its copy. The orchestrator added, after review round 1 of [PR #206](https://github.com/Hexsis-LLC/orc-notes/pull/206) found that a 0.6.0 machine owning a linked workspace keeps no undo log and so can't rewind its own writes after it upgrades: `workspace link` and `workspace merge` refuse with `MACHINE_UPDATE_REQUIRED` while a machine the sync service lists that owns or links the workspace last reported a version before 0.7.0 ([spec](../.cadre/tracks/sync-service/spec.md), FR-050, NFR-011). A machine the service no longer lists isn't counted: it writes nothing more, and counting it would refuse every link to a workspace whose owning identity was removed and added back, with advice no update could follow, as review round 2 found.

Changed on 2026-12-23: copies of other machines no longer fold into one database where linked. Each machine's part stays separate and is joined when read ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine)). This note doesn't change which release carries shared workspaces; the next one does.

Changed on 2026-12-23: 0.7.0 ships without shared workspaces, which come in a later release ([decision](#ship-070-without-shared-workspaces)). What stands of this decision is the order to upgrade in: the sync service first, then every machine.

## Present Orc Notes in the README as a new product

Accepted on 2026-12-12. The owner said, relayed by the orchestrator: "The "Coming from OR Notes" section can be removed from the README. I was the only user, and I still am. You can write the README from the point of view of this being a completely brand-new product, not assuming that anyone has migrated from it before or anything like that." So the root `README.md` presents Orc Notes as a new product, because the owner was its only user. It doesn't mention OR Notes, the move of the data folder from before the rename, or which earlier version of Orc Notes works with which. It keeps what a new user needs today: deploying the sync service from the release tag `v0.6.0` or a later one, upgrading the service before the machines when a new release comes out, and every install, update, and uninstall command. The docs in `docs/` keep the rename's runbook, [operations/rename-from-or-notes.md](operations/rename-from-or-notes.md), for a machine that still runs OR Notes.

## Show each session's overview in the app, and let agents register harnesses

Accepted on 2026-12-12. The owner said, relayed by the orchestrator: "I want the Orc Notes app to give the ability to look at different sessions and see the configuration of different sessions. Specifically, I want to see the session harness that's being used, etc. If we don't have the ability for a session to change its harness, then we should be able to do that as well, because sometimes you might use a meta harness like T3 code, for example. Because these meta harnesses sync with the harness underneath, which would be Claude code, if someone moves from Claude code to T3 code, they can continue the same session. But the harness information in this session that was started is no longer accurate, so the agent needs to be able to update that."

Later the same day they added: "Don't we have custom harnesses able to be added? I thought I already told you that we should not assume we know all the harnesses. Seems like we only know about Claude Code, Codex, and T3 Code, but an agent should be able to be adding its own entries."

The owner decided:

1. A session's page shows four groups: its harness and every move between harnesses with when it happened; its machine, whether it's open or closed, and when it started, was last active, and closed; the instructions that apply to it (global, harness, machine, and workspace), which of them are pending, and its context check; and counts with links for its unfinished entries, what waits on you, and its fog, with links to its map and log.
2. It's an Overview tab, first in the workspace's tab row whenever a session is chosen, before List, opened from the workspace's Sessions menu and from session names wherever they appear. Other machines' sessions open there too, read-only from their copies, like every other view.
3. `orcnotes session resume <name>` requires `--harness`. A resume without it is refused with an error naming the flag and the harnesses. `session show` stays as it is.

The orchestrator decided the rest under the owner's standing rules:

4. An agent registers a harness once, and the CLI stays strict: `orcnotes harness add <id> --name <display name>`, with the ID in lowercase kebab-case, and `orcnotes harness list` lists them. `claude-code`, `codex`, and `t3-code` stay built in. Removing or renaming a harness is left out.
5. Everything that takes a harness accepts a built-in or registered ID. Any other is still refused with `HARNESS_UNKNOWN`, whose advice says how to register it, so a typo never makes a new harness.
6. Registered harnesses sync to the owner's other machines, like global and harness instructions, so a session or a harness instruction that names one works on every machine.
7. The app shows a registered harness by its display name everywhere it shows a harness, and its Add a project page can put a custom harness into the copied prompt.
8. The skill and the docs tell agents to pass `--harness` on every resume and to register their harness when it isn't listed.

Asked whether a session's `orcnotes://` reference should open the Overview, the orchestrator kept it opening the session's filtered list ([ADR 0009](adr/0009-desktop-app-deep-links-and-routes.md)); the Overview's Copy link copies that reference.

This reverses part of [Make every write explicit](#make-every-write-explicit): harness names no longer come from a closed set that grows only on purpose. The Cadre track `session-overview-harness` builds it ([spec](../.cadre/archive/session-overview-harness/spec.md), [ADR 0026](adr/0026-registered-harnesses.md)).

Changed on 2026-12-13: the owner approved the Overview's prototype (Pane v3) with Overview first in the tab row, then List, Map, Kanban, Activity, Instructions, and Log, where decision 2 first put it beside the Log tab. Relayed by the orchestrator; revision 2 of the track's spec says the same.

Changed on 2026-12-14: `antigravity` (Antigravity) and `grok-build` (Grok Build) are to become built-in harnesses beside `claude-code`, `codex`, and `t3-code`, built by the Cadre track `harness-agent-skills`. A machine where an agent registered either ID sees it once, as built in ([decision](#install-the-orc-notes-skill-for-each-managed-harness), Q10).

## Show every time in the person's local time zone

Accepted on 2026-12-13. The owner said, relayed by the orchestrator: "Frontend should show time (wherever we are showing date and/or time) in local time, not UTC. We can save time in UTC." The owner saw UTC times in the review screenshots of the Session Overview tab ([PR #205](https://github.com/Hexsis-LLC/orc-notes/pull/205)), which ran in a headless browser set to UTC. So:

- Every date and time the desktop app shows a person, on screen, in a tooltip, or in an accessible name, is in the time zone of the machine it runs on, with the offset wherever it shows an exact time. That covers the relative times and the exact time on hover ([desktop-app FR-004](../.cadre/archive/desktop-app/spec.md)), the toolbar's last update, the revisit time on an entry's Compare page, and the date in a refusal that says a workspace was renamed or deleted.
- Times stay stored and sent in UTC, as RFC 3339 ([ADR 0002](adr/0002-storage-location-and-schema-shape.md), [ADR 0004](adr/0004-cli-output-contract.md)). The front end formats each one into the person's zone, and the core doesn't format times for the app. Where a refusal's message names a date, the front end rewrites it from the refusal's time in its details. What the CLI prints for agents doesn't change, and neither does what the app copies or shows for agents and tools: references, commands, and file paths stay machine-readable.
- The sync service's web UI shows no UTC time either. It is rendered on the server with no JavaScript ([tech stack](../.cadre/tech-stack.md)), so it can't learn the reader's time zone: the Connect token page says how long the token works, "for the next hour", in place of the UTC time it stops, and the other pages say how long ago a machine was seen. The orchestrator chose this under the owner's standing rules, since a script would change the stack.
- The front-end tests run in Asia/Kolkata, UTC+5:30, so a time shown in UTC fails them, on CI's UTC runners too, and review screenshots use the time zone of the machine that takes them, never UTC ([desktop-app.md](development/desktop-app.md#check-every-layout)). The desktop crate's tests pin the wording of the two refusals' dates that the front end rewrites.

## Park entries until another entry finishes, and give them deadlines

Accepted on 2026-12-05. Most parked entries wait on an event, so agents invented revisit dates; a due date lived only in a title; and nothing listed what was parked, or how long each item had waited on the person. Of the five options on [issue #140](https://github.com/Hexsis-LLC/orc-notes/issues/140), the owner said: "build 1 (a wake trigger: park an entry until another entry finishes, with a date as a fallback), 2 (a deadline separate from revisit, with a warning before it), and 3 (a deferred view, folded into #102's `waiting` command). Skip 4 (waiting on an outside party) and 5 (recording who agreed)."

So:

1. **A wake trigger.** `--wake-on <entry>` on `entry touch`, `entry next`, and `entry status` parks an entry until another entry finishes, with an optional revisit time as the fallback. The trigger is one of the entry's blockers, and the same write adds the "blocked by" link when it is missing. When the trigger finishes, nothing writes to the parked entry; its next checkpoint raises `blocker_finished`. A parked entry isn't overdue.
2. **A deadline,** separate from the revisit time: the revisit time is when the agent looks again, and a deadline is when the real world needs the entry. Checkpoints, `session resume`, `orcnotes waiting`, and the app warn before a deadline and when it has passed.
3. **`orcnotes waiting`** lists what waits on the person, each item with how long it has waited and what its human note asks, then the parked entries, then the entries whose deadline is near or passed.

Waiting on an outside party and recording who agreed to park an entry stay out.

This also settles [issue #102](https://github.com/Hexsis-LLC/orc-notes/issues/102). On 2026-12-04 the owner turned down its first proposal, a required `--asked <how>` on a touch or park: "The 'how it asks' one is not going to solve the issue. What should happen is that, in the instructions, the agent is instructed to ensure that any open questions are visible in the status updates or in the responses they give. Putting it as its own section, 'Hey, these are things still waiting on you,' instead of just one line at the end of a long message. … rather than having the agent put a reason or a method of how it asks (which an agent can still just put whatever it wants and just snooze that message anyway)." So, while any entry waits on the person, the skill has every status update and every reply that reports progress end with its own "Waiting on you" section, built from `orcnotes waiting`, that says for each item how long it has waited and what the person must do; it is never one line at the end, and never left out because nothing changed. The app's Waiting on you shows each item's age and deadline, and the entry view an entry's park and deadline, read-only.

The orchestrator settled these engineering choices: "parked" is derived from the entry's trigger and the trigger's state, so no write follows the trigger's finish; `--wake-on` adds a missing "blocked by" link rather than refusing; a park has one trigger; and the deadline warning is a workspace threshold that changes only on the user's words, like drift and checkpoints.

On 2026-12-14 the owner answered the two questions the track left open, relayed by the orchestrator:

1. The default deadline warning is 2 days: "2 days (Recommended)".
2. A park by `entry next --revisit` or `entry status --revisit` requires `--reason`: "Require --reason (Recommended)". Every park records why, as `entry touch --note` already does.

The same day the orchestrator put #102's clause "rather than having the agent put a reason or a method of how it asks" to the owner beside answer 2. The owner answered: "Keep --reason required". The two record different things. `--reason` says why the agent parks the entry, for the waiting view and the entry's history. The rejected `--asked` was to record how the agent asked the person, as proof that the person had been told, which an agent could fill in with anything. `--reason` doesn't replace the "Waiting on you" section, which stays the fix #102 asked for.

The Cadre track `wake-triggers-deadlines` builds it ([spec](../.cadre/archive/wake-triggers-deadlines/spec.md), [ADR 0029](adr/0029-wake-triggers-and-deadlines.md)). This narrows [Enforce the staleness rules agents declare](#enforce-the-staleness-rules-agents-declare) and [Run checkpoints for the agent and settle each item](#run-checkpoints-for-the-agent-and-settle-each-item).

## Take the recommended options for agent friction

Accepted on 2026-12-14. The Cadre track `agent-friction`, for issues #150 to #157, found six fixes that would narrow or reverse an owner decision, and asked the owner about each. The owner chose the recommended option every time, relayed by the orchestrator:

1. Should `log add` go through while a checkpoint is open (#150)? "Only if it declares". A line that declares its promise, with `--follow-up` or `--no-promise`, goes through; an undeclared one stays held. This narrows [Run checkpoints for the agent and settle each item](#run-checkpoints-for-the-agent-and-settle-each-item).
2. May a line declare at write time that it promises nothing (#150)? "Optional flag". `log add --no-promise` is optional; after it, checkpoints raise no item for that line, and lines without it are raised as before. This narrows [Turn promises in the log into follow-up entries](#turn-promises-in-the-log-into-follow-up-entries).
3. Should the context check's refusal count as the print (#151)? "Yes, refusal prints". The refusal prints the instruction list and counts as the print, so `--have-all` works straight after it. This changes "print first, then answer" in [Recover an agent's context after compaction, in any harness](#recover-an-agents-context-after-compaction-in-any-harness): the refusal is a print, and `--have-all` still needs a print since the last write.
4. May an agent confirm a still-right next step to clear drift (#152)? "Confirm with a note". `entry next <entry> --still-current --note <why>`, recorded as a version, restarts the drift count, and the entry drifts again after 3 more lines. This narrows [Refuse writes to an entry whose next step has drifted](#refuse-writes-to-an-entry-whose-next-step-has-drifted).
5. May progress be appended to a needs-human entry without rewriting its human note (#153)? "Append + say unchanged". `entry edit --append … --human-note-unchanged`, recorded on the version, is allowed. This narrows [Add human notes to entries](#add-human-notes-to-entries).
6. Should the baseline workflows gain shortcut transitions (#154)? "No, refusal is enough". The baseline workflows don't change; the refusal of a move no transition allows names the path and the command that adds the transition.

Revision 2 of the track carries out 1 to 5, with one schema step and new sync body versions after sync phase 6 ([spec](../.cadre/archive/agent-friction/spec.md)).

## Install the Orc Notes skill for each managed harness

Accepted on 2026-12-14. The planning of the Cadre track `harness-agent-skills`, after the owner's "Plan it now", raised eleven questions, each with options and a recommendation ([spec](../.cadre/tracks/harness-agent-skills/spec.md#questions-and-the-owners-answers), [research](research/agent-skills-per-harness-2026-12-14.md), [pull request #229](https://github.com/Hexsis-LLC/orc-notes/pull/229)). Asked whether to accept every recommendation or to go through them one by one, the owner chose "Accept all ★ (Recommended)". So they accepted the recommendation listed for each question:

- **Q1, harnesses:** the first release manages all four: Claude Code, Codex, Antigravity, and Grok Build.
- **Q2, folders:** Claude Code's copy goes into its own skill folder, and one copy for Codex, Antigravity, and Grok Build into the shared `~/.agents/skills/`, which all three read.
- **Q3, project copies:** Orc Notes writes no file into a repository. The CLI checks the per-project copies others made in every managed harness's project folder ([decision](#scope-workspaces-to-repositories-and-keep-data-out-of-them)).
- **Q4, the install command:** `orcnotes skills install` and `orcnotes skills remove` require `--harness <harness>` or `--all`, and the bare command is refused. This is a breaking change, shipped in a minor version. The README, the install guide, the app's first steps, and the setup prompt will say `orcnotes skills install --all`.
- **Q5, the session's harness:** a session write in a `claude-code`, `codex`, `antigravity`, or `grok-build` session is refused until a folder that harness reads holds a current copy. A `t3-code` session needs Claude Code's folder or the shared one, and a registered harness needs any copy.
- **Q6, upgrades:** the installed CLI refreshes every copy Orc Notes installed, in both folders, on its first run after an upgrade, and installs none it didn't.
- **Q7, removal:** removing for one of Codex, Antigravity, or Grok Build is refused while the shared folder serves another of them; `--all`, or naming all three, removes it. Uninstalling Orc Notes leaves the copies, and the install guide says to run `orcnotes skills remove --all` first.
- **Q8, Settings:** Settings installs, updates, and removes the copy in each skill folder, as managing "its skill", and confirms before removing the shared copy ([decision](#keep-the-desktop-app-read-only-for-work)).
- **Q9, builds that aren't the installed CLI:** they need `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and a `HOME` other than the account's home ([decision](#gate-writes-on-a-current-acknowledged-skill)).
- **Q10, built-in harnesses:** `antigravity` and `grok-build` become built in ([decision](#show-each-sessions-overview-in-the-app-and-let-agents-register-harnesses)).
- **Q11, the overview:** it already says the CLI writes only Claude Code's copy, and this track makes Codex's real.

This narrows [Install and update the skill from the CLI](#install-and-update-the-skill-from-the-cli), [Gate writes on a current, acknowledged skill](#gate-writes-on-a-current-acknowledged-skill), and [Show each session's overview in the app, and let agents register harnesses](#show-each-sessions-overview-in-the-app-and-let-agents-register-harnesses), and confirms [Scope workspaces to repositories and keep data out of them](#scope-workspaces-to-repositories-and-keep-data-out-of-them) and [Keep the desktop app read-only for work](#keep-the-desktop-app-read-only-for-work). The track builds it after `agent-friction`, `sync-service` phases 6 and 7, and `wake-triggers-deadlines`; until then, the CLI and the app behave as before.

Clarified on 2026-12-27: Windows shipped after these answers, so this note says how two of them read there and changes neither ([issue #351](https://github.com/Hexsis-LLC/orc-notes/issues/351), [issue #230](https://github.com/Hexsis-LLC/orc-notes/issues/230), [ADR 0033](adr/0033-skill-folders-per-managed-harness.md), [research](research/agent-skills-per-harness-2026-12-27.md)).

- **Q2, folders:** on Windows the home folder is the one `USERPROFILE` names, where the harnesses look, and `HOME` only when `USERPROFILE` is missing. So the folders are `%USERPROFILE%\.claude\skills\` and `%USERPROFILE%\.agents\skills\`.
- **Q9, builds that aren't the installed CLI:** `HOME`, and on Windows `USERPROFILE` too, must name an existing folder that neither is the account's home nor holds it. `CLAUDE_CONFIG_DIR`, and `CODEX_HOME` and `GROK_HOME` when they are set, must name existing folders inside that home. Otherwise a variable left over from the person's own shell would lead back to their real folders.

## Rebuild shared workspaces from parts, each written by one machine

Accepted on 2026-12-23. Shared workspaces, built on `main` but never released, had 19 open bugs, most of them from machines writing the same tables and undoing and redoing each other's work. The owner said: "Are you monkey patching a feature in??? Bro rebuild it if the implementation is flawed!" Shown [the rebuild plan](https://glasspage.ai/p/0qy0xd2m7n52zs1rfk2j), they approved its version 1 with "approve" and no comment.

So most of the current sharing code is deleted, and a smaller version is built on the read-only copies 0.6.0 has:

- **Each machine writes only its own part.** A shared workspace is one list put together from every machine's part, each entry marked with its machine. A write is final once it's made, online or offline, and nothing is undone.
- **Everything works offline.** Other machines' parts show how old they are.
- **A machine can leave, come back, or change service,** and its own work goes with it.

What the owner gives up:

- Taking over a session from another machine gives its unfinished entries new IDs. The old ones stay, and each new one points back to its original.
- Workflows can differ between machines. A change on one is shown on the others, which adopt it with a command.
- An entry can be finished while the one blocking it has just been reopened on another machine, because its own machine hadn't heard yet.

It changes seven earlier decisions:

1. Linked workspaces no longer fold into one database; each machine's part stays separate and is joined when read ([release](#ship-shared-workspaces-as-070-upgrading-the-service-and-every-machine-together), [linking](#share-a-workspace-per-checkout-with-workspace-link), [views](#show-every-machines-work-in-the-main-views-read-only)).
2. Two workspaces join as a group instead of [merging](#merge-two-workspaces-for-one-repository-with-the-owners-words), and that can be undone. Agents still need the owner's words when both sides have work.
3. [Unlinking](#share-a-workspace-per-checkout-with-workspace-link) stays, and the machine that leaves keeps only its own work.
4. Agents have no [ordinary conflicts](#let-agents-settle-sync-conflicts-except-over-the-owners-words) to settle. Only the workspace's name and thresholds can clash: the later one applies and the other is shown, and the owner is told too when one was set in their words.
5. A session doesn't [move between machines](#build-sync-to-the-approved-plan) when resumed (decision 6 there). The work continues in a new session, linked to the old one.
6. [Shared configuration](#build-sync-to-the-approved-plan) doesn't sync into one: workflows belong to each machine and are adopted on request.
7. The owner's answers of December 2026 about conflicts after a [return or a change of service](#share-every-workspace-when-a-machine-connects) are no longer needed, because nothing gets replaced.

0.7.0 ships without shared workspaces, which the owner decided separately ([decision](#ship-070-without-shared-workspaces)). The Cadre track `sync-service` builds the plan ([spec](../.cadre/tracks/sync-service/spec.md), [ADR 0031](adr/0031-shared-workspaces-from-parts.md)).

Changed on 2026-12-25: linking ships first in a smaller form, in 0.8.0, and the rest of the plan follows it ([decision](#ship-linking-first-in-a-smaller-form-in-080)).

## Ship 0.7.0 without shared workspaces

Accepted on 2026-12-23. The orchestrator asked "Should 0.7.0 ship without shared workspaces?" and recommended yes. The owner answered: "Yeah, go ahead. I think I already answered this as well."

So 0.7.0 ships without them, and they come in a later release, not named yet. [#314](https://github.com/Hexsis-LLC/orc-notes/pull/314) switched the first build off: no command or screen shares a workspace. Its release notes therefore list only the known problems a person can reach without shared workspaces, not the gaps in the first build that the [note of 2026-12-22](#share-every-workspace-when-a-machine-connects) planned to list. This changes [Ship shared workspaces as 0.7.0, upgrading the service and every machine together](#ship-shared-workspaces-as-070-upgrading-the-service-and-every-machine-together). [Rebuild shared workspaces from parts, each written by one machine](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine) says what they become.

Changed on 2026-12-25: the later release is 0.8.0, with a smaller first version of linking ([decision](#ship-linking-first-in-a-smaller-form-in-080)).

## Name the way back for a machine restored from a backup

Accepted on 2026-12-23. The orchestrator asked: "If you restore Orc Notes from an old backup on a synced machine, its new changes stop syncing (0.6.0 does this too). How should 0.7.0 get that machine syncing again?" The owner chose "Small fix (Recommended)" over "Automatic fix". The small fix read: "The error tells you what to do: remove the machine in the sync service's web page, add it again, connect it. Your other machine keeps the old copy, read-only, so nothing is lost. Downside: afterwards that machine can't rename or delete the workspaces it had shared before; I'd fix that later."

So 0.7.0 carries [#318](https://github.com/Hexsis-LLC/orc-notes/pull/318), and [#313](https://github.com/Hexsis-LLC/orc-notes/pull/313), the automatic fix, was closed unmerged. The sync service still refuses what the restored machine writes next, and `orcnotes sync now` and the app's Sync now name the steps, which the [operator guide](operations/sync-service.md#when-a-machines-own-database-is-restored) gives in full. [#319](https://github.com/Hexsis-LLC/orc-notes/issues/319) tracks the downside.

## Ship linking first, in a smaller form, in 0.8.0

Accepted on 2026-12-25. The owner said, relayed by the orchestrator:

> "What I want you to do is get out project linking as soon as possible. All the different bugs and shit that you are finding are not relevant for what it needs to do. These are edge cases. You have probably solved the 99th percentile of issues, and don't get held up on the 1% of rare cases where things might break. We can fix that when we need to. Get it out as soon as possible. I want it yesterday."

So the next release, 0.8.0, brings shared workspaces in a first version, together with Windows. The design is unchanged ([decision](#rebuild-shared-workspaces-from-parts-each-written-by-one-machine), [ADR 0031](adr/0031-shared-workspaces-from-parts.md)).

- **In it:** linking and unlinking from any machine, one joined list in the CLI and the app, read-only for other machines' work, and consolidating two linked projects (below).
- **After it:** deleting the first build's code, workspace instructions across a group, links between parts, clashes over the name and thresholds, adopting workflow changes, takeover, deleting a shared workspace from any member, and the generated test. A rare case found while building becomes an issue. Only one where ordinary use loses or corrupts work, or stops sync on a machine, holds the release.

The same day the owner asked for a way to consolidate duplicates:

> "there are duplicate projects right now in my sync service across my machines, so ensure that there's a way for an agent to consolidate things. I don't want the platform itself to do it. Let's keep that as a future feature, but ideally, what can happen then is the agent can essentially backfill from another project into its own project, make that project the link project, and delete the old one. If it is possible for us to merge two projects, and then the agent can consolidate it, essentially we tell Orc Notes, 'Hey, these two projects are getting merged.' Then the agent consolidates any duplicate tasks, timelines, connections, whatever it is, or relationships between the two projects, fixes all of those things, and it's just synced between machines."

So linking is the step that says two projects are getting merged. An agent then marks one entry as a duplicate of another, or brings another machine's entry over into its own part, always by a write to its own part. Orc Notes never decides what is a duplicate, and [only a person deletes a workspace](#let-only-a-person-delete-a-workspace).

The Cadre track `sync-service` builds it in its phase 7 ([spec](../.cadre/tracks/sync-service/spec.md)).

## Release Orc Notes for Windows alongside macOS and Linux

Accepted on 2026-12-25. The owner said: "Make a windows build. Add a new project in T3 and clone under ~/dev". An agent on the owner's Windows PC built a preview of 0.7.0, and the orchestrator reported what worked and what didn't. The owner then said: "Run the exe. Update the readme for windows and publish as a release alongside linux and mac". Both are relayed by the orchestrator.

So from 0.8.0 each release also carries Orc Notes for Windows 10 and 11 on x86_64. The orchestrator approved the rest in the Cadre track `windows-release` under the owner's standing rules ([spec](../.cadre/archive/windows-release/spec.md), [ADR 0032](adr/0032-windows-release.md)):

- **One installer.** `orc-notes_x64-setup.exe` puts the app and the CLI in `%LOCALAPPDATA%\Orc Notes`, for the person who runs it, without an administrator. It isn't signed yet, so Windows may say "Windows protected your PC".
- **PATH is the person's to change.** The installer adds nothing to PATH. The CLI, Settings, the setup prompt, and the docs give the steps in Windows' own dialog.
- **No updater.** Nothing checks for updates, as on Linux. The person runs the newest installer over the installed copy, which keeps their data. `orcnotes update` and Settings give its link.
- **Closing the window quits,** because the app has no tray icon there.
- **Published together.** A release waits for its Windows files as it does for its Linux files.

Left for later: a CI job that runs the tests on Windows, code signing, an updater, a tray icon, and an installer that adds PATH. This widens [Ship one bundle from GitHub Releases, macOS first](#ship-one-bundle-from-github-releases-macos-first) and [Publish each release only with its Linux files](#publish-each-release-only-with-its-linux-files).

Changed on 2026-12-25: "No updater" no longer holds. From the release after 0.8.0 the Windows app checks for updates and installs them, as on macOS ([decision](#update-orc-notes-from-the-app-on-windows)).

Changed on 2026-12-25: "PATH is the person's to change" no longer holds. From the release after 0.8.0 the installer adds `%LOCALAPPDATA%\Orc Notes` to the person's own PATH, and the uninstaller takes out that one entry and nothing else. The orchestrator made that rule, and this change to it, under the owner's standing rules: [Ship one bundle from GitHub Releases, macOS first](#ship-one-bundle-from-github-releases-macos-first) already puts the CLI on the user's PATH. The steps in Windows' own dialog stay for a PATH the installer can't change ([issue #348](https://github.com/Hexsis-LLC/orc-notes/issues/348), [ADR 0032](adr/0032-windows-release.md#path)).

Changed on 2026-12-26: the installer and the programs in it stay unsigned for now. Asked to choose Azure Artifact Signing, SSL.com, SignPath Foundation, or not now, the owner said, relayed by the orchestrator: "for the second thing, which is the Windows installer, we don't need to sign anything right now." [Issue #346](https://github.com/Hexsis-LLC/orc-notes/issues/346) stays open for later.

## Build each release in GitHub Actions, approved by an owner

Accepted on 2026-12-25. The owner said, relayed by the orchestrator: "I want you to: move all our builds into GitHub CI; make it protected; use GitHub Secrets; approval by me only, or repository owners rather. The workflow is a manual workflow that is started by a manual tag. Essentially, we can start a tag, create a tag, and then use that tag to then create the workflow or start the workflow. The workflow will add the artifacts of each of them to that release tag. […] once you push everything to main, you want to cut a release, create a tag, and you are able to: create the release, run the workflow, add the published artifacts. All of those things should be able to be done by you, and when I say by you, I mean from the terminal, from the GitHub CLI, everything. Do that."

So, from 0.8.0:

- `.github/workflows/release.yml` builds the macOS, Linux, and Windows files on GitHub's runners. It is started by hand, on a `v*` tag, and attaches the files to that tag's draft release. It never publishes.
- The updater's key and its password are secrets of the protected `release` environment. The one job that uses them waits for an approval by one of the organisation's owners.
- An agent does the rest from the terminal: the tag, the draft, starting the workflow, publishing, the cask, and the PKGBUILD. Only a person approves, on GitHub; an agent never does, even though agents use the owner's `gh` login.
- The scripts still run by hand on the owner's machines, as the fallback.

On edge cases the owner said the same day: "don't get held up on the 1% of rare cases where things might break. We can fix that when we need to."

[release.md](operations/release.md) is the runbook, and [ADR 0013](adr/0013-release-pipeline.md) records the design. This replaces "Ignore GitHub CI... Upload the build from CLI releases", of 2026-11-30, in [Release Orc Notes unsigned through our own Homebrew tap](#release-orc-notes-unsigned-through-our-own-homebrew-tap), and "Builds stay local" in [Release Orc Notes for Arch Linux through the AUR](#release-orc-notes-for-arch-linux-through-the-aur). It widens [Run task check in CI on every pull request](#run-task-check-in-ci-on-every-pull-request) beyond `task check`.

Changed on 2026-12-30: the workflow also publishes the release and updates the Homebrew tap, so "It never publishes" no longer holds, nor does "publishing, the cask" in what an agent does from the terminal. The owner asked: "After signing, can't the publishing happen automatically through CI so that you don't have to always publish it manually? Or is it because you are generating the release notes?" The orchestrator offered "publish and update Homebrew automatically", with one new key that can write only to the Homebrew repository, behind the same approval as the signing key. The owner answered: "Go for it."

The owner was told that:

- Their approval makes the release public within minutes. There is still one approval per release, and only a person gives it.
- They get the finished release notes with the approval link, because the workflow publishes the notes the draft holds.
- The Arch package keeps its pull request: an agent still updates the PKGBUILD that way.

This holds from the release after 0.12.0. An agent still pushes the tag, makes the draft with its notes, and starts the workflow, and the scripts still publish from the terminal as the fallback ([release.md](operations/release.md#cut-a-release), [ADR 0013](adr/0013-release-pipeline.md)).

## Update Orc Notes from the app on Windows

Accepted on 2026-12-25. The owner opened Settings on Windows, saw no update there, and asked: "On Windows, isn't an update available through the GUI?" The orchestrator relayed it and approved the rest, in the Cadre track `windows-updater`, under the owner's standing rules ([issue #339](https://github.com/Hexsis-LLC/orc-notes/issues/339), [spec](../.cadre/archive/windows-updater/spec.md), [ADR 0032](adr/0032-windows-release.md#updates)).

So, from the release after 0.8.0:

- **As on macOS.** Settings checks for a release at most once a day while the switch is on, offers it, and installs it. The sidebar offers it too, and `orcnotes update` hands it to the app.
- **The person restarts.** Update app downloads the release and checks its signature. Restart Orc Notes then runs the installer, which closes the app, updates the app and the CLI together, and opens the app again.
- **An agent's work goes on.** The installer never ends an `orcnotes` command. One that runs during the update carries on, and if a program holds a file so that it can't be updated, the installer changes nothing and says so.
- **The same key and approval.** The job that signs the Mac's update signs the Windows installer too. No secret is added, and an owner approves each release once, as before.
- **One last installer by hand.** 0.8.0 on Windows has no updater, so the person installs the next release from the same download link.

On rare cases the owner said the same day: "don't get held up on the 1% of rare cases where things might break. We can fix that when we need to." The spec lists what is left out.

This replaces "No updater" in [Release Orc Notes for Windows alongside macOS and Linux](#release-orc-notes-for-windows-alongside-macos-and-linux). Linux is unchanged: the package manager updates Orc Notes there.

Changed on 2026-12-26: from 0.10.0, `orcnotes update` has the app look for the newest release at once, unless the app looked in the last five minutes and found nothing newer, on Windows as on macOS ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

## Remove deleted work for good after 14 days

Accepted on 2026-12-25. Asked whether deleted work may be removed for good, the owner chose the recommended "After 14 days", relayed by the orchestrator. So an entry or a session that an agent deletes stays hidden and restorable for 14 days. After that it's removed for good, on every machine and on the sync service, with its history and its reasons. Why: a deleted entry's text otherwise stays on every machine and the service, and every machine that joins has to fetch it.

This narrows "A deleted entry is hidden, kept in history, and restorable" in [Version every change to an entry](#version-every-change-to-an-entry) and "Every reason is kept in history" in [Require a reason for every consequential change](#require-a-reason-for-every-consequential-change).

Built on 2026-12-25, in 0.10.0: `entry delete` takes many entries at once, and a session that holds 200 or more entries finished more than 7 days ago can't write until the agent deletes some or keeps them with a reason ([ADR 0006](adr/0006-acknowledgement-model.md)).

Built on 2026-12-26: each machine removes its own work that was deleted at least 14 days ago, in `orcnotes sync now` or the app, once every machine can read the full copy that takes it from the service and the other machines ([ADR 0017](adr/0017-sync-service-stores-and-relays.md)). A machine on no sync service, never connected or disconnected after it was removed from its service, does it after a write, once a day. One whose sync is paused waits until it connects again. A removed entry keeps its ID, status, and dates, so what links to it still reads, and a command that names it says when it was deleted ([ADR 0002](adr/0002-storage-location-and-schema-shape.md)).

Changed on 2026-12-26: a removal alone sends a full copy at most once a week, so deleted work can stay up to a week longer than the 14 days ([decision](#send-a-removal-to-the-other-machines-at-most-once-a-week)). A backup on the machine itself can hold removed text for about 30 more days ([decision](#keep-two-local-backups-none-over-30-days-old)).

## Let the service forget changes a newer full copy replaces

Accepted on 2026-12-25. Asked whether the sync service may forget old changes that a newer full copy replaces, the owner chose the recommended "Yes", relayed by the orchestrator. So once a machine has sent a full copy of its work, the service may drop that machine's earlier changes the copy replaces, and a machine that joins fetches the copy instead of every change since the first.

This changes decision 13, "The service keeps every operation for now", in [Build sync to the approved plan](#build-sync-to-the-approved-plan).

Built in part on 2026-12-25: the service drops replaced changes when a machine asks ([ADR 0017](adr/0017-sync-service-stores-and-relays.md)).

Built on 2026-12-26 for 0.10.0: `orcnotes sync now` and the app send a full copy of every workspace with 200 or more of a machine's own changes since its last one, once one of them has 2,000, at most once a day, and then ask the service to drop what the copies replace. They do so only while the service can drop and every other machine it lists has reported 0.10.0 or later, since an earlier release can stop at a copy's work ([#316](https://github.com/Hexsis-LLC/orc-notes/issues/316)). `orcnotes sync status` and Settings › Sync name the machines that keep old changes on the service.

## Drop old log lines and settled checkpoints after 30 days

Accepted on 2026-12-25. Asked whether old log lines and settled checkpoints should go from a session still in use, the owner chose the recommended "After 30 days", relayed by the orchestrator. As the design the question came from recommended, none goes that is newer than the session's last retro, so a retro still sees every line it hasn't read.

This changes the "append-only" log in [Keep the orchestrator's log in OR Notes](#keep-the-orchestrators-log-in-or-notes), and narrows [Run checkpoints for the agent and settle each item](#run-checkpoints-for-the-agent-and-settle-each-item).

Built on 2026-12-26, in the same removal as deleted work, and sent [at most once a week](#send-a-removal-to-the-other-machines-at-most-once-a-week). Only an open session drops any: a closed session keeps its log until it's deleted. A quiet session's log may end up empty. These stay longer than 30 days:

- everything in a session that has never had a retro;
- a line no checkpoint has covered yet, or that a checkpoint item still names;
- a line that counts toward the drift of an unfinished entry;
- a session's latest checkpoint, and an item of an older one about an unfinished entry, so a later checkpoint doesn't ask again.

Nothing records that a line went, so a read that reaches back that far says that older ones may have been removed: the app's Log tab, `orcnotes log`, `session show`, and the reads of checkpoints ([ADR 0002](adr/0002-storage-location-and-schema-shape.md)). What must last, such as an approval, belongs in an entry or a doc.

## Treat a session as stale after 14 idle days by default

Accepted on 2026-12-25. Asked when a session is stale if no agent set a rule, the owner chose the recommended "After 14 idle days", relayed by the orchestrator. A rule the agent sets with `--idle-after` still replaces the default. The agent asks the owner before it deletes a stale session.

This changes "Built-in thresholds stay rejected: every rule is the agent's own" in [Enforce the staleness rules agents declare](#enforce-the-staleness-rules-agents-declare), for sessions only: a status still has no check-within rule until an agent sets one.

## Keep two local backups, none over 30 days old

Accepted on 2026-12-26. Orc Notes backs a database up beside itself before an update that changes its schema, and before a connect that renumbers instructions, and a backup made before a removal still holds the removed text. Asked how long a backup on the machine may keep it, the owner chose the recommended option, relayed by the orchestrator: "Two, up to 30 days (Recommended)". So at most two backups of a database stay, and none that's over 30 days old, even when it's one of the two. Removed text can stay on that machine for about 30 more days. The cost: 30 days after the last backup there is none, so no way back from a damaged database there, or to an older release with its data.

The other choice was to keep the newest two, whatever their age.

Built on 2026-12-26 ([cli.md](development/cli.md#delete-old-backups)). The data folder kept from before the rename to Orc Notes stays untouched, with its text, until the person deletes it. So do backups from before the database that's there now was made, or, when an older release made it, from before its first row.

## Send a removal to the other machines at most once a week

Accepted on 2026-12-26. Removing old work means sending a full copy of the workspace it went from, and an open session has something to remove almost every day. Asked how often a removal alone may start that, the owner chose the recommended option, relayed by the orchestrator: "Once a week (Recommended)", whose text was "Less data sent. Deleted work can stay on the service and other machines up to a week longer than the 14 days."

So a machine with something to remove sends it no sooner than a week after its last full copies, unless many changes start a round first. It removes nothing until then, on the machine itself too, so its own database and the others' never disagree. This covers removed entries and sessions as well as old log lines and checkpoints. Full copies that many changes start, at most once a day, take what is due with them. It narrows [Remove deleted work for good after 14 days](#remove-deleted-work-for-good-after-14-days) and [Drop old log lines and settled checkpoints after 30 days](#drop-old-log-lines-and-settled-checkpoints-after-30-days), whose limits are the earliest time something goes.

Built on 2026-12-26 ([ADR 0017](adr/0017-sync-service-stores-and-relays.md)).

## Take the recommended options for agent paper cuts

Accepted on 2026-12-28. A check of the open issues agents had filed about everyday use, against release 0.11.0, found four fixes that would narrow an owner decision. The owner was asked about each and chose the recommended option every time, relayed by the orchestrator:

1. Checkpoints stop agents about every 10 writes to ask if each entry's next step is still right. May they ask less (#45, #63, #98)? "Ask less (Recommended)". A checkpoint asks only when the entry itself changed since its next step was set, not when a log line just mentioned it. A "still right" answer needs a short note and is remembered, so it isn't asked again until something changes. This narrows [Run checkpoints for the agent and settle each item](#run-checkpoints-for-the-agent-and-settle-each-item).
2. Checkpoints also ask if each new log line hides a promise. When should they still ask (#42)? "Only if untracked (Recommended)". A line is skipped when an unfinished entry it names got or confirmed its next step at or after that line. All the others are asked about. This narrows [Turn promises in the log into follow-up entries](#turn-promises-in-the-log-into-follow-up-entries).
3. Agents are regularly asked if they still have all their rules in memory. Should they have to prove it (#379)? "Ask for proof (Recommended)". Orc Notes names two rules, and the agent must give each one's last words. If it can't, it has to read them again. This narrows [Recover an agent's context after compaction, in any harness](#recover-an-agents-context-after-compaction-in-any-harness).
4. Agents often add their session name to commands that only read, and get refused. May those commands accept it (#363)? "Accept a real one (Recommended)". The read works as normal, and a session name that doesn't exist is still refused. This narrows [Make the CLI as strict as possible for agents](#make-the-cli-as-strict-as-possible-for-agents).

For 1 and 2 the owner saw what five days of real use had shown: 708 of 777 next-step questions were answered "nothing changed", and 1 of 405 log-line questions had hidden a promise.

Two decisions stay as they are, and the owner wasn't asked about them. Log lines are never edited ([decision](#keep-the-orchestrators-log-in-or-notes)), so #178 stays open. A status has no check-within rule until an agent sets one ([decision](#treat-a-session-as-stale-after-14-idle-days-by-default)); for #65, Orc Notes only lists the unfinished statuses without one, and the skill recommends times.

The Cadre track `agent-paper-cuts` builds all of this, with smaller fixes that needed no answer ([spec](../.cadre/tracks/agent-paper-cuts/spec.md)).

## Open

No question is open now.
