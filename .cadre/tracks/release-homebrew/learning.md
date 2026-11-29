# Incremental Learning: Release Orc Notes through Homebrew

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"25492e7b8588c3941d78d1c30646b131978fecbd1fcced38839bb3e045f5b6e6"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | `orcnotes update` adds `UPDATES_OFF`, `NOT_BUNDLED_CLI`, and `NO_CHANGE` refusals; the release scripts and workflow refuse with messages a person or agent acts on. | Quote exact backticked commands (`brew install --cask hexsis-llc/tap/orc-notes`, the command that turns update checks on) an agent can run from where it stands; never let a refusal block the command that clears it; prove each CLI refusal's advice with a test that runs it and retries `orcnotes update`. The release scripts' messages name the file, secret, or command to fix. |

The core-invariant and scope-guard patterns don't apply: this track adds no core rule over sessions, entries, or workflows, and no bulk guard.
<!-- cadre:pattern-seed:end -->

## Phase 1: Release scaffolding, docs, and the decision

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
