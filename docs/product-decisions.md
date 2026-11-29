# Product Decisions

The owner's decisions about OR Notes, one entry each. A changed decision gets a dated note, not a rewrite. Questions the owner has not decided yet are under [Open](#open).

## Let the owner decide the tech stack and agents own the engineering

Accepted on 2026-11-26. exaby73 chooses languages, frameworks, hosting, and third-party services. Agents make every engineering decision inside that stack, including structure, libraries, interfaces, and tests, and record the ones that are hard to reverse as ADRs in `docs/adr/`.

## Keep OR Notes offline-only and open source

Accepted on 2026-11-26. OR Notes runs entirely on the user's machine: it makes no network calls at runtime, with no accounts, sync service, telemetry, or auto-update check. Its source is public under an open-source licence, chosen before the first public release (see [Open](#open)).

Changed on 2026-11-28: OR Notes may now check for and download updates to the app, the CLI, and its skill, and nothing else. No workspace data and no telemetry ever leave the machine, and one setting turns update checks off. The licence is now decided: [License OR Notes under MIT](#license-or-notes-under-mit). This narrows "no network calls at runtime"; see [Ship one bundle from GitHub Releases, macOS first](#ship-one-bundle-from-github-releases-macos-first).

Changed on 2026-11-29: the source isn't public yet. The repository stays private until it goes public before the first release ([decision](#host-or-notes-on-github)).

## Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite

Accepted on 2026-11-26. One Rust core library owns the domain and storage, a local SQLite database. A Rust CLI, the interface agents call, and a Tauri 2 desktop app with a React and TypeScript front end, the board people and agents watch, both build on that core. exaby73 asked for the recommended stack and approved this one with the setup plan: it gives agents a single fast-starting CLI binary, keeps the desktop app small, and lets the CLI and the app share one implementation of every rule.

Changed on 2026-11-28: the desktop app is a read-only view for people, not a board agents watch ([decision](#keep-the-desktop-app-read-only-for-work)), and the stack itself is unchanged. The history is stored in the same SQLite database ([ADR 0001](adr/0001-sqlite-for-workspace-data-and-history.md)).

Changed on 2026-11-29: the desktop app's front end is Svelte 5 with SvelteKit and TypeScript, not React. exaby73 chose it. Agents writing Svelte use Svelte's official MCP server and AI tooling, which is developer tooling only: OR Notes itself still offers agents no MCP server ([decision](#give-agents-a-cli-and-nothing-else)) and makes no network calls beyond updates. The rest of the stack is unchanged.

## Keep agent skills up to date in every pull request

Accepted on 2026-11-26. `skills-lock.json` lists the agent skills this repository uses, and `task setup` installs the latest version of each. When an update changes `skills-lock.json`, the agent commits it in the pull request it is working on, so skills never fall behind. [manage-agent-skills.md](development/manage-agent-skills.md) says how.

## Deliver work through Cadre

Accepted on 2026-11-26. Agents deliver every change through Cadre's workflow in `.cadre/`, which `.cadre/workflow.md` defines: a track, with its spec, plan, phases, and review, for a feature or a bug; quick for one bounded change; and Wisp for exploration that changes nothing. The issue tracker ([issue-tracker.md](agents/issue-tracker.md)) stays where work is asked for, triaged, and closed: a track names the issue it delivers, and the change that delivers it closes it. Cadre's approvals add to the repository's own rules and replace none of them. Only Cadre's commands change `.cadre/`.

## Review every pull request with a separate agent

Accepted on 2026-11-26. A pull request merges only after a separate agent reviews it, in rounds, until a round finds nothing High or Medium, and the head that merges is the head that was reviewed. [review.md](agents/review.md) says how.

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

## Scope workspaces to repositories and keep data out of them

Accepted on 2026-11-28. A **Workspace** belongs to one Git repository and is shared by all of its worktrees, with an override for work outside any repository. All workspaces share one SQLite database in the user's app-data folder. OR Notes writes no files into a repository, isn't Git-based, adds no rule to a repository's `AGENTS.md`, and has no team sharing, so nobody working in a repository is pushed into using it. The OR Notes skill, not a repository rule, tells agents to use it, and installing the skill per project stays supported ([decision](#install-and-update-the-skill-from-the-cli)).

## Let agents define and evolve their own workflows

Accepted on 2026-11-28. Agents define each **Workflow**, its statuses, and the transitions between them, and reshape them as they learn how the user, their subagents, and the project work; the CLI moves existing entries to match. OR Notes enforces the transitions agents define and maps every status to a **Status group**. A new workspace starts from the CLI's baseline, from nothing, or from another workspace's workflows and instructions, and CLI updates never change an existing workspace. The agent's own instructions live in the database beside a reference generated from the live workflows, so an agent always reads how the workspace works today, not what the skill's examples said. OR Notes has no built-in threshold for stale work: the skill tells agents to check often and lets each decide what stale means.

Changed on 2026-11-29: a workspace's instructions are now one of three layers, beside global and harness instructions, and the CLI prints each instruction when its cadence comes due ([decision](#give-each-session-harness-aware-instructions)).

Changed on 2026-11-29: agents now declare their own staleness rules and the CLI enforces them; built-in thresholds stay rejected ([decision](#enforce-the-staleness-rules-agents-declare)).

Changed on 2026-11-29: drift, friction, and checkpoints bring built-in defaults (3 log lines, 3 occurrences, and 10 writes and 20 minutes), which the agent changes for a workspace only on the user's word, recorded with `--user-said` ([drift](#refuse-writes-to-an-entry-whose-next-step-has-drifted), [checkpoints](#run-checkpoints-for-the-agent-and-settle-each-item), [friction](#track-friction-and-bring-it-to-the-user)). This narrows "OR Notes has no built-in threshold for stale work"; staleness rules still have no default. It also narrows "CLI updates never change an existing workspace": these defaults and the new rules apply to existing workspaces once the CLI is updated, but the CLI still changes no workspace's workflows or instructions. The baseline's instruction to list unfinished entries and open fog every 10 writes is left out only of new workspaces, and the agent removes it from older ones. The owner accepted both narrowings when approving those decisions.

## Organise work into resumable orchestration sessions

Accepted on 2026-11-28. Every **Entry** belongs to one **Session**, an orchestration session that any agent can resume, so one orchestrator's work is never confused with another's. A session closes only when an agent deliberately closes it, and not while it holds any **Fog items** or unfinished entries, those in a status outside the done group. Before closing, an agent moves each unfinished entry to another session or abandons it by moving it to a done-group status such as "dropped", and turns each fog item into an entry, moves it to another session, or removes it. A fog item moves with the entry it's attached to; moved to another session on its own, it goes to that session's top level or to an entry there that the agent names. Agents judge which sessions are stale; the skill tells an agent to look for them when a new agent conversation starts and to ask the user whether to clean them up. Cleaning up closes a session, which stays readable and can be reopened; deleting one is a separate command.

Changed on 2026-11-29: each session also keeps a **Session log**, and resuming a session shows where it stands, including its most recent log lines and the entries waiting on the human ([decision](#keep-the-orchestrators-log-in-or-notes)).

Changed on 2026-11-29: a fog item is now dismissed with a reason instead of removed ([decision](#end-fog-by-promoting-or-dismissing-it)); stale sessions follow the idle-after rule an agent declares for the workspace ([decision](#enforce-the-staleness-rules-agents-declare)); and reopening, deleting, and restoring a session each need a reason ([decision](#require-a-reason-for-every-consequential-change)).

Changed on 2026-11-29: closing a session is also refused while a checkpoint item or a friction key is pending in it ([checkpoints](#run-checkpoints-for-the-agent-and-settle-each-item), [friction](#track-friction-and-bring-it-to-the-user)).

## Version every change to an entry

Accepted on 2026-11-28. An entry's body is Markdown that agents rewrite freely, and every change to an entry is kept as a **Version**, so agents can read any past version, compare two, and ask what changed since a point. A deleted entry is hidden, kept in history, and restorable. The history is stored in SQLite ([ADR 0001](adr/0001-sqlite-for-workspace-data-and-history.md)); agents never handle versions or storage directly.

Changed on 2026-11-29: every version can carry the reason for its change ([decision](#require-a-reason-for-every-consequential-change)), an entry can carry a versioned human note ([decision](#add-human-notes-to-entries)), and only a finished entry with no live children, unfinished dependents, or open fog can be deleted ([decision](#make-the-cli-as-strict-as-possible-for-agents)).

## Borrow wayfinder's map and fog without its workflow

Accepted on 2026-11-28. Entries link as "part of", "blocked by", and "related to". Any entry with children is a **Map**, a session's top-level entries and fog form that session's map, and the **workspace map** combines every session's map. A map can hold **Fog items**, known unknowns not yet turned into entries. Like every entry, every fog item belongs to one session, and it attaches either to an entry with children or to its session's top level. This borrows the idea of wayfinder's map and fog of war and nothing else: no ticket types, steps, or process, so an agent can work the wayfinder way or any other.

Changed on 2026-11-29: any entry can hold fog items, not only an entry with children. An entry with fog shows as a small map of its own, and the fog sits beside it until an agent promotes it into a child entry of that entry. Everything else about fog stays: it belongs to a session, moves with its entry, blocks closing its session, and, moved to another session on its own, goes to that session's top level or to an entry there that the agent names. The owner decided this from dogfooding ([issue #10](https://github.com/exaby73/or-notes/issues/10)).

Changed on 2026-11-29: an entry can't be finished while it holds fog items ([decision](#refuse-to-finish-an-entry-that-holds-fog)).

Changed on 2026-11-29: a fog item ends by promotion or by dismissal with a reason, never by removal ([decision](#end-fog-by-promoting-or-dismissing-it)).

Changed on 2026-11-29: `ornotes map` gives each entry with children a roll-up over its live descendants: how many wait on the human, how much open fog sits on it and them, and how many are finished out of the total. Deleted entries and dismissed fog don't count. The owner approved it with the decisions of 2026-11-29 ([decision](#give-every-unfinished-entry-a-next-step)).

## Give agents a CLI and nothing else

Accepted on 2026-11-28. Agents use OR Notes only through the `ornotes` CLI, which prints readable text by default and JSON on request. v1 has no MCP server. The CLI keeps no state between calls and never needs the desktop app running. Its settings, including the update-check switch it shares with the desktop app, and the time of its last update check live in the app-data folder.

## Keep the desktop app read-only for work

Accepted on 2026-11-28. In v1 the desktop app shows, live, what orchestrators are tracking, and lets people copy links; it changes no session or entry and sends no notifications. It may manage OR Notes itself: its skill, the CLI and app versions, and updates. This may change in a later version.

## Install and update the skill from the CLI

Accepted on 2026-11-28. The CLI writes the OR Notes skill into the global skill folders of Claude Code and Codex, refreshes it after the CLI is upgraded, and warns when a copy installed inside a project is older. The skill is also published from this repository, for anyone who installs it per project.

Changed on 2026-11-29: the CLI no longer warns. It refuses writes while the skill is missing, failed to refresh, would be downgraded, or is older inside the project, and after a refresh it waits for `ornotes skills ack` ([decision](#gate-writes-on-a-current-acknowledged-skill)).

## Ship one bundle from GitHub Releases, macOS first

Accepted on 2026-11-28. Each release is one bundle at one version: the desktop app, the CLI it puts on the user's PATH, and the skill. It updates from GitHub Releases, through the app's updater or `ornotes update`, after a check at most once a day. The first release is for macOS, and v1 has no install without the app. The repository must be public before the first release, so the updater can reach its releases.

Changed on 2026-11-29: a newer release found by the update check needs one acknowledgement per version, instead of a notice ([decision](#gate-writes-on-a-current-acknowledged-skill)).

## License OR Notes under MIT

Accepted on 2026-11-28. OR Notes is released under the MIT licence, whose text is in [LICENSE](../LICENSE).

## Host OR Notes on GitHub

Accepted on 2026-11-27. The owner hosts OR Notes at [github.com/exaby73/or-notes](https://github.com/exaby73/or-notes), private until the first release. The repository must be public before that release ([decision](#ship-one-bundle-from-github-releases-macos-first)). This narrows "Its source is public" in [Keep OR Notes offline-only and open source](#keep-or-notes-offline-only-and-open-source): the source becomes public by the first release. When it goes public, and whether the issue tracker moves to GitHub Issues, are still [open](#open).

Changed on 2026-11-29: the issue tracker moved to this repository's GitHub Issues ([decision](#track-issues-in-github-issues)). Only when the repository goes public is still open.

## Track issues in GitHub Issues

Accepted on 2026-11-29. Issues live in GitHub Issues at [exaby73/or-notes](https://github.com/exaby73/or-notes/issues), not in local markdown under `.scratch/`. Agents file, triage, and close them with the `gh` CLI, using the triage labels in [triage-labels.md](agents/triage-labels.md). [issue-tracker.md](agents/issue-tracker.md) says how.

## Give each session harness-aware instructions

Accepted on 2026-11-29. Each **Session** records the **Harness** its agent runs in, such as T3 Code, Claude Code, or Codex. Besides each workspace's instructions, the user's machine holds **global instructions**, for every session, and **harness instructions**, for every session in one harness, in the same local SQLite database. Each instruction has a cadence: on session start or resume, every N writes, or on session close. The CLI adds the instructions that are due to its normal output, so the agent can't miss them. They hold chores that don't belong in a repository rule; the owner's example is unlinking merged pull requests from the thread in T3 Code. This extends the workspace instructions in [Let agents define and evolve their own workflows](#let-agents-define-and-evolve-their-own-workflows) and keeps OR Notes out of repositories ([decision](#scope-workspaces-to-repositories-and-keep-data-out-of-them)). [overview.md](product/overview.md#instructions) describes them.

Changed on 2026-11-29: due instructions are pending until the agent acknowledges each one ([decision](#have-agents-acknowledge-due-instructions)), and harness names come from a closed set ([decision](#make-every-write-explicit)).

Changed on 2026-11-29: the orchestrator's interim instructions that stand in for the decisions of 2026-11-29 on next steps, drift, follow-ups, checkpoints, and friction (global i12, i13, and i15, and workspace i16, in its own database) can be removed once OR Notes 0.3.0 ships. For each one, the orchestrator names the mechanism that replaces it ([next steps](#give-every-unfinished-entry-a-next-step), [drift](#refuse-writes-to-an-entry-whose-next-step-has-drifted), [follow-ups](#turn-promises-in-the-log-into-follow-up-entries), [checkpoints](#run-checkpoints-for-the-agent-and-settle-each-item), or [friction](#track-friction-and-bring-it-to-the-user)), shows from its own database that the mechanism has done its work at least once, gets the user's agreement, and removes the instruction with a reason naming the mechanism. An instruction that no mechanism replaces stays, and the orchestrator records why.

Changed on 2026-11-29: a cadence can also be `every:<N>/<duration>`, such as `every:10/30m`: due at the first write when at least N writes and at least the duration have passed since it last came due in the session, the same combined cadence checkpoints use ([decision](#run-checkpoints-for-the-agent-and-settle-each-item)). `every:<N>` keeps its meaning ([issue #33](https://github.com/exaby73/or-notes/issues/33)).

Changed on 2026-11-29: an `every:<N>/<duration>` instruction's duration now counts from its latest acknowledgement in the session, whether by `instructions ack` or by a write carrying it out with `--for`, and its writes from when it last came due. Before it first comes due in a session, both count from the later of the session's latest start and the instruction's addition or latest cadence edit, so an instruction added or edited mid-session waits its full cadence. The orchestrator decided it under standing rule 5, from review of [PR #38](https://github.com/Hexsis-LLC/or-notes/pull/38) and [issue #43](https://github.com/Hexsis-LLC/or-notes/issues/43).

## Build a CLI proof of concept and dogfood it

Accepted on 2026-11-29. The first build is a proof of concept: the `ornotes` CLI and its skill for Claude Code. The desktop app follows in the next track. From then on, the orchestrator tracks its own work on OR Notes in OR Notes. It records the friction, bugs, missing features, and instructions the owner keeps repeating, and turns them into improvements. Each finding becomes a GitHub issue labelled `dogfood` ([decision](#track-issues-in-github-issues)), and the orchestrator may approve the ones that serve existing decisions ([decision](#let-the-orchestrator-approve-routine-changes)). The proof of concept isn't a release: v1 still ships as one bundle with the desktop app ([decision](#ship-one-bundle-from-github-releases-macos-first)), and its skill still installs for Claude Code and Codex ([decision](#install-and-update-the-skill-from-the-cli)).

## Refuse to finish an entry that holds fog

Accepted on 2026-11-29. An entry can't be finished while it holds open **Fog items**: OR Notes refuses any change that would put an entry holding fog into a done-group status, whether it moves the entry or reshapes its workflow, the same way it refuses to close a session that holds fog. The refusal names each fog item and says to promote, move, or remove it. Because a finished entry can't hold fog, fog can't be attached to one either. This adds to [Borrow wayfinder's map and fog without its workflow](#borrow-wayfinders-map-and-fog-without-its-workflow). The owner decided this after fog sat unresolved for hours on an entry marked done while dogfooding ([issue #20](https://github.com/exaby73/or-notes/issues/20)).

Changed on 2026-11-29: only open fog counts, and the refusal says to promote, move, or dismiss each fog item, since removing fog is replaced by dismissing it ([decision](#end-fog-by-promoting-or-dismissing-it)). Finishing an entry is also refused while it is blocked by an unfinished entry or has unfinished children ([decision](#make-the-cli-as-strict-as-possible-for-agents)).

## Keep the orchestrator's log in OR Notes

Accepted on 2026-11-29. OR Notes is meant to be an orchestrator's only log, so an orchestrator keeps no checkpoint file beside it, such as notes in `.scratch/` kept to survive compaction. Each **Session** keeps a **Session log**: a chronological, append-only journal whose lines each have their text, time, and session, and can name related entries. It holds decisions, approvals, merges, and other events that aren't one entry's state; an entry's own progress stays in the entry, whose body remains an editable note. The log records what happened in the orchestration, not documentation: owner decisions still go in a repository's decision register ([decision](#track-an-orchestrators-commitments-not-documentation)). Resuming a session is the "where am I" summary: besides its unfinished entries, fog, and recent versions, it shows the session's most recent log lines and its entries waiting on the human, with no separate command. The CLI's contract only grows for this: new commands and JSON fields, and no existing field or flag changes. The owner decided this from dogfooding ([issue #19](https://github.com/exaby73/or-notes/issues/19)). [overview.md](product/overview.md#workspaces-and-sessions) describes it.

Changed on 2026-11-29: `ornotes session show <name>` prints the same summary as resuming the session, for re-reading it, without recording a resume, changing the harness, or making any instruction pending again. Resuming still starts each agent conversation and follows compaction. This narrows "with no separate command" ([issue #32](https://github.com/exaby73/or-notes/issues/32)).

Changed on 2026-11-29: resuming a session also shows each unfinished and waiting entry's next step, each log line's follow-ups, the open checkpoint's pending items, and the pending friction keys, and a log line can create follow-up entries in the same command ([follow-ups](#turn-promises-in-the-log-into-follow-up-entries), [checkpoints](#run-checkpoints-for-the-agent-and-settle-each-item)). The "checkpoint file" this decision rules out is a file kept beside OR Notes, not a **Checkpoint**, which OR Notes runs itself.

## Manage all project tooling with asdf

Accepted on 2026-11-29. Every tool needed to work on OR Notes comes through asdf, pinned in `.tool-versions` at the repository root: the Rust toolchain, Task, and everything `Taskfile.yml` and the scripts need, including Node.js, which runs `npx skills`, and pnpm for the desktop app. A fresh machine with only asdf, Git, and basic system tools must be able to set up, build, and test the project: `scripts/bootstrap.sh` installs the pinned tools, then `task setup` and `task check` run. [setup.md](development/setup.md) lists each pinned tool and says how.

## Make the CLI as strict as possible for agents

Accepted on 2026-11-29. The `ornotes` CLI is for agents, so it is as strict as possible: wherever it could refuse, require, or record explicitly, it doesn't warn, print a notice, fall back to a default, or silently forgive. A command that would do nothing is refused, an input that names something that doesn't exist is refused, and every consequential change records why. The desktop app is for people, so experience comes first there ([decision](#keep-the-desktop-app-read-only-for-work)). A strictness audit found 46 lenient behaviours, which [issue #26](https://github.com/exaby73/or-notes/issues/26) tracks, and the decisions below settle the ones that needed the owner. This extends standing rule 5 in [Let the orchestrator approve routine changes](#let-the-orchestrator-approve-routine-changes).

## Have agents acknowledge due instructions

Accepted on 2026-11-29. An instruction that comes due is pending for the session until the agent acknowledges it with `ornotes instructions ack <id>`, optionally with a note. While any is pending, the session's writes are refused and the refusal lists them; reads still work. Closing a session is refused until every close instruction that applies to it is acknowledged, so no instruction appears after the session has closed. Reopening a session counts as a start. This changes how the CLI delivers instructions in [Give each session harness-aware instructions](#give-each-session-harness-aware-instructions) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-11-29: a refused close stores the close instructions it was refused over as pending, and these hold only the session's next close and any edit or removal of that instruction, not the session's other writes. The agent can do what they ask, then acknowledge them and close. This narrows "While any is pending, the session's writes are refused" for stored close instructions only. The orchestrator decided it under standing rule 4, from review of [PR #27](https://github.com/exaby73/or-notes/pull/27).

Changed on 2026-11-29: a close instruction can be acknowledged only while it is pending, that is, once a refused close stored it. Acknowledging one right after the session starts, or after a close refused for another reason, is refused with a pointer to `ornotes session close`, so every close instruction is seen at a close before it is acknowledged. The orchestrator accepted it under standing rule 2, from review of [PR #27](https://github.com/exaby73/or-notes/pull/27).

Changed on 2026-11-29: `ornotes instructions ack` takes several instruction IDs in one call, with one shared note. If any named instruction isn't pending, the whole call is refused and acknowledges none. No form acknowledges every pending instruction at once ([issue #31](https://github.com/exaby73/or-notes/issues/31)).

Changed on 2026-11-29: a session write that carries out pending instructions can name them with `--for <instruction>`, and then acknowledges them in the same command, recording what it wrote as the evidence. It passes the pending check only when it names every pending start and write instruction of the session, and a refused write acknowledges none ([issue #34](https://github.com/exaby73/or-notes/issues/34)).

## Enforce the staleness rules agents declare

Accepted on 2026-11-29. Agents declare when their work goes stale, and the CLI enforces their rules: a status can carry a check-within rule (for example `workflow status set question asked --check-within 1d`), and a workspace an idle-after rule for its sessions. Built-in thresholds stay rejected: every rule is the agent's own. `entry list --overdue` lists entries past their rule, a session's writes are refused while it holds an overdue entry until each is moved or touched with a note, and starting or resuming a session is refused while another session is stale until each is closed or kept with a reason. This narrows "OR Notes has no built-in threshold for stale work" in [Let agents define and evolve their own workflows](#let-agents-define-and-evolve-their-own-workflows) and "agents judge which sessions are stale" in [Organise work into resumable orchestration sessions](#organise-work-into-resumable-orchestration-sessions) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-11-29: "Built-in thresholds stay rejected" now holds for staleness rules only: drift, friction, and checkpoints have built-in defaults, which the agent changes only on the user's word ([drift](#refuse-writes-to-an-entry-whose-next-step-has-drifted), [checkpoints](#run-checkpoints-for-the-agent-and-settle-each-item), [friction](#track-friction-and-bring-it-to-the-user)). The owner accepted this narrowing. A pending friction key or checkpoint item now refuses a session's writes before an overdue entry does, and giving an overdue entry a new next step with `ornotes entry next` clears it, as touching it does.

## Require a reason for every consequential change

Accepted on 2026-11-29. A status or a transition can require a reason, and the baseline requires one for every move to `dropped` and for reopening `done`. A reason is also always required to delete an entry, to remove a link, to move an entry or a fog item to another session, to reopen, delete, or restore a session, to dismiss a fog item, to remove an instruction, and for a workflow change that moves entries. Every reason is kept in history: on the entry's version, the workflow change, the session's events, the fog item's events, or the instruction's history ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-11-29: restoring a deleted entry also requires a reason, kept on the version the restore writes, so history records why an entry came back as well as why it left. The orchestrator decided it under standing rule 5, from review of [PR #27](https://github.com/exaby73/or-notes/pull/27).

## Make every write explicit

Accepted on 2026-11-29. Nothing an agent writes depends on a default or on the environment. `entry add` requires `--status`. Every session write requires `--session`; the `ORNOTES_SESSION` environment variable is removed, and the output of every write names the session it acted in. Harness names come from a closed set, `claude-code`, `codex`, and `t3-code`, which grows only on purpose ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

## Gate writes on a current, acknowledged skill

Accepted on 2026-11-29. The CLI refuses writes while its skill isn't in order: missing (unless a current copy is installed in the project), failed to refresh, or about to be downgraded by an older CLI. An older copy installed inside the project also refuses writes. After the CLI refreshes the skill, the agent rereads it and acknowledges that with `ornotes skills ack`, and writes wait until it does; a newer release needs one acknowledgement per version. None of this ever blocks offline use. A build that isn't the installed CLI refuses to run unless `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` point it at other folders. This changes [Install and update the skill from the CLI](#install-and-update-the-skill-from-the-cli) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

## End fog by promoting or dismissing it

Accepted on 2026-11-29. A fog item ends in one of two ways: promoted into an entry, or dismissed with `ornotes fog dismiss <fog> --reason <text>`, which replaces removing it. A dismissed fog item is kept in history, no longer blocks finishing an entry or closing a session, and the CLI always shows it to agents. The desktop app hides dismissed fog by default behind a toggle, in the desktop-app track ([issue #17](https://github.com/exaby73/or-notes/issues/17)). This changes [Borrow wayfinder's map and fog without its workflow](#borrow-wayfinders-map-and-fog-without-its-workflow) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

## Add human notes to entries

Accepted on 2026-11-29. An entry can carry a **Human note**: a separate, versioned field beside the agent's body, written for a person who may know little about the project. It uses ASD-STE100 Simplified Technical English with enough context, in the style of Matt Pocock's Wait What skill: what the entry is, why it needs the human, the options, and the agent's recommendation, in the glossary's terms. The agent's body stays fully self-contained and never relies on the human note. Moving an entry into any status that needs the human, on every path that can do it, is refused unless the same command writes the human note, and while an entry is in such a status, editing its body is refused unless the same command also rewrites the note. Any other entry may get one; agents lean towards a note on larger or more central entries and skip small stepping-stone entries, and write one when a person asks through a deep link. Agents see a human note only when they ask for it: the CLI's normal views leave it out. The desktop app shows it to people, in the desktop-app track ([issue #17](https://github.com/exaby73/or-notes/issues/17)) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-11-29: a new human note must follow a fixed shape. The owner found that real notes read badly in the desktop app: the orchestrator wrote each one as one line, so its bold labels ran together in one paragraph, and the notes left out the concrete ask and how to answer. In the owner's words, a note must say "what's needed from me, why it's needed from me", with context and proper formatting. So every new note is Markdown with these level-2 headings, in this order, each with text under it: `## What this is`, `## What I need from you`, `## Why it needs you`, `## Options`, `## My recommendation`, and `## How to answer`. Other headings and Markdown can go between them. Every path that writes a note refuses one that doesn't follow the shape with the new code `HUMAN_NOTE_INVALID`, names the missing, out-of-order, repeated, or empty headings, shows the template, and changes nothing. Notes stored before this change stay as they are: only new writes are checked. The orchestrator decided it under standing rule 5, as a strictness fix that serves [Make the CLI as strict as possible for agents](#make-the-cli-as-strict-as-possible-for-agents).

## Give every unfinished entry a next step

Accepted on 2026-11-29. Every unfinished **Entry** carries one short **Next step** and who takes it: the agent, a subagent, or the human. `entry add` and `fog promote` require it, and so does every change into an unfinished status; finishing an entry clears it. `ornotes entry next` changes it. `session resume`, `entry list`, and the desktop app show it, so a body that has gone out of date no longer hides what happens next. Reshaping a workflow keeps each moved entry's next step and needs none.

The owner decided this and the four decisions after it on 2026-11-29, after a day of dogfooding OR Notes 0.2.0 in which entry bodies went hours out of date, promises lived only in log lines, a check that nothing had slipped answered "nothing slipped" while things had, and the same shell-quoting error came back several times without being raised. The principle behind all five: OR Notes makes the agent recognise these things and bring them to the user, and doesn't rely on the agent remembering. Each works offline and by rule, as a refusal or a requirement, never a warning ([decision](#make-the-cli-as-strict-as-possible-for-agents)). The owner approved them with the `tracking-health` track, with five smaller changes noted on the decisions they change. They change the CLI's commands and refusals, so the CLI, the core, and the skill go to 0.3.0 together.

## Refuse writes to an entry whose next step has drifted

Accepted on 2026-11-29. Once the **Session log** names an entry a set number of times after its next step last changed, the entry is drifting: every write to it is refused with `ENTRY_DRIFTING`, naming the lines that counted, until the same command changes its next step or finishes it. A log line naming it is refused too, so an agent can't keep talking about an entry without updating it. The default is 3 lines. The agent changes it for a workspace only on the user's word, and the CLI records those words with `--user-said`. This narrows "OR Notes has no built-in threshold for stale work" in [Let agents define and evolve their own workflows](#let-agents-define-and-evolve-their-own-workflows) and "Built-in thresholds stay rejected" in [Enforce the staleness rules agents declare](#enforce-the-staleness-rules-agents-declare): drift has a built-in default, and it applies to existing workspaces once the CLI is updated. Staleness rules still have no default.

## Turn promises in the log into follow-up entries

Accepted on 2026-11-29. A log line that defers, promises, or hands off something creates each thing it promises as a **Follow-up** in the same command: `ornotes log add <text> --follow-up <title>`, repeatable, makes one entry per follow-up, each with its own next step, related to the entries the line names. The line and its follow-ups are written together or not at all, and the log and `session resume` show each line's follow-ups. OR Notes can't read a promise from text, so the skill tells agents to give every such line a follow-up, and each checkpoint raises every new line without one ([decision](#run-checkpoints-for-the-agent-and-settle-each-item)). A follow-up is related to the line's entries, not part of them, so it never blocks finishing them.

## Run checkpoints for the agent and settle each item

Accepted on 2026-11-29. OR Notes runs each **Checkpoint** for the agent instead of asking the agent to check its own work. A checkpoint computes what may have slipped in the session since the last one: overdue and drifting entries, unfinished entries with no next step, entries a log line named but nobody updated, next steps that may be out of date, open fog, log lines that created no follow-up, and one question about friction. Each becomes a pending item, and the session's writes are refused with `CHECKPOINT_PENDING` until the agent settles every item, each named explicitly; no command settles a whole checkpoint at once. Some items settle only by the write that clears them, such as changing a next step. A checkpoint comes due after 10 session writes and at least 20 minutes since the last one was settled, whichever comes later, and `ornotes checkpoint run` opens one at once. "Check that nothing slipped" means running a checkpoint and settling every item, never a bare answer.

The checkpoint replaces the baseline's workspace instruction to list unfinished entries and open fog every 10 writes ([issue #33](https://github.com/exaby73/or-notes/issues/33)). A new workspace's baseline no longer adds it, and the skill tells the agent to remove it from an existing workspace. The defaults change for a workspace only on the user's word, recorded with `--user-said`. This narrows the same two lines as [Refuse writes to an entry whose next step has drifted](#refuse-writes-to-an-entry-whose-next-step-has-drifted), and "CLI updates never change an existing workspace" in [Let agents define and evolve their own workflows](#let-agents-define-and-evolve-their-own-workflows): the checkpoint and its defaults apply to existing workspaces once the CLI is updated, but the CLI still changes no workspace's workflows or instructions.

## Track friction and bring it to the user

Accepted on 2026-11-29. The agent records each piece of **Friction** it meets with `ornotes friction add <kind> --key <key>`: a command that failed and was retried, a command far slower than expected, a warning left unaddressed, a shell-quoting error, a step of the process it had to work around, or a missing tool or flag. The key names the cause, not the instance, so repeats count together, and the kinds are a closed set that grows on purpose. When a key's occurrences in a workspace reach a threshold, 3 by default, it becomes pending and holds the session's writes with `FRICTION_PENDING` until the agent settles it as the user's **Friction policy** allows: surface it to the user with a proposal (the default), fix it or file an issue, or add an instruction for the agent itself. Dismissing it with a reason is always allowed. Only the user's words set a policy, globally or for a workspace, for one kind or every kind, or change the threshold, and the CLI records them with `--user-said`. OR Notes doesn't record the CLI's own refusals as friction, because a refused command changes nothing; that is left for a later decision. This narrows the same two lines as [Refuse writes to an entry whose next step has drifted](#refuse-writes-to-an-entry-whose-next-step-has-drifted).

## Open

- **When the repository goes public:** it must be public before the first release ([decision](#ship-one-bundle-from-github-releases-macos-first)); the timing isn't set.
