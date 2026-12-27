# Plan: Orc Notes skills for Claude Code, Codex, Antigravity, and Grok Build

- Track: `harness-agent-skills`
- Spec revision: 8
- Plan revision: 8
- Status: proposed

The start conditions are met: `agent-friction`, `sync-service` through phase 7, and `wake-triggers-deadlines` have merged (checked on 2026-12-27 at `1c8f5747`). No owner decision or ADR since 2026-12-14 changes an answer Q1 to Q11.

Three pull requests against `main`, one per phase. Sizes are estimates of changed lines, tests and docs included.

| Pull request | Delivers | Size | After |
| --- | --- | --- | --- |
| 1, phase 1 | Folder table, foreign copies, Windows home (#351), isolation (#230), two built-in harnesses, ADR 0033 | about 900 | none |
| 2, phase 2 | The CLI's commands and gate, the skill's text, every doc and script that names the command | about 1,800 | 1 |
| 3, phase 3 | Settings per skill folder | about 800 | 1 |

Pull requests 2 and 3 can be built side by side. `main` can be released after 1 and after 2, and not with 3 and without 2, since only 2 refreshes the shared copy after an upgrade. The breaking change ships in a minor version (ADR 0004).

**Windows.** CI's Windows job runs the core's and the CLI's tests on every pull request, so each criterion marked **W** in the spec needs its tests to run there, not be `cfg(unix)`. The desktop crate's tests don't run on Windows; Settings there rests on the core's tests and a fixture with Windows paths. The installer script runs only on GitHub's runner, in the release workflow and its dry run. Nothing is checked on a person's PC.

Rules for every phase:

- Never run the CLI or the app with the real home, never read or write a real harness folder or Orc Notes' real data, and never reach `https://orc.ex3.dev`. Every try-out sets a temporary `HOME` (and `USERPROFILE` on Windows), `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR` inside that home, and clears `CODEX_HOME` and `GROK_HOME`.
- Open nothing on the owner's desktop and capture nothing of it. App screens come from headless Chromium over the dev fixtures.
- Agents run every User Manual Verification task, headless, and record its evidence in the execution record and the pull request. What no agent can reach headless is recorded as not checked.
- Write each test first and see it fail for the right reason. Tests follow `docs/development/writing-tests.md` and `gwt-tester`.
- A CLI change updates `SKILL.md`, the contract lists, and the skill text tests in the same commit.
- Before each push, run the affected tests, lint, and format, and `scripts/check-names.sh` after `git add`. Nothing merges until CI is green at the head. Bring `main` in by merge; never force-push.

## Phase 1: Skill folders, a safe home, and the built-in harnesses

- Phase dependencies: none

### Outcome

The core knows every folder on the three systems, never touches a file Orc Notes didn't write, and finds the home folder on Windows where the harnesses do. A build that isn't the installed CLI can't reach the real home. Sessions name `antigravity` and `grok-build` without registering them. Commands keep their form, and still manage Claude Code's copy only.

Manual verification (agents, headless): the built CLI, with a temporary home, runs each refusal of AC-010 that needs no missing `HOME`, the foreign copy of AC-014, and AC-011's sessions, with the files under the temporary home listed before and after; CI's Windows job is green and its log shows the W tests of AC-002, AC-009, AC-010, and AC-014 ran.

- [x] T1.1 Record how the decisions read now (FR-050): with `docs-governance` and `domain-modeling`, add the register's dated note for Windows and #230, write ADR 0033, "Skill folders per managed harness" (or the next free number), add ADR 0026's note on the built-ins, and update `GLOSSARY.md` for **Harness**, **Managed harness**, and **Skill folder**. Run the agreement search over what merged since this revision; if an owner decision now changes the spec, stop and report. <!-- commit: 29c832f2d64154d57b6300c6a526f1380fdc0f8c -->
  - Task dependencies: none
  - Commit group: decisions
- [x] T1.2 Tests first, then the table and the home (FR-001 to FR-004, AC-002): a pure function from the system and its variables to `<home>`, used by every caller, and the table of skill folders, other skill folders, and per-project folders with their readers. Leaves the callers on Claude Code's folder. <!-- commit: 7d0af63b4350efc02d7c9e17bee9455025cb3575 -->
  - Task dependencies: none
  - Commit group: folders
- [x] T1.3 Tests first, then install, refresh, read, and remove for any skill folder, with the `foreign` state and `SKILL_FOREIGN_COPY` in the core, the CLI, and Settings' existing row (FR-007, NFR-001, AC-009, AC-014). On Windows the link tests use a junction, which needs no special right. <!-- commit: 7d0af63b4350efc02d7c9e17bee9455025cb3575 -->
  - Task dependencies: T1.2
  - Commit group: folders
- [x] T1.4 Tests first, then the isolation check (FR-025, AC-010): one core function over the variables and the account's homes, with `ORCNOTES_TEST_ACCOUNT_HOME` in debug builds, unit-tested for every case. Then set what it needs in `crates/orcnotes/tests/support/mod.rs`, `scripts/test-desktop.sh`, `scripts/test-windows.sh`, `scripts/bench-cli.sh`, and `scripts/release/dry-run-linux.sh` (NFR-003), and update `docs/development/cli.md`, the skill's `NOT_INSTALLED_CLI` row, and ADR 0006's note. <!-- commit: 8176b2e1cbcd8d2f576c1eecee2af257196844fa -->
  - Task dependencies: T1.2
  - Commit group: isolation
- [x] T1.5 Tests first, then the built-in harnesses (FR-006, FR-008, AC-011): the core's list, a replayed registration of each ID, also under another display name, the app's names and its Add a project list, the setup prompt's text for each, and the skill's list. <!-- commit: b54d98755d5d9fd26b8209d52a76b443cb71a8f1 -->
  - Task dependencies: none
  - Commit group: harnesses
- [x] T1.6 User Manual Verification <!-- commit: c2035ab8cb3cd7fdf8e99eb188ca0fe396b9fdba -->

- Phase completion commit: `c2035ab8cb3cd7fdf8e99eb188ca0fe396b9fdba`

## Phase 2: The CLI, the gate, and the skill's text

- Phase dependencies: P1

### Outcome

`orcnotes skills install`, `status`, and `remove` work per harness and for all, an upgrade refreshes both copies, the gate covers every copy a managed harness loads, and the skill, docs, scripts, and messages say so.

Manual verification (agents, headless): the built CLI, linked as the only `orcnotes` on a temporary `PATH` with a temporary home, runs AC-001 and AC-003 to AC-008 as command sequences, with the output and the files under the home recorded; `task bench` passes; CI's Windows job is green and its log shows the W tests of AC-001, AC-004, and AC-006 ran; a dry run of the release workflow passes AC-015 on GitHub's runner.

- [x] T2.1 Tests first, then `skills install`, `remove`, and `status` (FR-010 to FR-013, FR-015, AC-001, AC-003 to AC-005), with the contract, the help text, and the skill's rows. <!-- commit: 627cf609ab19cae2656beb6bd16eb6f181d17594 -->
  - Task dependencies: none
  - Commit group: commands
- [x] T2.2 Tests first, then the gate (FR-020 to FR-024, AC-006 to AC-008): the refresh of both folders, the harness check with `--harness` on `session start` and `resume`, the other-copy refusal, and the order. Each refusal's advice is run by a test. Add the codes to `ErrorCode::ALL`, the contract, and the skill, and amend ADR 0006. <!-- commit: 34a89c07172d745bd1844252f2a8dc784ea86290 -->
  - Task dependencies: T2.1
  - Commit group: gate
- [x] T2.3 Tests first, then the skill's text (FR-040 to FR-043, AC-013): folders per harness, naming the skill in Codex, and the after-compaction steps and read-in-parts rule within the first 16,000 bytes. <!-- commit: 09ef124a3ae1e559684e2fc14462c3ca915dae3b -->
  - Task dependencies: T2.2
  - Commit group: skill-text
- [x] T2.4 Everything that names the old command or the old folders (FR-042, FR-051, AC-016): `README.md`, `docs/product/overview.md`, `docs/operations/install.md` with removal and naming the skill in Codex, `docs/operations/rename-from-or-notes.md`, `docs/development/cli.md`, the setup prompt and its repository rule, the app's messages in `DatabaseState.svelte`, `SyncSettings.svelte`, and `src-tauri/src/error.rs`, and `scripts/bench-cli.sh`. Finish with a search of the repository. <!-- commit: b941807ec6e2a4b5fb00367b3ecaf2f8cac1ea0e -->
  - Task dependencies: T2.3
  - Commit group: docs
- [x] T2.5 `scripts/release/try-windows-installer.sh` installs with `--all` while `HOME` names another folder, and checks both copies in the runner's profile (AC-015). Try it only through the release workflow's dry run on GitHub. <!-- commit: f86ab86cb45625ce8e4e0989574a00e7f110bf2b -->
  - Task dependencies: T2.1
  - Commit group: installer-check
- [x] T2.6 User Manual Verification <!-- commit: f86ab86cb45625ce8e4e0989574a00e7f110bf2b -->

- Phase completion commit: `f86ab86cb45625ce8e4e0989574a00e7f110bf2b`

## Phase 3: Settings in the desktop app

- Phase dependencies: P1

### Outcome

Settings shows and manages a copy per skill folder, confirms before removing the shared one, and lists stale copies elsewhere read-only. A development build can't change the real folders.

Manual verification (agents, headless): `scripts/test-desktop.sh` and the front end's tests pass; headless Chromium over the fixtures, at 1440 px and phone width, light and dark, shows AC-012's screens; `svelte-autofixer` reports nothing on each changed component.

- [x] T3.1 Tests first, then the app's commands (FR-031, FR-032, FR-034): a skill folder's ID in `skill_install`, `skill_update`, and `skill_remove`, the folders and other copies in `app_versions`, and the development build's refusal through the core's check. Amend ADR 0007, `docs/design/desktop-app.md`, and the run steps in `docs/development/desktop-app.md`. <!-- commit: 1c306e9e92bba226bd7a90456ec7ed4232dbb4e8 -->
  - Task dependencies: none
  - Commit group: app-commands
- [x] T3.2 Tests first, then the front end (FR-030, FR-031, AC-012): a row per folder, the confirmation, the foreign row, the other copies, and a fixture with Windows paths, under the design decision and with the `svelte` MCP server. Re-capture a README screenshot only if it shows these rows. <!-- commit: a823bd35da714c2af786f53e098a0c9cf24a953a -->
  - Task dependencies: T3.1
  - Commit group: app-ui
- [x] T3.3 User Manual Verification <!-- commit: a823bd35da714c2af786f53e098a0c9cf24a953a -->

- Phase completion commit: `a823bd35da714c2af786f53e098a0c9cf24a953a`

## Phase 4: Track-level User Manual Verification

### Outcome

Agents check the merged result against every acceptance criterion, headless, with temporary data, and record the evidence. They list what couldn't be checked, among it a real harness loading the skill on Windows. The owner runs no check.

- [x] T4.1 User Manual Verification <!-- commit: 5d4c9745897d73eacf87abb73a82fde9e91ee0b8 -->

- Phase completion commit: `5d4c9745897d73eacf87abb73a82fde9e91ee0b8`

## Approval

Pending.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
