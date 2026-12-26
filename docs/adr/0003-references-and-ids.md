---
status: accepted
---

# Name entries `e<N>` and reference them as `ornotes://` URLs

> Amended on 2026-12-26: in the app, a link without a machine inside text another machine wrote opens on that machine first, not here first as the 2026-12-04 note on machines says ([ADR 0025](0025-read-other-machines-work-and-qualify-references.md), [decision](../product-decisions.md#show-every-machines-work-in-the-main-views-read-only)).

> Amended on 2026-12-25: the first build of shared workspaces, which no release had, is deleted ([decision](../product-decisions.md#rebuild-shared-workspaces-from-parts-each-written-by-one-machine), [ADR 0031](0031-shared-workspaces-from-parts.md)), and the rules it gave references go with it: a reference no longer finds a workspace through a machine that owned it before, or one that links it. A reference naming a machine that doesn't have that workspace is refused with `WORKSPACE_NOT_FOUND`, naming both.

> Amended on 2026-12-04: on a connected machine, a global, harness, or machine instruction takes the next number above every number that ends in the machine's slot followed by 0, such as 20, 120, 220 in slot 2, rather than any number ending in 0, so no two machines' instructions share a number now that they apply on all the owner's machines ([decision](../product-decisions.md#apply-global-and-harness-instructions-on-all-the-owners-machines), the owner's "Number by machine slot"). Workspace instructions still end in 1 to 9. The first command on a connected machine after schema 9, once per slot, backs the database up and moves each of its own such instructions whose number doesn't fit to the next that does, keeping each move in `instruction_renumbers`, so the old number answers `INSTRUCTION_RENUMBERED` with the new one, and records a fresh machine share. A machine that isn't connected numbers as before.

> Amended on 2026-12-04: a reference may name the machine that owns its workspace, `orcnotes://<machine>@<workspace>/…`, or before a global or harness instruction's empty host, `orcnotes://<machine>@/instruction/<i>`, the machine's name percent-encoded and matched ignoring case. One without a machine resolves here first, as before, then in the one other machine's read-only copy that holds the name, and is refused with `REFERENCE_AMBIGUOUS` when several do ([ADR 0025](0025-read-other-machines-work-and-qualify-references.md), [decision](../product-decisions.md#show-every-machines-work-in-the-main-views-read-only)).

> Amended on 2026-11-29: a repository's default workspace name no longer gets a `-2` suffix; when it is taken, `ornotes init` is refused with `WORKSPACE_NAME_TAKEN` and needs `--name`. Workflow, status, and session names now match exactly, including case, while uniqueness still ignores case. A new reference form, `ornotes://<workspace>/entry/<entry>/human-note`, names an entry's **Human note** ([decisions](../product-decisions.md#make-the-cli-as-strict-as-possible-for-agents), [human notes](../product-decisions.md#add-human-notes-to-entries)).

> Amended on 2026-11-29: an instruction gets a reference, `ornotes:///instruction/<i>` (an empty host) for a global or harness instruction and `ornotes://<workspace>/instruction/<i>` for a workspace instruction, so a reference's workspace becomes optional; [ADR 0009](0009-desktop-app-deep-links-and-routes.md) records the forms and the routes the desktop app gives every reference ([decision](../product-decisions.md#show-instructions-in-the-desktop-app-read-only)).

> Amended on 2026-11-30: with the rename to Orc Notes, references use the `orcnotes://` scheme, and the CLI is `orcnotes`. The CLI refuses an `ornotes://` reference with `REFERENCE_SCHEME_RENAMED`, advising the same command with `orcnotes://`; the desktop app opens one at the same place and says links now start `orcnotes://` ([decision](../product-decisions.md#rename-or-notes-to-orc-notes), [ADR 0012](0012-rename-to-orc-notes.md)).

> Amended on 2026-12-01: schema version 6 numbers instructions in a column of their own, `instructions.number`, set to the row ID for every instruction from before, so `i<N>` names the same instruction; new ones take the next number above every number. On a machine connected to a sync service, a new entry or fog item takes the next number in its workspace above every one it has seen that ends in the machine's slot, 1 to 9, which the service gave it, so no two machines take the same short ID, offline or not ([ADR 0015](0015-sync-operations-and-ids.md)); a machine that isn't connected numbers as before. Every synced row also has a global ID, which operations name it by; references still use short IDs and names. Instructions are numbered the same way within their workspace, not across the machine, since global and harness instructions apply only on the machine that made them. `i<N>` is unique within a workspace, and among one machine's global and harness instructions; in a workspace, `i<N>` names that workspace's instruction before a global or harness one. On a connected machine, a workspace instruction takes the next number in its workspace, above this machine's global and harness numbers too, that ends in the machine's slot; a global or harness instruction takes the next number above every instruction's that ends in 0, which no slot is. Connecting moves the instructions in the way, once, after backing the database up: each global or harness instruction whose number doesn't end in 0 takes the next number above every instruction's that does, and each instruction ending in 0 in a workspace it shares takes the next number in that workspace that doesn't. The moves don't depend on the slot, so `sync connect`'s refusal and Settings › Sync list them, old number to new, before connecting, and `sync connect` lists them after. Each move is kept in `instruction_renumbers`, and a short ID that names an old number is refused with `INSTRUCTION_RENUMBERED`, naming the new one, where it can still mean the moved instruction: a workspace instruction's old number in its workspace; a global or harness instruction's outside any workspace, and in every workspace this machine held when it connected. In a workspace received from another machine, `i<N>` names that workspace's own instruction. No machine ever hands out an old global or harness number in a workspace this machine held: connecting raises each such workspace's `instruction_floor` to the highest old number it moved, its snapshot carries the floor, and every machine numbers the workspace's instructions above it. So an old number always answers with a pointer, never with another instruction; refusing the number only when it's ambiguous was rejected, since it leaves agents a refusal where they could have had the pointer. A replay names rows by global ID and is never refused; a full reference names whatever holds the number now ([decision](../product-decisions.md#let-the-app-renumber-instructions-when-it-connects)). So no synced instruction ever shares a number with another machine's, or with this machine's own global or harness ones.

> Amended on 2026-12-03: the 2026-12-01 note's "in every workspace this machine held when it connected" means a workspace that existed when connecting renumbered; its "No machine ever hands out an old global or harness number in a workspace this machine held" holds only for those. A workspace this machine makes afterwards, connected or paused, gets no `instruction_floor`, since its sessions only ever knew the new numbers. So an old global or harness number isn't refused there (`created_at` after the move's `renumbered_at`), and when another machine numbers an instruction there with it, `i<N>` names that instruction rather than pointing at the moved global one ([issue #82](https://github.com/Hexsis-LLC/orc-notes/issues/82)).

> Amended on 2026-12-04: an agent can rename a workspace with `orcnotes workspace rename`. A workspace's name is still unique on the machine, and its **Former names** are reserved for it there too, compared ignoring case. References keep their form, with the current name as their host. The CLI refuses a former name, in a reference, `--workspace`, `workspace link`, or `init --from`, with `WORKSPACE_RENAMED`, naming the current name in `details.now`; the desktop app opens the same place under the current name. So, as with renumbered instructions, an old name always answers with a pointer, never with another workspace ([decision](../product-decisions.md#let-agents-rename-a-workspace), [ADR 0024](0024-rename-a-workspace-with-former-names.md)).

Agents type IDs into the CLI and paste **References** between the CLI, the desktop app, and the agent chat, so both formats are public interfaces that follow semantic versioning.

## IDs

- An **Entry** is `e<N>` and a **Fog item** is `f<N>`, numbered from 1 within each workspace and never reused, even after a delete.
- An instruction is `i<N>`, numbered across the machine, because global and harness instructions belong to no workspace. Its number is never reused.
- A **Version** of an entry is a number from 1, counted per entry. A point in history is written `<entry>@<n>`, such as `e12@3`, and means the moment that version was written.
- A **Workspace** is named by a slug: lowercase letters and digits in groups joined by single hyphens, at most 63 characters, unique on the machine. A repository's workspace defaults to the slug of its main worktree's folder name, with `-2`, `-3`, and so on added when that name is taken.
- A **Session** is named by its name, unique among its workspace's sessions that aren't deleted.

## References

A reference is a URL with the scheme `ornotes` and the workspace slug as its host:

| Names           | Reference                                                  |
| --------------- | ---------------------------------------------------------- |
| A workspace     | `ornotes://<workspace>`                                    |
| A session       | `ornotes://<workspace>/session/<session>`                  |
| An entry        | `ornotes://<workspace>/entry/<entry>`                      |
| A version       | `ornotes://<workspace>/entry/<entry>/version/<n>`          |
| A comparison    | `ornotes://<workspace>/entry/<entry>/compare/<from>..<to>` |
| A filtered view | `ornotes://<workspace>/entries?<filters>`                  |

- Filters are the `entry list` flags without their dashes: `session`, `workflow`, `status`, `group` (`todo`, `in_progress`, `waiting`, or `done`), `needs-human`, `parent`, `text`, `all`, and `deleted`, where the flags without values take `true`. They appear in that order.
- Session names and filter values are percent-encoded: every byte outside `A-Z a-z 0-9 - . _ ~` becomes `%XX`.
- A parser accepts one trailing `/` and rejects anything else that doesn't match a form above, including unknown filters.

## Considered Options

- **Plain numbers for entries.** Rejected: entries, fog items, and instructions would share one number space in agents' reading, and `#12` is a shell comment.
- **IDs unique across the machine.** Rejected: short per-workspace numbers are easier to read and type; the workspace in a reference makes them unique.
- **A path-only reference, `ornotes:///workspace/...`.** Rejected: the host form is shorter and lets a deep link handler read the workspace directly.

Accepted on 2026-11-29 ([decision](../product-decisions.md#give-agents-a-cli-and-nothing-else), [track](https://github.com/exaby73/or-notes/issues/3)).
