# Incremental Learning: Strict CLI for agents

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/core-invariant-guards.md","sha256":"7a71457e731df41da27d66271132227620b0f542b8c36d2a9527618e0ead79e2"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/core-invariant-guards.md` | Almost every requirement adds a core rule that several commands can break: the finish checks (`ENTRY_BLOCKED`, `ENTRY_HAS_UNFINISHED_CHILDREN`, beside #25's `ENTRY_HOLDS_FOG`) on `entry status`, `entry restore`, and every workflow-level change; the delete refusals; `NOT_IN_ACTING_SESSION` on every entry and fog write; `INSTRUCTIONS_PENDING` and `ENTRIES_OVERDUE` on every session write; `REGROUP_CHANGES_DONE` and `NO_PATH_TO_DONE` on workflow changes; and `NO_CHANGE` on every no-op. | Put each check in `ornotes-core`, not the CLI. Inside the command's transaction, make the change, run the check, then write versions, events, write counts, and pending instructions, so a refusal rolls everything back; refuse before the change only when the rule reads state the change doesn't touch. Find every path that changes the guarded fields, including bulk and workflow-level ones, and call the check on each. Check only operations that can break the rule, so an older violation can't block an unrelated change. Make each refusal say what to do from where the agent stands, and list what blocked it in `error.details` when it covers several items; a deleted session needs `ornotes session restore` first. Test each path Given/When/Then: refused, and nothing changed, including no new version. The guard doesn't repair data that broke the rule before it existed. |

Project guidance also carried forward: `.cadre/guidelines.md` (the core owns every rule, one transaction per command, text and `--json` as public interfaces with semantic versioning, Given/When/Then tests asserting only their names) and its "Delivering through Cadre" notes (real SHA-256 handoff hashes, one product commit per commit group, `task check` on the merged tree after integrating parallel lanes, `git branch -d` after merge, `.cadre/` kept out of formatters).
<!-- cadre:pattern-seed:end -->
