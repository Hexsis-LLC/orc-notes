# Revision 4: harness-agent-skills

- Source status: planned
- Target status: planned
- Base commit: 7b91ef8587b141c65c1d0a5b06fa511c5d8151dd
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 4
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

Round 2 of pull request #229's review covered the fix commits `65744e2..7b91ef8`. It found no High, two Medium, and three Low findings:

- Medium 1: a copy without Orc Notes' marker had no state of its own. `skills status` would call it `outdated`, and Settings would offer an Update that FR-007 refuses, so revision 3's fix for M2 stopped short of status and Settings.
- Medium 2: FR-034 never said what counts as a temporary `HOME`. AC-017 tested only an unset `HOME`, so a dev app run with the real `HOME` still passed, and moving `HOME` without the toolchain's folders breaks `task app:dev`.
- Low 1: `ORCNOTES_TEST_ACCOUNT_HOME` replaced the password-database lookup, so setting it let the real home through FR-025.
- Low 2: the spec gave the skill's size as both 122 KB and 124 KB; the file is 124,502 bytes.
- Low 3: Grok Build's desktop app also reads `~/.codex/skills/` and `.codex/skills/` (https://docs.grok.com/build/agents-window/skills), which FR-003 and FR-004 left out.

This revision fixes all five. The research note's matching line goes in the pull request's docs.

## Proposed artifact changes

- `spec.md` (revision 4):
  - FR-012 adds the state `foreign`.
  - FR-030 shows a foreign copy in plain words, with no action.
  - AC-016 checks status and Settings for it.
  - FR-034 refuses while `HOME` is the account's home from the password database, or `CODEX_HOME` or `GROK_HOME` points outside it. Its steps export `CARGO_HOME`, `RUSTUP_HOME`, and `ASDF_DATA_DIR` before moving `HOME`.
  - AC-017 is rewritten to match.
  - FR-025 checks `HOME` against both the password database's home and `ORCNOTES_TEST_ACCOUNT_HOME`.
  - FR-003 and FR-004 name Grok Build as a reader of Codex's folders.
  - The size note says 124 KB.
- `plan.md` (revision 4): T2.2, T3.2, T3.4, T4.2, and T4.4 take the changes. No task ID, dependency, or commit group changes.
- `learning.md`, `dependency-context.json`, `state.json`: revision counters only.

## Affected work and provenance

None. The track is `planned`, with no execution.

## Review and verification impact

Round 3 checks this revision's commits against `7b91ef8`. Phase 4's verification runs the new AC-017.

## Cascading dependency impact

None. No track depends on `harness-agent-skills`, and it declares no Cadre dependency.

## Approval

Pending.
