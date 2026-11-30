---
status: accepted
---

# Give each machine its own token, and guard the web UI with an admin secret

The owner decided on per-machine tokens, and a small web UI protected by a secret in an environment variable ([decision](../product-decisions.md#give-each-machine-its-own-sync-token), [decision](../product-decisions.md#self-host-the-sync-service-with-docker-and-docker-compose)). This records how the sync service makes, stores, checks, and revokes them. Phase 1 of the Cadre track `sync-service` builds it ([spec](../../.cadre/tracks/sync-service/spec.md)).

## Machine tokens

- The owner adds a machine in the web UI with a name, unique among live machines ignoring case. The service gives it a global ID and the lowest free slot from 1 to 9 ([ADR 0015](0015-sync-operations-and-ids.md)), and refuses a tenth live machine.
- It makes a **connect token**: `ocs_connect_` and 32 random bytes from the operating system, in hex. It stores only the token's SHA-256 and shows the token once, on a page that isn't cached, with the exact connect instructions. A connect token works once and expires after an hour.
- The machine swaps it at `POST /v1/connect` for its **machine token**: `ocs_machine_` and 32 random bytes in hex, returned once. The service stores only its SHA-256, and the connect token is spent, so a copy left in a shell history or a chat is useless.
- Every machine request carries the machine token as a bearer token. The service hashes it and looks the hash up. A random 256-bit token can't be guessed, so one SHA-256 is enough; a slow password hash would add nothing.
- The owner can issue a new connect token for any live machine. It replaces an unused one, and using it replaces the machine's token, so the old one stops working. This is how a machine that lost its token reconnects.
- Removing a machine stops its token at once: its next request is refused with `MACHINE_REMOVED`, its open streams close, and its slot is freed. Its history stays. A restored backup undoes removals and token replacements made after it was taken, so the restored tokens work again; [operations/sync-service.md](../operations/sync-service.md#restore-a-backup) says to remove those machines again and replace those tokens before trusting the service. The service doesn't detect a restore; a marker that would make the overview remind the owner is possible later.
- The prefixes make a leaked token easy to recognise and for secret scanners to find. The service never logs a token.
- The machine keeps its token in a file readable only by its user (phase 2), not the OS keychain: releases are unsigned, so after each update the macOS Keychain could ask again, and an agent's command would wait on a dialog nobody sees.

## The admin secret

- `ORCNOTES_SYNC_ADMIN_SECRET` is required, and at least 64 characters, with no spaces at its ends; the service refuses to start otherwise, giving the command that makes one: `openssl rand -hex 32`, 64 random hex characters, 256 bits.
- Sign-in compares the SHA-256 digests of the given and the configured secret in constant time, and never logs either.
- A good sign-in sets the cookie `__Host-orcnotes-sync-session`: 32 random bytes in hex, `Secure`, `HttpOnly`, `SameSite=Strict`, and `Path=/`, lasting 12 hours. The service stores only its hash, with a fingerprint the service makes at random each time it starts, so nothing it stores is derived from the secret, and a copy of the database or a backup gives no way to test guesses at it offline. Restarting, which a changed secret needs, therefore signs every browser out.
- Every form carries a CSRF token derived from the session's cookie, so it needs no storage of its own, and a form without the right one is refused. `SameSite=Strict` is the second layer.
- **No lockout.** A wrong secret never locks sign-in, for one address or for everyone. Round 2 of [PR #68](https://github.com/Hexsis-LLC/orc-notes/pull/68)'s review showed that a per-address lock can be dodged, by spoofing `X-Forwarded-For` when the port is published directly and by rotating IPv6 addresses, while a lock on everyone, which the approved plan had, lets anyone keep the owner out of the only place a leaked machine can be removed. Asked to choose, the owner chose "No lock" ([decision](../product-decisions.md#give-each-machine-its-own-sync-token)).
- **The defence is the secret's entropy.** At 256 random bits, guessing it is out of reach at any rate an attacker could send, which is why the service refuses a secret under 64 characters.
- **The remaining risk is guessing traffic,** which nothing stops. The service compares the secret first, so the right secret always signs in. Only wrong tries spend the per-address rate limit, 30 a minute in bursts of 10, keyed by an IPv6 client's /64, with the address taken from `X-Forwarded-For` only when the connection comes from the proxy's private network; past it, a wrong try is refused with 429 before anything is written. So the limit bounds what wrong tries write and the work they cause, not guessing: an attacker learns each guess is wrong either way, and the secret's 256 bits are what defeat guessing. Round 3 of [PR #68](https://github.com/Hexsis-LLC/orc-notes/pull/68)'s review found that charging the limit before the comparison let anyone sharing the owner's address, through NAT, a VPN, or a proxy that hides addresses, keep the owner out.
- **Wrong tries leave bounded records.** Each adds one to a count for its day, kept for 30 days, and writes no row of its own, so guessing can't grow the database or its backups. The overview shows the last 7 days' count.
- Pages run no script. Every response carries the content security policy `default-src 'none'; style-src 'self'; img-src 'self'; form-action 'self'; frame-ancestors 'none'`.

## Considered Options

- **One shared token for every machine.** Rejected: one machine couldn't be removed alone, and the web UI couldn't tell machines apart.
- **The admin secret as the machines' credential.** Rejected: it would sit on every machine, and rotating it would disconnect them all.
- **Signed tokens (JWT) instead of stored hashes.** Rejected: revoking one needs a stored list anyway, and a lookup by hash is simpler and revokes at once.
- **A lock on everyone after many wrong tries from anywhere,** as the approved plan had. Rejected: it lets anyone keep the owner out of the only place a leaked machine can be removed. So is letting the right secret through a global lock, which leaves the lock nothing to stop.
- **A lock per address.** Rejected by the owner: it can be dodged by spoofing `X-Forwarded-For` where no proxy sits in front, and by rotating IPv6 addresses, so it adds little beside a 256-bit secret, and it's still a way to keep someone out.
- **A slow password hash (Argon2) for tokens.** Rejected: tokens carry 256 random bits, so brute force is already out of reach. The admin secret has the same 256 bits; its wrong sign-in tries are rate limited per address, which bounds their writes, not guessing.
- **A session fingerprint derived from the secret.** Rejected in round 1 of [PR #68](https://github.com/Hexsis-LLC/orc-notes/pull/68)'s review: an unsalted SHA-256 of the secret in every session row and backup would let anyone holding a backup test guesses at full speed. A slow KDF with a stored salt would keep sessions across restarts, but restarts are rare, and a random fingerprint stores nothing to attack.
- **The OS keychain for the machine token.** Rejected for now, as above; revisit once releases are signed.

Accepted on 2026-11-30 ([decision](../product-decisions.md#give-each-machine-its-own-sync-token)).
