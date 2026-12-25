# Incremental Learning: Release Orc Notes for Windows

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | The CLI gains `UPDATES_FROM_INSTALLER` and Windows text for `NOT_INSTALLED_CLI`, and the release scripts gain refusals. | Give the exact fix. Build install and update advice from the core's one place per delivery. Keep `task install` out of text for people who use Orc Notes. Where only a person can follow the advice, pin its text and details and say why the test doesn't run it. Scripts name the fix and install nothing. |

`core-invariant-guards` and `scope-guards-to-the-change` govern rules over work, which this track doesn't touch.
<!-- cadre:pattern-seed:end -->

## Phase 1: Windows as a released platform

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
