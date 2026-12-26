---
status: accepted
---

# Read other machines' work from their copies, and name the machine in references

> Amended on 2026-12-26: in the app, a link that names no machine, inside text another machine wrote, opens on that machine when its copy here holds the workspace, by its name now or a former one, with no notice. This narrows "Every reference from before keeps its meaning" and "the two never resolve differently" below, and adds a row to the table. Only the app knows whose text a link is in, so it passes that machine to `resolve_reference`, which looks there before it asks the shared resolver; the resolver and the CLI don't change ([decision](../product-decisions.md#show-every-machines-work-in-the-main-views-read-only), [issue #325](https://github.com/Hexsis-LLC/orc-notes/issues/325)). An entry adopted from another machine is this machine's text, so its links open as this machine's.

> Amended on 2026-12-23: 0.7.0 ships without shared workspaces ([decision](../product-decisions.md#ship-070-without-shared-workspaces)), so in it every other machine's workspace is still read from that machine's copy, not "from 0.7.0" on as the note of 2026-12-12 below says.

> Amended on 2026-12-23: the note of 2026-12-12 below no longer holds. No workspace leaves its machine's copy for this machine's database: every other machine's part of a shared workspace is read from that machine's copy, and joined with this machine's own when read ([decision](../product-decisions.md#rebuild-shared-workspaces-from-parts-each-written-by-one-machine), [ADR 0031](0031-shared-workspaces-from-parts.md)).

> Amended on 2026-12-12: from 0.7.0 a workspace linked on this machine leaves its owning machine's copy for this machine's database, which the option "Folding the copies into the main database first" below left for later ([ADR 0027](0027-shared-workspaces.md), [ADR 0028](0028-two-way-replay.md)). It keeps its owning machine, the machine that first shared it: the holdings list it once, as this machine's, with its owning machine and the machines that link it, and its references are qualified with its owning machine and resolve here. A workspace not linked here is read from its owning machine's copy as before, and that copy holds the work of every machine that links it.

Until two-way sync, a machine keeps every other machine's work in a **Read-only copy** per machine (`sync/machines/<machine>/`), and its own work in its own database. The owner wants every machine's workspaces in the app's main views, references copied on one machine that open on another, and agents that can read other machines' work and see who owns an entry ([decision](../product-decisions.md#show-every-machines-work-in-the-main-views-read-only), the Cadre track `sync-service`, phase 4).

## Where work is held, and one resolver

- **Holdings.** `orcnotes::holders` lists what a machine holds: its own database, and each copy with its machine's global ID and name, how current it is (`as_of`, the time the service received the last operation the copy applied), and why it stopped. Reads open a copy read-only, through `read_only::open`, and never migrate or write it, or take its `apply.lock`.
- **The owning machine.** A workspace belongs to the machine whose copy holds it, or to this machine for its own database: the machine that first shared it.
- **One resolver**, in the `orcnotes` library, finds a workspace or a reference for the CLI and the app. The app links the library already ([ADR 0019](0019-typed-sync-operations.md)), so the two never resolve differently, which keeps [ADR 0009](0009-desktop-app-deep-links-and-routes.md)'s one router.

## Machine-qualified references

A reference may name the owning machine before its workspace, `orcnotes://<machine>@<workspace>/…`, in every form of [ADR 0003](0003-references-and-ids.md) and ADR 0009, and before the empty host of a global or harness instruction, `orcnotes://<machine>@/instruction/<i>`. The machine's name is percent-encoded by ADR 0003's rule and matched ignoring case, since the service keeps names unique ignoring case.

| The reference                                     | Resolves to                                                                                                  |
| ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| Names this machine                                | This machine's database.                                                                                     |
| Names another machine                             | That machine's copy only; an unknown name is `MACHINE_UNKNOWN`.                                              |
| Names none, in another machine's text, in the app | That machine's copy when it holds the name, with no notice; otherwise the rows below.                        |
| Names none, and this machine holds the name       | This machine's, as before, with a notice giving every other machine's reference to a workspace of that name. |
| Names none, and one other machine holds it        | That machine's copy.                                                                                         |
| Names none, and several other machines hold it    | Refused with `REFERENCE_AMBIGUOUS`, listing each machine's reference.                                        |

Every reference from before keeps its meaning. A reference is built with the machine when the workspace is another machine's, or when another machine holds a workspace with the same name, so a reference copied on the Mac from the Linux machine's workspace opens the same entry on the Linux machine, where the qualifier names itself. Otherwise it's built as before.

## The CLI and the app read through it

- **The CLI.** A global `--machine <name>` reads that machine's copy, only on the reads that name a workspace. `--workspace` alone never reaches a copy: a name only another machine holds is refused with `WORKSPACE_ON_OTHER_MACHINE`, and a write to it changes nothing. A read from a copy carries `held_on` ([ADR 0004](0004-cli-output-contract.md)).
- **The app.** Its read commands take an optional machine and read that copy; their names don't change, and they still only read ([ADR 0007](0007-desktop-app-read-only-boundary.md)).

## Considered Options

- **The workspace's global ID as the qualifier.** Rejected: it can't be read or typed, and the owner thinks in machines. A machine removed and added again gets a new global ID but keeps its name, so a name-qualified reference survives that too.
- **A query parameter, `?machine=`.** Rejected: ADR 0003's filtered views already use the query, and an instruction reference has no path to hang one on.
- **Always qualifying references.** Rejected: references built on a machine that isn't connected, or for a name no other machine holds, would change for nothing, and every reference from before would look out of date.
- **Folding the copies into the main database first.** Rejected for now: that's two-way sync's replay, much larger than reading; the resolver keeps the same contract once the copies are folded in.
- **A separate Other machines page.** Phase 3 built one; it couldn't open another machine's entry, map, or session in the full views, or copy a reference from them, which is what the owner asked for.

Accepted on 2026-12-04 ([decision](../product-decisions.md#show-every-machines-work-in-the-main-views-read-only)).
