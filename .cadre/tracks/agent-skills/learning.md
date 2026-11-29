# Incremental Learning: Agent skills for Claude Code, Codex, Antigravity, and Cursor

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
| `patterns/actionable-refusals.md` | The track adds `AGENT_UNKNOWN`, `NOT_IN_REPOSITORY`, and `SKILL_FOLDER_SHARED`, and rewrites the advice of `SKILL_MISSING`, `SKILL_PROJECT_COPY_OUTDATED`, `SKILL_REFRESH_FAILED`, `SKILL_NEWER_THAN_CLI`, `NOT_INSTALLED_CLI`, and `HARNESS_UNKNOWN`. | Quote exact backticked `ornotes …` commands an agent can run from where it stands, naming the repository root with `--repo`, every agent the copy serves, and the harness name the agent gave; list each item in `error.details` (`details.copies`, `details.agents`, `details.harnesses`); never let the gate block `skills install`, `skills remove`, or `skills status`, the commands its advice names, and never let `harness add` need a session; prove the advice works with a test that extracts and runs the backticked commands (then `skills ack` for the skill gate) and retries the refused command. |
| `patterns/core-invariant-guards.md` | The install, remove, and status rules (no downgrade, no symbolic links, `NO_CHANGE`, the shared-folder remove rule) must refuse the same way from the CLI and the desktop app, and harness validation moves from a constant to stored data read on every path that takes a harness. | Put every rule in `ornotes-core`, call it from both adapters, and check every path that writes or removes a copy, including the refresh and "Install for all", and every path that takes `--harness`; a refusal changes no file and writes no harness or event; test each path Given/When/Then, including that nothing changed. |
| `patterns/scope-guards-to-the-change.md` | The gate now reads many copies across agents and two worktree roots, and the refresh rewrites several. | Check and refresh only the copies OR Notes owns (the table's folders), never folders it doesn't write; let the command that resolves a refusal (`skills install --project`) skip the gate; never write a project copy from the refresh or the gate, only from the command the person or agent asked for. |
<!-- cadre:pattern-seed:end -->
