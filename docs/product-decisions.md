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


Changed on 2026-11-29: the stack is unchanged by the rename to Orc Notes; the app's bundle identifier becomes `com.hexsis.orcnotes` ([decision](#rename-or-notes-to-orc-notes)). Releases are built with GitHub Actions and installed with Homebrew ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).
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

## Organise work into resumable orchestration sessions

Accepted on 2026-11-28. Every **Entry** belongs to one **Session**, an orchestration session that any agent can resume, so one orchestrator's work is never confused with another's. A session closes only when an agent deliberately closes it, and not while it holds any **Fog items** or unfinished entries, those in a status outside the done group. Before closing, an agent moves each unfinished entry to another session or abandons it by moving it to a done-group status such as "dropped", and turns each fog item into an entry, moves it to another session, or removes it. A fog item moves with the entry it's attached to; moved to another session on its own, it goes to that session's top level or to an entry there that the agent names. Agents judge which sessions are stale; the skill tells an agent to look for them when a new agent conversation starts and to ask the user whether to clean them up. Cleaning up closes a session, which stays readable and can be reopened; deleting one is a separate command.

Changed on 2026-11-29: each session also keeps a **Session log**, and resuming a session shows where it stands, including its most recent log lines and the entries waiting on the human ([decision](#keep-the-orchestrators-log-in-or-notes)).

Changed on 2026-11-29: a fog item is now dismissed with a reason instead of removed ([decision](#end-fog-by-promoting-or-dismissing-it)); stale sessions follow the idle-after rule an agent declares for the workspace ([decision](#enforce-the-staleness-rules-agents-declare)); and reopening, deleting, and restoring a session each need a reason ([decision](#require-a-reason-for-every-consequential-change)).

## Version every change to an entry

Accepted on 2026-11-28. An entry's body is Markdown that agents rewrite freely, and every change to an entry is kept as a **Version**, so agents can read any past version, compare two, and ask what changed since a point. A deleted entry is hidden, kept in history, and restorable. The history is stored in SQLite ([ADR 0001](adr/0001-sqlite-for-workspace-data-and-history.md)); agents never handle versions or storage directly.

Changed on 2026-11-29: every version can carry the reason for its change ([decision](#require-a-reason-for-every-consequential-change)), an entry can carry a versioned human note ([decision](#add-human-notes-to-entries)), and only a finished entry with no live children, unfinished dependents, or open fog can be deleted ([decision](#make-the-cli-as-strict-as-possible-for-agents)).

## Borrow wayfinder's map and fog without its workflow

Accepted on 2026-11-28. Entries link as "part of", "blocked by", and "related to". Any entry with children is a **Map**, a session's top-level entries and fog form that session's map, and the **workspace map** combines every session's map. A map can hold **Fog items**, known unknowns not yet turned into entries. Like every entry, every fog item belongs to one session, and it attaches either to an entry with children or to its session's top level. This borrows the idea of wayfinder's map and fog of war and nothing else: no ticket types, steps, or process, so an agent can work the wayfinder way or any other.

Changed on 2026-11-29: any entry can hold fog items, not only an entry with children. An entry with fog shows as a small map of its own, and the fog sits beside it until an agent promotes it into a child entry of that entry. Everything else about fog stays: it belongs to a session, moves with its entry, blocks closing its session, and, moved to another session on its own, goes to that session's top level or to an entry there that the agent names. The owner decided this from dogfooding ([issue #10](https://github.com/exaby73/or-notes/issues/10)).

Changed on 2026-11-29: an entry can't be finished while it holds fog items ([decision](#refuse-to-finish-an-entry-that-holds-fog)).

Changed on 2026-11-29: a fog item ends by promotion or by dismissal with a reason, never by removal ([decision](#end-fog-by-promoting-or-dismissing-it)).

## Give agents a CLI and nothing else

Accepted on 2026-11-28. Agents use OR Notes only through the `ornotes` CLI, which prints readable text by default and JSON on request. v1 has no MCP server. The CLI keeps no state between calls and never needs the desktop app running. Its settings, including the update-check switch it shares with the desktop app, and the time of its last update check live in the app-data folder.


Changed on 2026-11-29: the CLI becomes `orcnotes` when the rename lands ([decision](#rename-or-notes-to-orc-notes)).

Changed on 2026-11-29: the CLI no longer checks for updates itself. The desktop app checks, at most once a day, and the CLI reads the app's last check from the shared settings file; `orcnotes update` hands off to the app ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)). This narrows "the time of its last update check" above.
## Keep the desktop app read-only for work

Accepted on 2026-11-28. In v1 the desktop app shows, live, what orchestrators are tracking, and lets people copy links; it changes no session or entry and sends no notifications. It may manage OR Notes itself: its skill, the CLI and app versions, and updates. This may change in a later version.

## Install and update the skill from the CLI

Accepted on 2026-11-28. The CLI writes the OR Notes skill into the global skill folders of Claude Code and Codex, refreshes it after the CLI is upgraded, and warns when a copy installed inside a project is older. The skill is also published from this repository, for anyone who installs it per project.

Changed on 2026-11-29: the CLI no longer warns. It refuses writes while the skill is missing, failed to refresh, would be downgraded, or is older inside the project, and after a refresh it waits for `ornotes skills ack` ([decision](#gate-writes-on-a-current-acknowledged-skill)).


Changed on 2026-11-29: the skill becomes `orcnotes`, installed into an `orcnotes` folder, when the rename lands, and the CLI refuses while an old `ornotes` copy is left ([decision](#rename-or-notes-to-orc-notes)).
## Ship one bundle from GitHub Releases, macOS first

Accepted on 2026-11-28. Each release is one bundle at one version: the desktop app, the CLI it puts on the user's PATH, and the skill. It updates from GitHub Releases, through the app's updater or `ornotes update`, after a check at most once a day. The first release is for macOS, and v1 has no install without the app. The repository must be public before the first release, so the updater can reach its releases.

Changed on 2026-11-29: a newer release found by the update check needs one acknowledgement per version, instead of a notice ([decision](#gate-writes-on-a-current-acknowledged-skill)).


Changed on 2026-11-29: the bundle installs only through the Homebrew cask `orc-notes` from the Hexsis tap, which puts the CLI on the user's PATH by linking it from inside the app; releases are unsigned for now; and `orcnotes update` hands off to the app's updater ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).
## License OR Notes under MIT

Accepted on 2026-11-28. OR Notes is released under the MIT licence, whose text is in [LICENSE](../LICENSE).

## Host OR Notes on GitHub

Accepted on 2026-11-27. The owner hosts OR Notes at [github.com/exaby73/or-notes](https://github.com/exaby73/or-notes), private until the first release. The repository must be public before that release ([decision](#ship-one-bundle-from-github-releases-macos-first)). This narrows "Its source is public" in [Keep OR Notes offline-only and open source](#keep-or-notes-offline-only-and-open-source): the source becomes public by the first release. When it goes public, and whether the issue tracker moves to GitHub Issues, are still [open](#open).

Changed on 2026-11-29: the issue tracker moved to this repository's GitHub Issues ([decision](#track-issues-in-github-issues)). Only when the repository goes public is still open.


Changed on 2026-11-29: the repository becomes `Hexsis-LLC/orc-notes` with the rename ([decision](#rename-or-notes-to-orc-notes)), and the owner makes it public before the first release, after checking its history for secrets ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)).
## Track issues in GitHub Issues

Accepted on 2026-11-29. Issues live in GitHub Issues at [exaby73/or-notes](https://github.com/exaby73/or-notes/issues), not in local markdown under `.scratch/`. Agents file, triage, and close them with the `gh` CLI, using the triage labels in [triage-labels.md](agents/triage-labels.md). [issue-tracker.md](agents/issue-tracker.md) says how.


Changed on 2026-11-29: the issues move with the repository to `Hexsis-LLC/orc-notes` when the rename lands ([decision](#rename-or-notes-to-orc-notes)).
## Give each session harness-aware instructions

Accepted on 2026-11-29. Each **Session** records the **Harness** its agent runs in, such as T3 Code, Claude Code, or Codex. Besides each workspace's instructions, the user's machine holds **global instructions**, for every session, and **harness instructions**, for every session in one harness, in the same local SQLite database. Each instruction has a cadence: on session start or resume, every N writes, or on session close. The CLI adds the instructions that are due to its normal output, so the agent can't miss them. They hold chores that don't belong in a repository rule; the owner's example is unlinking merged pull requests from the thread in T3 Code. This extends the workspace instructions in [Let agents define and evolve their own workflows](#let-agents-define-and-evolve-their-own-workflows) and keeps OR Notes out of repositories ([decision](#scope-workspaces-to-repositories-and-keep-data-out-of-them)). [overview.md](product/overview.md#instructions) describes them.

Changed on 2026-11-29: due instructions are pending until the agent acknowledges each one ([decision](#have-agents-acknowledge-due-instructions)), and harness names come from a closed set ([decision](#make-every-write-explicit)).

## Build a CLI proof of concept and dogfood it

Accepted on 2026-11-29. The first build is a proof of concept: the `ornotes` CLI and its skill for Claude Code. The desktop app follows in the next track. From then on, the orchestrator tracks its own work on OR Notes in OR Notes. It records the friction, bugs, missing features, and instructions the owner keeps repeating, and turns them into improvements. Each finding becomes a GitHub issue labelled `dogfood` ([decision](#track-issues-in-github-issues)), and the orchestrator may approve the ones that serve existing decisions ([decision](#let-the-orchestrator-approve-routine-changes)). The proof of concept isn't a release: v1 still ships as one bundle with the desktop app ([decision](#ship-one-bundle-from-github-releases-macos-first)), and its skill still installs for Claude Code and Codex ([decision](#install-and-update-the-skill-from-the-cli)).

## Refuse to finish an entry that holds fog

Accepted on 2026-11-29. An entry can't be finished while it holds open **Fog items**: OR Notes refuses any change that would put an entry holding fog into a done-group status, whether it moves the entry or reshapes its workflow, the same way it refuses to close a session that holds fog. The refusal names each fog item and says to promote, move, or remove it. Because a finished entry can't hold fog, fog can't be attached to one either. This adds to [Borrow wayfinder's map and fog without its workflow](#borrow-wayfinders-map-and-fog-without-its-workflow). The owner decided this after fog sat unresolved for hours on an entry marked done while dogfooding ([issue #20](https://github.com/exaby73/or-notes/issues/20)).

Changed on 2026-11-29: only open fog counts, and the refusal says to promote, move, or dismiss each fog item, since removing fog is replaced by dismissing it ([decision](#end-fog-by-promoting-or-dismissing-it)). Finishing an entry is also refused while it is blocked by an unfinished entry or has unfinished children ([decision](#make-the-cli-as-strict-as-possible-for-agents)).

## Keep the orchestrator's log in OR Notes

Accepted on 2026-11-29. OR Notes is meant to be an orchestrator's only log, so an orchestrator keeps no checkpoint file beside it, such as notes in `.scratch/` kept to survive compaction. Each **Session** keeps a **Session log**: a chronological, append-only journal whose lines each have their text, time, and session, and can name related entries. It holds decisions, approvals, merges, and other events that aren't one entry's state; an entry's own progress stays in the entry, whose body remains an editable note. The log records what happened in the orchestration, not documentation: owner decisions still go in a repository's decision register ([decision](#track-an-orchestrators-commitments-not-documentation)). Resuming a session is the "where am I" summary: besides its unfinished entries, fog, and recent versions, it shows the session's most recent log lines and its entries waiting on the human, with no separate command. The CLI's contract only grows for this: new commands and JSON fields, and no existing field or flag changes. The owner decided this from dogfooding ([issue #19](https://github.com/exaby73/or-notes/issues/19)). [overview.md](product/overview.md#workspaces-and-sessions) describes it.

## Manage all project tooling with asdf

Accepted on 2026-11-29. Every tool needed to work on OR Notes comes through asdf, pinned in `.tool-versions` at the repository root: the Rust toolchain, Task, and everything `Taskfile.yml` and the scripts need, including Node.js, which runs `npx skills`, and pnpm for the desktop app. A fresh machine with only asdf, Git, and basic system tools must be able to set up, build, and test the project: `scripts/bootstrap.sh` installs the pinned tools, then `task setup` and `task check` run. [setup.md](development/setup.md) lists each pinned tool and says how.

## Make the CLI as strict as possible for agents

Accepted on 2026-11-29. The `ornotes` CLI is for agents, so it is as strict as possible: wherever it could refuse, require, or record explicitly, it doesn't warn, print a notice, fall back to a default, or silently forgive. A command that would do nothing is refused, an input that names something that doesn't exist is refused, and every consequential change records why. The desktop app is for people, so experience comes first there ([decision](#keep-the-desktop-app-read-only-for-work)). A strictness audit found 46 lenient behaviours, which [issue #26](https://github.com/exaby73/or-notes/issues/26) tracks, and the decisions below settle the ones that needed the owner. This extends standing rule 5 in [Let the orchestrator approve routine changes](#let-the-orchestrator-approve-routine-changes).

## Have agents acknowledge due instructions

Accepted on 2026-11-29. An instruction that comes due is pending for the session until the agent acknowledges it with `ornotes instructions ack <id>`, optionally with a note. While any is pending, the session's writes are refused and the refusal lists them; reads still work. Closing a session is refused until every close instruction that applies to it is acknowledged, so no instruction appears after the session has closed. Reopening a session counts as a start. This changes how the CLI delivers instructions in [Give each session harness-aware instructions](#give-each-session-harness-aware-instructions) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

Changed on 2026-11-29: a refused close stores the close instructions it was refused over as pending, and these hold only the session's next close and any edit or removal of that instruction, not the session's other writes. The agent can do what they ask, then acknowledge them and close. This narrows "While any is pending, the session's writes are refused" for stored close instructions only. The orchestrator decided it under standing rule 4, from review of [PR #27](https://github.com/exaby73/or-notes/pull/27).

Changed on 2026-11-29: a close instruction can be acknowledged only while it is pending, that is, once a refused close stored it. Acknowledging one right after the session starts, or after a close refused for another reason, is refused with a pointer to `ornotes session close`, so every close instruction is seen at a close before it is acknowledged. The orchestrator accepted it under standing rule 2, from review of [PR #27](https://github.com/exaby73/or-notes/pull/27).

## Enforce the staleness rules agents declare

Accepted on 2026-11-29. Agents declare when their work goes stale, and the CLI enforces their rules: a status can carry a check-within rule (for example `workflow status set question asked --check-within 1d`), and a workspace an idle-after rule for its sessions. Built-in thresholds stay rejected: every rule is the agent's own. `entry list --overdue` lists entries past their rule, a session's writes are refused while it holds an overdue entry until each is moved or touched with a note, and starting or resuming a session is refused while another session is stale until each is closed or kept with a reason. This narrows "OR Notes has no built-in threshold for stale work" in [Let agents define and evolve their own workflows](#let-agents-define-and-evolve-their-own-workflows) and "agents judge which sessions are stale" in [Organise work into resumable orchestration sessions](#organise-work-into-resumable-orchestration-sessions) ([issue #26](https://github.com/exaby73/or-notes/issues/26)).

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
## Open

- **When the repository goes public:** it must be public before the first release ([decision](#ship-one-bundle-from-github-releases-macos-first)), and the owner makes it public after a check of its history for secrets ([decision](#release-orc-notes-unsigned-through-our-own-homebrew-tap)); the date isn't set.
