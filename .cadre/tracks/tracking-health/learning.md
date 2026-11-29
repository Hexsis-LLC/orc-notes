# Incremental Learning: Tracking health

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
| `patterns/actionable-refusals.md` | Every new refusal (`NEXT_STEP_REQUIRED`, `ENTRY_DRIFTING`, `CHECKPOINT_PENDING`, `CHECKPOINT_ITEM_NOT_PENDING`, `FRICTION_PENDING`, `FRICTION_NOT_PENDING`, `FRICTION_OUTCOME_NOT_ALLOWED`, `FRICTION_KIND_UNKNOWN`) tells the agent what to do next, often through another hold (a friction key while a checkpoint is open, an overdue entry that is also drifting). | Advice gives exact backticked `ornotes …` commands from where the agent stands, lists every item in `error.details`, never blocks the only command that clears it (list the exemptions with the rule in ADR 0006), gives an order that works when several holds stack, and is proven by a test that runs the advice and then the original command (NFR-005, AC-045). |
| `patterns/core-invariant-guards.md` | The next-step, drift, checkpoint, and friction rules are core rules that many commands can break: every entry write, `fog promote`, `log add` with follow-ups, workflow-level changes, and the settle commands. | Put each check in `ornotes-core`, run it inside the command's transaction, find every path that changes the guarded fields (including workflow-level and bulk changes, FR-010), check only operations that can break the rule, and test each refused path for no change, including no version (NFR-003, AC-046). |
| `patterns/scope-guards-to-the-change.md` | Drift and missing next steps can already hold for old data (FR-012, the migration), checkpoint and friction holds must let their resolving commands through (FR-043), and the checkpoint compares state since a mark. | The command that clears a blocker skips that blocker for its own target (`entry next` for drift, missing next step, and overdue; a write on a pending item's subject for `CHECKPOINT_PENDING`; the settle commands for their holds); older violations don't block unrelated changes beyond what FR-012 requires; test each boundary both ways. |
<!-- cadre:pattern-seed:end -->

## Phase 1: Decisions and architecture records

### Inputs read

Pattern Seed; spec revision 1; `docs/product-decisions.md`, `docs/product/overview.md`, `GLOSSARY.md`, ADRs 0002, 0004, 0005, 0006.

### Task observations

- T1.1 (`2b86ef5`): D1 to D5 recorded as register entries; D6 and O1 to O5 as Changed notes on the decisions they change.
- T1.2 (`4baff4a`): the overview gained a "Checkpoints and friction" section; the glossary gained six terms in a group "Catching what slips"; both owner-accepted narrowings are Changed notes.
- T1.3 and T1.4 (`c3163ba`): ADR 0010 written; ADR 0006's refusal order and exemptions rewritten to FR-042 and FR-043; ADRs 0002, 0004, 0005 noted.

### Decisions and corrections

- ADR 0010 adds `instruction_acks.write_count` and `instruction_acks.evidence` to schema version 5, beyond FR-006's list, because O3 (`--for` evidence) and O4 (`every:<N>/<duration>` last-due count) can't be built without them and Phase 2 is the only migration. Engineering detail inside FR-052 and FR-053.
- The first checkpoint after the migration needs no stored mark: each session's first checkpoint opens at its first write after the migration.
- An entry with no next step is never drifting; it meets `NEXT_STEP_REQUIRED`. Clearing the next step on finish also resets its change time and log mark.
- JSON envelope (main's decision for Phases 6 and 7): beside `instructions`, the envelope gains `checkpoint` (null, or the checkpoint the command opened, with its items) and `friction_due` (an array of keys the command made pending, empty when none). Record it in ADR 0004 when those phases land.

### Reusable pattern candidates

- Check every optional requirement's stored state against the single migration before schema work.

### Phase completion

- Commit: `c3163bab6592faa6dda9aec3baa31002c042d7a5`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.
