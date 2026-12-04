#!/usr/bin/env bash
# Build the universal macOS release bundle on the owner's Mac: the desktop
# app with the CLI inside it, ad-hoc signed, with the updater archive, its
# signature, the updater manifest, the Homebrew cask, and a build record
# (docs/operations/release.md).
#
# Needs macOS, the tools .tool-versions pins (scripts/bootstrap.sh), and both
# Rust targets (aarch64-apple-darwin and x86_64-apple-darwin). It signs the
# update with the owner's updater key: the private key from
# ORCNOTES_UPDATER_KEY_FILE (default ~/.orcnotes-release/updater.key) and its
# password from ORCNOTES_UPDATER_KEY_PASSWORD_FILE (default
# ~/.orcnotes-release/updater.key.password). Only Tauri's signer, run on the
# finished archive, gets them, the key as its file's path and the password in
# its environment, never the app's build; it never prints them. A
# TAURI_SIGNING_PRIVATE_KEY already in the shell is refused, so a stray key
# can't sign a release.
#
# A real release needs a clean tree and the public key the app embeds,
# packaging/updater/update-key.pub. RELEASE_DRY_RUN=1 builds a dry run
# instead (scripts/release/dry-run.sh), which may use a throwaway key and a
# changed tree, and which publish-release.sh refuses.
#
# It reads the network only to install the front end's locked packages, and
# publishes nothing: publish-release.sh and update-tap.sh publish what it
# writes to RELEASE_OUT.
set -euo pipefail

: "${RELEASE_APP_NAME:=Orc Notes}"
: "${RELEASE_CLI_PACKAGE:=orcnotes}"
: "${RELEASE_CLI_BIN:=orcnotes}"
: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"
: "${RELEASE_PUBLIC_KEY_FILE:=packaging/updater/update-key.pub}"
: "${RELEASE_OUT:=target/release-bundle}"
: "${ORCNOTES_UPDATER_KEY_FILE:=$HOME/.orcnotes-release/updater.key}"
: "${ORCNOTES_UPDATER_KEY_PASSWORD_FILE:=$HOME/.orcnotes-release/updater.key.password}"
: "${RELEASE_DRY_RUN:=}"
committed_public_key=packaging/updater/update-key.pub

fail() {
  echo "build-macos: $*" >&2
  exit 1
}

cd "$(git rev-parse --show-toplevel)"
root=$(pwd)

# The output folder is deleted and rebuilt, so it must be a folder under
# target/, never a path that could hold anything else.
case "$RELEASE_OUT" in
  target/?*) ;;
  *) fail "RELEASE_OUT is \"$RELEASE_OUT\"; it must be a folder under target/, such as target/release-bundle, because the build deletes it first" ;;
esac
case "$RELEASE_OUT" in
  *..*) fail "RELEASE_OUT is \"$RELEASE_OUT\"; it must not contain .." ;;
esac

# --- The updater's key: the owner's files, never a key in the shell. ---

[ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ] && [ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ] \
  || fail "TAURI_SIGNING_PRIVATE_KEY or its password is set in this shell; unset both (\`unset TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD\`) and name the key's file with ORCNOTES_UPDATER_KEY_FILE and ORCNOTES_UPDATER_KEY_PASSWORD_FILE instead"
[ -f "$ORCNOTES_UPDATER_KEY_FILE" ] && [ -r "$ORCNOTES_UPDATER_KEY_FILE" ] \
  || fail "the updater's private key $ORCNOTES_UPDATER_KEY_FILE doesn't exist or can't be read; restore it from the owner's backup, or set ORCNOTES_UPDATER_KEY_FILE to where it is (docs/operations/release.md#the-updaters-key)"
[ -f "$ORCNOTES_UPDATER_KEY_PASSWORD_FILE" ] && [ -r "$ORCNOTES_UPDATER_KEY_PASSWORD_FILE" ] \
  || fail "the updater key's password file $ORCNOTES_UPDATER_KEY_PASSWORD_FILE doesn't exist or can't be read; restore it from the owner's backup, or set ORCNOTES_UPDATER_KEY_PASSWORD_FILE to where it is (docs/operations/release.md#the-updaters-key)"

# Tauri builds from the app's folder, so the files' paths are made absolute.
absolute() {
  echo "$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
}
key_file=$(absolute "$ORCNOTES_UPDATER_KEY_FILE")
password_file=$(absolute "$ORCNOTES_UPDATER_KEY_PASSWORD_FILE")

# Only 1 asks for a dry run and only empty for a release: any other value
# would otherwise give a marked build.
case "$RELEASE_DRY_RUN" in
  "") dry_run=false ;;
  1) dry_run=true ;;
  *) fail "RELEASE_DRY_RUN is \"$RELEASE_DRY_RUN\"; set it to 1 for a dry run, or unset it (\`unset RELEASE_DRY_RUN\`) for a release" ;;
esac
if ! $dry_run; then
  # A real release signs with the key whose public half the app embeds, from
  # the committed tree only.
  [ -f "$committed_public_key" ] \
    || fail "$committed_public_key doesn't exist; the app embeds it, so a release can't be built without it"
  cmp -s "$RELEASE_PUBLIC_KEY_FILE" "$committed_public_key" \
    || fail "RELEASE_PUBLIC_KEY_FILE is $RELEASE_PUBLIC_KEY_FILE, not the key the app embeds, $committed_public_key; unset it for a release, or set RELEASE_DRY_RUN=1 for a dry run"
  [ -z "$(git status --porcelain)" ] \
    || fail "the working tree has uncommitted changes; a release is built only from a commit (\`git status\` lists them), or set RELEASE_DRY_RUN=1 for a dry run"
fi

# --- Preflight: refuse before building anything that couldn't ship. ---

# The workspace-delete track's release gate: no release carries a
# local-only delete (docs/operations/release.md). It names what's missing.
cargo run --quiet --locked -p release-tools -- release-gate >/dev/null || exit 1

[ "$(uname -s)" = Darwin ] || fail "the release builds only on macOS"
for cmd in cargo rustup pnpm lipo codesign shasum tar; do
  command -v "$cmd" >/dev/null || fail "\`$cmd\` isn't on PATH; run scripts/bootstrap.sh (Xcode Command Line Tools give lipo and codesign)"
done
installed_targets=$(rustup target list --installed)
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  grep -qx "$target" <<<"$installed_targets" \
    || fail "the Rust target $target isn't installed; run \`rustup target add aarch64-apple-darwin x86_64-apple-darwin\`"
done
[ -f "$RELEASE_PUBLIC_KEY_FILE" ] \
  || fail "the update public key $RELEASE_PUBLIC_KEY_FILE doesn't exist; the release checks the archive's signature against the key the app embeds"

app_dir=apps/desktop
tauri_dir=$app_dir/src-tauri
[ -f "$tauri_dir/tauri.conf.json" ] || fail "$tauri_dir/tauri.conf.json doesn't exist; the release needs the desktop app"
product_name=$(node -p "require('./$tauri_dir/tauri.conf.json').productName")
[ "$product_name" = "$RELEASE_APP_NAME" ] \
  || fail "the app's productName is \"$product_name\", not \"$RELEASE_APP_NAME\"; set RELEASE_APP_NAME or rename the app"
cargo metadata --no-deps --format-version 1 \
  | node -e '
      const [pkg, bin] = process.argv.slice(1);
      const meta = JSON.parse(require("fs").readFileSync(0, "utf8"));
      const found = meta.packages.find((p) => p.name === pkg);
      if (!found || !found.targets.some((t) => t.kind.includes("bin") && t.name === bin)) {
        console.error(`build-macos: the workspace has no package ${pkg} with a binary ${bin}; set RELEASE_CLI_PACKAGE and RELEASE_CLI_BIN`);
        process.exit(1);
      }
    ' "$RELEASE_CLI_PACKAGE" "$RELEASE_CLI_BIN"

version=$(cargo run --quiet --locked -p release-tools -- version)
echo "Building $RELEASE_APP_NAME $version"

rm -rf "$RELEASE_OUT"
mkdir -p "$RELEASE_OUT/sidecar"
out=$(cd "$RELEASE_OUT" && pwd)

# --- The CLI, for both architectures, as the app's sidecar. ---

for target in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --release --locked -p "$RELEASE_CLI_PACKAGE" --bin "$RELEASE_CLI_BIN" --target "$target"
done
# Tauri bundles an external binary named <name>-<target triple> as <name>.
# A universal build checks for each architecture's copy while it builds that
# slice, then bundles the universal one.
sidecar="$out/sidecar/$RELEASE_CLI_BIN"
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  cp "target/$target/release/$RELEASE_CLI_BIN" "$sidecar-$target"
done
lipo -create \
  "target/aarch64-apple-darwin/release/$RELEASE_CLI_BIN" \
  "target/x86_64-apple-darwin/release/$RELEASE_CLI_BIN" \
  -output "$sidecar-universal-apple-darwin"

# --- The app: universal, ad-hoc signed, with the updater archive. ---

# Release-only settings, merged over tauri.conf.json, so `tauri dev` never
# needs the sidecar. The ad-hoc identity ("-") signs the whole bundle, which
# Apple silicon needs to run it; it isn't a Developer ID. Tauri makes no
# updater artifacts: this script archives and signs the app itself below, so
# the signing key never reaches the app's build, which runs the front end's
# tools. The updater's public key and endpoint come from the same key file
# the signature check below uses.
node -e '
  const [out, sidecar, keyFile, repository] = process.argv.slice(1);
  const fs = require("fs");
  const config = {
    bundle: {
      createUpdaterArtifacts: false,
      externalBin: [sidecar],
      macOS: { signingIdentity: "-" },
    },
    plugins: {
      updater: {
        pubkey: fs.readFileSync(keyFile, "utf8").trim(),
        endpoints: [`https://github.com/${repository}/releases/latest/download/latest.json`],
      },
    },
  };
  fs.writeFileSync(`${out}/tauri.release.conf.json`, JSON.stringify(config, null, 2) + "\n");
' "$out" "$sidecar" "$RELEASE_PUBLIC_KEY_FILE" "$RELEASE_REPOSITORY"

(cd "$app_dir" && pnpm install --frozen-lockfile)
# Marks a real release's build: only a marked build may move the data folder
# from before the rename (apps/desktop/src-tauri/src/state.rs), so a bundle
# from a plain `tauri build` never moves real data. The mark comes from this
# script alone, wherever it runs, never from a CI variable, and never for a
# dry run, whose bundle can then never move real data, even if it's opened.
if $dry_run; then
  unset ORCNOTES_RELEASE_BUILD
else
  export ORCNOTES_RELEASE_BUILD=1
fi
(cd "$app_dir" && pnpm tauri build --ci --target universal-apple-darwin --bundles app --config "$out/tauri.release.conf.json")

bundle_dir=target/universal-apple-darwin/release/bundle/macos
app="$bundle_dir/$RELEASE_APP_NAME.app"
archive="$root/$bundle_dir/$RELEASE_APP_NAME.app.tar.gz"
[ -d "$app" ] || fail "the build made no $app"

# The updater's archive: the app at its top level, as the updater unpacks it,
# with no macOS metadata files. Then its signature, bound to this version:
# the signer reads the key from its file's path and the password only from
# its own environment, never a command line or output.
rm -f "$archive" "$archive.sig"
COPYFILE_DISABLE=1 tar -czf "$archive" -C "$bundle_dir" "$RELEASE_APP_NAME.app"
(
  cd "$app_dir"
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$(cat "$password_file") \
    pnpm tauri signer sign --private-key-path "$key_file" --app-version "$version" "$archive" >/dev/null
)
[ -f "$archive.sig" ] || fail "signing made no $archive.sig"

# --- Check what was built before anything is published. ---

cli_in_app="$app/Contents/MacOS/$RELEASE_CLI_BIN"
[ -x "$cli_in_app" ] || fail "the app has no CLI at $cli_in_app"
main_binary=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")
for binary in "$app/Contents/MacOS/$main_binary" "$cli_in_app"; do
  archs=$(lipo -archs "$binary")
  for arch in arm64 x86_64; do
    grep -qw "$arch" <<<"$archs" || fail "$binary isn't universal: it has only $archs"
  done
done
codesign --verify --deep --strict "$app" || fail "the app's ad-hoc signature doesn't verify; macOS would call it damaged"
reported=$("$cli_in_app" --version)
[ "$reported" = "$RELEASE_CLI_BIN $version" ] \
  || fail "the CLI in the app reports \"$reported\", not \"$RELEASE_CLI_BIN $version\""
cargo run --quiet --locked -p release-tools -- verify-signature \
  --public-key-file "$RELEASE_PUBLIC_KEY_FILE" --signature-file "$archive.sig" --file "$archive"

# --- The release's files. ---

asset="${RELEASE_APP_NAME// /.}_${version}_universal.app.tar.gz"
cp "$archive" "$out/$asset"
cp "$archive.sig" "$out/$asset.sig"
sha256=$(shasum -a 256 "$out/$asset" | awk '{ print $1 }')
(cd "$out" && shasum -a 256 "$asset" "$asset.sig" >SHA256SUMS)

notes=$(mktemp)
trap 'rm -f "$notes"' EXIT
printf '%s %s. See https://github.com/%s/releases/tag/v%s\n' \
  "$RELEASE_APP_NAME" "$version" "$RELEASE_REPOSITORY" "$version" >"$notes"
cargo run --quiet --locked -p release-tools -- manifest \
  --url "https://github.com/$RELEASE_REPOSITORY/releases/download/v$version/$asset" \
  --signature-file "$out/$asset.sig" \
  --notes-file "$notes" \
  --pub-date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >"$out/latest.json"
cargo run --quiet --locked -p release-tools -- cask \
  --template packaging/homebrew/orc-notes.rb.in --sha256 "$sha256" >"$out/orc-notes.rb"

# The build record publish-release.sh reads, and never uploads.
commit=$(git rev-parse HEAD)
clean=true
[ -z "$(git status --porcelain)" ] || clean=false
printf 'version=%s\ncommit=%s\nclean=%s\ndry_run=%s\n' "$version" "$commit" "$clean" "$dry_run" >"$out/build-info"

rm -rf "$out/sidecar" "$out/tauri.release.conf.json"
echo "Built $RELEASE_APP_NAME $version into ${out#"$root"/}:"
ls -l "$out"
