---
status: accepted
---

# Stream from the sync service with Server-Sent Events and send with HTTPS POST

> Amended on 2026-12-26: the catch-up before a command asks for 4 operations first, not 500, and for four times as many each time while the answers stay small and the larger page would still arrive in the time left. A command has 1.5 seconds for the network and keeps only whole pages, so on a slower line a page holding full copies never arrived, at that command or any later one. Only an answer's arrival counts toward the next page's time, not connecting or the wait for it to begin, which a larger page doesn't make longer, and one command's requests, its catch-up's and its write's send, share one connection, so a line that is slow to respond but not slow to carry still brings hundreds of small operations in one command. `sync now` and the app still start at 500. `sync now` also catches up again after it sent full copies, so the next command doesn't fetch them back ([ADR 0017](0017-sync-service-stores-and-relays.md)).

> Amended on 2026-12-25: a machine may ask the service to drop the changes its newer full copy replaces, and `hello` says whether the service can ([ADR 0017](0017-sync-service-stores-and-relays.md) has the rules).
>
> - `POST /v1/replaced` takes `{"copies": [{"workspace": ID, "first": N, "last": N}], "machine": {"first": N, "last": N}}`, where each range is the asking machine's own `machine_seq` numbers of one full copy, in as many parts as it was sent, and `machine` is its machine share. Either may be left out. It answers `{"dropped": N, "service": …}`. A repeat drops nothing more, so asking again is safe. An ask that names neither is refused with 400 `INVALID_REQUEST`, a range that isn't one whole copy with 409 `REPLACED_MISMATCH`, and one that leaves out a copy or a share it needs with 409 `REPLACED_NEEDS_COPY` or `REPLACED_NEEDS_SHARE`.
> - `hello` gains `drops_replaced: true`. A machine asks only a service that says so. Earlier clients ignore the field.
> - A machine reads on as before: it asks for what comes after its cursor and needs no number to follow the last, so a dropped operation just isn't there. Because the service may have dropped the operation that added an instruction, for a machine share that comes later, a copy now applies an operation that names a global, harness, or machine instruction it doesn't hold without that instruction, instead of stopping. An operation that names no workspace, such as adding a global instruction, applies without a workspace's own instruction too: its session may have raised or carried one out, and the workspace's newer full copy comes later. An operation of a workspace still stops at that workspace's own instruction it lacks, which no drop explains. A newer full copy keeps when each change it holds first arrived here, and removes the parts of a copy that never finished.
>
> Machines ask from 0.10.0 on, in `orcnotes sync now` and the app, never in an ordinary write.

> Amended on 2026-12-25: a machine catches up in pages, and saves each page in one go.
>
> - **The app catches up before it opens the stream.** It asks for the service's `hello`, so it can name the machines whose work arrives, then for `GET /v1/ops?after=` pages of 500, as `sync now` does, and then opens the stream after its cursor. It reports its position once a page. Live, it reports at once for the first five operations of a burst and then at most once a second, so its reports stay well under the service's limit of 20 requests a second and leave the rest for this machine's own writes, which it sends between pages.
> - **One transaction per copy.** A page's operations for a copy go into one transaction, with the copy's database and its `apply.lock` held for at most 100 ms at a time, then let go for 5 ms so another process waiting for the copy gets it. This machine's cursor moves last, once the copies are saved, so a process killed in between applies nothing twice and loses nothing: each copy keeps a cursor of its own. An operation that reads another copy, as one that names instructions does, applies with everything before it saved, and is saved at once. A share, whose foreign keys are checked only as it commits, commits its copy at once, so one that can't apply stops that copy alone. The parts of a full copy are read back once, when the last one arrives, not at each part.
> - **An answer has a limit, 30 of the largest operations** (272 KiB each, about 8 MiB), taken from those constants. `ureq` stops at 10 MB by default, which a page of 500 can pass: 500 of the largest are over 125 MiB. A page over the limit, or too slow for a request that waits the usual 10 seconds, is asked for again with 30 operations, then 1, and grows back fourfold while the answers stay small and quick. Asking for less was chosen over a limit that covers a full page, which a small machine might not hold in memory nor a slow link carry in time. An answer still over the limit is refused with what to do. The limit holds for every answer the client reads, except the live stream, which is read an event at a time.
> - **A page that can't be saved,** on a full disk for example, ends the app's connection, which it tries again with its usual growing waits. The app's log says why once, until the reason changes or a connection goes live. When the connection drops after the catch-up has saved a page, the waits start again from 1 second, as after a proven stream.
>
> Nothing changed in the service or in a database's schema.
>
> **Measured on 2026-12-25** on an Apple silicon Mac in ordinary use, with release builds, a service on loopback, and operations from two other machines:
>
> |                                                            | Before                             | After          |
> | ---------------------------------------------------------- | ---------------------------------- | -------------- |
> | `sync now`, 4,004 operations                               | 10.5 to 13.0 s                     | 3.1 to 4.2 s   |
> | `sync now`, 16,004 operations                              | 57.3 s                             | 13.6 s         |
> | The app, 4,006 operations                                  | 3,183 applied when stopped at 60 s | 3.2 to 4.2 s   |
> | The app, 16,006 operations                                 | 3,716 applied when stopped at 60 s | 13.9 to 14.4 s |
> | The app's reports, 16,006 operations                       | one per operation                  | 33             |
> | A full copy in 37 parts                                    | 1.0 s                              | 0.7 s          |
> | A full copy in 73 parts, 14.4 MB                           | failed over 10 MB                  | 1.9 s          |
> | Longest write here while the app catches up, by run        | 83 to 194 ms                       | 34 to 281 ms   |
> | Median of those writes                                     | 24 to 32 ms                        | 24 to 36 ms    |
> | Writes here that had to queue meanwhile                    | 155 of 191, 325 of 345             | 0              |
> | Longest write here during `sync now`, which catches up too | 2.9 s                              | 1.4 to 1.8 s   |
> | Longest wait for a copy's `apply.lock`                     | 36 to 47 ms                        | 102 to 120 ms  |
>
> The same on a Windows PC (i7-13620H, NVMe, Defender on), with 16,006 operations, measured before the review's fixes to [PR #362](https://github.com/Hexsis-LLC/orc-notes/pull/362):
>
> |                   | Before                             | After          |
> | ----------------- | ---------------------------------- | -------------- |
> | `sync now`        | 162.8 s, one run                   | 18.8 to 19.0 s |
> | The app           | 1,497 applied when stopped at 60 s | 19.1 to 19.5 s |
> | The app's reports | 1,498                              | 32 to 33       |
>
> The 100 ms was picked from the Mac's runs: 4,000 operations took 3.8 to 4.6 s at 50 ms, 3.1 to 4.2 s at 100 ms, and 3.4 to 3.7 s at 250 ms, with longest waits for the lock of 65, 119, and 250 ms.

> Amended on 2026-12-12: every network step a command takes counts against one budget of 1.5 seconds, timed from its first network step, with reading the outbox and recording a failure inside it, so a command takes at most 1.5 seconds longer than on an unconnected machine even when the service accepts the connection and never answers (`sync-service` FR-038, [issue #202](https://github.com/Hexsis-LLC/orc-notes/issues/202)). Each request gets what's left less 200 ms, at most 1 second of it to connect; the send's write before its first request waits for a database another process holds only until then, recording what the service answered, that it accepted the send or wants a resend, waits only until 100 ms is left, without the disk sync, and if that database is still held the operations stay queued and the next send gives them again, which the service answers with the seqs it first gave; and the failure it records after one is tried once, without waiting for that database or the disk; with nothing left, the write stays queued and says the command's network time ran out, without starting the 30-second skip. `sync now` and the app keep their own limits.

> Amended on 2026-12-04: a machine fills each send by count and by bytes, at most 100 operations and 2 MiB less 64 KiB together, and on a 413 that isn't `OP_TOO_LARGE` sends half as many and tries again (review B H2 of PR #101). The service reads a send's body only after it has checked the machine's token, and answers `SEND_TOO_LARGE` past 2 MiB. A refusal waiting can't fix (`OP_TOO_LARGE`, `UNSUPPORTED_OPERATION`, `UNKNOWN_KIND`, `INVALID_OPERATION`, `OP_CONFLICT`, `SEQ_CONFLICT`, `SEQ_GAP`, `OP_MACHINE_MISMATCH`, `TOO_MANY_OPS`, `INVALID_REQUEST`) never starts the CLI's 30-second wait, and `sync now` reports it as `SYNC_OPERATION_REFUSED`. A `SEQ_GAP` whose `details.expected` is below what the machine sent marks what it sent from there as unsent and sends it again, once. After review round 2: a send after a CLI write or app write carries at most about 256 KiB, so a write stays quick, while `sync now` and the app's worker keep 2 MiB sends; and `hello`'s `machine` gains `machine_seq`, the highest of this machine's `machine_seq`s the service holds, so a machine with nothing queued, which never meets a `SEQ_GAP`, sends again what a restored service lost, at `sync now` and when the app's stream opens. A machine reading a `hello` without it, from a 0.4.0 service, sends nothing again on its account; 0.4.0 machines ignore the field.

> Amended on 2026-12-01: the waits start again from 1 second only after a stream that was proven, by its `hello` or by sending anything after staying up longer than the silence limit. A stream that opens and drops before then counts as a failed attempt, so a service or proxy that accepts the stream and closes it at once is retried with growing waits, not every second (review round 1 of [PR #77](https://github.com/Hexsis-LLC/orc-notes/pull/77)).

> Amended on 2026-12-03: phase 3 relays operations on the stream only to a client that asks, with `Last-Event-ID` or `?after=`: it sends every operation after that `seq` as an `op` event whose ID is its `seq`, with data `{seq, received_at, envelope}`, then each new one as it's stored. A client that asks for neither, as 0.4.0's app doesn't, gets `hello`, `machines`, and keep-alives as before. `POST /v1/ops` takes up to 100 operations in up to 2 MiB, each up to 256 KiB; `GET /v1/ops?after=N&limit=M` returns up to 500; `POST /v1/cursor` records the last `seq` a machine applied. Every answer's `service` gains `last_seq`.

The owner decided that both the app and the CLI talk to the sync service: each write sends its change at once, best-effort, and a change that can't be sent is queued; the app keeps a live connection ([decision](../product-decisions.md#sync-from-the-app-and-the-cli)). This records how they talk to it. The service side of the stream is built in phase 1 of the Cadre track `sync-service`; the clients in its phases 2 and 3 ([spec](../../.cadre/tracks/sync-service/spec.md)).

## The live stream: Server-Sent Events

- `GET /v1/stream` is one HTTPS response that stays open, in the `text/event-stream` format of the WHATWG HTML standard. It sends a `hello` event, then a `machines` event whenever a machine is added, removed, connects, goes live, or drops, and, from phase 3, each operation as the service stores it, with its `seq` as the event ID.
- A reconnecting client sends the last event ID it applied as `Last-Event-ID`, which is the standard's own reconnection rule, so the cursor and the stream's resume point are the same number.
- The service sends a keep-alive comment every 15 seconds. The app treats 40 seconds of silence as a dropped connection and reconnects after 1, 2, 4 … up to 30 seconds.
- Each stream wakes from a signal the service raises after each commit, then reads what's new from the database. The database is the only source, so a slow or briefly disconnected client misses nothing.
- A machine holds at most 4 streams, and the service 64.
- The service serves each connection with hyper's HTTP/1 directly, not through `axum::serve`, which sets no timer: a connection whose request headers don't arrive within 30 seconds, or that stays idle that long between requests, is closed, so a slow client can't hold it open where the port is published without a proxy in front. At most 512 connections are served at once, and more wait to be accepted. The trade-off: Traefik keeps idle connections to the service for 90 seconds by default, longer than the service's 30, so a request can rarely reach a pooled connection the service has just closed, and Traefik answers 502. The CLI and the app (phase 2 and later) retry a send that gets a 502; sends are safe to repeat, because the service answers a repeated operation with the `seq` it already gave.
- The stream works only if every proxy between the machine and the service passes each event on as it comes. A proxy that buffers or compresses the response, such as Traefik's `compress` middleware without `text/event-stream` excluded, a CDN in front, or nginx with `proxy_buffering` on, holds events back and can make the app's 40-second silence rule drop a healthy stream. The service sends `X-Accel-Buffering: no`; [operations/sync-service.md](../operations/sync-service.md#check-it) says how to check a deployment and fix each case, and phase 1's manual check measures it through Traefik.

## Sends: HTTPS POST

- Every send, from the CLI and from the app, is `POST /v1/ops` with up to 100 operations, oldest first, and the answer gives each one's `seq`. Catching up is `GET /v1/ops?after=<seq>`.
- The CLI sends after its write commits, never before. It spends at most 1.5 seconds on the network, 1 of them connecting. If the service doesn't answer, the operation stays in the outbox, the command still succeeds and says it queued, and the CLI skips the network for 30 seconds before it tries again.
- Machine requests carry their token as `Authorization: Bearer`, and their Orc Notes version as `Orcnotes-Version`. Errors are JSON, `{"error": {"code", "message"}}`, with stable codes, in the spirit of [ADR 0004](0004-cli-output-contract.md).
- Clients refuse a plain `http://` address except on `localhost` or a loopback address, for trying the service locally. The reverse proxy in front of the service holds the certificate.

## Crates

- The service: axum on tokio, using axum's `Sse` and `KeepAlive`.
- The CLI and the app: one blocking client crate on `ureq`, over rustls with the platform verifier, with a time limit for the whole request and for connecting. The app runs it on its own threads beside its 250 ms change check ([ADR 0008](0008-desktop-app-live-updates.md)), so it needs no async HTTP code, and every request is made in Rust, never in the webview ([ADR 0007](0007-desktop-app-read-only-boundary.md)).

## Considered Options

- **WebSocket.** Rejected: it adds its own framing and pings, a second way to send beside the CLI's POST, and an async client in the app, for a second direction we don't need.
- **Polling.** Rejected: a request every second or two from every machine, and still slower than a pushed event.
- **reqwest in the CLI.** Rejected: it brings tokio and hyper into a CLI that runs once per command. The app already has reqwest for its updater; the sync client stays one small blocking implementation for both.
- **A third-party SSE parser.** Rejected: the format is a few lines to read, and the candidate crates are unmaintained.

Accepted on 2026-11-30 ([decision](../product-decisions.md#sync-from-the-app-and-the-cli)).
