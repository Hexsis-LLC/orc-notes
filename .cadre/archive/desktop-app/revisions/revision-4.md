# Revision 4: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: ef3b93ca6334cfa1b8fc71fcb50a57f3fbf0364b
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 4
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

The owner decided on 2026-11-29 that the desktop app shows each session's log. Asked "should the desktop app show each session's log?", the owner chose "Yes, on the session": a Log tab on each session, newest first, with entry IDs linked, read-only, and updating live like the rest of the app. Revision 2 had left the session log out of scope until this answer.

## Proposed artifact changes

- **spec.md (revision 4):**
  - Goal and scope notes revision 4 and adds the Log tab to the views.
  - New FR-031 defines the Log tab: lines newest first with text and time, named entries linked to their detail, pages of 100, read-only, live, reached from the sessions panel and a session-filtered workspace, not a remembered view, and no new reference form.
  - FR-010 and FR-019 mention it.
  - AC-006 and AC-030 include it. New AC-042 covers the view and AC-043 the read command.
  - Out of scope drops the session-log line.
- **plan.md (revision 4):**
  - T2.3 adds the session-log page read, and T3.1 the `session_log` command.
  - T4.1 records two register entries (the treatment A pick and the session-log decision). T4.2 adds `session_log` and the Log tab's route to the design doc's contract before the client. T4.5 gives the Log tab its place in the shell. T4.7 no longer asks the session-log question.
  - New T7.6 builds the Log tab (commit group `session-log`), and Phase 7's barrier becomes T7.7.
  - T9.1, T9.2, and Phase 10 cover the tab.
  - Phase 1's verified commit markers are copied from the journal: T1.1 `c2e6e4b`, T1.2 and T1.9 `e71555c`, and the phase completion commit `e71555c`.
- **learning.md, dependency-context.json:** spec and plan revision 4; patterns and dependencies unchanged.
- **state.json:** track revision 4; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T00-07-38-351Z` is at a quiescent boundary: Phase 1 is complete, no worker runs, and no other phase has started.
- Every Phase 1 task keeps its commit and evidence, and no work is invalidated or reverted.
- Pending tasks T7.6 (now T7.7, the barrier) are renumbered.
- The execution is superseded, and a new one starts for the revised graph with the inherited Autonomous mode and parallel scheduling.

## Review and verification impact

No review cycle exists. Phase 7 gains the Log tab in its manual verification, and the track-level verification uses it. Phase 4's design pause no longer asks the session-log question, because the owner has answered it.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none. Track `strict-cli` is unaffected: the core's `log` module that the read builds on is already on `main`.

## Approval

The orchestrator approves under standing rule 4, because the revision carries out the owner's decision of 2026-11-29.
