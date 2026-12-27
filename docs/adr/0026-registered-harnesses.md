---
status: accepted
---

# Register harnesses in schema version 10, and sync them like machine-level rows

> Amended on 2026-12-27: `antigravity` (Antigravity) and `grok-build` (Grok Build) are built in too, so five harnesses need no registration. A machine that registered either keeps its row behind the built-in one, whose name is the one shown, and a registration of either that an older version sends still replays, under any display name, as Registering below says ([decision](../product-decisions.md#install-the-orc-notes-skill-for-each-managed-harness), [ADR 0033](0033-skill-folders-per-managed-harness.md)).

On 2026-12-12 the owner said "we should not assume we know all the harnesses", and an agent should be able to add its own ([decision](../product-decisions.md#show-each-sessions-overview-in-the-app-and-let-agents-register-harnesses)). Until then a harness was one of three names compiled into the core (`types::HARNESSES`), and every command that took one refused any other with `HARNESS_UNKNOWN`. The same decision made `session resume` require `--harness`, so a session's harness follows the one it runs in.

## Schema version 10

Version 10 adds one table. Like every migration, it runs forward only, backs the database up first inside the migration's write lock ([ADR 0002](0002-storage-location-and-schema-shape.md)), and adds no row.

| Table       | Holds                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ----------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `harnesses` | One row per registration: `slug` (the harness ID, lowercase kebab-case, at most 64 characters), `name` (its display name, one line of 1 to 64 characters with none of `"`, `` ` ``, `$`, or `\`, which the setup prompt quotes for a shell), `added_at`, its global ID `gid`, and `owner_machine`: null for this machine's own, or the global ID of the machine it was kept from. One row per `slug` and owner. The built-in harnesses have no row, but a replayed registration of an ID a later release built in keeps its own. |

The table is a global-ID table: a registration's `gid` comes from the write's scope, and replay hands it back ([ADR 0015](0015-sync-operations-and-ids.md)).

## Which harness is accepted

- **On an agent's command,** a harness is accepted when it is built in (`claude-code`, `codex`, `t3-code`) or any row of `harnesses` holds it: this machine's own or one it keeps. Any other is refused with `HARNESS_UNKNOWN`, whose details list the accepted IDs and whose advice is the exact `orcnotes harness add <id> --name <display name>`, after checking for a typo. Nothing registers a harness implicitly.
- **On replay,** a command that names a harness (`session start`, `session resume`, `instructions add`, `instructions edit`) checks only that the ID is well formed. The machine that wrote the operation already checked that it was registered there, and the harness may be one that machine keeps from a third machine, which this machine's copy of it never received as an operation.
- **`session resume` without `--harness`** is refused with `HARNESS_REQUIRED` on an agent's command, and still applies on replay, keeping the session's harness, since older builds recorded `session.resume` operations without one.

## Registering

`orcnotes harness add <id> --name <display name>` is a write that takes no session, as `machine add` is, so an agent in a new harness can register it before it can start a session there. It waits for a current, acknowledged skill, like every write. Adding a built-in ID, or an ID already held with the same name, succeeds and changes nothing. An ID held with another name is refused with `HARNESS_EXISTS`, naming the name it has and the machine it came from, and so is a new ID with a name an accepted harness already has, ignoring case, built-in ones included, naming that harness. A replayed registration skips that name check, and is written even for a built-in ID: the machine that wrote it checked, and a later release may build in a harness under a name or an ID an earlier one let a machine register, and refusing the replay would stop that machine's copy for good. The row takes the recorded global ID and stays behind the built-in harness, which `harness list`, every lookup, and the app's harness list put first, one per ID. An ID held with another name is still refused on replay: a copy holds only its writer's own registrations, and the writer refused that itself, so only a copy that has diverged meets it. `orcnotes harness list` lists the built-in harnesses, then the registered ones by ID.

## Sync

- **The operation.** A registration records a `harness.add` operation at body version 1, `{ id, name }`, a machine-level write with no workspace, sent as `machine.add` is. A build that doesn't know the kind stops at it until it is updated ([ADR 0019](0019-typed-sync-operations.md)).
- **Copies.** Replay adds the registration to the sending machine's read-only copy here.
- **Keeping.** Before the CLI checks a harness, it keeps every other machine's own registrations from its copy, as it keeps their global, harness, and machine instructions (sync-service phase 5): a new one is added under that machine's global ID in `owner_machine`, and only from a copy whose cursor moved since it was last kept. So a harness registered on one machine is accepted on every connected machine that has received the operation. A machine the sync service no longer lists keeps its registrations, as its instructions are kept.
- **Snapshots.** The machine snapshot a machine sends when it connects carries its own rows of `harnesses`, so a machine that registered harnesses before it connected, or one rebuilding a copy, still gets them. A snapshot from schema 9 has no such table, which is no error. A machine with no instructions or policies of its own still sends its share once it has registrations, which the share's confirmation (`SYNC_SHARE_UNCONFIRMED`) doesn't list: they name only harnesses. A copy mirrors only a share's own registrations, and refuses one that carries another machine's.
- **Names.** The app reads display names from this machine's rows and from each copy's, one per ID: this machine's own first, then the earliest registration. Two machines may register one ID with two names; each keeps its own, and the app shows this machine's. A built-in ID keeps its built-in name, whatever registrations hold it.

## Considered Options

- **Keep the closed set and grow it in releases.** Rejected by the owner: an agent in a harness Orc Notes doesn't know couldn't record where it runs.
- **Accept any well-formed ID on every command.** Rejected: a typo would make a new harness silently, and the strict CLI forgives nothing silently ([decision](../product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)). Registering once keeps the strictness and costs one command.
- **Register per workspace.** Rejected: harnesses, like global and harness instructions, belong to the machine and the owner's other machines, not to a repository.
- **Registered harnesses as rows that sync** (chosen). It follows how machine-level instructions sync, so a harness instruction or a session that names a registered harness works on every connected machine.
- **Removing or renaming a harness.** Left out: either would strand the sessions and instructions that name it, and the owner asked only to add.

## Consequences

- Schema 10 is shared with no other track at the time of writing. A track that merges a schema step first takes 10, and this one renumbers to the next.
- An older machine stops at `harness.add` until it is updated, as at any kind it doesn't know.
- The app reads display names through a read command, `harnesses`, and stays read-only ([ADR 0007](0007-desktop-app-read-only-boundary.md)).
