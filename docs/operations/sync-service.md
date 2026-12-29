# Deploy the Sync Service

How to deploy `orcnotes-sync`, the service you host so your own machines sync through it, on Coolify, on Dokploy, or with plain Docker Compose, and how to back it up, restore it, upgrade it, and change its secret. Read this before you deploy the service or change `deploy/sync/`. The decisions behind it are in [product-decisions.md](../product-decisions.md#self-host-the-sync-service-with-docker-and-docker-compose), and the design in [ADR 0017](../adr/0017-sync-service-stores-and-relays.md) and [ADR 0018](../adr/0018-sync-machine-tokens-and-admin-secret.md).

The service has its web UI, machines and their tokens, and the live stream. From 0.4.0, Orc Notes on your machines connects to it with `orcnotes sync connect` or Settings › Sync. From 0.5.0, each machine sends it the work it records, and shows the others' work read-only on the app's Other machines page. From 0.5.1, machines also send where each workspace lives, workspace renames, and instructions scoped across machines. From 0.6.0, a machine also sends the delete of a workspace a person deleted in the app, and the service erases that workspace. From 0.8.0, a machine also sends which workspaces it has linked to other machines', and the entries it adopts from them. Anyone can host it: it serves one person's machines, and there's no hosted Orc Notes service or account.

## Which version to deploy

Deploy from a release tag, `v0.10.0` or later, before any machine runs 0.10.0. A machine on 0.10.0 writes every operation at schema 16, and a `v0.8.0` or `v0.9.0` service reads schemas 6 to 15, so it refuses all of them (`UNSUPPORTED_OPERATION`): the machine keeps them queued, and sends them once the service is upgraded. Upgrade the service first, then every machine soon after ([Upgrade](#upgrade)): a machine on 0.9.0 stops applying a 0.10.0 machine's work at the first full copy of a workspace it sends, as when it connects, and asks to be updated, while its own work still syncs. A `v0.9.0` service still serves machines on 0.9.0. From 0.8.0 a machine can link its workspace to another machine's, which sends `workspace.group`, and adopt that machine's entries, which sends `entry.adopt`: kinds of operation a 0.7.0 machine can't read and a `v0.7.0` service refuses as ones it doesn't know (`UNKNOWN_KIND`): the machine that linked keeps the link queued, with every write after it, until the service is upgraded. Upgrade the service first, then every machine soon after ([Upgrade](#upgrade)): a machine on 0.7.0 stops applying other machines' work at the first link and asks to be updated, while its own work still syncs. A `v0.7.0` service still serves machines on 0.7.0. A machine on 0.7.0 writes every operation at schema 15, and a `v0.6.0` service reads schemas 6 to 9, so it refuses all of them (`UNSUPPORTED_OPERATION`): the machine keeps them queued, and sends them once the service is upgraded. Upgrade the service first, then every machine soon after ([Upgrade](#upgrade)): a machine on 0.6.0 stops applying another machine's work at the first thing it can't read, such as a deadline, or the workspaces a 0.7.0 machine shares when it connects, and asks to be updated, while its own work still syncs. A `v0.6.0` service still serves machines on 0.6.0. When a person deletes a shared workspace, a machine on 0.6.0 sends `workspace.delete`, a kind of operation a 0.5.1 machine can't read and a `v0.5.1` service refuses as one it doesn't know (`UNKNOWN_KIND`): the machine keeps the delete queued, with every write after it, until the service is upgraded. A `v0.6.0` service stores the delete and erases the workspace ([Operations](#operations)). Upgrade the service first, then every machine soon after ([Upgrade](#upgrade)): once another machine deletes a workspace, a machine on 0.5.1 stops applying that machine's work at the delete, and any machine's work at an operation the service erased, and asks to be updated: `orcnotes sync now` and the app say its copy of that machine stopped, and that updating Orc Notes usually fixes it. A `v0.5.1` service still serves machines on 0.5.1. A machine on 0.5.1 sends operations that a 0.5.0 service refuses and a 0.5.0 machine can't apply: they're written at schema 9, where 0.5.0 reads up to 7, and they include workspace locations (`workspace.locate`), renames (`workspace.rename`), and instruction changes that carry a machine scope. A `v0.5.1` service stores them, and takes a workspace's name only from the machine that first sent that workspace, so only that machine can rename it. Upgrade the service first, then every machine soon after ([Upgrade](#upgrade)): a machine on 0.5.0 stops applying work from machines on 0.5.1 until it updates. A `v0.5.0` service still serves machines on 0.5.0, the first release whose machines send their work. A `v0.4.0` service still serves machines on 0.4.0, the first release whose machines connect, but they send nothing. `v0.3.2` was the first release with `deploy/sync/`, and `v0.3.1` and earlier have no service to deploy. Build from a tag, never from a branch, so you know which service you run ([decision](../product-decisions.md#build-sync-to-the-approved-plan), decision 11).

## What you deploy

- One container, built from this repository by `deploy/sync/Dockerfile`: a static `orcnotes-sync` binary on a distroless image, running as user 65532, with no shell.
- One named volume, `orcnotes-sync-data`, mounted on `/data`. It holds the database, `orcnotes-sync.db`, and the nightly backups in `/data/backups/`.
- Your platform's reverse proxy in front of it, which holds the HTTPS certificate. The service listens on plain HTTP on port 8080 inside Docker's network only.

`deploy/sync/docker-compose.yml` describes all of it. It builds the image from the repository; no image is published to a registry.

## Settings

The service reads its settings from environment variables only, and refuses to start, naming the variable, when one is missing or wrong.

| Variable                                   | Required         | What it is                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------------------------------------------ | ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ORCNOTES_SYNC_ADMIN_SECRET`               | Yes              | The secret you sign in to the web UI with. At least 64 characters: make it with `openssl rand -hex 32`, which gives 64 random hex characters, 256 bits. Sign-in never locks, so this is what keeps guessing out. Machines never see it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `ORCNOTES_SYNC_PUBLIC_URL`                 | Yes              | The `https://` address your machines use, such as `https://sync.example.com`. The web UI puts it in every connect command. `http://` is accepted only for `localhost`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `ORCNOTES_SYNC_TRUST_PROXY`                | No               | `true` behind a reverse proxy, which the compose file uses unless you set it: the service then counts each client under the address the proxy puts last in `X-Forwarded-For`, for its rate limits on connects and wrong sign-in tries. It trusts the header only on a connection from a private or loopback address, as the proxy on Docker's network is. Set it to `false` whenever no reverse proxy sits in front of the service, as when you publish its port directly. This matters most when Docker publishes the port through its userland proxy, `docker-proxy`, as it does for a port bound to `127.0.0.1` or with Docker's iptables rules off: every connection then arrives from Docker's private gateway, so with `true` any client could pick the address it's counted under. That affects only the rate limits; the right secret always signs in. |
| `ORCNOTES_SYNC_BACKUP_KEEP`                | No               | How many nightly backups to keep. 7 by default.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `ORCNOTES_SYNC_DATA_DIR`                   | Set by the image | `/data`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `ORCNOTES_SYNC_PORT`, `ORCNOTES_SYNC_BIND` | No               | 8080 and `0.0.0.0` by default.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

## On Coolify

1. Add a new resource from this Git repository, with the **Docker Compose** build pack, at a release tag ([which version](#which-version-to-deploy)). Set **Base Directory** to `/deploy/sync` and **Docker Compose Location** to `/docker-compose.yml`. Coolify runs Compose in the base directory, so the compose file's `build.context: ../..` resolves from there, to the repository's root; with the base directory left at `/`, it would point outside the checkout and Coolify would stop the deployment. This is the setup [Coolify's Docker Compose docs](https://coolify.io/docs/applications/build-packs/docker-compose) give for a compose file in a subfolder with a `..` context. From any other folder, plain `docker compose -f deploy/sync/docker-compose.yml` resolves the context from the compose file's own folder, which is also the repository's root.
2. Set the domain on the `orcnotes-sync` service with its internal port, such as `https://sync.example.com:8080`. Coolify's Traefik gets the certificate.
3. Set the environment variables. For `ORCNOTES_SYNC_ADMIN_SECRET`, paste the output of `openssl rand -hex 32`, run on your own machine, and keep it: you sign in with it. Set `ORCNOTES_SYNC_PUBLIC_URL` to the domain, without the port.
4. Deploy. Coolify uses the compose file's health check, and stops routing to the container while it's unhealthy.
5. Open the address, sign in with the secret, and add your first machine.

## On Dokploy

1. Create a **Compose** service from this Git repository, at a release tag ([which version](#which-version-to-deploy)), with the compose path `./deploy/sync/docker-compose.yml`. Use the plain Compose type: Dokploy doesn't build images in Stack mode.
2. In the service's **Domains** tab, add your domain for the service `orcnotes-sync`, container port 8080, with Let's Encrypt. Dokploy writes the Traefik labels and joins the service to its network. Use a domain of your own: Dokploy's generated `traefik.me` domains are HTTP only ([Dokploy: generated domains](https://docs.dokploy.com/docs/core/domains/generated)), and machines connect only over HTTPS.
3. In the **Environment** tab, set `ORCNOTES_SYNC_ADMIN_SECRET` and `ORCNOTES_SYNC_PUBLIC_URL`.
4. Deploy, open the address, sign in, and add your first machine.

## With plain Docker Compose

To try the service on your own machine:

```sh
cd deploy/sync
export ORCNOTES_SYNC_ADMIN_SECRET="$(openssl rand -hex 32)"
export ORCNOTES_SYNC_PUBLIC_URL=http://localhost:8080
export ORCNOTES_SYNC_TRUST_PROXY=false   # nothing sits in front of it here
echo "$ORCNOTES_SYNC_ADMIN_SECRET"   # you sign in with this
```

Add `ports: ["127.0.0.1:8080:8080"]` to the service, run `docker compose up --build`, and open `http://localhost:8080`. On a server, put a reverse proxy with HTTPS in front of it instead of publishing the port.

## Check it

- `https://<your address>/healthz` answers `ok`.
- Sign in, add a machine on Machines, and copy its connect token from the page that shows it, once.
- Before you connect a machine, you can check a token with `curl`. This uses the token up, so make a new one for the machine afterwards:

  ```sh
  curl -X POST -H "Authorization: Bearer ocs_connect_…" https://<your address>/v1/connect
  ```

  The answer holds the machine token. With it, `curl -N -H "Authorization: Bearer ocs_machine_…" https://<your address>/v1/stream` holds the live stream open: the machine shows as Live in the web UI, and a keep-alive line, `:`, arrives every 15 seconds. If the keep-alives arrive in bursts or not at all, the proxy is buffering the stream.

  To stop the buffering, check what sits between you and the service:

  - **Compression.** Coolify's gzip option adds Traefik's `compress` middleware. Turn it off for this service, or, in a Traefik setup of your own, give the middleware `excludedContentTypes: text/event-stream` ([Traefik: compress](https://doc.traefik.io/traefik/v3.4/middlewares/http/compress/)).
  - **A CDN in front,** such as Cloudflare's proxied ("orange cloud") DNS record. Make the record DNS only, or turn off the CDN's buffering for this host. [Behind Cloudflare](#behind-cloudflare) says why DNS only is the better choice.
  - **An nginx of your own** in front: set `proxy_buffering off;` for this host. The service already sends `X-Accel-Buffering: no`, which nginx honours by default.

## Behind Cloudflare

If Cloudflare serves your domain's DNS, make the service's record **DNS only** (grey cloud), so machines reach your server and its Let's Encrypt certificate directly. That's what we recommend, and the only setup the service was checked with.

A **proxied** record (orange cloud) puts Cloudflare between your machines and the server, and needs three things to know:

- **The certificate, and its renewals.** Your platform gets its Let's Encrypt certificate with an HTTP check on `/.well-known/acme-challenge/`, which only works over plain HTTP. With the proxy on and Cloudflare's Always Use HTTPS, that check is redirected to HTTPS at Cloudflare's edge, so the first certificate is never issued, and a renewal about 60 days later fails too: when the certificate expires, Full (strict) answers 526 and every machine's connection drops. So leave Always Use HTTPS off for this record, or add a redirect rule that skips `/.well-known/acme-challenge/*`, or have your platform use a DNS challenge instead. Getting the first certificate while the record is DNS only isn't enough: it doesn't renew.
- **The SSL/TLS mode.** Set it to **Full (strict)**, so Cloudflare connects to your server over HTTPS and checks that certificate. Flexible connects over plain HTTP, which your platform's proxy redirects to HTTPS, so the redirect loops; Full doesn't check the certificate at all. A wrong mode shows Cloudflare's error 525 or 526, or a redirect loop.
- **The rate limits.** The service counts connects, and wrong sign-in tries, per client address, read from the last hop in `X-Forwarded-For`. Behind Cloudflare's proxy that hop is Cloudflare's edge, not your machine, so everyone who reaches the service through the same edge shares one count: other people's connect requests can use up your 10 connects a minute. Wrong sign-in tries are counted apart, and never stop the right secret. The service doesn't read `CF-Connecting-IP`: it can't tell Cloudflare's header from one a client made up, because the request reaches it through your platform's proxy either way.

Cloudflare's proxy can also hold back the live stream; see [Check it](#check-it).

## Sign-in

- Sign-in lasts 12 hours, or until the service restarts. The cookie works only over HTTPS, or on `localhost`.
- A wrong secret never locks sign-in, for you or anyone, by design: what keeps guessing out is the secret's length and randomness. Make it with `openssl rand -hex 32`.
- After 10 wrong tries in a row from one address, further wrong tries from it are refused for a few seconds each. The right secret always signs in, whoever else shares your address.
- The overview shows how many wrong tries were made in the last 7 days. The service keeps only a count per day, for 30 days, so guessing doesn't grow its database or backups.

## Machines and tokens

- Each machine gets a slot from 1 to 9, so at most nine machines are added at once.
- A connect token works once, within an hour. The machine swaps it for its own token. The service stores only hashes of tokens and shows each once.
- **New connect token** on Machines replaces a machine's unused token. Using it replaces the machine's own token, so a machine that lost its token reconnects this way.
- **Remove** stops the machine's token at once, closes its live connection, and frees its slot. A removed machine must be added again.

## Operations

Once your machines run a release with sync's phase 3, they send the service every change they make, as operations, and fetch each other's. The service numbers and stores every one, and never applies them. The overview lists each workspace the operations name, by the name the machine that made it last gave it (its current name once a rename arrives), with how many there are, and each machine's Operations column says how many it hasn't applied yet ("Up to date" or "N behind"). The service's database, and so each nightly backup, grows with the work your machines do; it keeps every operation, except a deleted workspace's and those a machine asks it to drop.

From 0.10.0, a machine with 2,000 or more changes to one workspace sends a full copy of its work, at most once a day, and asks the service to drop its own earlier changes, which the copy replaces. The copy also takes out work that an agent deleted at least 14 days ago, and an open session's log lines and settled checkpoints over 30 days old, once a retro has followed them, except the few that something still needs ([decision](../product-decisions.md#drop-old-log-lines-and-settled-checkpoints-after-30-days)). Once the drop is done, the service no longer holds what the copy took out. When there is only such work to take out, a machine sends a copy at most once a week. A machine does this in `orcnotes sync now` and in the app, and only once every other machine the service lists has connected with 0.10.0 or later. Until then `orcnotes sync status` and Settings › Sync name the machines the old changes wait for: update each, or remove one that's gone on the Machines page. The service then writes its database afresh, so the dropped text is gone from it and the file shrinks. Keep about twice the database's size free on `/data`. The delete overwrites what it drops through the write-ahead log, so the log first grows to about the size of what goes, up to the whole database. Writing the database afresh then needs room for what stays: once in that log, and once in SQLite's temporary copy, which the image keeps on `/data` too (`SQLITE_TMPDIR`). The nightly backups made before a drop still hold the changes until they age out.

If the log says "couldn't write the database afresh", the changes are gone, but some of their text may still be readable in the database's files. Check that `/data` has free space, then restart the service: it tries again at each start, and whenever a machine asks for a drop.

When a person deletes a shared workspace on the machine it belongs to, the service erases it once the delete arrives: every operation it stored of the workspace becomes an erased operation, which keeps only its IDs, its numbers, and when it arrived, and the delete stays as a tombstone, so a machine that was offline still learns of it. The overview stops listing the workspace, and the event log records only its global ID and how many operations were erased. The nightly backups made before the delete still hold the workspace until they age out, as the owner chose ("Let them age out"); to remove it sooner, delete those files from `/data/backups/` by hand. The backup it takes before an upgrade sits among them and ages out the same way. Any copy of the volume you keep elsewhere keeps the workspace until you remove it. Upgrading to 0.6.0 migrates the database to schema version 3, after the usual backup, which it now writes among the nightly ones in `/data/backups/`.

## Change the secret

Set a new `ORCNOTES_SYNC_ADMIN_SECRET` and redeploy. Every browser is signed out. Machines aren't affected: they use their own tokens.

## Back up and restore

- Every night at 03:00 UTC the service writes `/data/backups/orcnotes-sync-<date>.db` with SQLite's `VACUUM INTO`, while it keeps running, and keeps the newest `ORCNOTES_SYNC_BACKUP_KEEP`.
- Before it upgrades its own database at start, it writes `/data/backups/orcnotes-sync-<date>T<time>Z-before-v<old version>.db`, among the nightly backups, which keep it in date order and delete it with them once `ORCNOTES_SYNC_BACKUP_KEEP` newer ones exist.
- The image has no shell, so you reach the volume from the server with a throwaway container. Run these on the server, as a user who may run `docker`.

### Find the volume

Coolify and Dokploy put their own prefix on the volume's name, so look it up:

```sh
docker volume ls --format '{{.Name}}' | grep orcnotes-sync-data
```

Use that name as `<volume>` below. `docker ps` shows the service's container, `<container>`.

### Copy the backups off the server

Dokploy's **Volume Backups** can copy the named volume to S3 on a schedule and restore it from the same page. Turn on its **Turn off Container** option, which stops the service for the seconds a backup takes: a copy taken while it runs can catch the database and its write-ahead log at different moments ([Dokploy: Volume Backups](https://docs.dokploy.com/docs/core/volume-backups)). If a backup was taken without it, don't trust the copied live database after restoring the volume: restore the newest `/data/backups/orcnotes-sync-<date>.db` from the restored volume instead, with the steps below, since those copies are consistent. Coolify's scheduled backups cover its databases, not a compose service's volume, so on Coolify, or anywhere, copy the backups out yourself, by hand or from cron:

```sh
mkdir -p ~/orcnotes-sync-backups
docker run --rm -v <volume>:/data:ro -v ~/orcnotes-sync-backups:/backup alpine \
  sh -c 'cp /data/backups/*.db /backup/'
```

Then copy `~/orcnotes-sync-backups` to another machine or to storage of your own.

### Restore a backup

1. Stop the service from Coolify or Dokploy, or with `docker stop <container>`.
2. Put the backup to restore, such as `orcnotes-sync-2026-11-30.db`, in a folder on the server, and run this from that folder:

   ```sh
   docker run --rm -v <volume>:/data -v "$PWD":/backup alpine sh -c '
     cp /backup/orcnotes-sync-2026-11-30.db /data/orcnotes-sync.db &&
     rm -f /data/orcnotes-sync.db-wal /data/orcnotes-sync.db-shm &&
     chown 65532:65532 /data/orcnotes-sync.db'
   ```

   A backup still in the volume can be restored the same way, from `/data/backups/`. The `chown` keeps the file owned by the service's user, 65532, or the service can't write it.

3. Start the service, and before you trust it, bring its machines back in line with what you've done since the backup was taken. **A restore brings back every token the backup knew, including ones you have since revoked.**
   - Remove again, on Machines, every machine you removed since the backup was taken. Until you do, its old token works again.
   - Make a new connect token, and connect the machine with it, for every machine whose token you replaced since the backup was taken. That stops the old token again.
   - Add again every machine you added since the backup was taken.
   - Make a new connect token, and reconnect with it, every machine that connected since the backup was taken. A backup taken within an hour before a machine's first connect still holds that connect token as unused and unexpired, so the restore makes it work once more; a new connect token replaces it.

   If you're unsure what changed, make a new connect token for every machine and reconnect each one: that replaces every machine token the backup brought back.

### What a restore does to your machines' work

The backup holds the operations your machines had sent when it was taken, and nothing after. The machines catch it up on their own; you needn't do anything for this part:

- Each machine still holds every operation it sent, or, for 30 days after the service dropped one a full copy replaced, its IDs and numbers without its content, and the service knows the highest of each machine's `machine_seq`s it holds. Every `hello` says it: the one `orcnotes sync now` asks for before it sends, and the one the app's live stream opens with. When the machine sent more than that, it marks every operation it sent after that number as unsent and sends them again, in order, then what it had queued. This covers a machine with nothing queued; `sync now` says how many in `data.resent`.
- A CLI write doesn't ask for a `hello`. Its new operation's `machine_seq` follows the last one the machine sent, so the service answers `SEQ_GAP` with the `machine_seq` it expects; the machine marks what it sent from there as unsent and sends it again, then the write. A write sends at most about 256 KiB, so what doesn't fit goes with its next writes, or at once with `orcnotes sync now`.
- Each machine checks, before it catches up and before its app opens the live stream, that the service still holds the operation at its cursor. When it doesn't, as after a restore, the machine forgets its read-only copies of the other machines and rebuilds them from the service's first operation, so nothing numbered again after the restore is skipped; `sync now` says so in `data.rebuilt`.
- So once each machine has had its app open, run `orcnotes sync now`, or written once, the service holds everything again, in a new order. A machine whose app and CLI both stay off catches up the next time either runs. The other machines see what was sent again as it arrives.
- A backup from before a full copy brings back the changes the copy replaced. The machine sends the copy again and asks the service to drop them again, at its next `orcnotes sync now` or in its app.
- A backup more than 30 days old when you restore it can lack operations no machine holds any more. The service then refuses what the machine sends with `SEQ_GAP`, and it stays queued there. The nightly backups are never that old with the default `ORCNOTES_SYNC_BACKUP_KEEP`; a copy of the volume you kept elsewhere can be. Remove the machine and add it again, as [below](#when-a-machines-own-database-is-restored): it shares its workspaces as they are now.

## When a machine's own database is restored

A machine whose own database, `orcnotes.db`, was restored from an earlier backup lacks changes it had already sent. The service refuses its next write with `SEQ_CONFLICT`: the write stays on the machine, and `orcnotes sync now` there gives these steps.

Before you put a backup back, move the other `orcnotes.db.backup-…` files out of the data folder, since Orc Notes may delete one with work the restored database lacks ([the rule](../development/cli.md#delete-old-backups)).

1. On Machines, remove the machine, then add it again.
2. On that machine, run `orcnotes sync status`, which notices the removal, then `orcnotes sync connect <url> --token <connect-token>` with the new token. It lists the workspaces it's about to share; run it again with `--share-workspaces`.

The machine syncs again, as a new machine, and shares its workspaces as they are in the restored database, with what it wrote since.

A workspace you deleted after the backup comes back on that machine only. The service still holds the delete, so nothing written in the workspace reaches your other machines, though the machine says it was sent. To delete it there again, do it before the machine connects: once `orcnotes sync status` has noticed the removal, run `orcnotes sync disconnect --reason <text>`, then `orcnotes workspace delete <name>` in your own terminal, then connect. The delete says the service and your other machines keep the workspace for good, which isn't true of one you had already deleted: they no longer have it. Only you can delete it, so an agent following these steps should ask you whether to before it connects.

Once the machine has connected again, don't rename or delete a workspace it had shared before: the machine or the service refuses that with `WORKSPACE_ON_OTHER_MACHINE`, and when it's the service, everything the machine writes after it waits too. Do either before it connects, the same way.

Your other machines keep what it had sent before, read-only, under its old ID. To read what the backup lacks, run `orcnotes workspace list --all-machines` on one of them, which gives that ID, then a read with `--machine <id>`, such as `orcnotes entry list --machine <id> --workspace <name>`. Instructions the machine added after the backup stop applying on the other machines. A new global instruction on the restored machine can take the number of one it lost, and then isn't applied on the other machines ([#315](https://github.com/Hexsis-LLC/orc-notes/issues/315)): remove it on the restored machine and add it again, more than once if needed, so it gets a number that isn't taken.

## Upgrade

Point Coolify or Dokploy at the new release tag ([which version](#which-version-to-deploy)), and redeploy. The service is down for a few seconds. It upgrades its own database at start, after the backup above, and refuses a database newer than itself. Upgrade the service before your machines. Upgrading to 0.5.0, the first release with operations, adds them to its database (schema 2), after that backup; machines still on 0.4.0 keep connecting and showing Live as before, and send nothing until they're upgraded. Upgrading to 0.5.1 changes no service database schema. Upgrade the service, then every machine, soon after each other: a 0.5.0 service refuses what 0.5.1 machines send, and a machine still on 0.5.0 stops applying work from machines on 0.5.1 until it updates. Once it updates, it rebuilds its copies of the other machines and catches up on its own. Upgrading to 0.6.0 migrates the service's database to schema 3, after that backup, so it can erase a deleted workspace. Upgrade the service first, then every machine: a 0.5.1 service refuses a 0.6.0 machine's workspace deletes, and a machine still on 0.5.1 stops applying a machine's work once that machine deletes a workspace, until it updates. Once it updates, it rebuilds its copies of the other machines and catches up on its own. Upgrading to 0.7.0 changes no service database schema. Upgrade the service first, then every machine: a 0.6.0 service refuses everything a 0.7.0 machine sends, and a machine still on 0.6.0 stops applying a machine's work once that machine uses something new in 0.7.0, until it updates. Once it updates, it catches up at the next `orcnotes sync now`, or when you open the app once an `orcnotes` command has upgraded its database. Upgrading to 0.8.0 changes no service database schema. Upgrade the service first, then every machine: a 0.7.0 service refuses a 0.8.0 machine's links and adopted entries, and that machine keeps them queued, with every write after them, until the service is upgraded. A machine still on 0.7.0 stops applying other machines' work at the first link, that of machines that never linked included, until it updates, while its own work still syncs. Once it updates, it catches up by itself, at its first `orcnotes` command or when you open the app. A machine that comes straight from 0.6.0 catches up as it does when it upgrades to 0.7.0, above. Upgrading to 0.9.0 or 0.10.0 changes no service database schema. Before you upgrade any machine to 0.10.0, upgrade the service to it: a 0.9.0 service refuses everything a 0.10.0 machine sends, and the machine keeps it queued until the service is upgraded. A machine still on 0.9.0 stops applying a 0.10.0 machine's work once that machine sends a full copy of a workspace, until it updates, while its own work still syncs. Upgrading to 0.11.0 or 0.12.0 changes no service database schema. A 0.10.0 service works with 0.11.0 and 0.12.0 machines as it is, and so does a 0.11.0 service, so from 0.10.0 you can upgrade the service and the machines in any order. From an older release, upgrade the service first, as for 0.10.0.

### Go back to an older release

Whether you restore a backup depends on whether the service's database schema changed since. In [Upgrade](#upgrade), check every release after the one you go back to, up to the one you run:

- **Any of them changed the schema**: the service took a backup before it upgraded to the first that did, `/data/backups/orcnotes-sync-<date>T<time>Z-before-v<old version>.db`, where `<old version>` is the database schema's version, not the release's. 0.5.0 and 0.5.1 wrote it beside the database instead, as `/data/orcnotes-sync.db.backup-v1-<time>`. [Restore that backup](#restore-a-backup), and deploy the older tag where the steps say to start the service. Going from 0.7.0 back to 0.5.1 needs this, since 0.6.0 changed the schema.
- **None did**, as from 0.7.0 back to 0.6.0: the service took no backup. Redeploy the older tag, and restore nothing: an older backup would bring back tokens you've revoked since.

A backup in `/data/backups/` ages out with the nightly ones: the service deletes it once `ORCNOTES_SYNC_BACKUP_KEEP` newer ones exist, 7 by default. It never deletes the one 0.5.0 or 0.5.1 wrote beside the database. To keep the way back longer, [copy it off the server](#copy-the-backups-off-the-server).

## When it won't start

The log, which Coolify and Dokploy show, says why, naming the variable or the fix. A data folder the service can't write, as when a volume was made by another user, needs `chown -R 65532:65532` on the volume's folder. The log names each request's route, status, and machine, never a token, a cookie, or the secret.
