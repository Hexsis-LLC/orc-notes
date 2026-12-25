# Linked projects across machines, checked on 2026-12-25

This records the check of `sync-service` phase 7 (T7.6, [AC-058 and AC-059](../../.cadre/tracks/sync-service/spec.md#phase-7)) before 0.8.0. It ran at commit `90f0bae3`, before `main` from [#337](https://github.com/Hexsis-LLC/orc-notes/pull/337) on was merged in. All 39 checks passed.

## How it ran

Scripts drove the built `orcnotes` on temporary machines, each with its own home, data folder, and checkout, against a built `orcnotes-sync serve` on loopback. Machines were added and given tokens through the service's web UI. The builds were debug builds of `90f0bae3`, `v0.7.0`, and `v0.6.0`. Everything started on the old version with work already in it, then the service was upgraded in place, then the machines one at a time, as a real upgrade goes. The app wasn't run: its own tests cover it.

## stilt-rage: a finished project, and a checkout with no workspace

The Mac had 79 finished entries. The PC had a checkout with an HTTPS remote where the Mac's was SSH, and no workspace. Omarchy had a workspace of its own and stayed on 0.7.0.

- 0.7.0 machines synced with the upgraded service, and read each other, as before.
- The PC was told which `workspace link` to run. The link made its workspace, and it listed all 79 entries.
- The Mac, still on 0.7.0, stopped applying others' work at the link with `SYNC_UPDATE_REQUIRED`. It kept its entries, and what it wrote after that still reached the PC.
- Once updated, the Mac and the PC listed the same project. `e3`, which both have, opened separately by reference on each.
- Omarchy's writes went out all along. Once updated, it held everything the others wrote.

## orc-notes: two projects that both hold work

The Mac had 300 entries, 260 of them finished. The PC had one finished entry in a workspace of its own.

- The link was refused without the user's words, and with them both machines listed all 301 entries. A joined list took 0.09 seconds.
- The PC merged its entry into one of the Mac's and adopted three of the Mac's entries, with the links between them. Both machines then listed each piece of work once, and the Mac was told once about its three.
- An original that changed on the Mac was listed again, marked as changed since, and could be merged again. Undoing a merge brought the entry back on both.
- Writes made on both while the service was down reached the other afterwards.
- Unlinking left each machine its own part. Linking again, from the other side, brought back the project and its merges.
- The Mac disconnected, wrote, and connected again: the link and every write were still there.
- Omarchy, updated last and with no workspace, joined as the third machine, and all three listed one project.
- A new machine that connected at the end received every entry each machine had written, and nothing waited unsent.

## A 0.6.0 machine

The new service answered two 0.6.0 machines as the 0.7.0 service did. After other machines linked, a 0.6.0 machine's writes still went out, and once updated it caught up. Its `sync now`, `sync status`, and reads of another machine's work said that the copy had stopped, that this version of Orc Notes can't read it, and that updating usually fixes it. In JSON that's in `data.stopped`, not in `notices`; this record first said that nothing was said, because the script read only `notices`.
