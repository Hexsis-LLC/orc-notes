# Plan: Rename OR Notes to Orc Notes

- Track: `rename-orc-notes`
- Spec revision: 3
- Plan revision: 5
- Status: approved

Revision 2 changes no task: it brings the spec in line with what the owner's rule-5 approvals and PR #44's reviews A and B changed (FR-004, FR-005, FR-007, FR-008, FR-009, FR-012; `revisions/revision-2.md`). Their fixes landed in Phase 6's commit group `repository`, before T6.1 and T6.2 were recorded. Revision 3 changes no task either: it records the fixes of PR #44's review round 2, the data move rebuilt as a state machine with one commit point, the release-build mark, and the stricter names check (FR-004, FR-005, FR-008, FR-012, NFR-002, NFR-003, AC-005; `revisions/revision-3.md`). They landed on the branch after T6.1 and T6.2 were recorded. Revision 5 adds T7.10 and T7.11 to Phase 7, the two Lows of PR #52's review 6108650818. Revision 4 adds Phase 7, the fixes of review round 3, which the owner chose to merge PR #44 without and track in issue #51 (they must land before the first Homebrew release), and makes the track-level verification Phase 8. The spec is unchanged: each fix makes the code meet FR-004, FR-005, FR-012, AC-005, or NFR-004 as written.

Phase 1 records the owner's decision in the register now, in the planning pull request (`feat/rename-and-release`), and has no prerequisite. Every later phase starts only after PRs #22 and #38 have merged into `main` and the track branch has merged `main` (T2.1 checks and stops otherwise). Phase 2 does the mechanical rename behind one names module, so every later phase works on the new names. After Phase 2, two lanes run in parallel: **Lane A, the core and CLI** (Phase 3: the data-folder move and the strict refusals) and **Lane B, the desktop app** (Phase 4). Phase 5 (docs, ADRs, and the names check) joins both lanes. Phase 6 is the cutover: the repository rename, which the owner does, and the owner's machine. Before Phase 6's verification, the orchestrator runs a Cadre refresh that renames `.cadre/product.md`, `.cadre/guidelines.md`, `.cadre/tech-stack.md`, and the project's name, since a refresh needs no worker running; until then this spec overrides those files' names. Every refusal follows `.cadre/patterns/actionable-refusals.md`, every guard `.cadre/patterns/core-invariant-guards.md`, and every test `docs/development/writing-tests.md` and the `gwt-tester` skill. Every Svelte change uses the `svelte` MCP server and `svelte-autofixer`. Every phase ends with `task check` passing on its tree, and on the merged tree after the lanes join.

## Phase 1: Record the decision

- Phase dependencies: none

### Outcome

The register holds the owner's rename decision of 2026-11-29 and Changed notes on the decisions on `main` that name the product, so agents read the decision before the code changes. Manual verification: read the new entry and each note against the spec's FR-001; every heading kept its text; every relative link and anchor in `docs/product-decisions.md` resolves; `task check` passes.

- [x] T1.1 Add "Rename OR Notes to Orc Notes" (accepted 2026-11-29) to `docs/product-decisions.md` with every name, the move with a backup, the strict handling of old installs, the order after PRs #22 and #38, and 0.3.0 as the first release; add dated Changed notes to "Host OR Notes on GitHub", "Track issues in GitHub Issues", "Give agents a CLI and nothing else", "Install and update the skill from the CLI", and "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite"; keep every heading (FR-001, AC-001). <!-- commit: 28c8ac9c743975f0acf2c10ab35aafe3f7379917 -->
  - Task dependencies: none
  - Commit group: register
- [x] T1.2 Agreement search for the decision over every doc, `.cadre/` file, and the skill; list each doc that names the product, the CLI, the scheme, the identifier, or the repository, and record in the phase's learning that each is renamed by a later phase of this track (named), or keeps its text as a dated record (FR-001, FR-015). <!-- commit: 28c8ac9c743975f0acf2c10ab35aafe3f7379917 -->
  - Task dependencies: T1.1
  - Commit group: register
- [x] T1.3 User Manual Verification <!-- commit: 28c8ac9c743975f0acf2c10ab35aafe3f7379917 -->

- Phase completion commit: `28c8ac9c743975f0acf2c10ab35aafe3f7379917`

## Phase 2: One source for names and the mechanical rename

- Phase dependencies: P1

### Outcome

Every crate, package, binary, script, task, test, and the skill carry the new names, built from the core's `names` module, with the legacy names held apart for Phase 3. Nothing behaves differently yet except the names. Manual verification: build the CLI and the app from the branch; `orcnotes --version` prints `orcnotes 0.3.0` and the app opens as Orc Notes against a temporary `ORCNOTES_DATA_DIR`; read the T2.1 search list; `task check` passes.

- [x] T2.1 Confirm PRs #22 and #38 have merged into `main`; merge `origin/main` into the track branch (never rebase); run `task setup` and `task check`; confirm the version is 0.3.0, `names.rs`, `store.rs`, `updates.rs`, `tauri.conf.json`, and the skill are where FR-010 says; run a search for `ornotes`, `OR Notes`, `or-notes`, `com.exaby73`, and `exaby73/or-notes` over tracked files and record the full list, grouped by FR-003, FR-010, FR-011, and history, in the phase's learning. Record whether PR #41 has merged. Stop and ask the owner if either pull request is still open (spec Dependencies, FR-010, FR-011). <!-- commit: a524d5bd3485802a45847ccef2606ccc9492feeb -->
  - Task dependencies: none
  - Commit group: start
- [x] T2.2 Extend `names` with every name and legacy name FR-002 lists, and route `store` (`APP_IDENTIFIER`, `DATABASE_FILE`, the environment variable), `updates` (`RELEASE_REPOSITORY`, `REPOSITORY_URL`, `DISABLED_REASON`), the skill's install folder and frontmatter, the CLI's command name in advice and help, and the reference scheme through it; Given/When/Then tests that `tauri.conf.json`'s `productName`, `identifier`, window title, and schemes, the CLI's `[[bin]]` name, the skill's frontmatter name, and `RELEASE_REPOSITORY` agree with it (FR-002, AC-003). <!-- commit: b82fb66675c078c23044cdb41b1ee16f853b03a4 -->
  - Task dependencies: T2.1
  - Commit group: names
- [x] T2.3 Rename the crate directories and packages (`crates/orcnotes-core`, `crates/orcnotes`, `orcnotes-desktop`, library names `orcnotes_core` and `orcnotes_desktop`), the binaries, `apps/desktop/package.json`'s name, `skills/orcnotes/`, `ORNOTES_DATA_DIR` to `ORCNOTES_DATA_DIR` and `ORNOTES_WRITE_FIXTURES` to `ORCNOTES_WRITE_FIXTURES` in code and tests, the database file name, every test's expected text, `Taskfile.yml`, `scripts/install-cli.sh` (installs `orcnotes`; its refusal names an `ornotes` in `~/.local/bin` with `cargo uninstall --root ~/.local ornotes`), and the bench scripts; regenerate `Cargo.lock` and `pnpm-lock.yaml` (FR-003). <!-- commit: 075ff2317e07dcb821faf51900a9c0686dedd7a0 -->
  - Task dependencies: T2.2
  - Commit group: mechanical
- [x] T2.4 Rename what PR #22 and PR #38 add per FR-010 and the T2.1 list: `tauri.conf.json`, the menu, `deep_link.rs`, the front end's references and copy, every visible string in components and routes (Settings and About included), fixtures and `setup-prompts.json`, the app log's name, the skill text and every refusal's `next_steps`, and the baseline's instruction texts; and PR #41's additions if T2.1 found it merged (FR-010, FR-011, AC-010). <!-- commit: 075ff2317e07dcb821faf51900a9c0686dedd7a0 -->
  - Task dependencies: T2.3
  - Commit group: mechanical
- [x] T2.5 User Manual Verification <!-- commit: 075ff2317e07dcb821faf51900a9c0686dedd7a0 -->

- Phase completion commit: `075ff2317e07dcb821faf51900a9c0686dedd7a0`

## Phase 3: Lane A, the data-folder move and strict refusals

- Phase dependencies: P2

### Outcome

The core moves an old data folder once, safely, with a backup and a notice, and the CLI refuses old environment variables, old references, and old binaries and skills with advice that works. Manual verification: in a temporary `HOME`, seed an old data folder from a copy of a test database, run `orcnotes session list`, read the notice, inspect the new folder, the backup, and the marker file; set `ORNOTES_DATA_DIR` and follow the refusal; put a fake `ornotes` on `PATH` and an `ornotes` skill copy with the marker in a temporary `CLAUDE_CONFIG_DIR` and follow `LEGACY_INSTALL_FOUND`; run `orcnotes show ornotes://…` and follow its advice; `task check` passes.

- [x] T3.1 Add `ENV_VAR_RENAMED`, `REFERENCE_SCHEME_RENAMED`, `LEGACY_INSTALL_FOUND`, `DATA_MOVE_FAILED`, and `DATA_FOLDERS_CONFLICT` to `ErrorCode` inside the range `skill_text.rs` reads, and their places in the refusal order (FR-009). <!-- commit: adef0497b14153a30547b6a7fb8e25e47708aada -->
  - Task dependencies: none
  - Commit group: codes
- [x] T3.2 Implement the move in the core as a function of the parent folder (FR-004's five steps under an exclusive lock, the online backup with `integrity_check`, the copied files, `moved-from-ornotes.json`, the renamed backup, the marker file, `0700`), returning what moved; resolve the default data folder through it in the CLI and the app; Given/When/Then tests in temporary folders for the move, its idempotence, the one-`stat` fast path, a WAL-mode source with uncheckpointed writes, and a failure injected after each step leaving both folders as NFR-002 requires; the test helper that fails a test whose resolved path leaves its temporary root (FR-004, NFR-001, NFR-002, AC-004, AC-005). <!-- commit: 5927b3ff577abfbb44d3f38812636dd6e3f11cd1 -->
  - Task dependencies: T3.1
  - Commit group: data-move
- [x] T3.3 Refuse with `DATA_FOLDERS_CONFLICT` when both folders hold a database, listing both with size and last change, and with `DATA_MOVE_FAILED` naming the step; the CLI's one `notice:` line and the JSON envelope's `data_moved` on the command that moved it; tests that a second command prints no notice and that following the conflict's advice succeeds (FR-005, NFR-004, AC-004, AC-006). <!-- commit: 5927b3ff577abfbb44d3f38812636dd6e3f11cd1 -->
  - Task dependencies: T3.2
  - Commit group: data-move
- [x] T3.4 Refuse any `ORNOTES_*` environment variable with `ENV_VAR_RENAMED` before the data folder is resolved, with `details.variables` and the exact `export`/`unset` advice; tests that no folder is created and that following the advice succeeds; `--help` and `--version` still work (FR-006, NFR-004, AC-007). <!-- commit: d6a7c0e06511360b5aa796c38defa45f7983cb4c -->
  - Task dependencies: T3.1
  - Commit group: old-inputs
- [x] T3.5 Refuse `ornotes://` references on every CLI input that takes one with `REFERENCE_SCHEME_RENAMED` and the rewritten command; tests over each such input and an advice-running test (FR-007, NFR-004, AC-008). <!-- commit: d6a7c0e06511360b5aa796c38defa45f7983cb4c -->
  - Task dependencies: T3.1
  - Commit group: old-inputs
- [x] T3.6 Refuse writes with `LEGACY_INSTALL_FOUND` for an `ornotes` executable on `PATH`, a marked `ornotes` global skill copy, and an `ornotes` project copy, with `details.items` and exact removal advice; exempt reads, the `skills` commands, `--help`, and `--version`; never name a folder without the marker; an advice-running test in temporary folders (FR-008, NFR-004, AC-009). <!-- commit: a352db89ac7520b4ccafc0be6d87ee68956bfc91 -->
  - Task dependencies: T3.1
  - Commit group: old-installs
- [x] T3.7 Update the skill text for the five codes and the move notice, and the pinned CLI contract tests for the new codes, the `data_moved` field, and the renamed environment variable (FR-009). <!-- commit: ab8a0c7ba4d5b61194196e254b4f5c13e549014f -->
  - Task dependencies: T3.3, T3.4, T3.5, T3.6
  - Commit group: contract
- [x] T3.8 User Manual Verification <!-- commit: b354dec18b5c9e4ff9f00fbc5068da4acdc01721 -->

- Phase completion commit: `b354dec18b5c9e4ff9f00fbc5068da4acdc01721`

## Phase 4: Lane B, the desktop app

- Phase dependencies: P2

### Outcome

The app is Orc Notes everywhere a person looks, opens old `ornotes://` links with a quiet notice, and tells the person once that their data moved. Manual verification: run the app from the branch against a temporary data folder that the move just populated; see the banner and the Settings > About entry; open an `orcnotes://` and an `ornotes://` link with `open`; check the window, menus, Settings, and About; `task check` passes, including the front end's checks.

- [x] T4.1 Register both schemes in `tauri.conf.json`; route `ornotes://` links to the same place as `orcnotes://` and show the toast with Copy new link; treat both schemes as references in Markdown rendering; component and deep-link tests (FR-007, AC-008). <!-- commit: f77b87a4439362ddeb2e2ff6f1a2aab2b44c9e90 -->
  - Task dependencies: none
  - Commit group: app-links
- [x] T4.2 Show the move once in a dismissible banner on the workspace list and permanently in Settings > About, from `moved-from-ornotes.json` through a read-only Tauri command; component tests, including that nothing is offered that changes a session or entry (FR-005, AC-004). <!-- commit: 509fc3fa7e90b8bc7753f58dc549735535ed023a -->
  - Task dependencies: none
  - Commit group: app-move-notice
- [x] T4.3 Check every visible string, the About panel, menus, and the "Add a project" prompt against the names module; the boundary tests still pass; run `svelte-autofixer` on every changed component (FR-010, AC-003). <!-- commit: 5b70a85c9d0a92a96e3a2ef3fc56d041b3b7f2cf -->
  - Task dependencies: T4.1, T4.2
  - Commit group: app-copy
- [x] T4.4 User Manual Verification <!-- commit: 294f75066398e74715f43f990fd554ebf2c15392 -->

- Phase completion commit: `294f75066398e74715f43f990fd554ebf2c15392`

## Phase 5: Docs, ADRs, and the names check

- Phase dependencies: P3, P4

### Outcome

Every current doc uses the new names, ADR 0012 records the rename's engineering choices, dated records keep theirs with amendment notes, and `task check` fails on any old name outside an explained allowlist. Manual verification: read `AGENTS.md`, `GLOSSARY.md`, the overview, ADR 0012, and the amended ADRs against the spec; run `scripts/check-names.sh` and read every allowlist line's reason; every relative link and anchor resolves; `task check` passes.

- [x] T5.1 Write ADR 0012, "Rename to Orc Notes: one source for names, the data-folder move, and old installs" (FR-002, FR-004 to FR-008, with the alternatives in the spec's Additional Information), list it in `docs/adr/README.md`, and add `Amended on` notes to ADRs 0002, 0003, 0004, 0006, 0007, 0008, 0009, 0010, and 0011; add the compatibility Changed notes to the register's rename entry and the Changed notes on PR #22's decisions FR-001 lists (FR-001, FR-015, AC-001). <!-- commit: 0c41a15b3b636e0e421b2e2307c87d157b4f2563 -->
  - Task dependencies: none
  - Commit group: adr
- [x] T5.2 Rename the current docs: `AGENTS.md` and `CLAUDE.md`, `GLOSSARY.md` (opening line, **Orchestrator**, **Reference**, with the `domain-modeling` conventions), `docs/README.md`, `docs/product/overview.md`, `docs/development/`, `docs/agents/` (`issue-tracker.md`'s `--repo Hexsis-LLC/orc-notes`), `docs/operations/`, and `docs/design/`; finish the agreement search T1.2 started and record each doc's outcome (FR-013, FR-015). <!-- commit: 32a29131f3a0fda04895346d2b5be1c18733e9c1 -->
  - Task dependencies: T5.1
  - Commit group: docs
- [x] T5.3 Write `docs/operations/rename-from-or-notes.md`, the runbook FR-014 describes, including the app's reset local preferences and updating `git remote` URLs; list it in `docs/README.md` (FR-014). <!-- commit: 32a29131f3a0fda04895346d2b5be1c18733e9c1 -->
  - Task dependencies: T5.2
  - Commit group: docs
- [x] T5.4 Add `scripts/check-names.sh` and `scripts/check-names.allow` (each line with its reason) and run it from `task check`; Given/When/Then tests in a temporary Git repository that a stray old name fails it and an allowlisted one doesn't (FR-012, NFR-005, AC-002). <!-- commit: fb2f303f1d62e0e9159e18c2bdfd7f2585d14eeb -->
  - Task dependencies: T5.2
  - Commit group: names-check
- [x] T5.5 User Manual Verification <!-- commit: fb2f303f1d62e0e9159e18c2bdfd7f2585d14eeb -->

- Phase completion commit: `fb2f303f1d62e0e9159e18c2bdfd7f2585d14eeb`

## Phase 6: Cutover

- Phase dependencies: P5

### Outcome

The repository is `Hexsis-LLC/orc-notes`, the owner's machine runs Orc Notes on its moved data, and `.cadre/` names the product correctly. Manual verification: the owner confirms the repository rename and the redirect; the owner, or an agent the owner asks, follows the runbook on the owner's machine and the orchestrator resumes its session with `orcnotes`; the refresh's diff is read; `task bench` and `task check` pass.

- [x] T6.1 Ask the owner to rename the repository to `Hexsis-LLC/orc-notes` and wait for confirmation; then point the workspace `repository` field and every doc link the T2.1 list holds at it, update this checkout's `origin`, and confirm `gh repo view Hexsis-LLC/or-notes` redirects (FR-013, AC-011). <!-- commit: bace875f786b8c9906393d560a7796fa7213d56e -->
  - Task dependencies: none
  - Commit group: repository
- [x] T6.2 Run `task bench` and record the numbers against NFR-003; record in the phase's learning how PR #41 was handled (merged first and covered, or to be revised) (NFR-003, FR-011, AC-010). <!-- commit: bace875f786b8c9906393d560a7796fa7213d56e -->
  - Task dependencies: T6.1
  - Commit group: repository
- [x] T6.3 User Manual Verification <!-- commit: 74ae0df1ddced7bf8d5976896193ec73fe0b940f -->

- Phase completion commit: `bace875f786b8c9906393d560a7796fa7213d56e`

## Phase 7: Review round 3 remediation (#51)

- Phase dependencies: P5

### Outcome

The nine findings of PR #44's review round 3 (reviews 6108336800 and 6108272287), merged unfixed by the owner's choice and tracked in issue #51, are fixed test-first, one commit each, before the first Homebrew release. Manual verification: a separate agent reviews the diff, with the data move in full, and its findings are fixed (T7.10, T7.11); `task check` passes.

- [x] T7.1 After the conflict's `keep_new` advice sends the next run down the old-path-missing branch, copy the other files from the backup before writing the record, so a move interrupted before step 7 still carries `settings.json`, the migration backups, and `logs/` over; test it by killing after the commit, changing the old database, following `keep_new`, and resolving (#51 Medium, review 6108336800; FR-004, AC-005). <!-- commit: c1f5537de7d47e891b3d7acbd05d16a161cd17a7 -->
  - Task dependencies: none
  - Commit group: data-keep-new-files
- [x] T7.2 Make the no-journal conflict's `keep_new` advice also leave a plain file at the old path, so an old binary stops there; assert the old path is a file in the CLI test (#51; FR-004). <!-- commit: 9bc27a9b5829a57704d8dea73b19e7d435aae806 -->
  - Task dependencies: none
  - Commit group: conflict-marker
- [x] T7.3 Name an unreadable file that stops the move after its commit, in the message and `details.path`, with advice to make it readable (`chmod u+r`) or move it out, instead of the disk's (#51; FR-004, NFR-004). <!-- commit: 65b19c9eca4d387023c28643330006ff057b02b6 -->
  - Task dependencies: none
  - Commit group: unreadable-file
- [x] T7.4 Create the new data folder at `0700` in the same call, so a kill right after it can't leave it readable by others (#51; FR-004). <!-- commit: 792979bff2661e920012792a16a82f5b26b19172 -->
  - Task dependencies: none
  - Commit group: private-folder
- [x] T7.5 Add a stop between a copied file's temporary name and its rename, with a test that fails if a file appears at its own name before it's whole, and a test that runs the conflict's `keep_old` advice (#51; NFR-002, NFR-004). <!-- commit: 64f87fcfa85461a8106943d25ee2b0ba7a78728a -->
  - Task dependencies: none
  - Commit group: move-tests
- [x] T7.6 Catch old names split across Rust `///` and `//!` doc comments or Markdown `>` quotes, or joined by a non-breaking space or `&nbsp;`, with tests (#51, review 6108272287; FR-012). <!-- commit: 2415873f20ecc99bed054e8b68b67f9f91b35c77 -->
  - Task dependencies: none
  - Commit group: names-check
- [x] T7.7 Name the release mark once, in a `release_mark!()` macro both `RELEASE_MARK` and the build-time `option_env!` use, with a test (#51; FR-004). <!-- commit: 4ab2b2d13a5e27e64fbc3e933572c814490ff43f -->
  - Task dependencies: none
  - Commit group: release-mark
- [x] T7.8 Warn in `docs/operations/release.md` and `build-macos.sh` that a dry-run bundle is marked and moves real data if opened where the old data is (#51; FR-004). <!-- commit: 7397cda83b110989cf023c2fada172e5d1a2080d -->
  - Task dependencies: none
  - Commit group: dry-run-warning
- [x] T7.9 Name Orc Notes in `scripts/bootstrap.sh`'s header and drop its names-check allowlist rule (#51; FR-012). <!-- commit: 30b03c75fb4724dbdfa96da64dea3f4354b64766 -->
  - Task dependencies: none
  - Commit group: bootstrap-name
- [x] T7.10 Advise one recursive `chmod -R u+rX` on the folder being copied from, the old folder or its backup, for an unreadable file or folder after the commit, and never moving the old folder itself away; test a folder inside at `0600` and the old folder unreadable, each running the advice (review 6108650818; FR-004, NFR-004). <!-- commit: 0c19caf4057748ec972f091834074dad3b3a3d10 -->
  - Task dependencies: none
  - Commit group: unreadable-layouts
- [x] T7.11 Catch names wrapped in nested Markdown quotes or after a non-breaking space, and joined by `&#160;`, `&#xa0;`, `\u00a0`, or `\u{a0}`, with a test for each (review 6108650818; FR-012). <!-- commit: c84643b7697cd95a4cfe0244b0cb03d1cb0ca0f3 -->
  - Task dependencies: none
  - Commit group: names-check-forms
- [x] T7.12 User Manual Verification <!-- commit: 2ca18465ed40ddbc3280e831e1666c090bbe1b86 -->

- Phase completion commit: `2ca18465ed40ddbc3280e831e1666c090bbe1b86`

## Phase 8: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria, including AC-012 on the owner's machine and AC-013 after the Cadre refresh.

- [x] T8.1 User Manual Verification <!-- commit: 74ae0df1ddced7bf8d5976896193ec73fe0b940f -->

- Phase completion commit: `74ae0df1ddced7bf8d5976896193ec73fe0b940f`

## Approval

The owner approved the specification and this plan on 2026-11-29. Revision 2 is approved by the orchestrator under standing rule 2, as review remediation within the approved scope. Revision 3 is approved by the orchestrator under standing rule 2, as remediation of review round 2. Revision 4 is approved by the orchestrator under standing rule 2, as remediation of review round 3 (issue #51). Revision 5 is approved the same way, for PR #52's review 6108650818.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
