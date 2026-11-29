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
