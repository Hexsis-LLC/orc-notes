# Incremental Learning: Wake triggers, deadlines, and the waiting view

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | `WAKE_ON_FINISHED`, `REASON_REQUIRED` on a park, `NO_CHANGE` and `INVALID_INPUT` on `entry deadline`, and the new checkpoint items' `settle` and `alternatives` are all advice an agent follows literally. | Give exact backticked commands that run as given; never let a refusal block the command that clears it (the `--wake-on` link is added in the same write because `entry link` is held by `ENTRIES_OVERDUE`); a test runs each refusal's advice. |
| `patterns/core-invariant-guards.md` | The park, its trigger, and the deadline are core rules several commands can break: `entry next`, `touch`, `status`, `workflow`, `reopen`, `unlink`, finishing by any path, workflow-level changes, and replay. | Check inside the command's transaction after the change and before its versions, on every path that changes the guarded fields, workflow-level and bulk changes included. |
| `patterns/scope-guards-to-the-change.md` | "Parked" is a derived property over an entry and its trigger, read by staleness, checkpoints, `ENTRIES_OVERDUE`, and the retro. | Compare before and after; check only the rows the change moved; let the command that resolves a hold skip it; scope any rows a refusal persists. |
<!-- cadre:pattern-seed:end -->
