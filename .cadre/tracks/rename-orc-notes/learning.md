# Incremental Learning: Rename OR Notes to Orc Notes

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"25492e7b8588c3941d78d1c30646b131978fecbd1fcced38839bb3e045f5b6e6"},{"path":"patterns/core-invariant-guards.md","sha256":"7a71457e731df41da27d66271132227620b0f542b8c36d2a9527618e0ead79e2"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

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
