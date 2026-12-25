#!/usr/bin/env bash
# Install only Tauri's CLI, which signs the update, into a new folder, for the
# release workflow's signing job (docs/operations/release.md#security).
#
#   scripts/release/install-signer.sh <new folder>
#
# It downloads two npm packages, the CLI and its Linux x86_64 binary, at the
# version apps/desktop/pnpm-lock.yaml pins, checks each against the lock's
# SHA-512, and unpacks them. It runs no package manager and no install script,
# and brings in none of the front end's other packages. The CLI is then
# <new folder>/node_modules/@tauri-apps/cli/tauri.js, which needs Node.js.
set -euo pipefail

: "${NPM_REGISTRY:=https://registry.npmjs.org}"

fail() {
  echo "install-signer: $*" >&2
  exit 1
}

[ $# -eq 1 ] || fail "usage: install-signer.sh <new folder>"
into=$1
[ ! -e "$into" ] || fail "$into already exists; name a new folder"
lock="$(dirname "${BASH_SOURCE[0]}")/../../apps/desktop/pnpm-lock.yaml"

for name in cli cli-linux-x64-gnu; do
  # The package's entry in the lock's `packages:` part, `'<name>@<version>':`
  # with its digest on the next line.
  pinned=$(sed -n "/^  '@tauri-apps\/$name@[0-9.]*':\$/{
    n
    s/.*integrity: sha512-\([A-Za-z0-9+\/=]*\)}.*/\1/p
  }" "$lock")
  version=$(sed -n "s/^  '@tauri-apps\/$name@\([0-9.]*\)':\$/\1/p" "$lock" | sort -u)
  [ -n "$pinned" ] && [ -n "$version" ] && [ "$(wc -l <<<"$version")" -eq 1 ] && [ "$(wc -l <<<"$pinned")" -eq 1 ] \
    || fail "apps/desktop/pnpm-lock.yaml doesn't pin one version of @tauri-apps/$name with its SHA-512"
  package="$into/node_modules/@tauri-apps/$name"
  mkdir -p "$package"
  archive="$into/$name.tgz"
  curl --fail --silent --show-error --location --retry 3 --output "$archive" \
    "$NPM_REGISTRY/@tauri-apps/$name/-/$name-$version.tgz" \
    || fail "can't download @tauri-apps/$name $version from $NPM_REGISTRY"
  actual=$(openssl dgst -sha512 -binary "$archive" | openssl base64 -A)
  [ "$actual" = "$pinned" ] \
    || fail "@tauri-apps/$name $version isn't the package apps/desktop/pnpm-lock.yaml pins: its SHA-512 is $actual, not $pinned"
  tar -xzf "$archive" -C "$package" --strip-components 1
done
chmod +x "$into/node_modules/@tauri-apps/cli/tauri.js"
echo "Installed Tauri's CLI $version into $into."
