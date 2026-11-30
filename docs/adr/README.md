# Architecture Decision Records

Each ADR records an engineering choice that is hard to reverse and had real alternatives. Number them `NNNN-<short-title>.md`, starting at `0001`, and list each one here with its status.

| ADR | Title | Status |
| --- | --- | --- |
| [0001](0001-sqlite-for-workspace-data-and-history.md) | Store workspace data and its version history in SQLite | Accepted |
| [0002](0002-storage-location-and-schema-shape.md) | Store OR Notes in one app-data database with whole entry versions | Accepted |
| [0003](0003-references-and-ids.md) | Name entries `e<N>` and reference them as `ornotes://` URLs | Accepted |
| [0004](0004-cli-output-contract.md) | Print text by default and one JSON envelope with `--json` | Accepted |
| [0005](0005-schema-version-3-reasons-events-and-rules.md) | Store reasons, events, rules, and acknowledgements in schema version 3 | Accepted |
| [0006](0006-acknowledgement-model.md) | Hold writes until instructions and the skill are acknowledged | Accepted |
| [0007](0007-desktop-app-read-only-boundary.md) | Enforce the desktop app's read-only boundary in three layers | Accepted |
| [0008](0008-desktop-app-live-updates.md) | Detect changes by polling `PRAGMA data_version`, with a manual refresh as a fallback | Accepted |
| [0009](0009-desktop-app-deep-links-and-routes.md) | Open `ornotes://` references in the desktop app through one router | Accepted |
| [0010](0010-tracking-health-schema-version-5.md) | Store next steps, checkpoints, and friction in schema version 5 | Accepted |
| [0011](0011-desktop-app-updater.md) | Build updates on Tauri's updater plugin and a core updates module, switched off until the release track | Accepted |
| [0012](0012-rename-to-orc-notes.md) | Rename to Orc Notes: one source for names, the data-folder move, and old installs | Accepted |
| [0013](0013-release-pipeline.md) | Release one universal, ad-hoc signed bundle with a static updater manifest and a Homebrew tap | Accepted |
| [0014](0014-linux-release.md) | Release Orc Notes for Linux as a tarball and an AUR `-bin` package | Accepted |
