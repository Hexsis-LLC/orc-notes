# Revision 6: harness-agent-skills

- Source status: planned
- Target status: planned
- Base commit: 240325478ba8c499ce2ce30ceafc282a8e644047
- Previous track revision: 5
- New track revision: 6
- Previous spec revision: 5
- New spec revision: 6
- Previous plan revision: 5
- New plan revision: 6
- Revision commit: pending

## Requested change

Round 4 of pull request #229's review covered the fix commit `6ce0968..2403254`. It found no High, one Medium, and four Low findings, and noted one ungraded point. On 2026-12-14 the owner chose to fix them all and run round 5. Any finding after round 5 goes to phase 1 (T1.2) as a revise before product code, not to another review round.

- Medium: the pinned pnpm 12.23.0 ignores `npm_config_store_dir`, and its metadata cache also moves with `HOME`, so FR-034's offline install fails with `ERR_PNPM_NO_OFFLINE_META` and AC-017 can't pass.
- Low 1: AC-010 ran a built CLI with `HOME` unset or empty, where a broken check falls back to the real home.
- Low 2: FR-025 compared only the account's home by canonical path. A string comparison let `CLAUDE_CONFIG_DIR=$HOME/../../Users/<me>/.claude` through, and canonicalising a folder that doesn't exist yet fails.
- Low 3: `dscl` prints `NFSHomeDirectory: <path>`, and puts a path with a space on its own line, so FR-034's comparison never matched.
- Low 4: with `CODEX_HOME` unset, Grok Build's `~/.codex/skills/` and Codex's are one folder, listed twice.
- Ungraded: FR-002 didn't say whether Grok Build's `~/.claude/skills/` follows `CLAUDE_CONFIG_DIR`.

## Proposed artifact changes

- `spec.md` (revision 6):
  - FR-034 exports `pnpm_config_store_dir="$(pnpm store path)"` and `pnpm_config_cache_dir="$(pnpm cache path)"` before moving `HOME`. It reads the account's home from the sixth field of `getent passwd` on Linux and the ninth of `id -P` on macOS, and resolves every path by FR-025's rules.
  - AC-017 checks the offline install with the pinned pnpm, and that both pnpm paths still name the real home's folders.
  - FR-025 compares every path canonically, with links and `..` resolved, and judges a missing folder by its nearest existing parent.
  - AC-010 proves every case through T3.4's unit test. The unset and empty `HOME` cases are proved only there.
  - FR-003 merges entries that resolve to one folder, with every harness that reads any of them. An entry that resolves to a skill folder is that skill folder.
  - FR-002 says Grok Build reads the literal `~/.claude/skills/`, which is one of its other skill folders while `CLAUDE_CONFIG_DIR` moves Claude Code's folder.
- `plan.md` (revision 6):
  - T2.1 tests the merging and Grok Build's `~/.claude/skills/`.
  - T3.4 adds the `..`, symbolic-link, and missing-folder cases, and keeps the unset and empty `HOME` cases in its unit test.
  - T4.4 takes the lookup, the pnpm cache, a home with a space, and the pinned pnpm's offline install.
  - No task ID, dependency, or commit group changes.
- `learning.md`, `dependency-context.json`, `state.json`: revision counters only.

## Affected work and provenance

None. The track is `planned`, with no execution.

## Review and verification impact

Round 5 checks this revision's commit against `2403254`. It is the last review round. Lows are fixed in one push, and a High or Medium becomes a revise in phase 1 (T1.2). Phase 4's verification runs the new AC-017.

## Cascading dependency impact

None. No track depends on `harness-agent-skills`, and it declares no Cadre dependency.

## Approval

Pending.
