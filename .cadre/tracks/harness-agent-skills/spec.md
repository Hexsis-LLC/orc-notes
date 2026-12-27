# Specification: Orc Notes skills for Claude Code, Codex, Antigravity, and Grok Build

- Track: `harness-agent-skills`
- Type: `feature`
- Decides experiment: none
- Revision: 8
- Status: proposed

## Goal and scope

Orc Notes ships one skill, `skills/orcnotes/SKILL.md`, which the CLI installs, refreshes, checks, and removes only in Claude Code's user-level skill folder. Agents in Codex, Antigravity, and Grok Build (Cursor until 2026-11-30) get it only by reading Claude Code's copy by hand.

This track gives each of the four a first-party copy, installed where that harness loads skills by itself, on macOS, Linux, and Windows: CLI commands per harness or for all, a skill gate over every copy a managed harness can load, the same copies in the desktop app's Settings, and after-compaction steps in the skill for each harness. The folders come from the research of [2026-12-14](../../../docs/research/agent-skills-per-harness-2026-12-14.md) and [2026-12-27](../../../docs/research/agent-skills-per-harness-2026-12-27.md).

Everything here rests on the owner's decision [Install the Orc Notes skill for each managed harness](../../../docs/product-decisions.md#install-the-orc-notes-skill-for-each-managed-harness), cited below as its answers Q1 to Q11. A requirement ends with the answer or decision it rests on.

Out of scope:

- Hooks, and any block in `CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, or another instruction or rules file ([decision](../../../docs/product-decisions.md#recover-an-agents-context-after-compaction-in-any-harness)).
- Writing any file into a repository (Q3).
- Plugins, marketplaces, and organisation-managed skill folders, and skills for T3 Code itself or for registered harnesses.
- A release. The version bump and the release follow the track under `docs/operations/release.md`.

## Functional Requirements

### Harnesses and folders

- FR-001: One table in the core holds the four **managed harnesses** and the **skill folder** Orc Notes writes for each, and the CLI and the app both read it. Claude Code's folder serves `claude-code`: `$CLAUDE_CONFIG_DIR/skills/` when that is set and not empty, otherwise `<home>/.claude/skills/`. The shared folder, `<home>/.agents/skills/`, serves `codex`, `antigravity`, and `grok-build`. The copy is always `orcnotes/SKILL.md` in it, the same bytes in both, so one `orcnotes skills ack` covers both. (Q1, Q2)
- FR-002: `<home>` is `HOME` on macOS and Linux. On Windows it is `USERPROFILE`, and `HOME` only when `USERPROFILE` is missing or empty, since the harnesses find their folders in the user's profile there and none is documented to read `HOME`. So the folders are `%USERPROFILE%\.claude\skills\` and `%USERPROFILE%\.agents\skills\`. One function in the core decides it for every caller. This corrects issue #351, where Orc Notes reads `HOME` first. (Q2; [Windows](../../../docs/product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux))
- FR-003: The table also holds the **other skill folders** a managed harness reads, which Orc Notes only reads: `$CODEX_HOME/skills/`, or `<home>/.codex/skills/` without it (`codex`, `grok-build`); `<home>/.gemini/config/skills/`, `<home>/.gemini/antigravity-cli/skills/`, `<home>/.gemini/skills/`, and `<home>/.gemini/antigravity/skills/` (`antigravity`); `$GROK_HOME/skills/`, or `<home>/.grok/skills/` without it, and `<home>/.cursor/skills/` (`grok-build`). An entry with the same path as a skill folder is that skill folder. (Q5; [the gate's note of 2026-12-14](../../../docs/product-decisions.md#gate-writes-on-a-current-acknowledged-skill))
- FR-004: The table holds the per-project folders, looked for in the checkout's root and the main worktree's root: `.claude/skills/` (`claude-code`, `grok-build`), `.agents/skills/` (`codex`, `antigravity`, `grok-build`), `.agent/skills/` (`antigravity`), `.codex/skills/` (`codex`, `grok-build`), `.grok/skills/` and `.cursor/skills/` (`grok-build`). Orc Notes never writes in them. (Q3)
- FR-006: `antigravity` ("Antigravity") and `grok-build` ("Grok Build") are built-in harnesses. Where one was registered before, `harness list` shows it once, as built in. (Q10)
- FR-007: **Orc Notes' copy** is an `orcnotes/SKILL.md` with Orc Notes' marker, of any version. A file there without the marker is **foreign**, such as one from `npx skills add`: Orc Notes never overwrites, refreshes, or removes it, in Claude Code's folder too, where install and refresh overwrite one today. Install, remove, and every write are refused with `SKILL_FOREIGN_COPY` while a skill folder holds one, naming its path and saying to move or remove it, then install. (Q6: only copies "Orc Notes installed"; [Keep the desktop app read-only for work](../../../docs/product-decisions.md#keep-the-desktop-app-read-only-for-work): only "its skill")
- FR-008: The track adds no schema step, no operation kind, and no new operation body, so a machine on 0.10.0 or older keeps syncing. A `harness.add` for `antigravity` or `grok-build` that such a machine sends, under any display name, replays here without stopping the exchange. (Q10; [ADR 0026](../../../docs/adr/0026-registered-harnesses.md))

### The CLI

- FR-010: `orcnotes skills install` and `orcnotes skills remove` take `--harness <harness>`, repeatable, or `--all`. Neither or both is refused with `INVALID_INPUT`, giving both forms. A harness that isn't managed is refused, naming the managed ones and, for `t3-code`, that it runs Claude Code or Codex. (Q4)
- FR-011: Install writes the copy once per folder the named harnesses need, and names each folder with the harnesses it serves. It checks every folder first and writes nothing when one refuses: a newer copy (`SKILL_NEWER_THAN_CLI`), a foreign one, or a symbolic link or junction at the `skills` folder, the `orcnotes` folder, or the file. When every folder is current it is refused with `NO_CHANGE`. (Q2, Q4)
- FR-012: `orcnotes skills status` lists the four managed harnesses, each with its folder and its copy's state: `missing`, `current`, `outdated`, `newer`, `foreign`, or `unreadable`. Then it lists every copy in another skill folder or a per-project folder with its state and readers, then whether this CLI's skill is acknowledged. It takes no new flag. (Q1, Q3)
- FR-013: Remove takes Orc Notes' copy out of each named harness's folder, with today's refusals. While the shared folder holds a copy, naming only some of its three harnesses is refused with `SKILL_FOLDER_SHARED`, naming the others and giving the command for all three. (Q7)
- FR-015: The JSON of the three commands lists folders and harnesses, and the contract test pins the flags, fields, and codes. The change is breaking under ADR 0004 and ships in a minor version. (Q4)

### The skill gate

- FR-020: The installed CLI refreshes Orc Notes' outdated copy in both skill folders, with one notice each, and creates none where there is none. (Q6)
- FR-022: A session write is refused with `SKILL_MISSING_FOR_HARNESS`, giving the exact `orcnotes skills install --harness <harness>`, until the skill folder that serves the session's harness, or a per-project folder it reads, holds a current copy. `t3-code` needs either skill folder; a registered harness needs any copy. For `session start` and `session resume` the harness is the one `--harness` names, so an agent that moves a session to another harness isn't held by the old one. (Q5)
- FR-023: Writes are refused while another skill folder holds an `orcnotes` copy that isn't current (`SKILL_OTHER_COPY_OUTDATED`), as they are for a per-project one (`SKILL_PROJECT_COPY_OUTDATED`), with the path, its readers, and what clears it. Orc Notes changes neither. (Q3; [the gate's note of 2026-12-14](../../../docs/product-decisions.md#gate-writes-on-a-current-acknowledged-skill))
- FR-024: The gate keeps its place among the refusals (ADR 0006), and its own order is: `SKILL_FOREIGN_COPY`, `SKILL_MISSING`, `SKILL_REFRESH_FAILED`, `SKILL_NEWER_THAN_CLI`, `SKILL_OTHER_COPY_OUTDATED`, `SKILL_PROJECT_COPY_OUTDATED`, `SKILL_MISSING_FOR_HARNESS`, `SKILL_ACK_REQUIRED`. It never holds `skills install`, `status`, or `remove`; `skills ack` meets the checks on copies, as today, and not the last two. ([Gate writes on a current, acknowledged skill](../../../docs/product-decisions.md#gate-writes-on-a-current-acknowledged-skill))
- FR-025: A build that isn't the installed CLI refuses every command with `NOT_INSTALLED_CLI`, before it reads or writes anything, unless all of these hold (Q9; issue #230):
  - `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and `HOME` are set, and on Windows `USERPROFILE` too, since `<home>` comes from it there;
  - `HOME`, and `USERPROFILE` on Windows, names a folder that exists and neither is the account's home nor contains it, so `/` and `/Users` are refused;
  - `CLAUDE_CONFIG_DIR`, and `CODEX_HOME` and `GROK_HOME` when they are set, names a folder that exists inside `<home>`.

  Each path is compared in its canonical form, which needs no rule for missing folders because a missing one is refused. The account's home comes from the password database, or on Windows from the profile folder Windows itself reports, never from a variable; when it can't be found, the build refuses. In a debug build, the folder `ORCNOTES_TEST_ACCOUNT_HOME` names counts as an account's home as well, never instead. The refusal gives the commands that make and set the folders.

### The desktop app

- FR-030: Settings' Versions group shows a row for each skill folder: its path, the harnesses it serves, its copy's state, and Install, Update, and Remove where they apply, under the core's rules. Removing the shared copy asks first, naming Codex, Antigravity, and Grok Build. A foreign copy's row says in plain words that Orc Notes didn't install the file and won't change it, and offers no action. (Q8)
- FR-031: Settings lists, read-only, every copy in another skill folder or a per-project folder that isn't current, with its readers, as it lists per-project copies today. (Q8)
- FR-032: The app's skill commands take a skill folder's ID in place of a harness, and ADR 0007's pinned list and the design doc change with them. (Q8)
- FR-034: A development build of the app refuses Settings' Install, Update, and Remove unless FR-025's check passes, saying what to set, so it can't write the real folders. Everything else in it works as today. (Q9)

### The skill's text

- FR-040: The skill says where each managed harness loads it, that one copy serves Codex, Antigravity, and Grok Build, and how to install it for your own. It documents every new flag, field, and code in the change that adds it. ([Install and update the skill from the CLI](../../../docs/product-decisions.md#install-and-update-the-skill-from-the-cli))
- FR-041: Within its first 16,000 bytes, which Claude Code keeps after compaction, the skill gives the steps after compaction: load it again in full (`/orcnotes` in Claude Code and Grok Build, `$orcnotes` in Codex, or the file `orcnotes skills status` names, in any harness), then `orcnotes session check --reload`. It says there too that it is long, about 148 KB, so an agent given only a part reads the file in parts to the marker at its end before `skills ack`. ([Recover an agent's context after compaction](../../../docs/product-decisions.md#recover-an-agents-context-after-compaction-in-any-harness))
- FR-042: The skill, the install guide, and the setup prompt say that in Codex a person or the repository's instructions must name the skill (`$orcnotes`), because Codex gives the model only a skill's name and path since 0.176.0. The setup prompt's optional repository rule, which the user's agent adds and Orc Notes never writes, names it. (Q1; [Add a project by copying a setup prompt](../../../docs/product-decisions.md#add-a-project-by-copying-a-setup-prompt-to-an-agent))
- FR-043: The frontmatter stays valid in all four: `name: orcnotes`, and a `description` of at most 1,024 characters. (Q1)

### Docs and decisions

- FR-050: The register's entry gains a dated note for Windows and issue #230, which records how Q2 and Q9 read there and changes neither. ADR 0033 records the folder table, the shared folder, and the other folders the gate reads. ADRs 0006, 0007, and 0026 get dated notes. ([Windows](../../../docs/product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux), Q2, Q9)
- FR-051: Every doc, script, message, and app text that names the bare `skills install` or `skills remove`, or says which folders or harnesses the skill covers, says what is now true, with `orcnotes skills install --all` where Q4 names it. (Q4, Q7, Q11)

## Non-Functional Requirements

- NFR-001: The only files Orc Notes writes for this are its own `orcnotes/SKILL.md` copies in the two skill folders. It never writes or removes through a symbolic link or junction, and removes a folder only when it is its own and empty.
- NFR-002: Nothing here reaches the network, and `task bench` still passes its 50 ms read and 100 ms write averages.
- NFR-003: No test or try-out reads or writes the real home's harness folders or Orc Notes' real data. The CLI's test support, `scripts/test-desktop.sh`, `scripts/test-windows.sh`, the bench, and `scripts/release/dry-run-linux.sh` set what FR-025 asks for and clear `CODEX_HOME` and `GROK_HOME`. Installers, and anything else that touches a real profile, run only on GitHub's runners.
- NFR-004: Agents run every check, headless, with temporary data; the owner runs none ([decision](../../../docs/product-decisions.md#let-agents-run-every-check-headless-never-the-owner)).
- NFR-005: Each refusal's advice is run by a test ([actionable refusals](../../patterns/actionable-refusals.md)). No new language, framework, provider, service, or tool.

## Acceptance Criteria

Each runs with a temporary home, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`. **W** marks one whose tests must also pass in CI's Windows job.

- AC-001 (W): `skills install --all` writes exactly two files, one in each skill folder, with identical bytes; `--harness codex` writes only the shared one and names the three harnesses it serves (FR-001, FR-011).
- AC-002 (W): With `USERPROFILE` and `HOME` naming different folders and no `CLAUDE_CONFIG_DIR`, the core's function gives folders under `USERPROFILE` for Windows and under `HOME` elsewhere. On Windows, the built CLI installs the shared copy under `USERPROFILE` and leaves `HOME` empty (FR-002).
- AC-003: Install with neither form, with both, or with `t3-code` changes nothing and gives the forms that work; a second `--all` is refused with `NO_CHANGE` (FR-010, FR-011).
- AC-004 (W): `skills status --json` lists the four harnesses with folder and state, and a stale copy in `<home>/.gemini/config/skills/` with Antigravity as its reader (FR-003, FR-012).
- AC-005: `skills remove --harness codex` is refused with `SKILL_FOLDER_SHARED`, and the command it gives removes the shared copy, as `--all` does (FR-013).
- AC-006 (W): The installed CLI's next command refreshes an older copy in each folder with one notice each, and writes then wait for one `skills ack` (FR-001, FR-020).
- AC-007: With only Claude Code's copy, a write in a `codex` session is refused with the exact install command, and goes through in a `claude-code`, a `t3-code`, and a registered harness's session. Resuming the `codex` session with `--harness claude-code` goes through (FR-022).
- AC-008: A stale copy in an other skill folder, and one in each per-project folder, refuses writes with its path and readers, and install and remove leave it as it was (FR-003, FR-004, FR-023).
- AC-009 (W): A symbolic link, or a junction on Windows, at the `skills` or `orcnotes` folder refuses install and remove and changes nothing (FR-011, NFR-001).
- AC-010 (W): A build that isn't the installed CLI is refused, and writes nothing, for each way FR-025 can fail, `/`, a parent of the account's home, and a link to either included. A pure function's unit tests cover every case, a missing `HOME` among them; the built CLI is only ever run with a temporary home (FR-025).
- AC-011: Sessions start with `antigravity` and `grok-build` without `harness add`, `harness list` shows each once where it was registered, and a replayed registration of either, under another display name too, leaves the exchange running (FR-006, FR-008).
- AC-012: Headless Chromium over the fixtures shows both rows, the confirmation naming three harnesses, a foreign row with no action, a stale other copy, and Windows paths that fit. The desktop crate's tests show each command changes only the folder it names, and that a development build without a temporary home refuses (FR-030 to FR-034).
- AC-013: The skill's text test finds each harness, folder, flag, and code, the after-compaction steps and the read-in-parts rule within the first 16,000 bytes, and valid frontmatter (FR-040 to FR-043).
- AC-014 (W): A foreign file in either skill folder is byte for byte the same after a refresh, install, and remove, each refused with `SKILL_FOREIGN_COPY` where it is a command; writes are refused until it's moved (FR-007).
- AC-015: On GitHub's Windows runner only, `scripts/release/try-windows-installer.sh` runs the installed CLI's `skills install --all` with `HOME` naming another folder, and finds both copies in the runner's own profile and nothing in `HOME` (FR-001, FR-002).
- AC-016: The contract test and `task bench` pass, CI is green at each pull request's head, and a search of the repository finds no bare `skills install` or `skills remove` that a person or agent is told to run, outside dated records and archives (FR-015, FR-051).

## Dependencies

None in Cadre. The track waited for `agent-friction`, `sync-service` through phase 7, and `wake-triggers-deadlines`, and all have merged: checked on 2026-12-27 at `1c8f5747`. `sync-service` phases 8 to 14 haven't started, and may edit `SKILL.md` later; whichever merges second brings `main` in.

## Experiment dependencies

None: Orc Notes has adopted no experiments contract and holds no undecided experiment.

## Approach

The core's `skill` module grows from one path into a table, with install, refresh, status, and remove per folder under today's rules plus the foreign-copy one. The CLI's commands and gate, and the app's Settings, read that table, so a vendor's move is a one-line change with a test.

An older machine needs nothing built for it. Read at the tags, 0.7.0 to 0.10.0 check only the shape of a harness ID that arrives by sync, so a session in `antigravity` or `grok-build` arrives and shows under that ID. Resuming it there is refused with `HARNESS_UNKNOWN`, whose command registers the harness; that registration comes back and replays here (FR-008).

## Known limits

Cases the track leaves alone, because a person or agent won't meet them in ordinary use, or because nothing is lost:

- A machine on 0.10.0 or older shows the new harnesses by their IDs, not their names, until it updates.
- On Windows, a copy an older CLI wrote under a `HOME` that differs from `USERPROFILE` stays there. No harness reads it.
- Codex on Windows asks Windows for the profile folder, so a `USERPROFILE` changed by hand moves Orc Notes' copy and not where Codex looks.
- `skills status` doesn't say that Grok Build also reads `~/.claude/skills/`. It then lists the skill twice, with the same bytes.
- With `CODEX_HOME` set, `~/.codex/skills/` isn't checked for Grok Build's desktop app; with `CLAUDE_CONFIG_DIR` set, neither is `~/.claude/skills/`.
- Two entries that reach one folder through a link are listed twice.
- Antigravity's `_agents/` and `_agent/` project folders, and skill folders below a repository's root, aren't checked.
- A release build of the app made from a checkout manages the real folders, as an installed one does. It still never touches a foreign copy.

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

- **Changed in revision 8:** Windows, issues #230 and #351, and Codex's list without descriptions come in. Path arithmetic for folders that don't exist, merging by canonical path, extra entries for moved variables, `skills status --harness`, and `task app:dev`'s precondition go out. No answer of the owner's changes.
- **Still unconfirmed:** whether `CLAUDE_CONFIG_DIR` moves Claude Code's skills, which Orc Notes already relies on; that Claude Code ignores `HOME` on Windows, where its docs name only `%USERPROFILE%`; where Grok Build's desktop app looks on Windows; and what Codex, Antigravity, and Grok Build's desktop app keep of a skill after compaction. FR-041 holds whatever they keep.
- **Risk:** vendors move folders. The table and its tests are the only place paths live, and the research notes date what was true.
- **Risk:** other tools read `~/.agents/skills/` too, and will load the Orc Notes skill. It does nothing without `orcnotes`.
- Splitting the skill into reference files was weighed and left out: it would change the single-file install, the marker, and the content hash.

## Dependent-track impact

- No track depends on this one. A track that adds a CLI command or error code after it adds it to the skill, as today, and one that changes the setup prompt keeps Q4's command.

## Approval

Pending.
