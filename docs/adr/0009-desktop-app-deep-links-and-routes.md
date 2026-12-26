---
status: accepted
---

# Open `ornotes://` references in the desktop app through one router

> Amended on 2026-12-26: a link in rendered Markdown still goes through the one router, but one that names no machine, inside text another machine wrote, opens on that machine when it has the workspace, so it can land on another view than the same reference pasted into the Open reference field ([ADR 0025](0025-read-other-machines-work-and-qualify-references.md), [decision](../product-decisions.md#show-every-machines-work-in-the-main-views-read-only)).

> Amended on 2026-12-04: the one router resolves through the `orcnotes` library's resolver, shared with the CLI, which reads machine-qualified references and other machines' read-only copies; another machine's workspace opens under `/m/<machine-id>/w/<workspace>/…`, mirroring each `/w/<workspace>/…` route ([ADR 0025](0025-read-other-machines-work-and-qualify-references.md)).

> Amended on 2026-11-30: references now use `orcnotes://`. The app registers `ornotes://` too: the one router rewrites an old link to `orcnotes://`, opens the same place, and shows a toast with Copy new link ([decision](../product-decisions.md#rename-or-notes-to-orc-notes), [ADR 0012](0012-rename-to-orc-notes.md)).

> Amended on 2026-12-04: routes and references are keyed on a workspace's name, which an agent can now change. A route or an `orcnotes://` reference that names a former name opens the same place under the current name, replacing that history entry, with a toast, since the app's commands answer a former name with `WORKSPACE_RENAMED` and `details.now`, which the front end handles in one place. A rename is never treated as a delete ([decision](../product-decisions.md#let-agents-rename-a-workspace), [ADR 0024](0024-rename-a-workspace-with-former-names.md)).

People paste and click **References** between the CLI, agent chats, and the desktop app ([ADR 0003](0003-references-and-ids.md)). The app has to open one from anywhere in macOS, from its own Open reference field, and from links inside rendered Markdown, and land on the same view each time.

## Registering the scheme

- The app registers the `ornotes` scheme through `tauri-plugin-deep-link`'s configuration, `plugins.deep-link.desktop.schemes: ["ornotes"]`. Tauri writes it into the bundle's `Info.plist`, which is where macOS reads URL schemes from, so the scheme works only for an installed bundle, not for `tauri dev`.
- At launch, the app reads the URL that started it with `get_current` in `setup`. While it runs, `on_open_url` receives later URLs.
- Either way the app shows and focuses its window, then emits one `open-reference` event with the reference text.

## One router

- Every reference, whether from the deep-link plugin, the Open reference field (`Cmd+L`), or an `ornotes://` link in Markdown, goes through the same path: the core's `reference::parse`, then resolution against the database, then the app route below.
- A malformed reference, or one naming something that doesn't exist, shows a clear message and leaves the current view as it was. Routing tests run through the Open reference path, because macOS deep-link launch can only be checked by hand.

## Routes

| Reference                                                  | App route                                                                                                                                                                   |
| ---------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ornotes://<workspace>`                                    | The workspace in its remembered view (list, map, or Kanban).                                                                                                                |
| `ornotes://<workspace>/session/<session>`                  | The workspace in its remembered view, filtered to that session.                                                                                                             |
| `ornotes://<workspace>/entry/<entry>`                      | The entry's detail.                                                                                                                                                         |
| `ornotes://<workspace>/entry/<entry>/human-note`           | The entry's detail with its human note in view and focused, or a message that a person asked for one ([track `strict-cli`](https://github.com/exaby73/or-notes/issues/26)). |
| `ornotes://<workspace>/entry/<entry>/version/<n>`          | The entry as it was at that version.                                                                                                                                        |
| `ornotes://<workspace>/entry/<entry>/compare/<from>..<to>` | The comparison of the two versions.                                                                                                                                         |
| `ornotes://<workspace>/entries?<filters>`                  | The workspace's list with exactly those filters.                                                                                                                            |
| `ornotes:///instruction/<instruction>`                     | The Instructions screen with that global or harness instruction in view.                                                                                                    |
| `ornotes://<workspace>/instruction/<instruction>`          | The workspace's Instructions tab with that instruction in view.                                                                                                             |

`docs/design/desktop-app.md` lists the SvelteKit path of each route. A filtered view's search parameters use ADR 0003's filter names and order, so the app's URL and the reference convert one to one.

## The instruction reference

An instruction's ID is numbered across the machine, and global and harness instructions belong to no workspace (ADR 0003). Its reference therefore has two forms:

- a global or harness instruction has an **empty host**, `ornotes:///instruction/i3`, which can't be mistaken for a workspace reference, because a workspace slug is never empty;
- a workspace instruction has its workspace as the host, `ornotes://<workspace>/instruction/i6`, like every other reference to something inside a workspace.

The core builds and parses both, so a reference's workspace becomes optional in `ornotes-core`. Resolving one checks that the instruction exists, isn't removed, and belongs to the layer the form names. `ornotes link instruction <instruction>` prints the right form for the instruction's layer, and `ornotes show` opens either.

## Considered Options

- **A reserved host for machine-level things, such as `ornotes://_machine/…`.** Rejected: it squats on a name, and any reserved word risks clashing with a later naming rule; an empty host says "no workspace" directly.
- **One machine-wide form for every instruction, `ornotes:///instruction/<i>`.** Rejected: a workspace instruction belongs to its workspace, and the app should open that workspace's tab, not the machine screen.
- **A separate route parser in the front end.** Rejected: two parsers drift; the core's `reference::parse` is the one the CLI already pins.
- **Opening references only from the Open reference field.** Rejected: references are pasted into terminals and chats, where clicking them is the whole point.

Accepted on 2026-11-29 ([decision](../product-decisions.md#show-instructions-in-the-desktop-app-read-only), [track](https://github.com/exaby73/or-notes/issues/17)).
