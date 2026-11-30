#!/usr/bin/env bash
# Runs the desktop app's Rust tests with every path to the person's own data
# pointing at a folder that doesn't exist: HOME, the XDG base folders,
# CLAUDE_CONFIG_DIR, ORCNOTES_DATA_DIR, and SHELL. On Linux the app-data
# folder comes from XDG_DATA_HOME before HOME, so both move. A test that
# still reaches the real machine, through code its text doesn't name, then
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
trap 'rm -f "$missing"' EXIT
HOME="$missing/home" \
	XDG_DATA_HOME="$missing/xdg-data" \
	XDG_CONFIG_HOME="$missing/xdg-config" \
	XDG_CACHE_HOME="$missing/xdg-cache" \
	XDG_STATE_HOME="$missing/xdg-state" \
	CLAUDE_CONFIG_DIR="$missing/claude" \
	ORCNOTES_DATA_DIR="$missing/data" \
	SHELL="$missing/shell" \
	cargo test --locked -p orcnotes-desktop "$@"
