# Architecture Decision Records

Each ADR records an engineering choice that is hard to reverse and had real alternatives. Number them `NNNN-<short-title>.md`, starting at `0001`, and list each one here with its status.

| ADR                                                                | Title                                                                                                                       | Status   |
| ------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------- | -------- |
| [0001](0001-sqlite-for-workspace-data-and-history.md)              | Store workspace data and its version history in SQLite                                                                      | Accepted |
| [0002](0002-storage-location-and-schema-shape.md)                  | Store OR Notes in one app-data database with whole entry versions                                                           | Accepted |
| [0003](0003-references-and-ids.md)                                 | Name entries `e<N>` and reference them as `ornotes://` URLs                                                                 | Accepted |
| [0004](0004-cli-output-contract.md)                                | Print text by default and one JSON envelope with `--json`                                                                   | Accepted |
| [0005](0005-schema-version-3-reasons-events-and-rules.md)          | Store reasons, events, rules, and acknowledgements in schema version 3                                                      | Accepted |
| [0006](0006-acknowledgement-model.md)                              | Hold writes until instructions and the skill are acknowledged                                                               | Accepted |
| [0007](0007-desktop-app-read-only-boundary.md)                     | Enforce the desktop app's read-only boundary in three layers                                                                | Accepted |
| [0008](0008-desktop-app-live-updates.md)                           | Detect changes by polling `PRAGMA data_version`, with a manual refresh as a fallback                                        | Accepted |
| [0009](0009-desktop-app-deep-links-and-routes.md)                  | Open `ornotes://` references in the desktop app through one router                                                          | Accepted |
| [0010](0010-tracking-health-schema-version-5.md)                   | Store next steps, checkpoints, and friction in schema version 5                                                             | Accepted |
| [0011](0011-desktop-app-updater.md)                                | Build updates on Tauri's updater plugin and a core updates module, switched off until the release track                     | Accepted |
| [0012](0012-rename-to-orc-notes.md)                                | Rename to Orc Notes: one source for names, the data-folder move, and old installs                                           | Accepted |
| [0013](0013-release-pipeline.md)                                   | Release one universal, ad-hoc signed bundle with a static updater manifest and a Homebrew tap                               | Accepted |
| [0014](0014-linux-release.md)                                      | Release Orc Notes for Linux as a tarball and an AUR `-bin` package                                                          | Accepted |
| [0015](0015-sync-operations-and-ids.md)                            | Sync operations in an envelope, ordered by the service, with global IDs and short IDs by slot                               | Accepted |
| [0016](0016-sync-transport.md)                                     | Stream from the sync service with Server-Sent Events and send with HTTPS POST                                               | Accepted |
| [0017](0017-sync-service-stores-and-relays.md)                     | The sync service stores and relays operations and never runs the rules                                                      | Accepted |
| [0018](0018-sync-machine-tokens-and-admin-secret.md)               | Give each machine its own token, and guard the web UI with an admin secret                                                  | Accepted |
| [0019](0019-typed-sync-operations.md)                              | Type each sync operation in the core, naming every row by global ID                                                         | Accepted |
| [0020](0020-deb-and-rpm-packages.md)                               | Release a .deb and an .rpm built from the Linux build, with dependencies proved from the binaries and checked in containers | Accepted |
| [0021](0021-schema-version-7-checklists-retros-and-refusal-log.md) | Store checklists, revisit times, retros, and a refusal log in schema version 7                                              | Accepted |
| [0022](0022-compaction-recovery.md)                                | Recover an agent's context after compaction with a forced context check                                                     | Accepted |
| [0023](0023-let-only-a-person-delete-a-workspace.md)               | Let only a person delete a workspace, and delete a shared one everywhere                                                    | Accepted |
| [0024](0024-rename-a-workspace-with-former-names.md)               | Rename a workspace and answer its former names with a pointer                                                               | Accepted |
| [0025](0025-read-other-machines-work-and-qualify-references.md)    | Read other machines' work from their copies, and name the machine in references                                             | Accepted |
| [0026](0026-registered-harnesses.md)                               | Register harnesses in schema version 10, and sync them like machine-level rows                                              | Accepted |
| [0027](0027-shared-workspaces.md)                                  | Share a workspace by linking a checkout, and apply its operations on every machine that links it                            | Accepted |
| [0028](0028-two-way-replay.md)                                     | Replay a linked workspace in the service's order, rewinding own writes through an undo log                                  | Accepted |
| [0029](0029-wake-triggers-and-deadlines.md)                        | Store wake triggers, park reasons, and deadlines in schema version 13, and derive the park                                  | Accepted |
| [0030](0030-workflow-changes-name-rows-by-global-id.md)            | Name the rows a workflow change touches by global ID, in schema version 15                                                  | Accepted |
