# Revision 5: harness-agent-skills

- Source status: planned
- Target status: planned
- Base commit: 6ce096820c5b8046263f35b5a3e2816dbb5a2f77
- Previous track revision: 4
- New track revision: 5
- Previous spec revision: 4
- New spec revision: 5
- Previous plan revision: 4
- New plan revision: 5
- Revision commit: pending

## Requested change

Round 3 of pull request #229's review covered the fix commits `7b91ef8..6ce0968`. It found no High, one Medium, and five Low findings. The owner chose to fix all six and run round 4:

- Medium: FR-025 and FR-034 missed an unset or empty `HOME`, where a home-folder lookup falls back to the real home, and a `CLAUDE_CONFIG_DIR` outside `HOME`, which reaches the real `~/.claude`.
- Low 1: FR-034's example, `~$(id -un)`, doesn't expand, so the precondition gave no real home to compare with.
- Low 2: pnpm's store moves with `HOME`, so an offline install under the moved `HOME` fails.
- Low 3: FR-031 listed only outdated and unreadable copies, leaving out foreign and newer ones.
- Low 4: T3.4's test of the home comparison ran the built CLI, so its equal-home case needed the real home.
- Low 5: FR-003 left unclear whether Grok Build's `~/.codex/skills/` follows `CODEX_HOME`.

## Proposed artifact changes

- `spec.md` (revision 5):
  - FR-025 also refuses an unset or empty `HOME`, and a `CLAUDE_CONFIG_DIR` outside `HOME`. It names `getpwuid` as the source of the account's home and compares canonical paths.
  - FR-034 refuses the same cases. It finds the account's home with `getent passwd` on Linux and `dscl` on macOS. Its steps also export pnpm's store, read with `pnpm store path`, as `npm_config_store_dir`.
  - AC-010 and AC-017 test those cases. AC-017 runs `pnpm install --frozen-lockfile --offline` under the moved `HOME`.
  - FR-031 lists every copy that isn't current: `outdated`, `newer`, `foreign`, or `unreadable`.
  - FR-003 lists Grok Build's `~/.codex/skills/` as its own entry, always under `HOME`.
- `plan.md` (revision 5):
  - T3.4 unit-tests the comparison as a pure function, with no CLI run against the real home.
  - T4.4 covers the new cases, `getent` or `dscl`, the pnpm store, and the offline install.
  - T4.1 pins `foreign` in `copy`.
  - T2.1 tests Grok Build's entry.
  - No task ID, dependency, or commit group changes.
- `learning.md`, `dependency-context.json`, `state.json`: revision counters only.

## Affected work and provenance

None. The track is `planned`, with no execution.

## Review and verification impact

Round 4 checks this revision's commits against `6ce0968`. Phase 4's verification runs the new AC-017.

## Cascading dependency impact

None. No track depends on `harness-agent-skills`, and it declares no Cadre dependency.

## Approval

Pending.
