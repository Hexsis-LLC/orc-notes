# Review Bugs: wake-triggers-deadlines @ 2026-12-16

- Review cycle: 1
- Status: approved
- Reviewed commit range: `bd0a3c459dafb9d5d24f6437d7cb87e6e7073989..ed8ac9812b50ef58a3edc2d56563ce05322656c8`

The review covered the whole delivered track against spec revision 2, read at `1dc985bd`. That commit adds only Cadre bookkeeping after the execution's head, `ed8ac981`. The product code arrived through PRs #221, #228, #236, #241 and #244, and phase 6's verification ran at `5161febc`. The review read the parks, wake triggers, deadlines, their sync bodies and replay, the schema 13 migration, `orcnotes waiting`, and the app's views. One probe ran headless against the core, on temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`. It found two bugs, a Medium and a Low.

## BUG-001: the retro counts a park's overdue time from a revisit time its trigger's finish already overtook

- Finding ID: `retro-overdue-trigger-before-revisit`
- Severity: Medium
- Evidence: in `crates/orcnotes-core/src/retro.rs:689-697` (`overdue_time`), each version's rule counts from the latest of the version's time, its revisit time, and the trigger's finish. That uses the revisit time whether or not it has passed, and the trigger's finish whether or not it had come yet. `park::ParkTimes::is_parked` and `counts_from` (`crates/orcnotes-core/src/park.rs:77-101`), which checkpoints, `ENTRIES_OVERDUE`, and `entry list --overdue` use, end the park at the earlier of the two and count only a revisit time that has passed.
- Impact: FR-010 extends the parked rule to "the retro's overdue time", so the retro must agree with what the session was held to. An entry parked on a trigger with a revisit fallback, whose trigger finishes first, is overdue for checkpoints and `ENTRIES_OVERDUE`, which refuse the session's other writes. Its retro reports no overdue time for that span. In the other order, where the revisit time passes first and the trigger finishes later, the retro also misses the span from the revisit time plus the rule to the finish.
- Reproduction: through the core, with `doing` checked within 1h, add e1 and e2 in `doing`. Run `entry::set_next_step_with` on e1 with `ParkGiven { wake_on: e2, revisit: 1d, reason }`. Move e1's versions and `checked_at` three hours back. Finish e2 and move its versions two hours back. `staleness::list_overdue` lists e1 overdue by 3600s with `parked: false`, while `retro::report(..).overdue.total_secs` is 0.
- Approved remediation acceptance criteria:
  - The retro's overdue time for each version counts with the same rule as `park::ParkTimes`: the entry isn't overdue while parked. Once the park ends, the staleness rule counts from the latest of the version's time and whichever of the revisit time and the trigger's finish had passed at that moment.
  - Given/When/Then tests in `crates/orcnotes-core/tests/retro.rs`, written first and seen failing, cover two cases. With the reproduction above, e1's overdue time is one hour. With a revisit time three hours ago and the trigger's finish an hour ago, the time matches that rule.
  - The existing retro tests still pass, the `parked_until_another` ones included.
- Human approval: the orchestrator approved this remediation on the owner's behalf under the owner's standing rules, in its reply to this review's findings.

## BUG-002: with no data change, the app's views don't follow the clock into a near deadline or the end of a park

- Finding ID: `app-clock-park-and-near`
- Severity: Low
- Evidence:
  - `apps/desktop/src/lib/format/time.ts:103-106` (`deadlineNow`) moves only `near` and `later` into `passed` as the clock passes the deadline. A `later` deadline that comes within the workspace's warning keeps its plain style.
  - `apps/desktop/src/lib/components/entry/EntryDetail.svelte:175` shows the Parked row from the read's `parked`, which doesn't change when the revisit time passes.
  - `LiveQuery` (`apps/desktop/src/lib/api/live.svelte.ts`) reads again only on `data-changed` or a manual refresh.
- Impact: FR-027 asks that a near deadline show in the accent and that ages update live, as the rest of the app does. FR-028 asks the entry view to show an unfinished entry's park. While the view stays open and nothing is written:
  - a deadline that turns near reads "Due in 1 day" without the accent;
  - an entry whose revisit time has passed still shows "Parked, Until <a past time>".
- Reproduction (read from the code; no probe ran): with fake timers over the dev fixtures, render Waiting on you with an entry whose deadline is 3 days away under a 2-day warning, and advance the clock by 1.5 days with no data event. The deadline keeps `data-state="later"`. Render the entry view of a fixture parked until a revisit time 1 hour away, with no trigger, and advance 2 hours. The Parked row still shows.
- Approved remediation acceptance criteria:
  - With the view open and no data change, a deadline takes the near style once within the workspace's deadline warning, and the entry view's Parked row goes once its revisit time passes, since a park ends at the earlier of its revisit time and its trigger's finish. The front end may judge this from data the reads it already makes give it, such as the time each deadline turns near.
  - The app's command list and permissions don't change (NFR-003).
  - Vitest component tests with fake timers, written first and seen failing, pin both.
  - `svelte-autofixer` reports nothing on each changed component, and the app's lint and tests pass.
- Human approval: the orchestrator approved this remediation on the owner's behalf under the owner's standing rules, in its reply to this review's findings.
