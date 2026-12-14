# Specification: Orc Notes skills for Claude Code, Codex, Antigravity, and Grok Build

- Track: `harness-agent-skills`
- Type: `feature`
- Decides experiment: none
- Revision: 3
- Status: proposed

## Goal and scope

Orc Notes ships one skill, `skills/orcnotes/SKILL.md`, which the CLI installs, refreshes, checks, and removes only in Claude Code's user-level skill folder. The owner's decision [Install and update the skill from the CLI](../../../docs/product-decisions.md#install-and-update-the-skill-from-the-cli) names Claude Code and Codex, and the product overview says the CLI writes both, but nothing writes Codex's. Agents in Codex, Antigravity (which replaced Gemini CLI on 2026-06-18), and Grok Build (formerly Cursor, renamed on 2026-11-30) get the skill only by reading Claude Code's copy by hand.

This track gives each of the four harnesses a first-party Orc Notes skill, installed where that harness loads skills by itself, through a CLI that installs, checks, and removes it per harness or for all of them, a desktop Settings that manages the same copies, a skill gate that covers every copy a managed harness can load, and after-compaction guidance in the skill for each harness. Where each harness loads skills comes from [docs/research/agent-skills-per-harness-2026-12-14.md](../../../docs/research/agent-skills-per-harness-2026-12-14.md).

The track is planned on 2026-12-14, on the owner's "Plan it now", and is built only after the tracks now in flight: `agent-friction`, `sync-service` phases 6 and 7, and `wake-triggers-deadlines` (issue #140), each of which changes the skill. It declares no Cadre dependency; phase 1 checks that their pull requests have merged ([Dependencies](#dependencies)).

The owner answered each of the questions in [Questions and the owner's answers](#questions-and-the-owners-answers) on 2026-12-14, accepting every recommendation ([decision](../../../docs/product-decisions.md#install-the-orc-notes-skill-for-each-managed-harness)). Each requirement an answer settles names its question.

In scope:

- The four harnesses Orc Notes manages a skill for, **managed harnesses**: `claude-code`, `codex`, `antigravity`, and `grok-build`.
- The user-level folders Orc Notes writes, the folders it reads to check for other copies, and per-project copies it checks.
- `orcnotes skills install`, `skills status`, and `skills remove` per harness and for all, and the skill gate over every copy.
- Settings in the desktop app managing the user-level copies.
- The skill's text: which harness loads it from where, and what to do after compaction in each.
- The docs that describe any of this, including the overview's claim about Codex.

Out of scope:

- Harness hooks, and any block in `CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, or another instruction or rules file: Orc Notes stays harness-agnostic, and its guardrails work through the CLI alone ([decision](../../../docs/product-decisions.md#recover-an-agents-context-after-compaction-in-any-harness)).
- Writing any file into a repository (Q3).
- Plugins, extensions, or marketplace entries for any harness, and Claude Code's or Antigravity's organisation-managed skill folders.
- Skills for T3 Code itself and for registered harnesses: T3 Code runs Claude Code or Codex, which load their own copies, and a registered harness reads whichever copy its agent finds.
- Windows paths, since Orc Notes ships for macOS and Linux.
- A release: the version bump and the release follow the track's merge under `docs/operations/release.md`.

## Functional Requirements

### Harnesses and folders

- FR-001: The core knows the four managed harnesses and, for each, the user-level folder Orc Notes writes its copy into: `claude-code` into Claude Code's folder, `$CLAUDE_CONFIG_DIR/skills/` when that variable is set and not empty, otherwise `~/.claude/skills/`; `codex`, `antigravity`, and `grok-build` into the shared folder `~/.agents/skills/`, which all three read and `CODEX_HOME` doesn't move (Q2). The copy is always `<folder>/orcnotes/SKILL.md`. One table in the core holds this, and the CLI and the desktop app read it.
- FR-002: A **skill folder** is one of these user-level folders, and it **serves** exactly the managed harnesses FR-001 maps to it: Claude Code's folder serves `claude-code`, and the shared folder serves `codex`, `antigravity`, and `grok-build`. Only this mapping counts for install, removal, the gate, and Settings. Grok Build also reads Claude Code's folder through its Claude compatibility, so `skills status` names it there as a reader, as it names the readers of other copies (FR-012), but Claude Code's folder never serves it. Every output that names a folder names the harnesses it serves.
- FR-003: The core also knows, for each managed harness, the other user-level folders it reads skills from, **other skill folders**: Codex's deprecated `$CODEX_HOME/skills/` (`~/.codex/skills/` when `CODEX_HOME` is unset); Antigravity's `~/.gemini/config/skills/`, `~/.gemini/antigravity-cli/skills/`, `~/.gemini/skills/`, and `~/.gemini/antigravity/skills/`; and Grok Build's `$GROK_HOME/skills/` (`~/.grok/skills/` when `GROK_HOME` is unset) and `~/.cursor/skills/`. Orc Notes reads an `orcnotes/SKILL.md` in them and never writes or removes one there.
- FR-004: The core knows, for each managed harness, the per-project folders it reads, in each folder from the checkout's root and the main worktree's root: `.claude/skills/` (`claude-code`, `grok-build`), `.agents/skills/` (`codex`, `antigravity`, `grok-build`), `.agent/skills/` (`antigravity`), `.codex/skills/` (`codex`), `.grok/skills/` and `.cursor/skills/` (`grok-build`). Today only `.claude/skills/` is checked.
- FR-005: Every copy Orc Notes writes is the same bytes, the embedded skill with its version and content-hash marker, so one `orcnotes skills ack` per version and content hash covers every copy, as today.
- FR-006: `antigravity` and `grok-build` become built-in harnesses, with the display names "Antigravity" and "Grok Build", beside `claude-code`, `codex`, and `t3-code`, so sessions name them without `orcnotes harness add` (Q10). A machine where an agent already registered either ID keeps working: the built-in takes over its ID, as issue #217's replay rule already allows for a replayed `harness.add`, and `harness list` shows it once, as built in.
- FR-007: **Orc Notes' copy** is an `orcnotes/SKILL.md` that ends with Orc Notes' marker, of any version. A file at that path without the marker belongs to someone else, such as a copy installed with `npx skills add`. Orc Notes never rewrites, refreshes, or removes it, in Claude Code's folder too, where `skills install` overwrote one until now. `skills install` and `skills remove` for its folder, and Settings' actions on it, are refused with a new error code, such as `SKILL_FOREIGN_COPY`, naming the path and what clears it: move or remove that file yourself, then install. Writes are refused while it stays, as for a stale copy (FR-023).

### The CLI

- FR-010: `orcnotes skills install` takes `--harness <harness>`, repeatable, or `--all`, and refuses with neither, or with both, with `INVALID_INPUT` listing the managed harnesses and both forms (Q4). A harness that isn't managed, `t3-code` or a registered one included, is refused with `HARNESS_UNKNOWN`-style advice naming the managed ones and, for `t3-code`, the harnesses it runs.
- FR-011: Install writes the copy into the skill folder of each named harness, once per folder, and prints each folder it wrote with the harnesses it serves. It keeps today's rules in every folder: it never downgrades a newer copy (`SKILL_NEWER_THAN_CLI`), never overwrites a copy without Orc Notes' marker (FR-007), never writes through a symbolic link in the folder, the skill's folder, or the file, and creates the folders it needs. A folder that already holds the current copy is reported as current and not rewritten; an install where every named folder is current is refused with `NO_CHANGE`.
- FR-012: `orcnotes skills status` reports every managed harness, whether or not installed: its skill folder, whether a copy is there, its version and content hash, and the copy's state (`missing`, `current`, `newer`, `outdated`, or `unreadable`); then each other skill folder and per-project folder that holds an `orcnotes` copy, with the harnesses that read it and its state; then whether this CLI's skill is acknowledged. `--harness <harness>` narrows it. It stays outside the skill gate.
- FR-013: `orcnotes skills remove` takes `--harness <harness>`, repeatable, or `--all`, required as for install. It removes Orc Notes' copy from each named harness's skill folder. A folder that serves a managed harness not named, and not removed by `--all`, is refused with a new error code, such as `SKILL_FOLDER_SHARED`, naming the folder, the harnesses it serves, and the command that removes it for all of them (Q7). It keeps today's refusals of a symbolic link and of a missing copy (`NO_CHANGE`), and never touches other skill folders or per-project folders.
- FR-014: `orcnotes skills ack` is unchanged: it acknowledges this CLI's version and content hash once every copy the gate checks is in order.
- FR-015: The text and the JSON of `skills install`, `status`, and `remove` change shape to list per folder and per harness. The CLI's contract (`contract.rs`) pins the new flags, the JSON fields, and any new error code, and the change is a breaking one under ADR 0004, shipped in a minor version (Q4).

### The skill gate

- FR-020: The installed CLI refreshes every one of Orc Notes' skill folders that holds an outdated copy of Orc Notes' own (FR-007), not only Claude Code's, on its first run after an upgrade, and writes no copy into a folder that holds none (Q6). Each refresh prints its own `notice:` naming the folder and the harnesses it serves; after any refresh, writes wait for `skills ack` as today.
- FR-021: Writes are refused with `SKILL_MISSING` while no managed harness's skill folder holds a copy and no per-project folder holds a current one, as today for Claude Code's folder alone.
- FR-022: A session write in a session whose harness is a managed one is refused while no folder that harness reads holds a current copy, Orc Notes' skill folder for it or a per-project folder it reads, with a new error code, such as `SKILL_MISSING_FOR_HARNESS`, naming the harness and the exact `orcnotes skills install --harness <harness>` (Q5). For `t3-code`, a current copy in Claude Code's folder or the shared folder is enough. A registered harness needs only FR-021.
- FR-023: Writes are refused while any other skill folder, or any per-project folder, holds an `orcnotes/SKILL.md` that isn't this CLI's current copy, with the path, the harnesses that read it, and the commands that clear it: replace it with a copy of Orc Notes' current one, or remove it. Per-project folders keep `SKILL_PROJECT_COPY_OUTDATED`; other skill folders take a new code, such as `SKILL_OTHER_COPY_OUTDATED`. A copy that is newer than the CLI keeps `SKILL_NEWER_THAN_CLI` wherever it is.
- FR-024: The refusals keep their place in the fixed order of refusals (ADR 0006), and none blocks `skills install`, `skills status`, `skills remove`, or `skills ack`, the commands that clear them.
- FR-025: A build that isn't the installed CLI still refuses every command unless `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` are set. It also refuses unless `HOME` is set to a folder other than the account's home in the password database, and while `CODEX_HOME` or `GROK_HOME` is set to a folder outside that `HOME`, so it can never reach the real `~/.agents`, `~/.codex`, `~/.gemini`, `~/.grok`, or `~/.cursor` (Q9). The refusal (`NOT_INSTALLED_CLI`) names every variable it needs. A debug build reads the account's home from `ORCNOTES_TEST_ACCOUNT_HOME` when it is set and not empty, in place of the password database, as `ORCNOTES_TEST_PACKAGED_CLI` stands in for the packaged path, so tests check the refusal against a temporary folder and never the real home.

### The desktop app

- FR-030: Settings' Versions group shows one row per skill folder: the folder's path, the harnesses it serves by their display names, the copy's version and content hash and state, with Install, Update, and Remove, which call the core's rules as the CLI does (Q8). Removing the shared folder's copy says, before it runs, that it removes the skill for Codex, Antigravity, and Grok Build together, and asks the person to confirm.
- FR-031: Settings lists each other skill folder and per-project copy that holds an outdated or unreadable `orcnotes` copy, with the harnesses that read it, read-only, as it lists per-project copies today, and says the CLI refuses writes until it's replaced or removed.
- FR-032: The app's commands `skill_install`, `skill_update`, and `skill_remove` take a skill folder's ID in place of a harness, `app_versions` returns the folders, and ADR 0007's pinned command list and the design doc's command contract change with them. The app writes only Orc Notes' own copies, as today.
- FR-033: The app's first-steps text, on the screen with no database, gives the new install command (`orcnotes skills install --all`, or `--harness`, as Q4 settles).
- FR-034: A development build of the app, run with `task app:dev`, runs only with a temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and with `CODEX_HOME` and `GROK_HOME` unset or under that `HOME`: the task's precondition refuses otherwise, and `docs/development/desktop-app.md`'s steps set them, so Settings in a dev build can't write the real `~/.agents/skills/` or make the installed CLI's copy look older than the skill.

### The skill's text

- FR-040: The skill says where each managed harness loads it from, that one copy in the shared folder serves Codex, Antigravity, and Grok Build, how to install it for the agent's own harness, and that Orc Notes writes no rules, hooks, or instruction files.
- FR-041: The skill's after-compaction guidance covers each managed harness: Claude Code keeps only the first 5,000 tokens of a skill after compacting, so invoke the skill again (`/orcnotes`); Codex, Antigravity, and Grok Build don't say what they keep, so read the skill's file again in full (in Codex `$orcnotes`, in Grok Build `/orcnotes`), at the path `orcnotes skills status` gives; then, in every harness, `orcnotes session check --session <name> --reload` before the next write, as today.
- FR-042: The steps an agent needs after compaction (load the skill again in full, and `orcnotes session check --reload` or `session resume`) appear within the skill's first 16,000 bytes, inside Claude Code's 5,000-token re-attach budget.
- FR-043: The skill documents every new flag, field, and error code in the same change as the CLI, and its frontmatter stays valid in all four harnesses: `name: orcnotes`, matching the folder, and a `description` of at most 1,024 characters.
- FR-044: The skill is about 124 KB, more than Antigravity inlines (24,000 bytes, and at most 800 lines or 45 KiB a read) or Grok Build's TUI inlines (25,000 tokens). Within its first 16,000 bytes, the skill tells the agent that it is long, and that an agent whose harness loaded only part of it reads the file in parts until it reaches the marker line at its end, `<!-- orcnotes-skill-version: … -->`, before `orcnotes skills ack` and after each compaction.

### Docs and decisions

- FR-050: The decision register records the owner's answers to the open questions, with dated Changed notes on the decisions they narrow: [Install and update the skill from the CLI](../../../docs/product-decisions.md#install-and-update-the-skill-from-the-cli), [Gate writes on a current, acknowledged skill](../../../docs/product-decisions.md#gate-writes-on-a-current-acknowledged-skill), [Keep the desktop app read-only for work](../../../docs/product-decisions.md#keep-the-desktop-app-read-only-for-work), and [Show each session's overview in the app, and let agents register harnesses](../../../docs/product-decisions.md#show-each-sessions-overview-in-the-app-and-let-agents-register-harnesses) for the built-in harnesses. An ADR records the skill folders, the shared folder, and the other skill folders the gate reads.
- FR-051: The product overview, `README.md`, `docs/operations/install.md` (install and removal), `docs/development/cli.md`, `docs/design/desktop-app.md`, ADR 0007, `GLOSSARY.md` (the harness list, and any new term such as skill folder), `.cadre/product.md` and `.cadre/guidelines.md` through Cadre's refresh, and the setup prompt the app copies, all say what the CLI and the app now do. The research note of 2026-12-01 gets an amended note pointing at the one of 2026-12-14.

## Non-Functional Requirements

- NFR-001: Harness-agnostic: no hook, no settings file of any harness, and no instruction or rules file is written or read for its content; the only files Orc Notes writes are its own `orcnotes/SKILL.md` copies in its skill folders, and their folders.
- NFR-002: Nothing reaches the network. Every folder is local, and no refusal depends on the network.
- NFR-003: Safety: Orc Notes never writes or removes through a symbolic link, never writes into a repository, never writes or removes a copy in another skill folder or a per-project folder, and never removes a folder that holds anything but its own file.
- NFR-004: Speed: the gate's extra checks read at most the folders FR-001 to FR-004 list, with one metadata call per folder that holds no copy. `task bench` still passes its 50 ms read and 100 ms write averages.
- NFR-005: Strict CLI, friendly app: the CLI requires the harness or `--all` and refuses everything ambiguous with exact commands that clear it ([actionable refusals](../../patterns/actionable-refusals.md)); the app explains each choice in plain words and confirms the one that reaches three harnesses.
- NFR-006: Isolation in tests and try-outs: every test and every agent run of a built CLI or app sets temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and the tests fail if any write lands outside the temporary `HOME`. The CLI's test support, `scripts/test-desktop.sh`, and the bench task remove `CODEX_HOME` and `GROK_HOME` from the environment, or set them under the temporary `HOME`. No test or try-out reads or writes the owner's real `~/.claude`, `~/.codex`, `~/.agents`, `~/.gemini`, `~/.grok`, `~/.cursor`, or Orc Notes data folder, or reaches `https://orc.ex3.dev`.
- NFR-007: Headless verification: every User Manual Verification task is run by agents with temporary data, its evidence recorded in the execution record and the phase's pull request; the owner runs none ([decision](../../../docs/product-decisions.md#let-agents-run-every-check-headless-never-the-owner)). App screens are checked in headless Chromium over the dev fixtures, never on the owner's desktop.
- NFR-008: Tests are Given/When/Then with `gwt-tester`, and each asserts only what its name says (`docs/development/writing-tests.md`).
- NFR-009: No new language, framework, hosting provider, third-party service, or tool outside `.tool-versions`.

## Acceptance Criteria

- AC-001: With a temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, `orcnotes skills install --all` writes exactly two files, `$CLAUDE_CONFIG_DIR/skills/orcnotes/SKILL.md` and `$HOME/.agents/skills/orcnotes/SKILL.md`, with identical bytes, and nothing else under `HOME` changes (FR-001, FR-005, FR-011, NFR-001).
- AC-002: `skills install` with no flag, with both forms, or with `--harness t3-code` is refused, changes nothing, and names the managed harnesses and the forms that work; a second `--all` with both copies current is refused with `NO_CHANGE` (FR-010, FR-011).
- AC-003: `skills install --harness codex` writes only the shared folder's copy, and its output and JSON name Codex, Antigravity, and Grok Build as served (FR-002, FR-011).
- AC-004: `skills status --json` lists all four managed harnesses with their folder and state, before and after an install, and lists a stale `orcnotes` copy placed in `$HOME/.gemini/config/skills/` with Antigravity as its reader (FR-012).
- AC-005: `skills remove --harness codex` with the shared copy installed is refused with the shared-folder code, naming Antigravity and Grok Build and quoting the command that removes it for all; `skills remove --harness codex --harness antigravity --harness grok-build` and `skills remove --all` each remove it (FR-013).
- AC-006: An older copy in both folders is refreshed by the installed CLI's next command, with one notice per folder, and writes are then refused with `SKILL_ACK_REQUIRED` until one `skills ack` (FR-005, FR-020).
- AC-007: With only Claude Code's copy installed, a session write in a session whose harness is `codex` is refused with the per-harness code and the exact install command; the same write in a `claude-code` or `t3-code` session goes through (FR-022).
- AC-008: A stale `orcnotes/SKILL.md` in `$HOME/.codex/skills/`, `$HOME/.grok/skills/`, or a checkout's `.agents/skills/` refuses writes, naming its path, its readers, and the commands that clear it, and neither `skills install` nor `skills remove` touches it (FR-003, FR-004, FR-023, NFR-003).
- AC-009: A symbolic link at the shared folder, its `orcnotes` folder, or the file refuses install and remove and changes nothing (FR-011, FR-013, NFR-003).
- AC-010: A build that isn't the installed CLI, run with temporary `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` and with `HOME` equal to the account's home, which the test sets to a temporary folder through `ORCNOTES_TEST_ACCOUNT_HOME`, is refused with `NOT_INSTALLED_CLI` naming `HOME`, and writes nothing; with `HOME` elsewhere but `CODEX_HOME` or `GROK_HOME` outside it, it is refused too (FR-025).
- AC-011: `orcnotes session start <name> --harness antigravity` and `--harness grok-build` work without `harness add`, and a database where `antigravity` was registered lists it once, as built in, and replays its `harness.add` (FR-006).
- AC-012: Settings, in headless Chromium over the fixtures, shows a row for Claude Code's folder and one for the shared folder naming Codex, Antigravity, and Grok Build, each with its state and actions; removing the shared copy asks for confirmation that names the three; an outdated copy in another skill folder is listed read-only. The desktop crate's command tests show each command writes only Orc Notes' copy in the folder it names (FR-030 to FR-033).
- AC-013: The skill's text test finds each managed harness, the shared folder, every new flag and error code, and, within the first 16,000 bytes, the after-compaction steps and the instruction to read the file in parts to its marker line; its frontmatter `name` is `orcnotes` and its `description` at most 1,024 characters (FR-040 to FR-044).
- AC-014: The contract test pins the new flags, JSON fields, and error codes; `task bench` passes; and `task check` is green in CI at the head of each phase's pull request (FR-015, NFR-004).
- AC-015: The overview, README, install guide, CLI and desktop docs, glossary, and ADRs agree with the built behaviour, and a search of `docs/` and `README.md` for the skill's folders and for "Claude Code and Codex" finds no statement the CLI doesn't make true (FR-050, FR-051).
- AC-016: A file without Orc Notes' marker at `$HOME/.agents/skills/orcnotes/SKILL.md` is left byte for byte by the installed CLI's refresh, `skills install --all`, `skills remove --all`, and Settings' Install, Update, and Remove, each of which is refused with the foreign-copy code naming the path; writes are refused until it's moved; and `skills remove --harness claude-code` removes Claude Code's copy alone (FR-002, FR-007).
- AC-017: `task app:dev`'s precondition refuses with `HOME` unset, or with `CODEX_HOME` or `GROK_HOME` set outside `HOME`, and `docs/development/desktop-app.md`'s run steps set a temporary `HOME` (FR-034).

## Dependencies

None in Cadre. The track is built after three tracks in flight that each change `skills/orcnotes/SKILL.md`, the skill gate's neighbours, or the CLI's contract:

- `agent-friction`;
- `sync-service`, through phase 7, its last delivery phase;
- `wake-triggers-deadlines` (issue #140).

Like `wake-triggers-deadlines`, which gates on sync's phase 6 the same way, phase 1's first task checks that each one's pull requests have merged on `main`, merges `main` into the track's branch, and stops and reports if any hasn't. The track is cut from the `main` that results. Declaring them as Cadre dependencies would also hold this track behind each one's final review and archival, which the orchestrator's order doesn't ask for.

## Experiment dependencies

None: Orc Notes has adopted no experiments contract and holds no undecided experiment.

## Approach

The core's `skill` module grows from one path into a table of managed harnesses and skill folders (FR-001 to FR-004), with install, refresh, status, and remove per folder, all keeping today's rules: the marker, no downgrade, no symbolic links. The CLI's `skills` commands take `--harness` or `--all`, and its gate reads the table: every Orc Notes folder refreshed, at least one copy, the session's own harness served, and no stale copy anywhere a managed harness reads. The desktop app's Settings reads the same table per folder. The skill's text gains a section on harnesses and per-harness compaction steps near its top.

Two choices are hard to reverse and get an ADR in phase 1: writing one copy into the shared `~/.agents/skills/`, which other tools read too, and reading other harnesses' skill folders, which ties the gate to paths vendors may change. The table is the only place either lives, so a vendor's move is a one-line change with a test.

## Questions and the owner's answers

The planning raised these questions on 2026-12-14. Asked whether to accept every recommendation or to go through them one by one, the owner chose "Accept all ★ (Recommended)" the same day, so each is decided as recommended, and the register records it as [Install the Orc Notes skill for each managed harness](../../../docs/product-decisions.md#install-the-orc-notes-skill-for-each-managed-harness). Each keeps the options that were weighed.

- **Q1. Which harnesses come in the first release?** (a) All four: Claude Code, Codex, Antigravity, and Grok Build. (b) Claude Code and Codex, which the 2026-11-28 decision already names, with Antigravity and Grok Build later. **Decided: (a), as recommended.** All four read the same `SKILL.md` and three share one folder, so the other two cost a table row, two built-in IDs, and tests.
- **Q2. Where does Orc Notes write the copy for Codex, Antigravity, and Grok Build?** (a) One copy in the shared `~/.agents/skills/`, which all three read. (b) A folder of each harness's own where it has one: Antigravity's `~/.gemini/config/skills/`, Grok Build's `~/.grok/skills/` (its TUI only), and for Codex the shared folder anyway, since its own `~/.codex/skills/` is deprecated. **Decided: (a), as recommended.** Codex has no current folder of its own, and the shared folder is the only one both surfaces of Grok Build read; the cost is that installing or removing for one of the three does it for all three (Q7).
- **Q3. Does Orc Notes write per-project copies?** (a) No: Orc Notes still writes no file into a repository ([decision](../../../docs/product-decisions.md#scope-workspaces-to-repositories-and-keep-data-out-of-them)), and the CLI checks the per-project copies a person or another tool made in every managed harness's project folder. (b) Add `orcnotes skills install --project`, which writes into the checkout's project folders, narrowing that decision. **Decided: (a), as recommended.** The user-level copies already reach every project, and a copy in a repository goes stale on every release for everyone who clones it.
- **Q4. How strict is `skills install`?** (a) It requires `--harness <harness>` or `--all`, and the bare command is refused; a breaking change, shipped in a minor version. (b) The bare command keeps installing Claude Code's copy, and the flags are added. **Decided: (a), as recommended,** as the strict CLI requires flags without defaults ([decision](../../../docs/product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)). The README, the install guide, the app's first steps, and the setup prompt then say `orcnotes skills install --all`.
- **Q5. Must the session's own harness have a copy?** (a) Yes: a session write in a `claude-code`, `codex`, `antigravity`, or `grok-build` session is refused until a folder that harness reads holds a current copy; `t3-code` needs either Claude Code's or the shared one; registered harnesses need any. (b) No: any one copy anywhere is enough, as today. **Decided: (a), as recommended.** It is the one check that tells an agent its harness can't load the skill by itself.
- **Q6. What does an upgrade update?** (a) The installed CLI refreshes every copy Orc Notes installed, in both folders, on its first run after an upgrade, and installs none it didn't. (b) It refreshes only Claude Code's, as today, and the others wait for `skills install`. **Decided: (a), as recommended.** A stale copy would otherwise refuse writes until someone reinstalls it by hand.
- **Q7. How does removal work when a folder serves several harnesses?** (a) Removing for one of Codex, Antigravity, or Grok Build is refused while the shared folder serves another of them, naming them and the command for all; `--all` and naming all three work. Uninstalling Orc Notes still leaves the copies, and the install guide says to run `orcnotes skills remove --all` first. (b) Removing for one removes the shared copy with a notice. (c) Uninstalling also removes the copies, through each package's uninstall step. **Decided: (a), as recommended.** The CLI never does more than it was asked, and no package step runs Orc Notes' code today.
- **Q8. May Settings install, update, and remove the copies for every managed harness?** The register lets the app manage "its skill" ([decision](../../../docs/product-decisions.md#keep-the-desktop-app-read-only-for-work)), and it already does for Claude Code. (a) Yes, per folder, with the shared folder's removal confirmed, read as within that decision, with a dated note saying so. (b) Settings shows every copy read-only and manages only Claude Code's. **Decided: (a), as recommended.** It writes only Orc Notes' own file, as today, though the shared folder is one other tools read too.
- **Q9. What must a build that isn't the installed CLI have set?** (a) `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and a `HOME` other than the account's home, since the shared folder has no variable of its own. (b) The first two, as today, plus a new `ORCNOTES_AGENTS_SKILLS_DIR` that moves only the shared folder. **Decided: (a), as recommended.** The tests already set `HOME`, and it also keeps a try-out away from the other skill folders the gate reads.
- **Q10. Do `antigravity` and `grok-build` become built-in harnesses?** (a) Yes, beside `claude-code`, `codex`, and `t3-code`. (b) No: agents register them with `orcnotes harness add`, as now. **Decided: (a), as recommended.** A harness Orc Notes installs a skill for should be one its sessions can name without a step.
- **Q11. The overview says the CLI writes Codex's folder too; it doesn't.** (a) Correct the overview now to say what the CLI does, and let this track make Codex's copy real. (b) Leave it until this track lands. **Decided: (a), as recommended,** which this track's planning pull request already does, since a current doc states today's truth.

## Additional Information

- Research: [docs/research/agent-skills-per-harness-2026-12-14.md](../../../docs/research/agent-skills-per-harness-2026-12-14.md), from each vendor's own docs and source. It found `~/.agents/skills/` read by Codex (its only current user folder), Antigravity, and both surfaces of Grok Build, and Claude Code keeping only a skill's first 5,000 tokens after compaction.
- Risk: vendors move folders. Codex moved its user folder from `~/.codex/skills/` to `~/.agents/skills/`, and Antigravity reads four user folders. The table (FR-001 to FR-004) and its tests are the only place paths live, and the research note dates what was true.
- Risk: the shared folder is read by any other tool that reads `~/.agents/skills/`, such as Gemini CLI on an enterprise plan. Those tools then load the Orc Notes skill too, which is harmless: it does nothing without `orcnotes`.
- Risk: Grok Build reads both Claude Code's folder and the shared one, so it sees two `orcnotes` skills. They are the same bytes whenever the gate lets a write through.
- Unconfirmed in the research: whether `CLAUDE_CONFIG_DIR` moves Claude Code's skills (Orc Notes already relies on it), whether Antigravity follows symbolic links, and what Codex, Antigravity, and Grok Build keep of a skill after compaction. FR-041 is written so that it holds whatever they keep.
- The skill is about 122 KB, around 30,000 tokens, far past Claude Code's 5,000-token re-attach budget and the parts Antigravity and Grok Build's TUI inline, which is why FR-042 and FR-044 place the after-compaction steps and the reading-in-parts rule near the top. Splitting the skill into reference files was weighed and left out: it would change the single-file install, the marker, and the content hash every adapter checks.
- Assumption: `HOME` is how every harness finds `~`, on macOS and Linux alike.

## Dependent-track impact

- Any track that adds a CLI command or error code after this one also adds it to the skill, as today; the new error codes extend `skill_text.rs`'s range.
- The setup prompt the app copies (Add a project) names the install command, so a track that changes the prompt follows Q4's answer.
- A later Windows release adds Windows folders to the same table.

## Approval

Pending.
