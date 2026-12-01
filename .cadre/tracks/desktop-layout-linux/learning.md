# Incremental Learning: Responsive desktop app and Linux rough edges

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
| `patterns/actionable-refusals.md` | FR-025 rewrites the setup prompt's install step, which is advice a person or agent follows literally, per platform. | Name how users install on their platform: on macOS the cask, on Linux the `orc-notes-bin` package's commands. Keep `task install` to checkout builds. Build the advice from one place (`updates::install_advice`) so it can't drift from the refusals and the skill. Advice only the person can follow (`makepkg -si`) is pinned by exact text, not run, with a comment saying why. |

The catalog's two guard patterns cover core write rules and don't apply: this track changes no core rule or write path.
<!-- cadre:pattern-seed:end -->
