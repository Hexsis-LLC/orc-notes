# Test fixtures

## `workspace-snapshot-schema-7.json`

A `workspace.snapshot` operation as a schema 7 build records it when its machine connects to a sync service, for the tests of migrating an older snapshot on arrival (the Cadre track `workspace-rename`, FR-016, AC-007, AC-010).

It was captured once, on 2026-12-04, before schema 8 existed, from the build at commit `f48ddf26` (schema 7). A temporary test in `tests/replay.rs` ran `recorded_after_sharing()`, which connects a machine to the sync service in process and records the snapshot of a workspace with work from before it connected. The test wrote that stream's first operation here as JSON, then was removed.

Don't regenerate it: a later build can't record schema 7. It holds no path from the machine that made it, since a snapshot leaves out machine-local columns.
