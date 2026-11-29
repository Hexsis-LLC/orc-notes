# Plan: Agent skills for Claude Code, Codex, Antigravity, and Cursor

- Track: `agent-skills`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

Phase 1 starts once PRs #22 and #38 have merged into `main`, then lands the decisions, ADRs 0007 and 0008, and the glossary. The Cadre refresh of `.cadre/guidelines.md` and `.cadre/product.md` runs before Phase 1, because a refresh needs no Cadre worker running. Phase 2 builds the core's agent table and its per-agent, per-scope rules; Phase 7 builds the stored harness list, independently of it. After Phase 2 two lanes run in parallel: **Lane A, the CLI** (Phase 3) and **Lane B, the desktop app** (Phase 5, Settings per agent). Phase 4 (skill text, contract, README, docs, and version) joins Lane A and the harness list. Phase 6, the agent choice on the "Add a project" page, joins everything, because its prompt quotes the CLI's commands and the harness list. Every guard follows `.cadre/patterns/core-invariant-guards.md`, every refusal follows `.cadre/patterns/actionable-refusals.md`, and every test follows `docs/development/writing-tests.md` and the `gwt-tester` skill. Every Svelte change uses the `svelte` MCP server and `svelte-autofixer`. Every phase ends with `task check` passing on its tree; after joining the lanes, `task check` runs on the merged tree.

## Phase 1: Start, decisions, and ADRs

- Phase dependencies: none

### Outcome

The branch starts from `main` with PRs #22 and #38 merged and the spec's Cadre refresh of `.cadre/guidelines.md` and `.cadre/product.md` committed, the owner's decisions of 2026-11-29 and their consequences are in the register, every doc agrees, and ADRs 0007 and 0008 record the agent table and the harness list before code depends on them. Manual verification: read the register, overview, glossary, ADRs 0005 to 0008, `.cadre/guidelines.md`, `.cadre/product.md`, and `docs/development/agent-skills.md` against the spec; every relative link and anchor resolves; `task check` passes.

- [ ] T1.1 Confirm PRs #22 and #38 have merged into `main`; branch from `origin/main`; run `task setup` and `task check`; confirm `ornotes_core::skill` exposes `install`, `remove`, and `status_at`, `ornotes skills remove` exists, the "Add a project" page exists, the schema is at version 5, the version is 0.3.x, and the spec's Cadre refresh is committed. Stop and ask the owner if either pull request is still open or the refresh hasn't run (spec Dependencies).
  - Task dependencies: none
  - Commit group: start
- [ ] T1.2 Record in `docs/product-decisions.md` the Changed notes of FR-001, dated 2026-11-29 and quoting the owner's words: four agents globally and per project, and manual installs; repository writes only with `--project`; the gate per agent with one acknowledgement per version; harnesses as a stored list agents add to (FR-001, AC-001).
  - Task dependencies: T1.1
  - Commit group: decisions
- [ ] T1.3 Run the agreement search and amend `docs/product/overview.md`, `GLOSSARY.md` (new **Coding agent**; **Harness** amended to the stored list; with the `domain-modeling` conventions), and `docs/development/agent-skills.md`'s "What this means for OR Notes"; add `Amended on` notes to ADRs 0005 and 0006; list every doc that mentions per-project copies, skill folders, or the harness set and whether it agrees, was amended, or got a note (FR-001, AC-001).
  - Task dependencies: T1.2
  - Commit group: decisions
- [ ] T1.4 Write ADR 0007, "Coding agents and their skill folders" (the table, the folder choices and the alternatives each agent reads, the shared `.agents/skills` project folder and `SKILL_FOLDER_SHARED`, acknowledgements per version and content hash, HOME isolation, the considered options), and ADR 0008, "Known harnesses as stored data" (schema version 6, the seed, harness events, unknown names still refused, the considered options); list both in `docs/adr/README.md` (FR-002, AC-001).
  - Task dependencies: T1.2
  - Commit group: adr
- [ ] T1.5 User Manual Verification

- Phase completion commit: pending

## Phase 2: The core's agent table and per-scope rules

- Phase dependencies: P1

### Outcome

`ornotes-core` names every agent and folder in one table, maps each copy to the agents it serves, and installs, removes, and reports a copy per agent and scope with the refusals FR-007 lists, so the CLI and the app share them. Manual verification: read the table against ADR 0007 and `docs/development/agent-skills.md`; run the core tests; `task check` passes.

- [ ] T2.1 Add the agent module: `AGENTS` with name, display name, global folder resolver (`CLAUDE_CONFIG_DIR` or `HOME` for Claude Code, `HOME` for the rest), and project folder, reading nothing about harnesses; `validate_agent` refusing with `AGENT_UNKNOWN` and `details.agents`; and add `AGENT_UNKNOWN`, `NOT_IN_REPOSITORY`, and `SKILL_FOLDER_SHARED` to `ErrorCode` between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`. Given/When/Then tests for every path resolution, the override, a missing `HOME`, and an unknown name, `t3-code` included (FR-004, FR-005, FR-015, AC-011).
  - Task dependencies: none
  - Commit group: agent-table
- [ ] T2.2 Map copy paths to the agents they serve, and find the repository root of the worktree around a folder (and the main worktree), refusing outside a repository with `NOT_IN_REPOSITORY`; tests for the shared `.agents/skills` folder, a linked worktree, and a folder outside any repository (FR-006, FR-008, AC-004).
  - Task dependencies: T2.1
  - Commit group: agent-table
- [ ] T2.3 Generalise `skill::install`, `skill::remove`, and `skill::status_at` to an agent and a scope: atomic write, refuse newer (`SKILL_NEWER_THAN_CLI`), symbolic links (`IO`), already current (`NO_CHANGE`), and a missing copy on remove (`NO_CHANGE`); refuse removing a shared project copy while another agent it serves isn't named (`SKILL_FOLDER_SHARED`, `details.agents`); each refusal leaves every file unchanged, tested Given/When/Then (FR-007, FR-009, NFR-003, AC-005, AC-006).
  - Task dependencies: T2.2
  - Commit group: per-scope-rules
- [ ] T2.4 Generalise refresh and the gate's reads to every agent: refresh every existing out-of-date global copy and never a project copy; collect project copies in `.claude/skills` and `.agents/skills` of both worktree roots; keep the existing Claude Code path and acknowledgements working unchanged; tests for each, including a Claude Code copy written by the previous version (FR-012, FR-013, FR-020, NFR-002, AC-009, AC-014).
  - Task dependencies: T2.3
  - Commit group: per-scope-rules
- [ ] T2.5 User Manual Verification

- Phase completion commit: pending

## Phase 3: The CLI's skills commands and gate per agent

- Phase dependencies: P2

### Outcome

`skills install`, `skills remove`, and `skills status` take `--agent`, `--all`, `--project`, and `--repo`, the skill gate's refusals and advice work per agent copy and can be followed literally, and a build that isn't the installed CLI needs a temporary `HOME` too. Manual verification: against temporary folders, install for each agent globally and into a scratch repository, read `skills status`, follow an outdated-copy refusal's advice to a successful write, and try `--repo` outside a repository; `task check` passes.

- [ ] T3.1 Add `--agent` (repeating), `--all`, `--project`, and `--repo` to `skills install` and `skills remove` with clap's conflicts and requirements; classify every skills subcommand in `Command::kind()`; implement FR-008's per-target results, `NO_CHANGE` only when every target is current, the commit-and-rerun next steps, and FR-009's removal; CLI integration tests for an install into a temporary Git repository, the marker content, outside a repository and with `--repo`, refusing a newer copy, `NO_CHANGE`, `--all`, and `SKILL_FOLDER_SHARED` followed to success (FR-008, FR-009, FR-015, AC-003 to AC-006).
  - Task dependencies: none
  - Commit group: install-remove
- [ ] T3.2 Rewrite `skills status` for FR-010 and FR-011: every agent's global copy and the repository's project copies with agents, state, and `acknowledged`, and the fixing command for each copy that isn't current; CLI tests for the text and JSON (FR-010, FR-011, AC-008).
  - Task dependencies: T3.1
  - Commit group: status
- [ ] T3.3 Rewrite the gate's refusals and the refresh notice for FR-012 and FR-013: `SKILL_MISSING` advice with one install command per agent, per-copy `SKILL_REFRESH_FAILED` and `SKILL_NEWER_THAN_CLI`, and `SKILL_PROJECT_COPY_OUTDATED` with `details.copies`, `details.paths`, and the per-root install and remove commands; a test extracts the backticked commands from each refusal, runs them, then `skills ack`, and checks the refused write now succeeds; a test checks a refused write leaves the project copy's bytes unchanged (FR-012, FR-013, NFR-002, AC-007, AC-009).
  - Task dependencies: T3.1
  - Commit group: gate
- [ ] T3.4 Require a temporary `HOME` for builds that aren't the installed CLI (not the account's home from the user database), name it in `NOT_INSTALLED_CLI`, and set `HOME` in `crates/ornotes/tests/support/mod.rs` for every test; tests for the refusal and for a run with all three set (FR-014, NFR-005, AC-010).
  - Task dependencies: none
  - Commit group: isolation
- [ ] T3.5 User Manual Verification

- Phase completion commit: pending

## Phase 4: Skill text, contract, README, docs, and version

- Phase dependencies: P3, P7

### Outcome

The skill, the pinned contract, the README, and `docs/development/cli.md` describe the per-agent CLI and the harness list exactly, and the CLI, core, app, and skill carry 0.4.0. Manual verification: read "The skill itself", the start steps, and the error table against the CLI's output; run the README's commands against a temporary `HOME` and a scratch repository; the skill text, contract, and README tests pass; `task check` and `task bench` pass.

- [ ] T4.1 Rewrite the skill's "The skill itself" section, the start steps (settle the skill, then `ornotes harness list` and `ornotes harness add <name>` if missing, then start or resume), and the error table rows (`SKILL_MISSING`, `SKILL_PROJECT_COPY_OUTDATED`, `HARNESS_UNKNOWN`, and the three new codes) (FR-016, FR-024, AC-011).
  - Task dependencies: none
  - Commit group: skill-text
- [ ] T4.2 Update the pinned contract (`crates/ornotes/src/contract.rs`, `crates/ornotes/tests/contract.rs`) for the new commands, flags, JSON fields, and codes, and `docs/development/cli.md` for trying per-agent installs against a temporary `HOME` (FR-016).
  - Task dependencies: T4.1
  - Commit group: contract-docs
- [ ] T4.3 Write the root `README.md` (or extend one that landed meanwhile) with the manual install of FR-026: the shallow, sparse clone of `https://github.com/Hexsis-LLC/or-notes`, one copy block per agent's global and project folder, and the marker rule; add it to `docs/README.md`'s start line if useful; add a Given/When/Then test that the README names every agent's folders from the agent table (FR-026, AC-019).
  - Task dependencies: T4.1
  - Commit group: readme
- [ ] T4.4 Bump the workspace version to 0.4.0, list the breaking changes for the pull request, and run `task bench` (FR-003, NFR-004, AC-015).
  - Task dependencies: T4.2, T4.3
  - Commit group: version
- [ ] T4.5 User Manual Verification

- Phase completion commit: pending

## Phase 5: Desktop Settings per agent

- Phase dependencies: P2

### Outcome

The desktop app's Settings show and manage each agent's global copy, with "Install for all", through the core's rules, and never touch a project copy. Manual verification: in the app against temporary folders, install, update, and remove each agent's copy, run "Install for all", and see each row's version, state, and acknowledgement; `task check` passes.

- [ ] T5.1 Change the skill Tauri commands (`skill_install`, `skill_update`, `skill_remove`, and the status they read) from a harness to an agent from `AGENTS`, refusing other names with `AGENT_UNKNOWN`, plus an install-for-all command; Tauri command tests (FR-017, FR-018, AC-012).
  - Task dependencies: none
  - Commit group: tauri-skills
- [ ] T5.2 Rework `SkillManager.svelte` and Settings into one row per agent with Install, Update, Remove (confirmed), the newer-copy message, and "Install for all" with its skipped report; Vitest component tests for every state and that no view offers a project install; `svelte-autofixer` clean (FR-017, FR-018, AC-012).
  - Task dependencies: T5.1
  - Commit group: settings-ui
- [ ] T5.3 Make the app's harness display (`format/harness.ts` and every view that shows a session's harness) show a display name for the five seeded harnesses and the stored name for any other; Vitest tests for both (FR-025, AC-018).
  - Task dependencies: none
  - Commit group: harness-display
- [ ] T5.4 User Manual Verification

- Phase completion commit: pending

## Phase 6: The agent choice on "Add a project"

- Phase dependencies: P4, P5

### Outcome

On #22's "Add a project" page the person chooses agents beside global or per project, and gets the right result: global copies installed by the app, or the exact CLI command for their agent to run in the repository; the harness option offers the stored list. Manual verification: use the page for one agent, several, and all, globally and per project, and paste a per-project prompt into an agent in a scratch repository; `task check` passes.

- [ ] T6.1 Extend the "Add a project" page: agent choice (one, several, all; at least one) beside the existing global (recommended) or per-project choice; global installs through the Tauri commands; per project adds `ornotes skills install --project --agent <agent>...`, built from the agent table, and the commit step to the prompt; the harness option reads the stored list and keeps a free name with the `ornotes harness add` step; Vitest tests pin the commands for one agent, several, and all, globally and per project, and that per project installs nothing; `svelte-autofixer` clean (FR-019, AC-013).
  - Task dependencies: none
  - Commit group: add-project
- [ ] T6.2 Run `task check` on the merged tree of every lane and fix anything the join broke (AC-015).
  - Task dependencies: T6.1
  - Commit group: join-check
- [ ] T6.3 User Manual Verification

- Phase completion commit: pending

## Phase 7: Known harnesses

- Phase dependencies: P1

### Outcome

Harnesses are a stored, machine-wide list: schema version 6 seeds it, `ornotes harness list` and `ornotes harness add` read and grow it with an event per addition, and every `--harness` validates against it with advice that leads to one deliberate `harness add`. Manual verification: migrate a copy of a version-5 database and check the backup, the five seeded names, and unchanged sessions; follow a `HARNESS_UNKNOWN` refusal's advice to a started session; `task check` passes.

- [ ] T7.1 Add schema version 6: the `harnesses` and `harness_events` tables, the seed of `claude-code`, `codex`, `t3-code`, `antigravity`, and `cursor` with one seeded `added` event each, and the backup (`ornotes.db.backup-v5-<time>`); migration tests for the backup, the seed, and unchanged session harnesses, including an unlisted legacy one (FR-021, AC-016).
  - Task dependencies: none
  - Commit group: harness-schema
- [ ] T7.2 Replace the `HARNESSES` constant with reads of the stored list in every harness validation (`session start`, `session resume`, `instructions --harness`, `instructions add --layer harness`); `HARNESS_UNKNOWN` lists the known harnesses in `details.harnesses` and quotes `ornotes harness list` and `ornotes harness add <the name given>`; core tests for each path and that a refusal changes nothing (FR-024, AC-017).
  - Task dependencies: T7.1
  - Commit group: harness-rules
- [ ] T7.3 Add `ornotes harness list` (read) and `ornotes harness add <name> [--reason] [--session]` (write; `INVALID_NAME`, `NO_CHANGE`, blank reason `INVALID_INPUT`; the event in the same transaction), classified in `Command::kind()`; CLI tests for each, and an advice test that extracts the commands from a `HARNESS_UNKNOWN` refusal, runs them, and retries the refused `session start` to success (FR-015, FR-022, FR-023, FR-024, AC-017).
  - Task dependencies: T7.2
  - Commit group: harness-cli
- [ ] T7.4 User Manual Verification

- Phase completion commit: pending

## Phase 8: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria.

- [ ] T8.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending owner approval.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
