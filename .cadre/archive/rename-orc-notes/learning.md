# Incremental Learning: Rename OR Notes to Orc Notes

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":3,"planRevision":5,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"25492e7b8588c3941d78d1c30646b131978fecbd1fcced38839bb3e045f5b6e6"},{"path":"patterns/core-invariant-guards.md","sha256":"7a71457e731df41da27d66271132227620b0f542b8c36d2a9527618e0ead79e2"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 3
- Plan revision: 5

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | The track adds `ENV_VAR_RENAMED`, `REFERENCE_SCHEME_RENAMED`, `LEGACY_INSTALL_FOUND`, `DATA_MOVE_FAILED`, and `DATA_FOLDERS_CONFLICT`, and renames the command in every existing refusal's advice. | Quote exact backticked `orcnotes …`, `export`, `unset`, `rm`, `cargo uninstall`, and `git rm` commands an agent can run from where it stands; list each leftover or variable in `error.details`; never let `LEGACY_INSTALL_FOUND` block the `skills` commands, reads, `--help`, or `--version`; prove each refusal's advice with a test that extracts and runs its commands in temporary folders, then reruns the refused command. |
| `patterns/core-invariant-guards.md` | The data-folder move and the environment-variable refusal must behave the same from the CLI and the app, which both resolve the data folder through the core. | Put the move and the refusals in the core; call them on every path that resolves the data folder; a refused or failed move leaves both folders as they were; test each path Given/When/Then, including that nothing changed. |
| `patterns/scope-guards-to-the-change.md` | `LEGACY_INSTALL_FOUND` reads the agent tools' skill folders and `PATH`, which OR Notes doesn't own. | Name and advise removing only what OR Notes wrote (a skill folder carrying its marker, an `ornotes` executable) and never a folder without the marker; the commands that resolve the refusal skip it. |
<!-- cadre:pattern-seed:end -->

## Phase 1: Record the decision

### Inputs read

- The Pattern Seed above; `docs/product-decisions.md`; `GLOSSARY.md`; `docs/product/overview.md`; `AGENTS.md`; the docs index; every tracked file outside `.cadre/archive/`, `.cadre/receipts/`, `.cadre/refreshes/`, and `.cadre/quick/` that names the product (search below).
- The orchestrator's relay of the owner's approval of this track, 2026-11-29, including "Compatibility: approved as you designed it".

### Task observations

- T1.1: the register entry "Rename OR Notes to Orc Notes" and the Changed notes on "Host OR Notes on GitHub", "Track issues in GitHub Issues", "Give agents a CLI and nothing else", "Install and update the skill from the CLI", and "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite" were written ahead of approval at the orchestrator's request (`c4aaa0d`), together with the release track's entry. Reviewed against FR-001: every name, the move with a backup, strict handling of old installs, the order after PRs #22 and #38, and 0.3.0 as the first release are there, and no heading changed. The owner's approval of the compatibility details is now a dated Changed note on the rename entry (this phase's commit), so T5.1 only adds the notes on PR #22's decisions.
- T1.2, the agreement search (`git grep -E "ornotes|OR Notes|or-notes|com\.exaby73"` over tracked files, 2026-11-29, on `main` plus this branch). Every hit contradicts the decision only in naming, which this track renames on schedule:
  - Renamed by Phase 2 (T2.2 to T2.4): `Cargo.toml`, `Cargo.lock`, `crates/ornotes-core/**` (20 source and 55 test files), `crates/ornotes/**` (18 source and 33 test files), `skills/ornotes/SKILL.md`, `Taskfile.yml`, `scripts/install-cli.sh`, `scripts/bench-cli.sh`, `scripts/bootstrap.sh` (a comment), and everything PRs #22 and #38 add (T2.1 lists them after the merge).
  - Renamed by Phase 5 (T5.2, T5.3): `AGENTS.md` (and `CLAUDE.md`), `GLOSSARY.md`, `docs/README.md`, `docs/product/overview.md`, `docs/development/cli.md`, `docs/development/setup.md`, `docs/development/writing-tests.md`, `docs/agents/issue-tracker.md`, `docs/adr/README.md`, `docs/operations/install.md` and `docs/operations/release.md` (they already use the new names and keep the old ones only where they describe the rename).
  - Dated records that keep their text and get `Amended on` notes in T5.1: ADRs 0001 to 0006 (0007 to 0011 arrive with PR #22).
  - The register: "Accepted" paragraphs keep the old names; the rename entry and Changed notes carry the new ones.
  - `.cadre/product.md`, `.cadre/guidelines.md`, `.cadre/tech-stack.md`, `.cadre/project.json`, and the two patterns that quote `ornotes` commands: changed only by the Cadre refresh before Phase 6's verification (AC-013); `.cadre/tracks.md` and this track's own files name the rename itself.

### Decisions and corrections

- The compatibility Changed note landed in Phase 1 rather than T5.1, because the owner approved it with the track; T5.1 no longer needs to add it.

### Reusable pattern candidates

None.

### Phase completion

- Commit: 28c8ac9c743975f0acf2c10ab35aafe3f7379917
- Human verification: not claimed; Track mode, agent-verified

## Phase 2: One source for names and the mechanical rename

### Inputs read

- Phase 1's learning; `crates/ornotes-core/src/names.rs`, `store.rs`, and `updates.rs`, `apps/desktop/src-tauri/tauri.conf.json`, and `skills/ornotes/SKILL.md` on `main` after PRs #22 (`c577992`) and #38 (`63e69af`) merged.

### Task observations

- T2.1: PRs #22 and #38 merged; `origin/main` merged into the branch (`f6adde4`), with the register, the ADR index, the overview, and `tracks.md` resolved by keeping both sides (one "Open" section; the "Whether OR Notes is renamed" open question dropped, since the rename entry answers it). `task setup` and `task check` passed on the merged tree (3,113 Rust tests, 606 front-end tests). Version 0.3.0. PR #41 is still open, so FR-011's revision path applies. The name search (`git grep -E "ornotes|OR Notes|or-notes|com\.exaby73|ORNOTES"` outside `.cadre/` history and `docs/`) found 277 code, test, script, and config files: `crates/ornotes-core` (30 source, 78 test), `crates/ornotes` (20 source, 51 test), `apps/desktop/src` (49), `apps/desktop/src-tauri` (34), `scripts/` (5), `skills/ornotes/SKILL.md`, `Taskfile.yml`, the Cargo manifests and lock, `apps/desktop/package.json`, and `eslint.config.js`. Docs (`docs/design` 15, `docs/adr` 12, `docs/development` 4, and the rest) are Phase 5's. Tokens: `ornotes` (CLI, crates, binaries, scheme, skill folder, the skill marker `ornotes-skill-version:`), `ORNOTES_DATA_DIR`, `ORNOTES_SESSION` (tests that the removed variable is ignored), `ORNOTES_WRITE_FIXTURES`, `ornotes.db`, `com.exaby73.ornotes`, `OR Notes`. `or-notes` appears as repository URLs (T6.1, after the owner's rename) and as a sample workspace name in fixtures (data; kept).
- T2.2 (`b82fb66`): `names` gained `IDENTIFIER`, `DATABASE_FILE`, `DATA_DIR_ENV`, `SKILL`, and `REPOSITORY`, and `store`, `updates`, the skill's folder, the CLI's clap name, the app's deep-link scheme and menu read them; `tests/names.rs` and a CLI unit test check the places that can't. Done before the replacement with the old values, so every commit stayed green.
- T2.3 and T2.4 (`075ff23`): one replacement over 274 files plus the folder moves; `names::legacy` added right after, so it kept the old names. A file created after the list (`tests/names.rs`) escaped the replacement; a whole-tree grep caught it.

### Decisions and corrections

- Advice strings keep the CLI's name as literal text; the names check guards them, not `names::CLI`.
- The app wasn't launched for the phase check: the owner tests only Homebrew builds.

### Reusable pattern candidates

- After any bulk rename, grep the whole tree again: files made after the list was taken escape it.

### Phase completion

- Commit: 075ff2317e07dcb821faf51900a9c0686dedd7a0
- Human verification: not claimed; Track mode, agent-verified

## Phase 3: Lane A, the data-folder move and strict refusals

### Inputs read

- Phase 2's learning; `store.rs`, `reference.rs`, the CLI's `main.rs`, `skill.rs`, `output.rs`, and the test harness.

### Task observations

- T3.1 (`adef049`): five codes after `NOT_INSTALLED_CLI`; the skill's refusal order renumbered with every exemption's check numbers.
- T3.2 and T3.3 (`5927b3f`): `data_move` and its 22 core tests, and the CLI's notice and `data_moved` in every envelope. Opening the old database, even read-only, rewrote its `-shm`, so the database and WAL are copied as files into a scratch folder and `VACUUM INTO` runs there; the old folder stays byte-identical.
- T3.4 and T3.5 (`d6a7c0e`): `renamed` refuses `ORNOTES_*` variables (in the CLI first and in `store::data_dir`) and `ornotes://` references; the CLI rebuilds the agent's command as the advice.
- T3.6 (`a352db8`): `LEGACY_INSTALL_FOUND` for writes. Project copies get `rm -r`, which works tracked or not, rather than `git rm -r`.
- T3.7 (`ab8a0c7`): the skill's "Moving from OR Notes".
- T3.8 (`b354dec`): the hand walkthrough found a missing noun in `LEGACY_INSTALL_FOUND`'s message.

### Decisions and corrections

- FR-009 put the data-folder refusals before `NOT_INSTALLED_CLI`; that would let any branch build move the real data folder, so the move runs after it, and ADR 0012 records why. Reported to the orchestrator as a deviation.
- The harness now sets `HOME` and `XDG_DATA_HOME` inside the temporary root for every CLI run and drops inherited `ORNOTES_*` variables (NFR-001).

### Reusable pattern candidates

- Advice-running tests catch backticked words that aren't commands, such as a bare `ornotes` or a variable prefix.

### Phase completion

- Commit: b354dec18b5c9e4ff9f00fbc5068da4acdc01721
- Human verification: not claimed; Track mode, agent-verified

## Phase 4: Lane B, the desktop app

### Inputs read

- Phase 2's learning; the app's deep links, router, toasts, Settings, workspace list, boundary tests, and pinned command lists.

### Task observations

- T4.1 (`f77b87a`): `openReference` rewrites `ornotes://` and shows a sticky toast with Copy new link; toasts gained an action. This commit left `config.rs`'s pinned scheme list failing; T4.2 fixed it.
- T4.2 (`509fc3f`): the read-only `data_move_record` command, the notice on the workspace list, and the Settings row. The front end's pinned `commandNames` also needed it, caught by `svelte-check` in the phase's `task check` and fixed in `294f750`.
- T4.3 (`5b70a85`): every remaining old name in the app is intentional; a core test keeps the Add a project prompt free of old names.

### Decisions and corrections

- A new command touches six pinned lists (Rust `COMMANDS`, `build.rs`, the capability, `commands.ts` and its `commandNames`, and the views test's allowed set); run the full `task check`, not single test files, after adding one.

### Reusable pattern candidates

- None.

### Phase completion

- Commit: 294f75066398e74715f43f990fd554ebf2c15392
- Human verification: not claimed; Track mode, agent-verified

## Phase 5: Docs, ADRs, and the names check

### Inputs read

- Phases 3 and 4's learning; every current doc, ADRs 0002 to 0011, the register.

### Task observations

- T5.1 (`0c41a15`): ADR 0012 and nine amendment notes; the register's notes on PR #22's decisions.
- T5.2 and T5.3 (`32a2913`): current docs renamed; the upgrade sections in `cli.md` and the asdf paragraph in `setup.md` rewritten, since the replacement changed what they meant; the runbook. `LEGACY_INSTALL_FOUND` now advises `asdf exec cargo uninstall` and `asdf reshim rust` for an old shim under asdf's Rust.
- T5.4 (`5d9e1eb`, `a0d7ce8`, `fb2f303`): `scripts/check-names.sh` with its allowlist and tests; the sample workspace `or-notes` became `orc-notes` in tests and fixtures. The check caught its own test file.
- After Phase 5, `task bench` showed the CLI bench inherited the machine's PATH, where an old `~/.local/bin/ornotes` refused its writes; the bench now has its own `HOME` and `PATH` (`d3918f4`). Bench on the same machine: `main` reads 8.4 to 8.9 ms and writes 12.0 to 12.7 ms; this branch reads 8.8 to 9.4 ms and writes 11.8 to 12.4 ms.

### Decisions and corrections

- `or-notes` is flagged only when it doesn't continue a word, so anchors and the runbook's file name pass.

### Reusable pattern candidates

- None.

### Phase completion

- Commit: fb2f303f1d62e0e9159e18c2bdfd7f2585d14eeb
- Human verification: not claimed; Track mode, agent-verified

## Phase 6: Cutover

### Inputs read

- Phase 5's learning; the owner's repository rename, relayed by the orchestrator; PR #44's reviews A (6107259065) and B (6107274513); `gh repo view Hexsis-LLC/or-notes`.

### Task observations

- T6.1 (`cc9415e`): every repository address names `Hexsis-LLC/orc-notes` (`names::REPOSITORY`, `updates::REPOSITORY_URL`, `AGENTS.md`, `Cargo.toml`, `setup_prompt.rs` and its fixtures and tests, `issue-tracker.md`, `setup.md`, `desktop-app.md`, and runbook step 9); the two temporary allowlist lines are gone. `gh repo view Hexsis-LLC/or-notes` resolves to `Hexsis-LLC/orc-notes`, and `git ls-remote` over the old address works.
- Reviews A and B were fixed between T6.1 and the group's recording, test-first and one commit each. Review A: `1b967ad` (only an installed release build of the app moves the data), `a7c0a7b` (the app's `blocked` state), `71fd0c7` (the names check: any case, binary files, line rules allow only what they match), `c79c9ef`, `99d8d37`, `bea088c`, `8b5b250`, `7ee97c8`, `8103fdd`, `1c62596`, `e1e7679`. Review B: `9621704` (the lock in the parent folder; the folder claimed with `create_dir`), `c2d306a` (recovery from an interrupted move), `30bef82` (refuse while the old database is in use or changes; a failed undo reported truthfully), `f4e52d2` (a symbolic-linked old folder refused), `a7831ed` (only an `ornotes` OR Notes built is named), `761763a`. `8e48164` and `bace875` follow up. Spec revision 2 records what they change.
- T6.2 (`bace875`): `task bench` passed. CLI reads average 9.4 ms and writes 10.9 ms; every desktop read command averages under 6 ms. Against `main` on the same machine (Phase 5's numbers), reads are 6 to 9% slower and writes about 10% faster, within NFR-003's 10%. PR #41 is still an open draft: it didn't land first, so its track is revised to the new names before it's implemented (FR-011).

- Review round 2 (reviews 6107775555 and 6107773963) found two more crash windows in the move: a stale in-progress file made the next run delete the real `orcnotes.db`, and torn files from an interrupted file copy were kept. Rather than patch them, `06c128e` rebuilt the move as a state machine with one commit point (renaming the fsynced, checked copy to `orcnotes.db`): only temporary names before it, no deletes after it, every state shown by the file system. Tests kill it at each of ten points and run it again. `fabc2dc` lets only a build `scripts/release/build-macos.sh` marked move data; `95ec8b0` resolves once at startup; `b513dc7` gives `task install` the CLI's removal rules; `f8ce138` catches camelCase, split, and path names; `cfda678` finishes the repository rename's notes.
- The CLI bench after round 2, three alternating runs on the same machine: this branch at `6d61469`, with the move's second `stat`, read 8.8, 9.0, and 10.9 ms and wrote 13.5, 12.2, and 13.8 ms; `main` read 9.7, 9.3, and 12.3 ms and wrote 12.5, 13.8, and 14.6 ms. All were well under 50 and 100 ms, and within the runs' own spread of each other. NFR-003 keeps only those absolute targets from revision 3: the orchestrator dropped the comparison with 0.3.0's numbers, which agents had written, not the owner.

### Decisions and corrections

- Phase 5's rule that `or-notes` is flagged only when it doesn't continue a word let `dev-or-notes` and other spellings through; `71fd0c7` replaced it (FR-012, revision 2). Links to the runbook and to the register's rename entry are now explicit allowlist line rules.
- The app's data move needed the same guard the CLI has: a development build must never move the owner's real folder (`1b967ad`, FR-004, revision 2).

### Reusable pattern candidates

- A concurrency test that passes before the fix proves nothing: the first two-runs-at-once tests passed vacuously and were replaced with contract tests (the lock is kept in the parent; a waiter that gives up leaves the other run's folder alone).
- Run the names check after `git add`: it reads tracked files only, so a new file escapes it until staged.
- A move across a crash needs a state machine with one commit point from the start: two rounds of patches to an in-progress flag each left a window where the next run deleted real data. Name every crash point and test each by killing there and running again.
- A test can emulate a kill with `std::panic::resume_unwind`: no cleanup code runs and locks drop, and the panic hook stays quiet.

### Phase completion

- Commit: pending
- Human verification: pending (T6.3)

## Phase 6 verification (T6.3) and Phase 8: Track-level User Manual Verification

### Inputs read

- Phase 6's and Phase 7's learning; the orchestrator's report of the owner's install on 2026-11-30; refresh `20261130` (`e71c0fb`) and its record; `scripts/check-names.allow`; `gh repo view Hexsis-LLC/or-notes`.

### Task observations

- **AC-011:** `gh repo view Hexsis-LLC/or-notes` still resolves to `Hexsis-LLC/orc-notes`, which is public.
- **AC-012, verified on the owner's machine.** The owner installed Orc Notes 0.3.0 from the tap on 2026-11-30. Their data moved from `com.exaby73.ornotes` to `com.hexsis.orcnotes`, and the old `ornotes` CLI and skill were removed after `LEGACY_INSTALL_FOUND` refused them. The orchestrator checked, read-only: both workspaces (or-notes, kerrigan-platform) are in the new folder, `orcnotes --version` prints 0.3.0, the `orcnotes` skill is installed and acknowledged, and `ornotes` is no longer on `PATH`. The owner accepted the install: "You can resolve orcnotes://or-notes/entry/e83 now as well." No agent read the backup folder, and the orchestrator didn't report resuming its session with `orcnotes` as a separate check: both rest on the owner's acceptance.
- **AC-013, met as the spec words it.** Refresh `20261130` (`e71c0fb`), approved by the orchestrator, made `product.md`, `guidelines.md`, `tech-stack.md`, and the project's name say Orc Notes, and changed no archived file: it only moved two quick records, unchanged, into `archive/.quick/`. Issue #49 (the GitHub CLI wording) is closed.
- **Not yet renamed:** `patterns/actionable-refusals.md` and `patterns/core-invariant-guards.md` still quote `ornotes` commands, and the `desktop-app`, `tracking-health`, and `release-homebrew` track folders still name the old product. Refresh `20261130` deferred the patterns until after PR #50, because active tracks' seeds pin their hashes. They need one more refresh, the one that archives the completed tracks; `scripts/check-names.allow` keeps their lines until then. T2.1's list named the two patterns with AC-013, but the criterion itself doesn't.

### Phase completion

- Human verification: the owner's acceptance of the installed 0.3.0, relayed by the orchestrator on 2026-11-30.
