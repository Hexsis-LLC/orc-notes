# Incremental Learning: Orc Notes skills for Claude Code, Codex, Antigravity, and Grok Build

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":8,"planRevision":8,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"002a562644a33f64852e9eb28c9bb6a99a474d0fbd223967ba462d6244f8d4c3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 8
- Plan revision: 8

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | The track adds and changes CLI refusals: `skills install` and `skills remove` without a harness, an unmanaged harness, the shared folder (`SKILL_FOLDER_SHARED`), a file Orc Notes didn't write (`SKILL_FOREIGN_COPY`), the per-harness gate (`SKILL_MISSING_FOR_HARNESS`), stale copies in other skill folders (`SKILL_OTHER_COPY_OUTDATED`), and `NOT_INSTALLED_CLI` with the home folder. | Give exact backticked commands that clear each refusal (`orcnotes skills install --harness <harness>`, `orcnotes skills remove --all`); never let a refusal block `skills install`, `status`, or `remove`, and let `ack` meet only the checks on copies; run each refusal's advice in a test, or pin it where only a person can follow it; name every path and the harnesses that read it in `details`. |

`core-invariant-guards` and `scope-guards-to-the-change` don't apply: the track adds no rule over entries, workflows, or rows that commands change, and the skill gate is a check of files before a write, not an invariant inside a command's transaction.

Reassessed in refresh `20261226`: `actionable-refusals` gained rules on splitting and quoting advised commands, names that start with `-`, test helpers that fill in flags, and wrapped errors, and its install advice covers `.deb`, `.rpm`, and Windows, so its hash moves from `4800e090…` to `002a5626…`. It still applies as the table says: the new refusals name harnesses and paths, so quote them and split them in tests as the pattern now says. The spec and plan are unchanged.

Reassessed in revision 8: `actionable-refusals` still applies, at the same hash, and the table above names the new codes. Advice that names a path must hold for Windows paths too. The two patterns left out still don't apply.
<!-- cadre:pattern-seed:end -->
