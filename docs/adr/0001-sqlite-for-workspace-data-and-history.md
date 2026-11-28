---
status: accepted
---

# Store workspace data and its version history in SQLite

OR Notes keeps every Version of every Entry, and agents ask for past versions, comparisons, and what changed since a point. We store all of it, current state and history alike, in the same local SQLite database (WAL mode, one transaction per command), not in a hidden Git repository per workspace. SQLite keeps many short CLI calls fast and safe when they write at once, adds no dependency on Git, and keeps every workspace in one file. Entries are small, so storing whole versions costs little space. Agents never see either choice: the CLI computes comparisons and serves history.

## Considered Options

- **A hidden Git repository per workspace, with SQLite as an index.** The owner floated this for Git's diffs and compact storage. It was rejected because two writers at once contend for Git's index lock, and it would add Git as a dependency and make every write update two stores.
- **Git alone.** Rejected for the same reasons, and because the queries agents need (unfinished entries by status group, activity since a time) would need an index anyway.

Accepted on 2026-11-28 ([decision](../product-decisions.md#version-every-change-to-an-entry)).
