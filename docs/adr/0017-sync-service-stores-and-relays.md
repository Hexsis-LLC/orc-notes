---
status: accepted
---

# The sync service stores and relays operations and never runs the rules

> Amended on 2026-12-04: for the `workspace-delete` track's later erasure, nothing ties a stored operation's `envelope`, `size`, or `kind` to each other, and `workspaces.name` is replaced by the next operation that names it, so erasing an envelope in place under the same `seq`, `op`, and `machine_seq` needs only updates to those columns. Machines notice a restore from an earlier backup on their own (docs/operations/sync-service.md): they send again from a `SEQ_GAP`'s `expected`, and rebuild their copies when the service no longer holds the operation at their cursor.

> Amended on 2026-12-04: the service also reads a `workspace.rename`'s new name, `to`, as it reads a name from a workspace's creation, snapshot, or part, still its one read of a body. It takes a workspace's name only from the machine that first sent the workspace's operations, from every source: another machine's creation, snapshot, or part is stored and sets no name. A `workspace.rename` from any other machine is refused with `WORKSPACE_ON_OTHER_MACHINE` (403) and stores nothing; machines refuse such a rename before it is sent, so the refusal means a machine's check failed. The sending machine keeps the operation queued and says why, as for any refused send ([decision](../product-decisions.md#let-agents-rename-a-workspace), [ADR 0024](0024-rename-a-workspace-with-former-names.md)).

The owner decided that their machines sync through a service they host with Docker and Docker Compose, written in Rust and sharing the core ([decision](../product-decisions.md#self-host-the-sync-service-with-docker-and-docker-compose), [decision](../product-decisions.md#build-the-sync-service-in-rust-sharing-the-core)). This records what the service does, what it leaves to the machines, how it stores its data, and how it's deployed. Phase 1 of the Cadre track `sync-service` builds it, without operations; phase 3 adds them ([spec](../../.cadre/tracks/sync-service/spec.md)).

> Amended on 2026-12-03: phase 3 of the `sync-service` track built the operations (spec FR-016). The service's schema 2 adds `operations` (the service's `seq`, the operation's ID, unique, the machine and its `machine_seq`, unique together, the workspace's global ID or none, the kind, the envelope as sent, its size, and when it was received), a `cursor` on each machine, the last `seq` it applied, and `workspaces`, each workspace's global ID and name. The service now depends on `orcnotes-core` for the envelope's types: it parses each operation with them and refuses an unknown envelope version, schema, kind, or body version, a field it doesn't know, or another machine's operation, then stores the envelope as sent. The one thing it reads from a body is a workspace's name, from `workspace.create` and `workspace.snapshot`, for the web UI (decision 9); it applies nothing. Nothing ties a stored envelope's text to the row's other columns, so a later erasure can replace it in place.

## What the service does

- It numbers, stores, and passes on operations ([ADR 0015](0015-sync-operations-and-ids.md)). It reads only their envelopes. On each send it checks the machine's token, that the envelope's `machine` is the token's machine, that the envelope's `v`, `schema`, and `kind` are ones it knows, that `machine_seq` is the next one for that machine or a repeat, and the size limits. Then it inserts the operation in one transaction, which gives it the next `seq`, and wakes every live stream ([ADR 0016](0016-sync-transport.md)).
- It never applies a body, keeps no copy of anyone's work as tables, and detects no conflict. Each machine replays every operation through the core's rules, and because every machine applies the same operations in the same order with the same code, every machine finds the same conflicts on its own.
- It depends on `orcnotes-core` only for the envelope's types, from phase 3, so the format is defined once. Phase 1 has no operations and doesn't depend on the core yet.
- It makes no network request of its own. It only answers.
- It is a separate crate, `crates/orcnotes-sync-server`, building the binary `orcnotes-sync`, on axum and tokio. Neither the `orcnotes` CLI nor the desktop app depends on it, and a test checks that.

## Its storage

- One SQLite database, `orcnotes-sync.db`, in the folder `ORCNOTES_SYNC_DATA_DIR` names, through the workspace's rusqlite with SQLite bundled. WAL mode, a 5-second busy timeout, and foreign keys, as the core uses ([ADR 0002](0002-storage-location-and-schema-shape.md)).
- `PRAGMA user_version` holds the service's own schema version, separate from the machines'. Migrations only move forward. Before migrating a database that already existed, the service writes `VACUUM INTO orcnotes-sync.db.backup-v<old>-<time>` beside it; a database newer than the service is refused, never downgraded.
- Schema version 1 holds the service's own ID, machines (global ID, name, slot, the machine token's hash, version, when added, connected, last seen, and removed), connect tokens (hash, machine, expiry, when used or replaced), admin sessions (the cookie's hash, the fingerprint of the service's start it was made in, expiry), a count of wrong sign-ins per day, kept for 30 days, so guessing can't grow the database or its backups, and events: machines added and removed, connects, and sign-ins. Phase 3 adds operations and the workspace index the web UI counts.
- A machine is **Live** while it holds a stream open, which the service counts in memory, and otherwise **Seen** at its last request, stored on each request, or **Never connected**.
- Every night at 03:00 UTC the service writes `VACUUM INTO backups/orcnotes-sync-<date>.db` in its data folder and keeps the newest `ORCNOTES_SYNC_BACKUP_KEEP` (7 by default). `VACUUM INTO` copies a live database without stopping the service.
- The service keeps every operation for now.

## Its deployment

- `deploy/sync/Dockerfile` builds from the repository root in two stages: Rust on Alpine compiles a static musl binary, and a distroless static image holds only that binary, running as the distroless non-root user, with `/data` as a volume. The binary checks its own health (`orcnotes-sync healthcheck` requests `/healthz` on its local port), since the image has no shell or curl.
- `deploy/sync/docker-compose.yml` builds that image from the repository, requires `ORCNOTES_SYNC_ADMIN_SECRET` and `ORCNOTES_SYNC_PUBLIC_URL` with Compose's `:?`, exposes port 8080 only to the proxy's network, and keeps the data in a named volume. Coolify and Dokploy build it from the Git repository at a release tag; no image registry is used until the owner decides on one.
- The platform's reverse proxy, Traefik by default on both, holds the certificate. The service listens on plain HTTP inside Docker's network. With `ORCNOTES_SYNC_TRUST_PROXY` on, and only for a connection from a private or loopback address, as the proxy's on Docker's network is, it reads the client's address from the last `X-Forwarded-For` entry the proxy added. That address only keys the per-address rate limits on connects and sign-in tries, counting an IPv6 client by its /64; nothing else depends on it. Behind Traefik a client can't choose it, because Traefik appends the address it saw. A client whose connection arrives from a public address is counted under that address, whatever it sends. Where the port is published through Docker's userland proxy, `docker-proxy`, as it is for a port bound to the host's loopback or where Docker's iptables rules are off, every connection arrives from the bridge's private gateway, so with `ORCNOTES_SYNC_TRUST_PROXY` on a client could choose the address it's counted under; [operations/sync-service.md](../operations/sync-service.md) says to turn it off whenever no reverse proxy sits in front. The rate limits are all that address affects, and the right secret always signs in, so a chosen address can't keep anyone out.
- Settings come only from environment variables, and the service refuses to start, naming the variable, when one is missing or invalid, or when it can't write its data folder.
- [operations/sync-service.md](../operations/sync-service.md) says how to deploy, back up, restore, and upgrade it.

## Considered Options

- **The service runs the rules too, keeping its own copy of every workspace.** Rejected: machines must decide on their own offline anyway; the service would have to upgrade in step with every rule change and could disagree with the machines; and a service that never reads bodies can later store them encrypted without other changes.
- **Postgres.** Rejected: a second database engine and a second container for a single owner's few machines. SQLite is already the project's database, and a volume holds it.
- **A shell-based image (Debian slim) with curl for the health check.** Rejected: a larger image with a shell and a package manager it doesn't need; the binary checks itself.
- **An image published to a registry.** Rejected for now: the owner decided Coolify or Dokploy build it from the repository, and a registry waits for their word.

Accepted on 2026-11-30 ([decision](../product-decisions.md#build-the-sync-service-in-rust-sharing-the-core)).
