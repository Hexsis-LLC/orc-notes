# Prototype: deleting a workspace in the app

A dated record, from 2026-12-04, of the prototype of Settings › Workspaces and its confirmation dialog, which the owner reviews before the app's Delete is built ([decision](../../../product-decisions.md#let-only-a-person-delete-a-workspace), the Cadre track `workspace-delete`, plan phase 3, FR-018, FR-019, FR-021). The owner chose "Settings › Workspaces" for where the app offers it.

## How it's built

- One static page, [index.html](index.html), takes its colours, type, spacing, heights, and corners from the app's own tokens (`apps/desktop/src/lib/styles/tokens.css`) and its bundled fonts. It copies the rules of the app's Settings group and row, action button, Remove… dialog (`SkillManager.svelte`), and toasts into [proto.css](proto.css), so it shows what the app would.
- `?state=` picks one of seven states, listed below. Every name, path, and count is invented.
- [shoot.mjs](shoot.mjs) screenshots every state in headless Chromium, offscreen, in light and dark, at 360 px and 1200 px wide, into [screens/](screens/): `node docs/design/prototypes/workspace-delete/shoot.mjs` from the repository root. It loads Playwright from the desktop app's devDependencies, and nothing is served or opened on the desktop.

## The states

| State            | Shows                                                                                                                                                                                                                                                                                              | Screens            |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------ |
| `list`           | Settings › Workspaces: a shared workspace, a shared leftover, one with no repository, and another machine's workspace, labelled "On arch-laptop", whose Delete… is disabled with its reason (FR-013). A footer says only the user can delete one, and agents can't.                                | `list-*`           |
| `dialog-empty`   | Delete… opened: what goes (repository, sessions with the open ones named, entries with the unfinished, fog, log lines, workspace instructions, and where it's shared), that it can't be undone and makes no backup, and the field "Type <name> to confirm", focused. Delete workspace is disabled. | `dialog-empty-*`   |
| `dialog-matched` | The name typed: Delete workspace is enabled.                                                                                                                                                                                                                                                       | `dialog-matched-*` |
| `dialog-refused` | A refusal in the dialog in the CLI's words, here `WORKSPACE_COPY_SOURCE`.                                                                                                                                                                                                                          | `dialog-refused-*` |
| `toasts`         | After a delete: the row has gone, and "Deleted <name>. Erasing it from the other machines…"; and, from a view whose workspace another machine deleted, "The workspace <name> was deleted" (FR-019, FR-020).                                                                                        | `toasts-*`         |
| `sync-refused`   | Settings › Sync refusing to connect to another service while a delete waits for the old one (`SYNC_DELETE_UNSENT`, the owner's "Refuse the switch"), with Cancel and Abandon the delete… (FR-014).                                                                                                 | `sync-refused-*`   |
| `sync-abandon`   | Abandoning: a dialog that says the old service and its machines keep the workspace for good, and needs its name typed (FR-014, FR-015).                                                                                                                                                            | `sync-abandon-*`   |

## Choices to review

- **Where:** a Workspaces group in Settings, one row per workspace: name, repository path in the mono face (or "No repository"), sessions and entries, "Shared", and Delete…. No workspace view gains an action.
- **The destructive button** is the app's existing `danger` style, in the text colour, never the accent, which stays for what needs the human and for focus.
- **The typed name** is the confirmation, as in the CLI: Delete workspace stays disabled until the field equals the name exactly.
- **The summary** is a two-column list whose labels share one column, so values line up across rows at every width.
- **Refusals** show inside the dialog or the group, on a neutral surface, in the CLI's own words.

## Not in the prototype

The app's shell (sidebar, toolbar), the other Settings groups, focus trapping and Escape, which the build adds and tests (FR-019), and the live toasts' timing.
