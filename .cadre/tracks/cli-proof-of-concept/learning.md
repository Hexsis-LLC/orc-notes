# Incremental Learning: CLI proof of concept

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| None | `.cadre/patterns/index.md` lists no patterns: no track has completed yet, so none can apply. | Carry forward the project guidance instead: `.cadre/guidelines.md` (core owns every rule, one transaction per command, text and `--json` as public interfaces, Given/When/Then tests asserting only their names) and its "Delivering through Cadre" notes (real SHA-256 handoff hashes, delete merged branches with `git branch -d`, keep `.cadre/` out of formatters). |

No existing pattern is relevant; this states that explicitly rather than inventing guidance.
<!-- cadre:pattern-seed:end -->
