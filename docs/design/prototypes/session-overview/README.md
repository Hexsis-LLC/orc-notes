# Prototype: a session's Overview tab

A dated record, from 2026-12-12, of the prototype of the session Overview tab that the owner reviewed before the page was built (the Cadre track `session-overview-harness`, plan phase 2, FR-016 to FR-025). The owner approved round 2 (the review's version 3) on 2026-12-13.

## How it's built

- [overview.mjs](overview.mjs) holds the Overview's markup and style, built from demo data with the app's own tokens.
- [capture.mjs](capture.mjs) opens the app's front end over its dev fixtures in headless Chromium, swaps every fixture name for neutral demo data (`acme-shop`, the session `lead`), puts the Overview in place of the Log, and screenshots nine variants into [screens/](screens/). Its header explains how to run it.

## What it shows

| Screen                        | Shows                                                                                                                                                                                                   |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `1-macos-light` to `4-*`      | A session on this machine, at 1280 px, with macOS and Linux chrome in light and dark: it started in Claude Code and moved to T3 Code; its context check isn't due; two of its instructions are pending. |
| `5-mid-1000-light`            | The same at 1000 px: still two columns, and the tabs drop their icons to fit.                                                                                                                           |
| `6-*` and `7-narrow-375-*`    | The same at 375 px: one column, the tabs folded into the View menu, every group on one tall page.                                                                                                       |
| `8-*` and `9-other-machine-*` | Another machine's session, read-only from its copy: it moved from Codex to Pi, a harness registered there; its context check is due; its machine has no instructions of its own.                        |

## What the owner decided

- **Overview is the first tab** when a session is chosen: Overview, List, Map, Kanban, Activity, Instructions, Log (round 1's comment, "Overview tab be first rather than last").
- **The groups' order** is as shown: Harness and Basics side by side, then Its work and Context check, then Instructions across the page. In one column the order stays the same.
- **The tab row** has seven tabs when a session is chosen, so it drops its icons below an 800 px header bar and folds into the View menu below 600 px, wider than the 680 px and 500 px it uses otherwise. A sweep from 320 px to 1400 px showed no overflow.

## Not in the prototype

Copy link, scroll restore, live reload, the links' targets, and the "Known only on" note for what a copy doesn't hold, which the build adds and tests.
