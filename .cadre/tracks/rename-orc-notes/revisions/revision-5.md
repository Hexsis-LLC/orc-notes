# Revision 5: rename-orc-notes

- Source status: in_progress
- Target status: in_progress
- Base commit: c84643b7697cd95a4cfe0244b0cb03d1cb0ca0f3
- Previous track revision: 4
- New track revision: 5
- Previous spec revision: 3
- New spec revision: 3
- Previous plan revision: 4
- New plan revision: 5
- Revision commit: pending

## Requested change

PR #52's review 6108650818 (0 High, 0 Medium, 2 Low) verified all nine findings of issue #51 fixed, and found two Lows. The orchestrator asked for them to be fixed test-first, recorded as tasks under Phase 7, and pushed in one push.

- **The unreadable-path advice:**
  - The advice `chmod u+r <file>` fails when a folder inside is at `0600`, and so does its alternative, "move it out".
  - When the old folder itself is unreadable, "move it out" leaves no backup.
- **The names check** still missed:
  - nested Markdown quotes;
  - a non-breaking space before the wrap;
  - the `&#160;` and `&#xa0;` entities;
  - the ` ` and `\u{a0}` escapes.

## Proposed artifact changes

- **plan.md (revision 5; spec still revision 3):**
  - Phase 7 gains two tasks, each with its own commit group:
    - **T7.10**, `unreadable-layouts`: one `chmod -R u+rX` on the folder being copied from, never moving the old folder away, with tests for a `0600` folder and an unreadable old folder.
    - **T7.11**, `names-check-forms`: the forms above, with a test for each.
  - The phase's manual verification becomes **T7.12**, and its outcome names these fixes.
  - T7.1 to T7.9 get the `[x]` and full-SHA commit markers the execution journal holds.
  - The introduction and the Approval section note revision 5.
- **learning.md:** the memory block and the revision lines go to plan revision 5. The pattern hashes are unchanged.
- **dependency-context.json:** plan revision 5.
- **state.json:** track revision 5, status `in_progress`.

## Affected work and provenance

- Execution `2026-11-30T07-59-46-450Z` is at a quiescent boundary:
  - no worker runs;
  - T7.1 to T7.9 are complete, at their own commits;
  - T7.10, the old verification task, is pending.
- It is superseded. A new execution starts with the inherited track approval mode and sequential scheduling.
- The two fixes are already on `fix/data-move-round3`, test-first: `0c19caf` (T7.10) and `c84643b` (T7.11). Each task's group records its commit once the new execution starts.
- Nothing is reverted.

## Review and verification impact

- No Cadre review cycle exists.
- The orchestrator diffs the push against `03f6040`, and no further review round follows.
- T7.12 is the phase's verification.
- T6.3 and T8.1 are unchanged.

## Cascading dependency impact

No Cadre track depends on `rename-orc-notes`, and it declares none.

## Approval

The orchestrator approves this revision under standing rule 2, as remediation of PR #52's review 6108650818 within the approved scope.
