# Specification: Rename OR Notes to Orc Notes

- Track: `rename-orc-notes`
- Type: `feature`
- Revision: 1
- Status: proposed

## Goal and scope

On 2026-11-29 the owner decided to rename the product. In the owner's words, relayed by the orchestrator: the product becomes **Orc Notes**, "as in the orc from Lord of the Rings; ORC also abbreviates orchestrator". The same day the owner fixed every name:

| What | Today | After this track |
| --- | --- | --- |
| Product name, as people read it | OR Notes | Orc Notes |
| CLI binary | `ornotes` | `orcnotes` |
| Reference scheme | `ornotes://` | `orcnotes://` |
| App bundle identifier | `com.exaby73.ornotes` | `com.hexsis.orcnotes` |
| Data folder | `~/Library/Application Support/com.exaby73.ornotes/` | `~/Library/Application Support/com.hexsis.orcnotes/` |
| Database file | `ornotes.db` | `orcnotes.db` |
| Homebrew cask | none | `orc-notes` (track `release-homebrew`) |
| Repository | `Hexsis-LLC/or-notes` (moved from `exaby73/or-notes`) | `Hexsis-LLC/orc-notes` |
| Copyright | Hexsis Limited, MIT (on PR #22's branch) | unchanged |
| Environment variable | `ORNOTES_DATA_DIR` (and the test-only `ORNOTES_WRITE_FIXTURES`) | `ORCNOTES_DATA_DIR` (`ORCNOTES_WRITE_FIXTURES`) |
| Crates | `ornotes-core` (`ornotes_core`), `ornotes`, `ornotes-desktop` (`ornotes_desktop`) | `orcnotes-core` (`orcnotes_core`), `orcnotes`, `orcnotes-desktop` (`orcnotes_desktop`) |
| Front-end package | `ornotes-desktop` | `orcnotes-desktop` |
| Skill | `skills/ornotes/`, name `ornotes`, installed into `<skills folder>/ornotes/` | `skills/orcnotes/`, name `orcnotes`, installed into `<skills folder>/orcnotes/` |

The owner also decided that the existing data folder moves once and automatically, with a backup and a clear notice, that its tests never touch real data, and that an old `ornotes://` link, an old `ornotes` binary, or an old `ornotes` skill left on a machine is handled "in strict style: refuse with advice that works". The register's decisions titled "OR Notes" get dated Changed notes, not rewrites.

**Order.** The rename lands after PRs #22 (`desktop-app`, branch `feat/desktop-app`) and #38 (`tracking-health`, 0.3.0, branch `feat/tracking-health`) merge into `main`, and is planned against `main` as it will be then. Phase 1 (the register entry and the Changed notes on decisions already on `main`) has no such prerequisite and lands in the planning pull request; every later phase waits for both merges. PR #41 (`agent-skills`, planned as 0.4.0) is planned to land after this track; if it merges first, Phase 3 covers what it adds too (FR-011).

**Version.** Nothing has been released, and #38 already set the workspace to 0.3.0, so the rename ships inside 0.3.0, the first release, as the owner decided ([decision](../../../docs/product-decisions.md#rename-or-notes-to-orc-notes)). Under ADR 0004 the rename is a breaking change to the CLI's contract (its command name, scheme, environment variable, error codes); the owner's decision and this spec's approval are that approval, and the version doesn't move again for it.

In scope:

- The register entry and Changed notes (FR-001), ADR 0012, and amendments to ADRs 0002, 0003, 0004, 0006, and 0011.
- One source for every name (FR-002), and the mechanical rename of crates, packages, binaries, the skill, scripts, tasks, tests, and docs (FR-003).
- The one-time, automatic move of the data folder with a backup and a notice (FR-004, FR-005).
- Strict handling of old environment variables, old references, and old binaries and skills left on a machine (FR-006 to FR-008).
- Everything PRs #22 and #38 add that names the product (FR-010), and PR #41's additions if it lands first (FR-011).
- A check that no old name survives outside an allowlist (FR-012).
- The repository rename, done by the owner, and the docs that follow it (FR-013).
- The steps the owner's own machine needs, as a runbook (FR-014).
- A Cadre refresh that renames `.cadre/product.md`, `.cadre/guidelines.md`, `.cadre/tech-stack.md`, and the project's name.

Out of scope:

- Releasing, the Homebrew cask, the updater, and signing: track `release-homebrew`.
- Rewriting history: archived Cadre tracks, receipts, execution journals, ADR bodies, and register "Accepted" text keep the old names as dated records.
- Rewriting stored data: entry bodies, log lines, instructions, and reasons that agents wrote with `ornotes` commands or `ornotes://` links stay as written (FR-007).
- Changing anything in `~/Library/Application Support/com.exaby73.ornotes`, `~/.claude`, or `~/.local/bin` on the owner's machine from this track's agents. The runbook (FR-014) is for the owner, or an agent the owner asks.
- Skills outside this repository, such as the owner's global `orchestrate` and `ornotes` skills in their own repositories.

## Functional Requirements

- FR-001: **Register.** `docs/product-decisions.md` holds the new entry "Rename OR Notes to Orc Notes", accepted 2026-11-29, and dated Changed notes, never rewrites, on each decision whose text names the product, the CLI, the scheme, the repository, the identifier, or the skill: on `main`, "Host OR Notes on GitHub", "Track issues in GitHub Issues", "Give agents a CLI and nothing else", "Install and update the skill from the CLI", and "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite"; from PR #22, "Move OR Notes to Hexsis and make Hexsis Limited its copyright holder" (the repository rename it deferred is now done), "Use concept C, Lookout, as the Orc Notes mascot and app icon" (the app now carries the name), and "Show every update setting, built and switched off" (its repository constant). Headings keep their text, so every anchor in the repository and in shipped refusal advice still resolves. The register's opening line says "Orc Notes (formerly OR Notes)". This spec's compatibility decisions (FR-004 to FR-008) are recorded as Changed notes on the rename entry once the owner approves them.
- FR-002: **One source for names.** The core's `names` module (from PR #22) holds the product name, the CLI's name, the scheme, the bundle identifier, the data folder's name, the database file's name, the environment variable's name, the skill's name, the repository, and, separately, each legacy name (`LEGACY_PRODUCT`, `LEGACY_CLI`, `LEGACY_SCHEME`, `LEGACY_IDENTIFIER`, `LEGACY_DATABASE_FILE`, `LEGACY_ENV_PREFIX`, `LEGACY_SKILL`). Code builds every user-visible name, path, and advice string from it. Tests fail when `tauri.conf.json`'s `productName`, `identifier`, window title, or deep-link schemes, the CLI's binary name in `Cargo.toml`, the skill's frontmatter name, or `updates::RELEASE_REPOSITORY` disagree with it.
- FR-003: **Mechanical rename.** Crate directories (`crates/orcnotes-core`, `crates/orcnotes`), package and library names, the binary, the desktop crate and its binary, `apps/desktop/package.json`'s name, `skills/orcnotes/`, `Taskfile.yml` descriptions, `scripts/install-cli.sh` (installs `orcnotes` into `~/.local/bin`, and its refusal names any `ornotes` it finds there with the exact removal steps), the bench scripts, the workspace `repository` field, every test (environment variables, database paths, expected text), the CLI's help and output, and every refusal's advice use the new names. `Cargo.lock` and `pnpm-lock.yaml` are regenerated, not hand-edited.
- FR-004: **Move the data folder once.** When the CLI or the app resolves the default data folder (no `ORCNOTES_DATA_DIR`) and the new folder holds no database while the old folder is a directory holding `ornotes.db`, the core moves it before anything else touches either folder, under an exclusive lock file in the parent folder:
  1. it copies the database into the new folder as `orcnotes.db` with SQLite's online backup API, so the copy is consistent even with a WAL, and runs `PRAGMA integrity_check` on the copy;
  2. it copies every other file in the old folder (settings, logs, migration backups) unchanged, except the database's `-wal` and `-shm` files;
  3. it writes `moved-from-ornotes.json` in the new folder, naming the old folder, the backup, the time, and the version;
  4. it renames the old folder to `com.exaby73.ornotes.backup-<UTC timestamp>`, untouched: that folder is the backup;
  5. it creates a plain file at the old path, `com.exaby73.ornotes`, whose text says where the data went and where the backup is, so an old `ornotes` binary fails instead of creating a new, empty database there (FR-008).
  The new folder keeps the `0700` permissions ADR 0002 requires. If any step fails, the core removes what it wrote in the new folder, leaves the old folder exactly as it was, and refuses with `DATA_MOVE_FAILED`, naming the step, the path, and the OS error, with advice that works (free space, permissions, or close the other process holding the lock). Once the old path is a plain file, or no old folder exists, resolving the folder does no extra work beyond one `stat`.
- FR-005: **Say that it moved.** The CLI command that performed the move prints one `notice:` line before its output (ADR 0004's notice format), naming the new folder and the backup, and its JSON envelope carries `data_moved: {from, to, backup}`; no later command repeats it. The app shows the same facts once, in a dismissible banner on the workspace list and permanently in Settings > About, reading `moved-from-ornotes.json`. When both folders hold a database (for example after an old binary ran again before the marker existed), every command refuses with `DATA_FOLDERS_CONFLICT`, listing both paths and their sizes and last-change times, and advice that names the exact commands to keep one and set the other aside; nothing is merged or deleted automatically.
- FR-006: **Old environment variables.** Any environment variable whose name starts with `ORNOTES_` makes every command, reads included, refuse with `ENV_VAR_RENAMED`, listing each one in `details.variables` with its replacement, and advice giving the exact `export ORCNOTES_…=<same value>` and `unset ORNOTES_…` lines. The refusal comes before the data folder is resolved, so a setting meant to isolate data can never fall through to the real data folder. `--help` and `--version` still work.
- FR-007: **Old references.** The CLI builds only `orcnotes://` references. Every CLI input that takes a reference refuses an `ornotes://` one with `REFERENCE_SCHEME_RENAMED`, whose advice is the same command with the reference rewritten to `orcnotes://` (same path and query), in backticks. The app registers both schemes: opening an `ornotes://` link opens the same place and shows a quiet toast saying links now start `orcnotes://`, with Copy new link; the app's Markdown rendering treats both schemes as references. Stored text keeps whatever scheme the agent wrote; nothing rewrites it.
- FR-008: **Old binaries and skills.** The CLI refuses writes with `LEGACY_INSTALL_FOUND` while any of these exists, listing each in `details.items` as `{kind, path, remove}`:
  - an executable named `ornotes` on `PATH` (advice: `cargo uninstall --root ~/.local ornotes` when it is `~/.local/bin/ornotes`, otherwise `rm '<path>'`);
  - an `ornotes` skill folder in an agent's global skill folder whose `SKILL.md` carries OR Notes's marker (advice: `rm -r '<path>'`, then `orcnotes skills ack` if the new skill isn't acknowledged yet);
  - an `ornotes` project copy in the current repository (advice: `git -C '<repo>' rm -r '<path>'`, and how to install the new copy as the CLI then supports it).
  Reads still work, and the `skills` commands and `--help`/`--version` are exempt, so the refusal never blocks the commands its advice names. A folder without the marker is never named or removed. The data-folder marker (FR-004 step 5) makes an old binary fail with an I/O error rather than start an empty database; ADR 0012 records what it prints.
- FR-009: **New error codes.** `ENV_VAR_RENAMED`, `REFERENCE_SCHEME_RENAMED`, `LEGACY_INSTALL_FOUND`, `DATA_MOVE_FAILED`, and `DATA_FOLDERS_CONFLICT` join `ErrorCode` inside the range `crates/orcnotes/tests/skill_text.rs` reads (between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`), and the skill describes each. The refusal order puts `ENV_VAR_RENAMED` and the data-folder refusals before `NOT_INSTALLED_CLI`, and `LEGACY_INSTALL_FOUND` with the skill gate; ADR 0006's order and exemptions list them.
- FR-010: **What PRs #22 and #38 add.** The rename covers, at least:
  - from #22: `apps/desktop/src-tauri/tauri.conf.json` (`productName`, `identifier`, window `title`, `plugins.deep-link.desktop.schemes`); `Cargo.toml`s; `ornotes_core::names`; `ornotes_core::store` (`APP_IDENTIFIER`, `DATABASE_FILE`); `ornotes_core::updates` (`RELEASE_REPOSITORY`, `REPOSITORY_URL`, `DISABLED_REASON`'s text); `updater.rs`; the menu (About and Quit take the product name); `deep_link.rs` and the front end's `deep-links.ts`, `copy.ts`, and reference parsing; every user-visible string in Svelte components and routes, Settings and About included; fixtures and `setup-prompts.json`; the "Add a project" page's prompt; the app log file's name; `scripts/bench-desktop.sh`; `docs/design/desktop-app.md`, `docs/design/brand/README.md` (whose note that the app keeps "OR Notes" until this track ends), `docs/development/desktop-app.md`; ADRs 0007, 0008, 0009, and 0011;
  - from #38: the skill text rewritten for 0.3.0, every refusal's advice (`next_steps`), `docs/development/cli.md`'s "Run the 0.3.0 dogfood check", ADR 0010, and the baseline's instruction texts (new workspaces get the new command name; existing workspaces' stored instructions are the agent's to update, FR-014).
  T2.1 regenerates this list from the merged `main` with a search, so nothing either branch adds after this spec is missed.
- FR-011: **What PR #41 adds, if it lands first.** The agent table's folder names (`<folder>/orcnotes`, `.agents/skills/orcnotes`), `skills install|remove|status` advice, the harness commands' advice, its README section, and `docs/development/agent-skills.md`. If #41 lands after this track, its track is revised to the new names before it is implemented; T6.2 records which happened.
- FR-012: **No old name survives by accident.** `scripts/check-names.sh`, run by `task check`, fails when `ornotes`, `OR Notes`, `or-notes`, `com.exaby73`, or `exaby73/or-notes` appears in a tracked file outside an allowlist (`scripts/check-names.allow`) of paths and line patterns that must keep them: the legacy constants and their tests, the migration and its tests, `CHANGELOG`-style dated records (register "Accepted" paragraphs, ADR bodies above their amendment notes), `.cadre/archive/`, `.cadre/receipts/`, and the runbook. Each allowlist line says why.
- FR-013: **Repository rename.** The owner renames `Hexsis-LLC/or-notes` to `Hexsis-LLC/orc-notes` when this track's pull request is ready to merge; GitHub redirects the old address. The workspace `repository` field, `updates::REPOSITORY_URL` and `RELEASE_REPOSITORY`, `AGENTS.md`, `docs/agents/issue-tracker.md` (every `gh` example's `--repo`), and every doc link use the new address; dated records keep the old one, which redirects.
- FR-014: **The owner's machine.** `docs/operations/rename-from-or-notes.md` is a runbook for a machine that ran OR Notes before the rename: install the new CLI (`task install`, now `orcnotes`), run any `orcnotes` command so the data folder moves, follow `LEGACY_INSTALL_FOUND`'s advice to remove the old binary and skill, acknowledge the new skill, have the orchestrator update its own global, harness, and workspace instructions that name `ornotes` commands (with `orcnotes instructions` edits and a reason), and update skills kept outside this repository. Agents follow it on the owner's machine only when the owner asks.
- FR-015: **Docs.** `AGENTS.md` (and `CLAUDE.md`, an identical copy today), `GLOSSARY.md` (its opening line and **Orchestrator**: "ORC in Orc Notes abbreviates orchestrator"; **Reference**: `orcnotes://`), `docs/README.md`, `docs/product/overview.md`, every doc in `docs/development/`, `docs/agents/`, `docs/operations/`, and `docs/design/` use the new names. ADR 0012, "Rename to Orc Notes: one source for names, the data-folder move, and old installs", records FR-002 and FR-004 to FR-008 with the alternatives considered; ADRs 0002, 0003, 0004, 0006, and 0011 (and 0007 to 0010 from the merged branches) get `Amended on` notes.

## Non-Functional Requirements

- NFR-001: **No test touches real data.** The data-folder move takes its parent folder as an argument; tests always pass a temporary folder and never call the OS's data folder. Every CLI and app test sets `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR` to temporary folders, and a test helper fails the test if a resolved data or skill path lies outside its temporary root. Measure: a test runs the whole suite's move cases with `HOME` pointing at a temporary folder and asserts the real `~/Library/Application Support/com.exaby73.ornotes` and `com.hexsis.orcnotes` folders' modification times are unchanged (read-only checks), or skips with a message when neither exists.
- NFR-002: **The move never loses data.** The old folder is renamed only after the copy passes `integrity_check` and every other file is copied; a crash at any point leaves either the untouched old folder, or the old folder renamed as a complete backup plus a complete new folder. Measure: tests inject a failure after each step and check both folders.
- NFR-003: **No slowdown.** With the move done, resolving the data folder adds at most one `stat` call; `task bench` stays under its targets (reads under 50 ms, writes under 100 ms) and within 10% of its 0.3.0 numbers on the same machine.
- NFR-004: **Strict advice works.** Each new refusal's advice is proved by a test that extracts its backticked commands, runs them in order against temporary folders, and then runs the refused command successfully (`.cadre/patterns/actionable-refusals.md`).
- NFR-005: **History stays intact.** No archived Cadre file, receipt, execution journal, or ADR body above its amendment notes changes; Cadre's receipts verify after the track.

## Acceptance Criteria

- AC-001: The register has the rename entry and every Changed note FR-001 lists; every heading kept its text; `grep` for each register anchor used in the repository and in refusal advice finds its heading.
- AC-002: `task check` passes, including `scripts/check-names.sh` with every allowlist entry explained.
- AC-003: The built app is `Orc Notes.app` with identifier `com.hexsis.orcnotes`, and its window, menus, Settings, and About say Orc Notes; `orcnotes --version` prints `orcnotes 0.3.0`.
- AC-004: Given a temporary home with an old data folder holding a database, settings, and a migration backup, the first `orcnotes` command moves it: the new folder has an `orcnotes.db` with the same rows, the settings, and `moved-from-ornotes.json`; the backup folder is byte-identical to the old folder; the old path is a plain file naming both; the command printed one notice and a second command prints none.
- AC-005: Given each step of the move made to fail, the command refuses with `DATA_MOVE_FAILED` naming the step, and the old folder is unchanged and the new folder holds nothing the move wrote.
- AC-006: Given both folders with a database, every command refuses with `DATA_FOLDERS_CONFLICT`, and following its advice in a test makes the next command succeed.
- AC-007: Given `ORNOTES_DATA_DIR` set, every command refuses with `ENV_VAR_RENAMED` before any folder is created, and following its advice succeeds.
- AC-008: `orcnotes show ornotes://…` refuses with `REFERENCE_SCHEME_RENAMED`, and running its advice opens the same target; the app opens an `ornotes://` link at the same place with the toast.
- AC-009: Given an `ornotes` executable on `PATH`, an `ornotes` global skill copy with OR Notes's marker, and an `ornotes` project copy, a write refuses with `LEGACY_INSTALL_FOUND` listing all three; reads and `skills` commands still work; following the advice makes the write succeed; a same-named folder without the marker is never listed.
- AC-010: The search T2.1 records over the merged `main` finds no product name outside the allowlist, covering everything FR-010 lists, and T6.2 records how PR #41 was handled.
- AC-011: The repository is `Hexsis-LLC/orc-notes`; `AGENTS.md`, `docs/agents/issue-tracker.md`, and `Cargo.toml` name it; the old address redirects.
- AC-012: The owner (or an agent the owner asks) follows `docs/operations/rename-from-or-notes.md` on the owner's machine, and the orchestrator's real database is in the new folder, its backup in place, and the orchestrator resumes its session with `orcnotes`.
- AC-013: `.cadre/product.md`, `.cadre/guidelines.md`, `.cadre/tech-stack.md`, and the project's name say Orc Notes through an approved Cadre refresh, and no archived Cadre file changed.

## Dependencies

No Cadre track dependency: the tracks this one follows, `desktop-app` and `tracking-health`, live on their pull request branches and are not in this checkout's Cadre state. External prerequisites, checked in T2.1 and stopping the track if unmet:

- PR #22 (`desktop-app`) and PR #38 (`tracking-health`) have merged into `main`;
- this branch has merged `main` (merge, never rebase, as `.cadre/guidelines.md` requires).

Phase 1 has no prerequisite.

## Additional Information

- **Why the app accepts old links but the CLI refuses them.** The owner's standing preference is a strict CLI for agents and a friendly app for people (decision "Make the CLI as strict as possible for agents"). An agent given refusal advice rewrites its link once; a person clicking an old link in a chat should just arrive. This is listed for the owner's approval.
- **Why a plain file at the old data path.** An old `ornotes` binary, from `task install` before the rename, can't be changed. Without the marker it would create a new, empty database in the old folder and the orchestrator's work would split across two databases. With a plain file there, its `create_dir_all` fails and it stops. The alternative, leaving the old folder as an empty directory or moving nothing, risks that split.
- **Why move rather than copy and keep using both.** One database is the product's rule (ADR 0001); a copy kept in sync is out of scope.
- **The app's local preferences** (last view per workspace, map pan and zoom) live in the webview's storage, which is keyed by the bundle identifier, so they reset once after the rename. Documented in the runbook; not migrated.
- **Risks.** A rename this wide can leave a stale name in advice an agent follows literally: FR-012's check and NFR-004's advice-running tests are the guard. The repository rename changes `git remote` URLs: GitHub redirects them, and the runbook says how to update them.
- **References.** `docs/product-decisions.md#rename-or-notes-to-orc-notes`; ADRs 0002, 0003, 0004, 0006, and 0011 (on PR #22); `crates/ornotes-core/src/names.rs` and `store.rs` on PR #22's branch; `.cadre/patterns/actionable-refusals.md`, `core-invariant-guards.md`.

## Dependent-track impact

- `release-homebrew`: its phases after Phase 1 build on the names, identifier, repository, and data folder this track sets; its first release, 0.3.0, follows this track.
- `agent-skills` (PR #41): revised to the new names before implementation if it lands after this track (FR-011).
- `desktop-app` and `tracking-health`: complete before this track starts; their archived records keep the old names.

## Approval

Pending owner approval.
