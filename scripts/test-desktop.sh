#!/usr/bin/env bash
# Runs the desktop app's Rust tests with every path to the person's own data
# pointing at a folder that doesn't exist: HOME, the XDG base folders,
# CLAUDE_CONFIG_DIR, CODEX_HOME, GROK_HOME, ORCNOTES_DATA_DIR, SHELL, and the
# session bus, with stand-ins for every program that opens files or links. On
# Linux the app-data folder comes from XDG_DATA_HOME before HOME, so both move.
# A test that still reaches the real machine, through code its text doesn't name, then
# fails instead of reading real data (writing-tests.md). Arguments go to
# `cargo test`.
set -euo pipefail

# The toolchain's own folders, found while HOME is still the real one, so
# cargo and rustc keep working with HOME moved.
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export ASDF_DATA_DIR="${ASDF_DATA_DIR:-$HOME/.asdf}"

# Each path lies inside a regular file, so reading it, or creating a folder
# or file there, fails with "not a directory".
missing="$(mktemp)"
# Nothing a test runs may open anything on the person's desktop: the session
# bus, which a file manager listens on, lies inside the same file, and the
# programs that open files, folders, and links are stand-ins first on PATH
# that open nothing and fail, so a test that runs one fails.
openers="$(mktemp -d)"
trap 'rm -f "$missing"; rm -rf "$openers"' EXIT
for opener in xdg-open gio kde-open kde-open5 gnome-open gvfs-open exo-open open; do
	printf '#!/bin/sh\necho "scripts/test-desktop.sh: a test ran %s $*; tests open nothing" >&2\nexit 1\n' "$opener" >"$openers/$opener"
	chmod +x "$openers/$opener"
done
PATH="$openers:$PATH" \
	BROWSER="$openers/xdg-open" \
	DBUS_SESSION_BUS_ADDRESS="unix:path=$missing/bus" \
	XDG_RUNTIME_DIR="$missing/run" \
	HOME="$missing/home" \
	XDG_DATA_HOME="$missing/xdg-data" \
	XDG_CONFIG_HOME="$missing/xdg-config" \
	XDG_CACHE_HOME="$missing/xdg-cache" \
	XDG_STATE_HOME="$missing/xdg-state" \
	CLAUDE_CONFIG_DIR="$missing/claude" \
	CODEX_HOME="$missing/codex" \
	GROK_HOME="$missing/grok" \
	ORCNOTES_DATA_DIR="$missing/data" \
	SHELL="$missing/shell" \
	cargo test --locked -p orcnotes-desktop "$@"
