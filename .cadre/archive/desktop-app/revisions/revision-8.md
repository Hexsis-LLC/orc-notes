# Revision 8: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 21175427d79ff6fa89b85aea383c2b0cdb862161
- Previous track revision: 7
- New track revision: 8
- Previous spec revision: 5
- New spec revision: 6
- Previous plan revision: 7
- New plan revision: 8
- Revision commit: pending

## Requested change

The owner decided two more things on 2026-11-29, after the hands-on pass, in the owner's words:

> "There's an item called 'About and Settings.' That's extremely weird. Just have it say 'Settings.'"
> "The settings should include all the things that we decided on, which are the update, skill updates, CLI updates, desktop updates, all of those things. Those are not there right now. I understand that right now it's not a published product, so updates can't really happen, but I would like to see that implemented here, even though it's switched off in the background, in the backend."

So the sidebar item is Settings, laid out like a macOS settings pane with Updates, Versions, and About, and the update code is built in the core and the app behind one release switch that's off, so nothing reaches the network until the release track turns it on. The orchestrator also asked, carrying out the owner's strictness about alignment, for the toolbar's back and forward controls to lead it as one fixed-width group, always shown and dimmed when unavailable, so the breadcrumb starts on one line on every page.

## Proposed artifact changes

- **spec.md (revision 6):** the scope note and the in-scope list record the decisions. FR-033 gains the forward control and the fixed line, with AC-050. FR-036 (Settings) and FR-037 (updates built and switched off), with AC-051 and AC-052. FR-021 and AC-024 name Settings. Dependent-track impact and Out of scope now say the release track turns on what this track builds switched off, and per-project copies that are out of date show in Settings.
- **plan.md (revision 8):**
  - T6.4 and T6.5 carry their verified commits, `3040791` and `b0ce377`.
  - Phase 6 gains T6.6, the toolbar's back and forward on one fixed line, in a new commit group, `toolbar-history`, depending on T6.5; its manual verification becomes T6.7, adding forward and the breadcrumb's line.
  - Phase 8 gains T8.5, "Turn About into Settings, with updates built and switched off", in a new commit group, `settings-updates`, depending on T8.2; its manual verification becomes T8.6, adding the update switch, the disabled actions, and Reveal in Finder.
- **learning.md, dependency-context.json:** spec revision 6 and plan revision 8. The pattern seed is reassessed: `core-invariant-guards` still applies, and the updates module follows it, keeping the settings file's rules in the core for the CLI and the app.
- **state.json:** track revision 8; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T08-27-44-052Z` is at a quiescent boundary: no worker runs, T6.4 and T6.5 are complete, and the only open nodes are six blocked manual verifications (T3.6, T4.8, T5.4, T6.6, T7.7, T8.5) waiting on the owner's hands-on pass. It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task keeps its commit and evidence; nothing is invalidated or reverted.
- The new tasks' work is already on the branch: T6.6 in `affb02f` and T8.5 in `2117542`, which the new execution records once it starts.
- Phase 6's manual verification moves from T6.6 to T6.7 and Phase 8's from T8.5 to T8.6, each with the added checks, and both are blocked again on the owner's hands-on pass, as are the other four.

## Review and verification impact

No review cycle exists. Phase 6's verification barrier now also waits for T6.6, and Phase 8's for T8.5. The other barriers are unchanged.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none. The release track, not yet a Cadre track, turns on the updates FR-037 builds switched off; the CLI's `ornotes update` follows on the same core module.

## Approval

The orchestrator approves this revision under standing rule 4, because it carries out the owner's decisions of 2026-11-29.
