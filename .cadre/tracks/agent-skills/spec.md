# Specification: Agent skills for Claude Code, Codex, Antigravity, and Cursor

- Track: `agent-skills`
- Type: `feature`
- Revision: 1
- Status: proposed

## Goal and scope

On 2026-11-29 the owner decided: "I want … the Codex, Claude Code, Gemini/Anti Gravity, and Cursor to be first-party supported for the skills, both for global skills and also per-project skills. And we should be able to actually install the agent we want to install, or all of them, by either asking the agent to do that or, for the global skills, it should be something that is managed within the desktop app." The owner then corrected it: Gemini CLI is deprecated and Antigravity has replaced it, so the supported agents are **Claude Code, Codex, Antigravity, and Cursor**, and no `gemini` entry exists anywhere.

The same day the owner answered the choices this track raised:

1. OR Notes may write into a repository, but only the skill copies someone explicitly asks for with `--project`, and nothing else.
2. Skill acknowledgements stay once per version and content hash, shown on each copy, with no schema change.
3. Harnesses become an open, stored list that agents add to: "Harnesses should be a list that agents can add to, so they can query the list. If their harness is not in there, then they can add it to that list. Any harness can work with it." An unknown `--harness` is still refused, so typos are caught, but its advice leads to one deliberate `ornotes harness add`.
4. The coding agents whose skill folders OR Notes knows are exactly Claude Code, Codex, Antigravity, and Cursor, separate from harnesses: "T3 Code should not be what we should be aware of." T3 Code is just a harness.
5. People can install the skill themselves from the open-source repository, and the README says how, with a shallow `git clone`.
6. The desktop app's "Add a project" page, which PR #22 builds, gains the agent choice instead of being built anew.
7. The version is 0.4.0, the next minor after #38's 0.3.0.

Today the CLI installs the skill only into Claude Code's global folder and only checks per-project copies in `.claude/skills/`. This track makes the four agents first-party for the skill, globally and per project:

- the core holds one table of supported agents and their global and project skill folders, the single place to change them;
- the CLI installs, removes, and reports the skill per agent or for all, globally or into a repository, and its skill gate, refresh, and refusal advice work per agent copy;
- the desktop app's Settings manage each agent's global copy, and its "Add a project" page asks the person which agents to set up and whether globally (recommended) or per project;
- harnesses become a stored list agents can read and add to, with the same strictness as every other write;
- the README says how to install the skill by hand from the repository;
- existing Claude Code copies and existing sessions' harnesses keep working with no action.

Where each agent reads skills is researched, with sources, in [docs/development/agent-skills.md](../../../docs/development/agent-skills.md). This spec relies on it: all four read the same `SKILL.md` format, so one file serves every agent and no agent needs a rule file, `AGENTS.md` entry, or other format instead.

This spec builds on decisions it doesn't reopen: everything in `docs/product-decisions.md`, `docs/product/overview.md`, `GLOSSARY.md`, ADRs 0001 to 0006, and `.cadre/product.md`, `.cadre/tech-stack.md`, and `.cadre/guidelines.md`, except the changes FR-001 records with the owner's approval of this spec. It builds on two open pull requests that must merge into `main` before implementation starts, and doesn't redo them:

- **#22 (`desktop-app`):** the desktop app, its Settings, its skill manager (`SkillManager.svelte`, the `skill_install`, `skill_update`, and `skill_remove` Tauri commands), its "Add a project" page (a copyable prompt asking global or project, with harness, path, and session options), the move of the skill module into `ornotes-core` (`ornotes_core::skill` with `install`, `remove`, and `status_at`), and `ornotes skills remove`.
- **#38 (`tracking-health`):** version 0.3.0, schema version 5, and its error codes and refusal order.

**This is a breaking change.** `skills install` and `skills remove` newly require `--agent` or `--all`, `skills status` JSON changes shape, `SKILL_PROJECT_COPY_OUTDATED`'s details change, `HARNESS_UNKNOWN`'s advice and details change, and builds that aren't the installed CLI need a temporary `HOME`. Under ADR 0004 a breaking change before 1.0 takes a minor version: the CLI, the core, the app, and the skill go to **0.4.0** together. The owner's approval of this spec is that approval.

In scope:

- The docs: Changed notes on the decisions this track changes, ADRs 0007 and 0008, the glossary's new **Coding agent** term and amended **Harness**, the agreement search, a Cadre refresh for `.cadre/guidelines.md` and `.cadre/product.md`, and the README's manual install.
- Schema version 6, its forward-only migration with a backup, and the stored list of known harnesses with `ornotes harness list` and `ornotes harness add`.
- The core's agent table and the per-agent, per-scope install, remove, and status rules the CLI and the app share.
- The CLI's `skills install`, `skills remove`, and `skills status` with `--agent`, `--all`, `--project`, and `--repo`; the skill gate, refresh, and refusal advice per agent copy; isolation of builds that aren't the installed CLI; new error codes; the pinned contract; the skill text; `docs/development/cli.md`.
- The desktop app's per-agent skill Settings, the agent choice on its "Add a project" page, and showing any harness name.

Out of scope:

- Gemini CLI, and any agent beyond the four.
- Writing Cursor rules (`.mdc`), `GEMINI.md`, `AGENTS.md` entries, or any format but `SKILL.md`.
- The desktop app installing a per-project copy itself: project copies are installed by an agent through the CLI.
- Folders OR Notes never writes, such as `.cursor/skills/`, `.agent/skills/`, `~/.codex/skills/`, or Antigravity's legacy and CLI-only folders: the gate neither checks nor refreshes them.
- A per-agent acknowledgement table (see FR-011).
- Removing a harness from the list, or changing a session's stored harness during the migration.

Conventions used below:

- A **coding agent** (CLI `--agent`) is an agent tool OR Notes installs its skill into: `claude-code`, `codex`, `antigravity`, or `cursor`, a closed set in code. A **harness** is the agent tool an orchestrator runs in, named from the stored list of known harnesses (FR-021). The two are independent: `t3-code` is a harness and not a coding agent, and nothing in the skill code knows about any harness.
- A **copy** is one `SKILL.md` OR Notes wrote, with the marker naming the version and content hash, exactly as today's `skill::contents()`. A **global copy** is in an agent's global folder; a **project copy** is in a repository.
- A copy is **current** when its marker names this build's version and content hash, as today.

## Functional Requirements

### Docs and contract

- FR-001: `docs/product-decisions.md` records, dated 2026-11-29 (the day the owner decided) and quoting the owner's words:
  - a Changed note on "Install and update the skill from the CLI": the CLI installs the skill for Claude Code, Codex, Antigravity, and Cursor, globally or into a repository on request; the desktop app manages each agent's global copy; people may also install it by hand from the repository; Gemini CLI isn't supported;
  - a Changed note on "Scope workspaces to repositories and keep data out of them": OR Notes writes into a repository only the skill copies someone explicitly asks for with `--project`, and nothing else;
  - a Changed note on "Gate writes on a current, acknowledged skill": the gate covers every agent's copies, and one acknowledgement per version and content hash covers them all;
  - a Changed note on "Make every write explicit", and one on "Give each session harness-aware instructions": harness names come from a stored list of known harnesses that agents read and add to, not a closed set in code; an unknown name is still refused.

  An agreement search amends every current doc that contradicts them, including `docs/product/overview.md` (the CLI's and the app's skill lines, and harnesses), `GLOSSARY.md` (new **Coding agent** term beside **Harness**, with the difference spelled out; Harness amended to the stored list), and the "What this means for OR Notes" section of `docs/development/agent-skills.md`, which gains links to the decisions. ADR 0006 gets an `Amended on` note. Before implementation starts (see Dependencies), a Cadre refresh, approved by the owner, amends `.cadre/guidelines.md` ("OR Notes writes no files into repositories", "the skill files it installs live in the agent tools' global skill folders", the `NOT_INSTALLED_CLI` rule, and the harness set) and `.cadre/product.md` (the "Files written into repositories" out-of-scope line, its skill line, and harnesses) with a dated note naming the decision, because only Cadre changes `.cadre/`.
- FR-002: ADR 0007, "Coding agents and their skill folders", records the agent table (FR-004), why each folder was chosen over the others the agent reads, the shared project folder and its remove rule (FR-006, FR-009), why acknowledgements stay per version and content hash (FR-011), HOME isolation (FR-014), and the considered options. ADR 0008, "Known harnesses as stored data", records schema version 6 (FR-021), the seed, harness events, and why unknown names are still refused. `docs/adr/README.md` lists both; ADR 0005 gets an `Amended on` note pointing at ADR 0008.
- FR-003: The workspace version becomes 0.4.0, so the CLI, the core, the app, and the skill marker all name it. The pull request lists every breaking change: `--agent` or `--all` required on `skills install` and `skills remove`, the `skills status` JSON shape, the `SKILL_PROJECT_COPY_OUTDATED` and `HARNESS_UNKNOWN` details, new error codes, and HOME isolation for builds that aren't the installed CLI.

### The core

- FR-004: A new core module holds the closed set of coding agents, `AGENTS`, as one table, the only place their folders are named. Each row gives the agent's name, its display name, its global skill folder, and its project skill folder relative to the repository root. The copy lives at `<folder>/ornotes/SKILL.md`:

  | Agent | Display name | Global folder | Project folder |
  | --- | --- | --- | --- |
  | `claude-code` | Claude Code | `$CLAUDE_CONFIG_DIR/skills` when set and non-empty, else `$HOME/.claude/skills` | `.claude/skills` |
  | `codex` | Codex | `$HOME/.agents/skills` | `.agents/skills` |
  | `antigravity` | Antigravity | `$HOME/.gemini/config/skills` | `.agents/skills` |
  | `cursor` | Cursor | `$HOME/.cursor/skills` | `.agents/skills` |

  Every agent gets the same bytes. A global folder that can't be resolved (no `HOME`, or for Claude Code neither variable) is refused with `IO`, naming the variable to set.
- FR-005: `AGENTS` is independent of harnesses: a harness is where the orchestrator runs and a coding agent is where the skill is installed. No skill code reads the harness list or a session's harness, and no agent is derived from a harness. An unknown agent name is refused with `AGENT_UNKNOWN`, listing `AGENTS` in `details.agents`.
- FR-006: Global folders are never shared between agents. The project folder `.agents/skills` is shared by `codex`, `antigravity`, and `cursor`: one project copy there serves all three. The core maps every copy path to the agents it serves, and every output that names a copy names those agents.
- FR-007: The core's install, remove, and status take an agent and a scope (global, or project with a repository root), so the CLI and the app share every rule (`core-invariant-guards`). Install writes atomically (a temporary file renamed into place) and refuses: a copy newer than this build (`SKILL_NEWER_THAN_CLI`, never a downgrade); a skill folder or file that is a symbolic link (`IO`); and a copy that is already current (`NO_CHANGE`). Remove deletes the copy and its `ornotes` folder once empty, refuses a symbolic link (`IO`), and refuses with `NO_CHANGE` when no copy is there.

### The CLI

- FR-008: `ornotes skills install (--agent <name>... | --all) [--project [--repo <path>]]`. `--agent` repeats; `--all` means every agent in `AGENTS`; giving neither or both is a usage error (exit 2). `--repo` without `--project` is a usage error.
  - Without `--project` it installs each named agent's global copy.
  - With `--project` it installs into the repository: the root of the worktree around the current folder, or around `--repo`. Outside a Git repository it's refused with `NOT_IN_REPOSITORY`, whose message says to run it from inside the repository or to pass `--repo <path>`. Each distinct project path is written once, so `--agent codex --agent cursor --project` writes one file.
  - Each target that is already current is reported as already current and left alone; the command is refused with `NO_CHANGE` only when every target is already current. A target newer than this build refuses the whole command with `SKILL_NEWER_THAN_CLI` before anything is written.
  - The output names each copy written or already current, with its path and the agents it serves. A project install also says, in text and in JSON `next_steps`, to commit those files and to run the same command again after each CLI upgrade. JSON: `{version, content_hash, scope, root, copies: [{path, agents, result: "written" | "already_current"}], next_steps}`, with `root` null for a global install.
- FR-009: `ornotes skills remove (--agent <name>... | --all) [--project [--repo <path>]]` removes the named copies, with the same flag rules and `NOT_IN_REPOSITORY` as FR-008. It's refused with `NO_CHANGE` when none of the named copies exists. Removing a shared project copy (FR-006) while an agent it also serves isn't named is refused with `SKILL_FOLDER_SHARED`, listing the other agents in `details.agents` and quoting the exact command that names them all; `--all` never hits it.
- FR-010: `ornotes skills status` reports every agent's global copy (agent, path, installed, version, content hash, state `current`, `outdated`, `newer`, `unreadable`, or `missing`, and `acknowledged`), and, inside a Git repository, every project copy of the worktree around the current folder and of the main worktree: path, agents served, version, content hash, state, and `acknowledged`. JSON: `{cli_version, content_hash, acknowledged, global: [...], project: {root, copies: [...]} | null}`. The text names, for each copy that isn't current, the exact command that fixes it.
- FR-011: Acknowledgements stay one per version and content hash (ADR 0006), as the owner decided: every copy is byte-identical, and an acknowledgement records that the agent reread the skill's text, not a file. No acknowledgement schema changes. Each copy in `skills status`, and in the app, reports `acknowledged`: true when the copy is current and this version and content hash are acknowledged.
- FR-012: The installed CLI, or a build run against temporary folders, refreshes every agent's existing global copy that is out of date, as it refreshes Claude Code's today: it never creates a copy, never overwrites a newer one, and never touches a project copy, because project copies are files the person commits. One notice names each copy it refreshed, says to reread the skill and run `ornotes skills ack`, and says that Cursor picks the change up only after a restart and the Antigravity CLI after `/skills reload` ([agent-skills.md](../../../docs/development/agent-skills.md)).
- FR-013: The skill gate, in order:
  - `SKILL_MISSING` when no agent has a global copy and no current project copy exists in the worktree around the current folder or the main worktree. The advice quotes one `ornotes skills install --agent <agent>` per agent in `AGENTS` and says to run the one for the agent you run in, then read the skill and run `ornotes skills ack`; `details.agents` lists them.
  - `SKILL_REFRESH_FAILED` naming each copy whose refresh failed, with its cause.
  - `SKILL_NEWER_THAN_CLI` for any global or project copy newer than this build.
  - `SKILL_PROJECT_COPY_OUTDATED` when any project copy in `.claude/skills/` or `.agents/skills/` of either worktree root isn't current. `details.copies` lists each as `{path, agents, root}`, and `details.paths` keeps today's list of paths. The advice quotes, per root, `ornotes skills install --project --repo <root> --agent <agent>...` naming the agents the outdated copies serve, and the alternative `ornotes skills remove --project --repo <root> --agent <agent>...`. Following the install advice makes the refused write succeed after `ornotes skills ack` (tested by running the extracted commands, `actionable-refusals`).
  - `skills install`, `skills remove`, and `skills status` always pass the gate, so the commands its advice names are never blocked by it; `skills ack` needs a current copy, as today.
- FR-014: A build that isn't the installed CLI refuses every command with `NOT_INSTALLED_CLI` unless `ORNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and `HOME` are all set and non-empty and `HOME` isn't the account's home folder from the user database, so such a build can't write into the real Codex, Antigravity, or Cursor folders either. The message names all three and `task install`. The CLI's test support sets `HOME` to a temporary folder for every test.
- FR-015: `skills install`, `skills remove`, and `skills status` are classified as skills commands in `Command::kind()`, `harness list` as a read, and `harness add` as a write. New error codes `AGENT_UNKNOWN`, `NOT_IN_REPOSITORY`, and `SKILL_FOLDER_SHARED` sit in `ErrorCode::ALL` between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`, so `skill_text.rs` fails when the skill leaves one out.
- FR-016: The skill's "The skill itself" section describes per-agent and per-project installs, removal, status, the shared project folder, that project copies are committed and reinstalled after each CLI upgrade, manual installs from the repository, and isolation; the error table gains the three new codes and rewrites `SKILL_MISSING`, `SKILL_PROJECT_COPY_OUTDATED`, and `HARNESS_UNKNOWN` to the new advice. The start steps still settle the skill first, then check the harness list (FR-024). The pinned contract (`contract.rs` and its tests) lists the new commands, flags, JSON fields, and codes. `docs/development/cli.md` describes trying per-agent installs against a temporary `HOME`.

### The desktop app

- FR-017: Settings lists one row per agent in `AGENTS`, in table order: its display name, global path, installed version, state (current, out of date, newer, missing), and whether it's acknowledged. Each row offers Install when missing, Update when out of date, and Remove (after a confirmation) when installed; a newer copy offers only Remove and says to update OR Notes. An "Install for all" action installs every agent whose copy is missing or out of date and reports any it skipped and why. After an install or update the app says agents reread the skill and run `ornotes skills ack` before their next write, as it does today. The app calls the core's rules (FR-007), not the CLI.
- FR-018: The skill Tauri commands take an agent from `AGENTS` instead of a harness, and refuse any other name with `AGENT_UNKNOWN`. They remain the app's only writing commands besides versions and updates; the app never installs, updates, or removes a project copy, and never writes into a repository.
- FR-019: The "Add a project" page PR #22 builds (a copyable prompt asking global or project, with harness, path, and session options) gains an agent choice: one, several, or all of the four coding agents, at least one. The owner confirmed this shape. Its existing global-or-project choice keeps global marked recommended. Then:
  - Global: on confirming, the app installs each chosen agent's global copy itself (FR-017's rules, reporting any already current or newer), and the prompt carries on as #22's page builds it, asking the agent to read the OR Notes skill and follow its start steps.
  - Per project: the app installs nothing; the prompt adds the exact `ornotes skills install --project --agent <agent>...` command for the chosen agents, run in the repository, and asks the agent to commit the files it names before following the skill's start steps.
  The page's harness option offers the stored harness list (FR-021) and keeps a free name, which the prompt tells the agent to add with `ornotes harness add` if it's missing. The prompt's commands come from the same agent table as the CLI's, and a component test pins them for one agent, several, and all, globally and per project.

### Migration

- FR-020: Existing installs keep working with no action: Claude Code's global copy stays at `$CLAUDE_CONFIG_DIR/skills/ornotes/SKILL.md` or `~/.claude/skills/ornotes/SKILL.md`; acknowledgements already recorded stay valid, since the acknowledgement table doesn't change; and an existing `.claude/skills/ornotes/SKILL.md` project copy is recognised as Claude Code's project copy and checked as today. The first run of the new version refreshes Claude Code's global copy like any upgrade (FR-012), and installs nothing for an agent that had no copy. Existing sessions keep their stored harness.

### Known harnesses

- FR-021: Schema version 6 is one forward-only migration after #38's version 5, backing an existing database up first (`ornotes.db.backup-v5-<time>`), as ADR 0002 requires. It adds `harnesses` (name, unique, added time) and `harness_events` (harness, kind `added`, reason or null, acting session or null, time), and seeds `harnesses` with exactly `claude-code`, `codex`, `t3-code`, `antigravity`, and `cursor`, with one `added` event each whose reason says it was seeded. It changes no session's stored harness. The known-harness list is machine-wide, beside global instructions, and belongs to no workspace.
- FR-022: `ornotes harness list` prints every known harness with when it was added, oldest first; JSON `{harnesses: [{name, added_at}]}`. It is a read and needs no workspace.
- FR-023: `ornotes harness add <name> [--reason <text>] [--session <name>]` adds a harness and records an `added` event in the same transaction. The name is validated as other names are (lowercase letters, digits, and hyphens, at most 63 characters; `INVALID_NAME`); a name already in the list is refused with `NO_CHANGE`; a blank `--reason` is refused with `INVALID_INPUT`. `--session` records the acting session as the event's actor and makes it a session write, as `instructions add --layer global --session` is today. It's refused by nothing but the skill gate otherwise, so an agent can add its harness before it has a session.
- FR-024: Every command that takes `--harness` (`session start`, `session resume`, `instructions --harness`, `instructions add --layer harness`, and any other) validates the name against the stored list, not a constant. An unknown name is still refused with `HARNESS_UNKNOWN`, listing the known harnesses in `details.harnesses`; its advice says to check `ornotes harness list` for the right spelling and, if the harness is genuinely new, to run `ornotes harness add <the name given>` and retry. Following that advice makes the refused command succeed (tested by running the extracted commands). A session whose stored harness isn't in the list resumes only with `--harness`, as today. The skill's start steps say: run `ornotes harness list`, add your harness with `ornotes harness add <name>` if it's missing, then start or resume the session.
- FR-025: The desktop app shows any harness name: a known display name for the five seeded harnesses and the stored name for any other, never an error or a blank.

### Manual install from the repository

- FR-026: The repository gains a root `README.md` (none exists on `main`, #22, or #38 today; if one has landed by Phase 1, the section is added to it) with a short description of OR Notes and a section on installing the skill by hand from the repository, with exact commands:
  - a shallow, sparse clone: `git clone --depth 1 --filter=blob:none --sparse https://github.com/Hexsis-LLC/or-notes.git`, then `git -C or-notes sparse-checkout set skills/ornotes`, with `--branch v<version>` to match the installed CLI once release tags exist;
  - copying `or-notes/skills/ornotes/SKILL.md` to `<folder>/ornotes/SKILL.md` for each agent's global or project folder, from the table in FR-004, in one copyable block per agent;
  - that the CLI checks a version and content-hash marker the repository's file doesn't carry. The installed CLI stamps a global copy with it on its next run, after which the agent rereads the skill and runs `ornotes skills ack`. A project copy without the marker refuses writes with `SKILL_PROJECT_COPY_OUTDATED`, so per project `ornotes skills install --project` is the way that works.
  The URL is `https://github.com/Hexsis-LLC/or-notes`, which the repository's planned rename to `orc-notes` will change. A test checks the README names each agent's global and project folder from the agent table, so a table change fails it.

## Non-Functional Requirements

- NFR-001: Nothing in this track reads the network; no refusal blocks offline use (ADR 0006).
- NFR-002: OR Notes writes into a repository only on `skills install --project` and deletes there only on `skills remove --project`; no refresh, gate, status, or app action writes there. A test checks that a write refused with `SKILL_PROJECT_COPY_OUTDATED` leaves the project copy's bytes unchanged.
- NFR-003: Copies are written atomically and never through a symbolic link, as today's `skill::write`.
- NFR-004: The skill gate reads at most four global and four project files per command; `task bench` stays under 50 ms per read and 100 ms per write on 1,000 entries.
- NFR-005: Every CLI test runs with `ORNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, `HOME`, and `PATH` set to temporary folders, so no test touches the real data, skill folders, or `~/.local/bin`.
- NFR-006: Tests are Given/When/Then with the `gwt-tester` skill and assert only what their names say (`docs/development/writing-tests.md`).

## Acceptance Criteria

- AC-001 (FR-001, FR-002): The register, overview, glossary, ADR 0006's note, ADR 0007, and `docs/adr/README.md` agree with this spec; every relative link and anchor resolves; the agreement search names every doc that mentions per-project skill copies or the skill's folders and whether it agrees, was amended, or got a note.
- AC-002 (FR-004, FR-006): Given a temporary `HOME` and `CLAUDE_CONFIG_DIR`, when `skills install --all` runs, then exactly four global copies exist at the table's paths, each with the version and content-hash marker.
- AC-003 (FR-008): Given a temporary Git repository, when `skills install --project --agent claude-code --agent codex` runs inside it, then `.claude/skills/ornotes/SKILL.md` and `.agents/skills/ornotes/SKILL.md` exist with the marker, and the output says to commit them and rerun after each CLI upgrade.
- AC-004 (FR-008): Given a folder outside any Git repository, when `skills install --project --agent codex` runs, then it is refused with `NOT_IN_REPOSITORY` and writes nothing; with `--repo <repository>` it succeeds.
- AC-005 (FR-007, FR-008): Given a copy whose marker names a newer version, when `skills install` targets it, then it is refused with `SKILL_NEWER_THAN_CLI` and no file changes; given every target already current, it is refused with `NO_CHANGE`.
- AC-006 (FR-009): Given a project copy in `.agents/skills`, when `skills remove --project --agent codex` runs, then it is refused with `SKILL_FOLDER_SHARED` and the copy remains; running the command the refusal quotes removes it.
- AC-007 (FR-013): Given an outdated project copy, when a write is refused with `SKILL_PROJECT_COPY_OUTDATED`, then running the install command it quotes, then `skills ack`, lets the same write succeed.
- AC-008 (FR-010, FR-011): Given global copies for two agents and a project copy, when `skills status --json` runs, then it lists all four global rows and the project copy with their states, agents, and `acknowledged`.
- AC-009 (FR-012): Given out-of-date global copies for Codex and Cursor and none for Antigravity, when the installed CLI runs any command, then both are refreshed, no Antigravity copy is created, no project copy changes, and one notice names both.
- AC-010 (FR-014): Given a build that isn't the installed CLI with `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` set but `HOME` equal to the account's home, when any command runs, then it is refused with `NOT_INSTALLED_CLI`.
- AC-011 (FR-005, FR-015): `skills install --agent gemini` and `skills install --agent t3-code` are refused with `AGENT_UNKNOWN` listing the four agents; the skill text test covers the three new codes.
- AC-012 (FR-017, FR-018): A component test shows one row per agent with its state and the actions FR-017 names; a Tauri command test refuses a name that isn't an agent with `AGENT_UNKNOWN`; no view offers to install a project copy.
- AC-013 (FR-019): Component tests show the "Add a project" page offering one, several, or all agents beside its global-or-project choice, global marked recommended; a global choice calls the install command for each chosen agent; a per-project choice installs nothing and shows the exact CLI command for the chosen agents.
- AC-014 (FR-020): Given a Claude Code global copy and an acknowledgement written by the previous version, when the new version runs, then the copy is refreshed in place, no copy is created for another agent, and after `skills ack` writes succeed.
- AC-015 (NFR-004, NFR-005): `task check` and `task bench` pass on the merged tree.
- AC-016 (FR-021): Given a version-5 database with sessions in `claude-code` and an unlisted legacy harness, when the new version opens it, then a backup exists, `harness list` shows exactly the five seeded names, and every session's stored harness is unchanged.
- AC-017 (FR-023, FR-024): Given `session start S --harness opencode` refused with `HARNESS_UNKNOWN`, when the agent runs the `ornotes harness add opencode` the advice quotes and retries, then the session starts; `harness add opencode` again is refused with `NO_CHANGE`; `harness add Bad_Name` is refused with `INVALID_NAME`; each refusal leaves no harness or event.
- AC-018 (FR-025): A component test shows a seeded harness's display name and an added harness's stored name.
- AC-019 (FR-026): The README's commands, run against a temporary `HOME` and a scratch repository, produce a copy at each agent's folders; the README test fails when the agent table changes a folder the README doesn't name.

## Dependencies

No Cadre track dependency is declared, because the `desktop-app` and `tracking-health` tracks live on unmerged branches (PRs #22 and #38) and don't exist in `main`'s Cadre state yet. Implementation starts only after both pull requests merge into `main`, and after a Cadre refresh, approved by the owner and run while no Cadre worker is running, amends `.cadre/guidelines.md` and `.cadre/product.md` as FR-001 says; Phase 1 checks both first. If either is still open when the owner wants to start, the owner decides whether to wait or to drop the desktop phases into a successor track.

## Additional Information

- Research and sources: [docs/development/agent-skills.md](../../../docs/development/agent-skills.md). Unconfirmed points there (whether `CLAUDE_CONFIG_DIR` moves Claude Code's skills, Codex's old `~/.codex/skills`, Antigravity reading `~/.agents/skills`) don't affect the chosen folders: each chosen folder is one the vendor's own docs list.
- Why each global folder: Claude Code's only documented one; Codex's only documented user folder; Antigravity's folder shared by its App, IDE, and CLI; Cursor's own `~/.cursor/skills/` rather than `~/.agents/skills/`, so removing Cursor's global copy never removes Codex's.
- Why the project folder for Cursor is `.agents/skills`: Codex and Antigravity read only that folder, so it holds a copy whenever either is set up; sharing it with Cursor means one fewer committed file.
- **Risk: Cursor may show two OR Notes skills.** Cursor also reads `~/.claude/skills/` and `.claude/skills/`, so with Claude Code installed too, Cursor sees two identical `ornotes` skills; what it does with them isn't documented. Accepted: the copies are identical, and the owner can revisit if dogfooding shows a problem.
- **Risk: Claude Code prefers a global copy over a project copy** of the same name, so in Claude Code a current global copy hides a project copy. Both are current under the gate, so it reads the same text.
- The skill is about 37 KB, over the Agent Skills spec's 5,000-token advice; shrinking it is out of scope.
- The owner's answers of 2026-11-29 settle every choice the first draft raised: repository writes only with `--project`, one acknowledgement per version, harnesses as a stored list, agents separate from harnesses, the README's manual install, extending #22's "Add a project" page, and 0.4.0.
- Release tags (`v<version>`) may not exist yet; FR-026's `--branch` advice applies once they do, and the README says so.

## Dependent-track impact

- `desktop-app` (PR #22): its skill manager and Tauri commands change from a harness to an agent; its "Add a project" page gains the agent choice; its harness display handles any name; its spec's FR-022 (manage the skill) gets a note when this track's docs land.
- `tracking-health` (PR #38): this track's schema version 6 follows its version 5, and the version goes from 0.3.0 to 0.4.0.

## Approval

Pending owner approval.
