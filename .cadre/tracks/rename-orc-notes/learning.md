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

Pending.

### Task observations

Pending.

### Decisions and corrections

Pending.

### Reusable pattern candidates

Pending.

### Phase completion

- Commit: pending
- Human verification: pending
