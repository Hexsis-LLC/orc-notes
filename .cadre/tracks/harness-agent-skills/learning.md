# Incremental Learning: Orc Notes skills for Claude Code, Codex, Antigravity, and Grok Build

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":7,"planRevision":7,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 7
- Plan revision: 7

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | The track adds and changes CLI refusals: `skills install` and `skills remove` without a harness, an unmanaged harness, the shared folder (`SKILL_FOLDER_SHARED`), the per-harness gate, stale copies in other skill folders, and `NOT_INSTALLED_CLI` with `HOME`. | Give exact backticked commands that clear each refusal (`orcnotes skills install --harness <harness>`, `orcnotes skills remove --all`); never let a refusal block `skills install`, `status`, `remove`, or `ack`, the commands that clear it; run each refusal's advice in a test, or pin it where only a person can follow it; name every path and the harnesses that read it in `details`. |

`core-invariant-guards` and `scope-guards-to-the-change` don't apply: the track adds no rule over entries, workflows, or rows that commands change, and the skill gate is a check of files before a write, not an invariant inside a command's transaction.
<!-- cadre:pattern-seed:end -->
