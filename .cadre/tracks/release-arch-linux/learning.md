# Incremental Learning: Release Orc Notes for Arch Linux

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"25492e7b8588c3941d78d1c30646b131978fecbd1fcced38839bb3e045f5b6e6"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | The track adds the CLI refusal `UPDATES_FROM_PACKAGE_MANAGER`, changes `NOT_INSTALLED_CLI`'s advice for a packaged CLI, and adds refusals to `build-linux.sh`, `dry-run-linux.sh`, `publish-linux.sh`, `update-aur.sh`, and `publish-release.sh --publish`. | Give the exact backticked command the agent or person runs from where they stand: the update commands (the PKGBUILD rebuild with `makepkg -si` while `orc-notes-bin` isn't on the AUR, then `yay -Syu orc-notes-bin`), the removal command for a shadowing `orcnotes`, `pacman -S --needed <packages>` for a missing system package, `gh release delete-asset` for a wrong draft asset, and the Mac's `publish-release.sh` when no release exists. Never let a refusal block the command that clears it. Prove the `NOT_INSTALLED_CLI` advice with a test that runs it in a temporary `PATH` and then retries. The package-manager advice can't be run by a test, because it installs a system package, which only the user can do; the test pins its exact text and `details.commands`, and its comment records that limit. |

The core-invariant and scope-guard patterns don't apply. This track adds no core rule over sessions, entries, fog, or workflows, and no bulk or derived-property guard: its changes are to platform behaviour, the update delivery's refusal, the installed-CLI check's advice, and the release scripts.
<!-- cadre:pattern-seed:end -->
