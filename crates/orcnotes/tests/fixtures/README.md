# Test fixtures

## `workspace-snapshot-schema-7.json`

A `workspace.snapshot` operation as a schema 7 build records it when its machine connects to a sync service, for the tests of migrating an older snapshot on arrival (the Cadre track `workspace-rename`, FR-016, AC-007, AC-010).

It was captured once, on 2026-12-04, before schema 8 existed, from the build at commit `f48ddf26` (schema 7). A temporary test in `tests/replay.rs` ran `recorded_after_sharing()`, which connects a machine to the sync service in process and records the snapshot of a workspace with work from before it connected. The test wrote that stream's first operation here as JSON, then was removed.

Don't regenerate it: a later build can't record schema 7. It holds no path from the machine that made it, since a snapshot leaves out machine-local columns.

## `workspace-snapshot-schema-8.json` and `machine-snapshot-schema-8.json`

A `workspace.snapshot` and a `machine.snapshot` operation as a schema 8 build records them when its machine connects, for the tests of migrating a snapshot from schema 8 to 9 on arrival (the Cadre track `sync-service`, phase 5, FR-033, AC-030). The machine share holds a global instruction and a harness instruction, which schema 9 gives a machine scope and an owner.

They were captured once, on 2026-12-04, before schema 9 existed, from the build at commit `63084e3c` (schema 8). A temporary test connected a machine with a workspace, an entry, and those two instructions to the sync service in process, and wrote the two operations from its outbox here as JSON, then was removed.

Don't regenerate them: a later build can't record schema 8.
