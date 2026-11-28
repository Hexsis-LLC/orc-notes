# Incremental Learning: Desktop app (read-only)

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":2,"planRevision":2,"patterns":[{"path":"patterns/core-invariant-guards.md","sha256":"7a71457e731df41da27d66271132227620b0f542b8c36d2a9527618e0ead79e2"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 2
- Plan revision: 2

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/core-invariant-guards.md` | T2.6 moves the skill's rules into the core, on top of track `strict-cli`'s skill gate, so the CLI and the app refuse a symbolic-link folder, or a write outside an install, the same way. T2.2 adds the read-only open, which guards the read-only rule for the app below every command. T2.5 adds a reference form and reads only. The app adds no write path to sessions, entries, fog items, or instructions, so the pattern's in-transaction checks for entry writes don't apply. | Put each skill rule (symbolic-link refusal, never creating a copy except by an install, removal) in `ornotes_core::skill` and have both adapters call it. Phrase each refusal so the person or agent knows what to do from where they stand. Test every path that can change the skill copy (install, update or refresh, remove) with a Given/When/Then test that the refusal leaves the files as they were. Enforce read-only in the core's connection, not only in the adapter's command list. |

The archived `cli-proof-of-concept` learning (`.cadre/archive/cli-proof-of-concept/learning.md`) is historical evidence, not a dependency. These of its lessons still apply, and `.cadre/guidelines.md` already carries them:

- run `task check` on the merged tree after integrating parallel phases, and chain pushes on it;
- give each commit group its own product commit;
- keep `.cadre/` out of formatters, now including Prettier and ESLint;
- compute real SHA-256 handoff hashes.
<!-- cadre:pattern-seed:end -->
