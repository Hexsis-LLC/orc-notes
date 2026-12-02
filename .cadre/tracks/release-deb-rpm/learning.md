# Incremental Learning: Release Orc Notes as .deb and .rpm packages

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
| `patterns/actionable-refusals.md` | The track changes the advice of `UPDATES_FROM_PACKAGE_MANAGER`, `NOT_INSTALLED_CLI`, `SKILL_NEWER_THAN_CLI`, the skill gate, and the setup prompt per Linux family, and adds refusals to `build-linux.sh` (including a missing or unreachable Docker), `publish-linux.sh`, `publish-release.sh --publish`, and the new `try-linux-packages.sh`. | Build every advice from one place per delivery and family in the core (`updates::install_advice`, `updates::newest_release_advice`), so the refusals, Settings, the setup prompt, and the skill give the same commands. Give exact backticked commands: `apt install ./…` and `dnf install <url>` install a system package, which only the user can do, so tests pin their exact text and `details.commands`, and their comments say why they aren't run. Scripts refuse naming the file, soname, or command that fixes it, and install nothing. Keep `task install` to text about a checkout build. |

The core-invariant and scope-guard patterns don't apply: this track adds no core rule over sessions, entries, fog, or workflows, and no bulk or derived-property guard. Its changes are to how the Linux advice is chosen, the release build, and the release scripts.
<!-- cadre:pattern-seed:end -->
