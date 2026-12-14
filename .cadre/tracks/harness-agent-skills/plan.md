# Plan: Orc Notes skills for Claude Code, Codex, Antigravity, and Grok Build

- Track: `harness-agent-skills`
- Spec revision: 7
- Plan revision: 7
- Status: proposed

The track declares no Cadre dependency. It starts only once `agent-friction`, `sync-service` through phase 7, and `wake-triggers-deadlines` have merged their pull requests on `main`; T1.1 checks that, and stops and reports if any hasn't. The owner answered the spec's questions Q1 to Q11 on 2026-12-14, accepting every recommendation, and pull request #229 recorded the answers in the register; T1.2 checks that they still stand.

- **One pull request per phase** against `main`, each reviewed under `docs/agents/review.md` and ready only when CI's `task check` is green at its head. A phase builds on the previous phase's branch, and merges `main` in once that phase has merged. The track's Cadre bookkeeping travels in the phase's pull request.
- **Contract:** the `skills` commands' change is breaking (ADR 0004). It lands in phase 3 with the skill's text and the contract test in the same commit, and ships in a minor version after the track, under `docs/operations/release.md`.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, `~/.codex`, `~/.agents`, `~/.gemini`, `~/.grok`, or `~/.cursor`, and never reach `https://orc.ex3.dev`. Every try-out sets temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and `CARGO_TARGET_DIR` stays inside the worktree.
- Never open anything on the owner's desktop or capture its screen. App screens come from headless Chromium over the dev fixtures.
- Every User Manual Verification task is run by agents, headless, with temporary data, and its evidence is recorded in the execution record and the phase's pull request; the owner runs none (NFR-007). A part no agent can reach headless is recorded as not checked.
- Write each test first and see it fail for the right reason before the code that passes it. Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and asserts only what its name says.
- Each CLI change updates `skills/orcnotes/SKILL.md`, the contract lists, and the skill text tests in the same commit.
- Every Svelte change goes through the `svelte` MCP server's docs, and `svelte-autofixer` runs on each changed component until it reports nothing.
- Before each push, run the tests the change affects, `task fmt` for the touched files, Prettier on the touched docs, and `scripts/check-names.sh` after `git add`. Desktop crate tests run through `scripts/test-desktop.sh`. CI runs `task check`; nothing merges until it is green at the head.
- Bring `main` in by merge, never rebase; never force-push.

## Phase 1: Start conditions and the decisions

- Phase dependencies: none

### Outcome

The tracks this one follows have merged and `main` is in the branch. The register's entry of 2026-12-14 with the owner's answers to Q1 to Q11, and its dated notes on the decisions they narrow or confirm, still stand and agree with every doc merged since. An ADR records the skill folders, the shared folder, and the other skill folders the gate reads. The glossary names the new built-in harnesses and any new term. No product code changes.

Manual verification (agents, headless): every relative link and anchor in the touched docs resolves; the agreement search of FR-050 names each doc that mentions the skill's folders or harness list and says whether it agrees, was amended, or got a note; Prettier and `scripts/check-names.sh` pass.

- [ ] T1.1 Check the start conditions first: the pull requests of `agent-friction`, `sync-service` phases 6 and 7, and `wake-triggers-deadlines` have merged on `main` (`gh pr list --state merged` and each track's state). If any hasn't, stop and report, and merge nothing. Only then merge `main` into the track's branch. Re-read `docs/research/agent-skills-per-harness-2026-12-14.md` and spot-check each table row against its cited page; record any vendor change since 2026-12-14 in the phase learning, and stop for a revise if a folder moved.
  - Task dependencies: none
  - Commit group: start
- [ ] T1.2 Load `docs-governance` and `domain-modeling`. Check that the register's entry "Install the Orc Notes skill for each managed harness" of 2026-12-14 and its dated notes on "Scope workspaces to repositories and keep data out of them", "Keep the desktop app read-only for work", "Install and update the skill from the CLI", "Gate writes on a current, acknowledged skill", and "Show each session's overview in the app, and let agents register harnesses" still match the spec, and that no later entry changes them; if one does, stop and route the track through Cadre's revise. Run the agreement search over the docs merged since 2026-12-14 and record each outcome in the phase learning.
  - Task dependencies: T1.1
  - Commit group: decisions
- [ ] T1.3 Write ADR 0029 (or the next free number), "Skill folders per managed harness": the table of managed harnesses, Orc Notes' two skill folders, the other skill folders and per-project folders the gate reads, why the shared folder, and how a vendor's move is handled. List it in `docs/adr/README.md`. Update `GLOSSARY.md`: the **Harness** entry's built-in list (Q10), and **Skill folder** and **Managed harness** if the domain model keeps them.
  - Task dependencies: T1.2
  - Commit group: decisions
- [ ] T1.4 User Manual Verification

- Phase completion commit: pending

## Phase 2: Skill folders in the core

- Phase dependencies: P1

### Outcome

`orcnotes-core`'s `skill` module holds the table of managed harnesses and folders (FR-001 to FR-004) and installs, refreshes, reads, and removes Orc Notes' copy per skill folder, with today's rules in each. The harness module builds in `antigravity` and `grok-build` (FR-006). The CLI and the app compile against the new API, and keep Claude Code's folder only until phases 3 and 4; the one change agents see in this phase is the two new built-in harnesses (T2.3).

Manual verification (agents, headless): `cargo test --locked -p orcnotes-core` passes; a throwaway test binary run with a temporary `HOME` resolves every folder under it and nothing outside it; with `CODEX_HOME` and `GROK_HOME` set, the deprecated Codex folder and Grok Build's folder move and the shared folder doesn't.

- [ ] T2.1 Tests first, then the table: `SkillFolder` (`claude`, `agents`) and `ManagedHarness` (`claude-code`, `codex`, `antigravity`, `grok-build`) with the folders each is served by, the other skill folders it reads, and the per-project folders it reads, resolved from `HOME`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, and `GROK_HOME` (FR-001 to FR-004). Tests: each harness's folders under a temporary `HOME`; `CLAUDE_CONFIG_DIR` moving Claude Code's folder only; `CODEX_HOME` not moving the shared folder; an empty variable treated as unset; Grok Build's `~/.codex/skills/` as its own entry under `HOME`, still checked when `CODEX_HOME` moves Codex's folder elsewhere, and merged with Codex's into one folder read by both when `CODEX_HOME` is unset; `~/.claude/skills/` as one of Grok Build's other skill folders when `CLAUDE_CONFIG_DIR` moves Claude Code's folder, and the same folder as Claude Code's, with Grok Build as a reader, when it's unset; two entries reaching one folder through a symbolic link listed once; with none of these folders created yet, the unset-`CODEX_HOME` and unset-`CLAUDE_CONFIG_DIR` cases still merged, through the same path function as the refusal (FR-002, FR-003, FR-025).
  - Task dependencies: none
  - Commit group: table
- [ ] T2.2 Tests first, then per-folder operations: install, refresh, status, and remove for a skill folder, keeping the marker, no downgrade (`SKILL_NEWER_THAN_CLI`), the symbolic-link refusals at each of the three levels, `NO_CHANGE` for a missing copy, and removal of the `orcnotes` folder only when empty (FR-005, FR-011, FR-013, NFR-003). A file without Orc Notes' marker reads as `foreign`, a state of its own, and is never rewritten, refreshed, or removed, and install and remove refuse it (FR-007), with tests in Claude Code's folder and the shared one. Reading of other skill folders' and per-project folders' copies, returning each with its readers and state (FR-003, FR-004). Keep `skill::path()` and its callers working on Claude Code's folder.
  - Task dependencies: T2.1
  - Commit group: operations
- [ ] T2.3 Tests first, then built-in `antigravity` ("Antigravity") and `grok-build` ("Grok Build") in `harness::BUILT_IN` (FR-006): `harness list` shows each once as built in, including on a database where it was registered; a replayed `harness.add` for either is accepted under issue #217's rule; sessions start and resume with either. Check the session overview and `contract.rs` for the harness list, and update `skills/orcnotes/SKILL.md`'s list of built-in harnesses and its text test in the same commit.
  - Task dependencies: none
  - Commit group: built-in-harnesses
- [ ] T2.4 User Manual Verification

- Phase completion commit: pending

## Phase 3: The CLI and the skill's text

- Phase dependencies: P2

### Outcome

`orcnotes skills install`, `status`, and `remove` work per harness and for all (FR-010 to FR-015); the gate refreshes both folders, requires the session's harness to be served, and refuses on stale copies in other skill folders and per-project folders (FR-020 to FR-024); a build that isn't the installed CLI also needs a temporary `HOME` (FR-025); the skill describes all of it and the after-compaction steps per harness near its top (FR-040 to FR-043); the contract pins every addition.

Manual verification (agents, headless), with a temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR` and the built binary linked as the only `orcnotes` on a temporary `PATH`: run each of AC-001 to AC-011, AC-013, and AC-016 as a command sequence, recording the output and `find "$HOME" -type f` before and after; `task bench` passes; `cargo test --locked -p orcnotes` passes.

- [ ] T3.1 Tests first (`crates/orcnotes/tests/skills.rs`), then `skills install --harness <harness>... | --all` and `skills remove --harness <harness>... | --all` (FR-010, FR-011, FR-013), with the refusals for no flag, both forms, an unmanaged harness (`t3-code` naming Claude Code and Codex), every folder current (`NO_CHANGE`), and the shared folder (`SKILL_FOLDER_SHARED` or the name ADR 0029 settles). Tests assert the exact files written under the temporary `HOME` (AC-001 to AC-003, AC-005, AC-009). Update `SKILL.md`, `cli.rs`'s help text, and `contract.rs`.
  - Task dependencies: none
  - Commit group: commands
- [ ] T3.2 Tests first, then `skills status [--harness <harness>]` (FR-012): every managed harness with its folder and state, with a copy without the marker shown as `foreign` (FR-007), then other skill folders' and per-project copies with their readers, then the acknowledgement, in text and JSON (AC-004). Update `SKILL.md` and `contract.rs`.
  - Task dependencies: T3.1
  - Commit group: commands
- [ ] T3.3 Tests first (`crates/orcnotes/tests/skill_gate.rs`), then the gate (FR-020 to FR-024): refresh of every Orc Notes folder holding an outdated copy with one notice each (AC-006); `SKILL_MISSING` while no copy exists; the per-harness refusal for a session write, with `t3-code` served by either folder and registered harnesses by any (AC-007); the other-copy and per-project refusals over every folder FR-003 and FR-004 list (AC-008); the foreign-copy refusal, and writes held while a copy without the marker sits in a skill folder (FR-007, AC-016); the refusals' place in the fixed order, and none holding a `skills` command. Each refusal's advice is run by a test, as the actionable-refusals pattern asks. Add every new code to `ErrorCode::ALL` inside the range `skill_text.rs` reads, and to `SKILL.md`'s order of refusals and error codes table.
  - Task dependencies: T3.1
  - Commit group: gate
- [ ] T3.4 Tests first, then the installed-CLI check (FR-025, AC-010). The comparison is a pure function, from `HOME`, the account's homes (the password database's and, in a debug build, `ORCNOTES_TEST_ACCOUNT_HOME`'s), and `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, and `GROK_HOME`, to the refusal or none. Unit-test it on its own over temporary folders and symbolic links: `HOME` unset, empty, or equal to either account home; each variable inside and outside `HOME`, including outside through `..` and through a symbolic link; a variable naming a folder that doesn't exist yet, judged by its nearest existing parent, inside and outside `HOME`; a missing path whose dropped components hold `..`, such as `$HOME/missing/../../../<account home>/.claude`, refused; a symbolic link inside `HOME` to a folder outside it, followed by `..`, judged by where the link leads; and the test variable never letting the password database's home through. The unset and empty `HOME` cases are tested only there. The integration tests run the built CLI only with a temporary `HOME`, using `ORCNOTES_TEST_ACCOUNT_HOME` for the equal-home case, so none runs with the real home or without `HOME`. Update `crates/orcnotes/tests/support/mod.rs` so every test's `HOME` is temporary, `CLAUDE_CONFIG_DIR` sits under it, and `CODEX_HOME` and `GROK_HOME` are removed or set under it; do the same in `scripts/test-desktop.sh` and the bench task; add a guard test that fails if a run writes outside the temporary `HOME` (NFR-006); and update `SKILL.md`'s `NOT_INSTALLED_CLI` row and `docs/development/cli.md`'s try-out steps.
  - Task dependencies: T3.3
  - Commit group: gate
- [ ] T3.5 Tests first (`crates/orcnotes/tests/skill_text.rs`), then the skill's text (FR-040 to FR-044, AC-013): a section near the top on which harness loads the skill from where, the shared folder, and installing for your own harness; the after-compaction steps per harness (Claude Code `/orcnotes`; Codex `$orcnotes` or the file; Antigravity the file; Grok Build `/orcnotes`), then `session check --reload`, inside the first 16,000 bytes; the statement that the skill is long and the instruction to read it in parts to its marker line before `skills ack` and after compaction, inside the same 16,000 bytes (FR-044); the "After compaction" section and the Install section rewritten to match; frontmatter checks for `name` and the 1,024-character `description`. Keep every existing skill text test passing.
  - Task dependencies: T3.2, T3.3
  - Commit group: skill-text
- [ ] T3.6 Update `docs/development/cli.md` (trying a build with a temporary `HOME`, the skill section, the gate's codes), `docs/product/overview.md`'s CLI section, `README.md`'s first steps and removal, `docs/operations/install.md`'s "Install the skill" and each removal step (`orcnotes skills remove --all`), and the setup prompt in `crates/orcnotes-core/src/setup_prompt.rs` with its test (FR-051). Run Prettier on the docs.
  - Task dependencies: T3.5
  - Commit group: docs
- [ ] T3.7 User Manual Verification

- Phase completion commit: pending

## Phase 4: Settings in the desktop app

- Phase dependencies: P3

### Outcome

Settings' Versions group shows a row per skill folder with the harnesses it serves and Install, Update, and Remove, confirms removal of the shared copy, and lists stale copies in other skill folders and per-project folders read-only (FR-030 to FR-033). The app's commands take a skill folder's ID, and ADR 0007 and the design doc's contract agree.

Manual verification (agents, headless): `scripts/test-desktop.sh` passes, with each skill command writing only its folder's copy under a temporary `HOME`; the front end's tests pass; headless Chromium over the dev fixtures, at 1440 px and at phone width, in light and dark, shows both rows, the confirmation naming Codex, Antigravity, and Grok Build, and a stale other copy listed read-only (AC-012); `task app:dev`'s precondition refuses without a temporary `HOME` (AC-017); `svelte-autofixer` reports nothing on each changed component.

- [ ] T4.1 Tests first (`apps/desktop/src-tauri`), then the commands: `app_versions` returns `skill_folders: [{id, path, harnesses, installed, version, content, copy}]` and `other_copies: [{path, harnesses, copy}]`, `copy` being `outdated`, `newer`, `foreign`, or `unreadable` (FR-031), in place of `skills` and `project_copies`; `skill_install`, `skill_update`, and `skill_remove` take `{ folder }` and refuse an unknown one (FR-032). The capability and command tests pin them; the isolation test keeps every path under a temporary `HOME`. Amend ADR 0007 with a dated note and update `docs/design/desktop-app.md`'s command table and Versions description.
  - Task dependencies: none
  - Commit group: app-commands
- [ ] T4.2 Tests first (Vitest), then the front end: the fixtures and `versions.ts` take the new shape; `SkillManager.svelte` shows one row per folder with the harnesses' display names, state, and actions, and a confirmation before removing the shared copy that names the three harnesses (FR-030); a `foreign` copy's row in plain words with no action (FR-030); the other copies' list (FR-031); the no-database screen's first steps give the new install command (FR-033). Follow the quiet-neutral treatment and the `impeccable` craft rules; use the `svelte` MCP server and `svelte-autofixer`.
  - Task dependencies: T4.1
  - Commit group: app-ui
- [ ] T4.3 Re-capture any README screenshot of Settings that shows the skill rows, from the made-up `acme-shop` demo in headless Chromium as `docs/screenshots/` says, or record that none shows them.
  - Task dependencies: T4.2
  - Commit group: app-ui
- [ ] T4.4 Tests first where a script can be tested, then `task app:dev`'s precondition in `Taskfile.yml` and `docs/development/desktop-app.md`'s run steps (FR-034, AC-017). The precondition refuses while `HOME` is unset, empty, or the account's home, found from the sixth field of `getent passwd` on Linux and the ninth of `id -P` on macOS and compared by canonical path (FR-025's rules), and while `CLAUDE_CONFIG_DIR` is unset or outside `HOME`, or `CODEX_HOME` or `GROK_HOME` is outside it. The doc's steps export `CARGO_HOME`, `RUSTUP_HOME`, `ASDF_DATA_DIR`, `pnpm_config_store_dir` (from `pnpm store path`), and `pnpm_config_cache_dir` (from `pnpm cache path`) from the real home first, then set a temporary `HOME` and `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` under it. Run each refusal case and the passing steps headless, then, under the moved `HOME`, `cargo --version`, `pnpm store path` and `pnpm cache path` naming the real home's folders, and `pnpm install --frozen-lockfile --offline` in `apps/desktop` with the pinned pnpm; test the account-home lookup with a home that has a space in it, without opening the app's window.
  - Task dependencies: none
  - Commit group: app-dev
- [ ] T4.5 User Manual Verification

- Phase completion commit: pending

## Phase 5: Track-level User Manual Verification

### Outcome

Agents verify the whole track against the specification and every acceptance criterion, headless, with temporary data, and record the evidence; the owner runs no check.

- [ ] T5.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
