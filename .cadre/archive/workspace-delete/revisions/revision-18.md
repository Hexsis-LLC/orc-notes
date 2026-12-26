# Revision 18: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: 006163ef
- Previous track revision: 17
- New track revision: 18
- Previous spec revision: 17
- New spec revision: 18
- Previous plan revision: 17
- New plan revision: 18
- Revision commit: pending

## Requested change

On 2026-12-08 the owner looked at T4.2's screenshots (#167), relayed by the orchestrator, and made two wording decisions:

- **The app's own wording for the Sync refusal.** Settings › Sync mustn't show the CLI's agent-facing text ("the user deleted the workspaces…", starting in lower case). The app says it to the person, with the same facts and actions, built from the refusal's details, covering every `SYNC_DELETE_UNSENT` variant. The CLI keeps its wording.
- **Settings › Workspaces' location line** matches 0.5.1's Workspaces page: the repository's folder, or the folder a workspace made outside one was made in, or "Folder not recorded yet". Never "No repository".

## Choices made

- **The refusal's details gain three fields,** so the app can say each variant without rewriting the CLI's string:
  - `step`: `switch`, `new_identity`, or `leave` (and `connect` for the share's own re-check, which names no service);
  - `to`: the service the step connects to;
  - `can_send`: whether the service the deletes wait for would still take them.

  `workspaces` and `service` stay.
- **The dialog's summary follows the same rule** as the row. Its first line is "Repository" or "Folder" with the path, or "Folder: Folder not recorded yet", never "Repository: No repository".
- **The delete dialog's own refusals stay in the CLI's words** (FR-019). The owner's decision names the Sync refusal only.

## Proposed artifact changes

- `spec.md` revision 18:
  - **FR-014:** Settings › Sync shows the refusal in the app's own words, from the refusal's details, which name the workspaces, the service, `step`, `to`, and `can_send`; the CLI keeps its wording.
  - **FR-015:** Settings' Disconnect shows the refusal in its own words, as FR-014 says.
  - **FR-018:** each row shows the workspace's location as the Workspaces page shows it, or "Folder not recorded yet".
  - **AC-009, AC-010:** Settings › Sync shows the refusal in the app's own words.
- `plan.md` revision 18: T4.2 notes the change and that the list's and the Sync refusal's screenshots are taken again.
- `learning.md`: the memory block moves to revisions 18 and 18, and the pattern seed records the reassessment.
- `dependency-context.json`: revisions 18 and 18, still no dependencies.
- `state.json`: track revision 18.

ADR 0004's note on `SYNC_DELETE_UNSENT` and the design doc gain the three detail fields, on #167.

## Affected work and provenance

- T4.2 is open as #167, not merged. This revision and the code change go into it, before its review.
- T4.1 (#164) is merged; its commands are unchanged but for the refusal's details.
- Completed tasks keep their recorded commits.

## Review and verification impact

New tests, one claim each:

- the app's sentence for a switch whose deletes can still be sent, a switch from a removed connection, connecting again as a new machine, a removed connection's disconnect, two workspaces, and a refusal with no step;
- the CLI's refusal details naming the step and whether the deletes can be sent;
- a row with a recorded folder showing it, and one without saying "Folder not recorded yet".

The screenshots `list-*`, `sync-refused-*`, and `sync-abandon-*` are taken again.

## Cascading dependency impact

No track depends on `workspace-delete`.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
