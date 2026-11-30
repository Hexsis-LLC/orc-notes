# Revision 4: rename-orc-notes

- Source status: in_progress
- Target status: in_progress
- Base commit: 30b03c75fb4724dbdfa96da64dea3f4354b64766
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 3
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

PR #44 merged as `298084d`, at `98cb16a`, with review round 3's findings still open: 1 Medium and 8 Lows across reviews 6108336800 and 6108272287. The owner chose to merge first, on 2026-11-30 ("Merge now, file an issue"). Issue #51 holds all nine findings, and they must land before the first Homebrew release.

The orchestrator asked for them to be fixed on `fix/data-move-round3`, branched from `origin/main`, through Cadre, the Medium first, test-first, one commit each. It allowed either a remediation phase on this track, which is still open on T6.3, or a quick. A quick ends in one combined commit, so this is a remediation phase.

## Proposed artifact changes

- **plan.md (revision 4; spec still revision 3):**
  - A new **Phase 7, "Review round 3 remediation (#51)"**, depending on P5.
    - It has nine tasks, one commit group each, T7.1 to T7.9, one per finding:
      - the Medium: copy the other files from the backup after `keep_new`;
      - the no-journal `keep_new` advice leaves the marker;
      - name an unreadable file in the refusal;
      - create the folder at `0700` in one call;
      - the stop before a file's rename, and the `keep_old` test;
      - the names check catches `///`, `//!`, `>` and non-breaking spaces;
      - the `release_mark!()` macro;
      - the dry-run warning;
      - `bootstrap.sh`'s header.
    - T7.10 is its manual verification: a separate agent's review of the diff, with the data move in full.
  - The track-level verification becomes **Phase 8 (T8.1)**, unchanged.
  - The introduction and the Approval section note revision 4.
  - Completed tasks, phases, commit groups and markers are unchanged.
- **learning.md:** the memory block and the revision lines go to plan revision 4. The spec revision and pattern hashes are unchanged.
- **dependency-context.json:** plan revision 4.
- **state.json:** track revision 4, status `in_progress`.

The spec doesn't change: each fix makes the code meet FR-004, FR-005, FR-012, NFR-002, NFR-004 or AC-005 as revision 3 wrote them.

## Affected work and provenance

- Execution `2026-11-30T07-14-06-004Z` is at a quiescent boundary:
  - no worker runs;
  - Phases 1 to 5 and T6.1 and T6.2 are complete;
  - T6.3 and the track-level verification are pending.
- It is superseded. A new execution starts with the inherited track approval mode and sequential scheduling.
- Phase 7's nine commits are already on `fix/data-move-round3`, test-first, one each: `c1f5537`, `9bc27a9`, `65b19c9`, `792979b`, `64f87fc`, `2415873`, `4ab2b2d`, `7397cda` and `30b03c7`. Each task's commit group records its commit once the new execution starts.
- Nothing is reverted.

## Review and verification impact

- No Cadre review cycle exists.
- T6.3 is unchanged.
- T7.10 is one short review round by a separate agent reading only the diff, with the data move in full.
- T8.1, the former T7.1, is unchanged.

## Cascading dependency impact

- No Cadre track depends on `rename-orc-notes`, and it declares none.
- `release-homebrew` is unaffected. T7.8 adds a warning to its dry-run docs, but changes no release step; the move from CI to local releases comes in its own revise.

## Approval

The orchestrator approves this revision under standing rule 2, as remediation of PR #44's review round 3 (issue #51) within the approved scope.
