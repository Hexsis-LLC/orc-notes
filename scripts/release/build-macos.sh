#!/usr/bin/env bash
# Build the universal macOS release bundle: the desktop app with the CLI
# inside it, ad-hoc signed, the updater's archive of it, the Homebrew cask,
# and a build record (docs/operations/release.md). The release workflow runs
# it on GitHub's macOS runner, and it runs by hand on a Mac.
#
# Needs macOS, the tools .tool-versions pins (scripts/bootstrap.sh), and both
# Rust targets (aarch64-apple-darwin and x86_64-apple-darwin). It signs no
# update and never needs the updater's key: scripts/release/sign-updates.sh
# signs the archive afterwards, so the key is never near the app's build,
# which runs its dependencies' code.
#
# A real release needs a clean tree and the public key the app embeds,
# packaging/updater/update-key.pub. RELEASE_DRY_RUN=1 builds a dry run
# instead (scripts/release/dry-run.sh), which may embed a throwaway key and
# come from a changed tree, and which publish-macos.sh refuses.
#
# It reads the network only to install the locked Cargo and pnpm packages,
# and publishes nothing: publish-macos.sh attaches what it and sign-updates.sh
# write to RELEASE_OUT.
set -euo pipefail

: "${RELEASE_APP_NAME:=Orc Notes}"
: "${RELEASE_CLI_PACKAGE:=orcnotes}"
: "${RELEASE_CLI_BIN:=orcnotes}"
: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"
: "${RELEASE_PUBLIC_KEY_FILE:=packaging/updater/update-key.pub}"
: "${RELEASE_OUT:=target/release-bundle}"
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

# The app's build runs its dependencies' code, so no key may be in reach.
for name in TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD ORCNOTES_UPDATER_KEY ORCNOTES_UPDATER_KEY_PASSWORD; do
  [ -z "${!name:-}" ] \
    || fail "$name is set in this shell, and the build must never see the updater's key; run \`unset $name\`, then run this again. scripts/release/sign-updates.sh signs the update after the build"
done

# Only 1 asks for a dry run and only empty for a release: any other value
# would otherwise give a marked build.
case "$RELEASE_DRY_RUN" in
  "") dry_run=false ;;
  1) dry_run=true ;;
  *) fail "RELEASE_DRY_RUN is \"$RELEASE_DRY_RUN\"; set it to 1 for a dry run, or unset it (\`unset RELEASE_DRY_RUN\`) for a release" ;;
esac
if ! $dry_run; then
  # A real release embeds the committed public key, whose private half signs
  # each update, and comes from the committed tree only.
  [ -f "$committed_public_key" ] \
    || fail "$committed_public_key doesn't exist; the app embeds it, so a release can't be built without it"
  cmp -s "$RELEASE_PUBLIC_KEY_FILE" "$committed_public_key" \
    || fail "RELEASE_PUBLIC_KEY_FILE is $RELEASE_PUBLIC_KEY_FILE, not the key the app embeds, $committed_public_key; unset it for a release, or set RELEASE_DRY_RUN=1 for a dry run"
  [ -z "$(git status --porcelain)" ] \
    || fail "the working tree has uncommitted changes; a release is built only from a commit (\`git status\` lists them), or set RELEASE_DRY_RUN=1 for a dry run"
fi

# --- Preflight: refuse before building anything that couldn't ship. ---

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
  || fail "the update public key $RELEASE_PUBLIC_KEY_FILE doesn't exist; the app embeds it, to check each update's signature"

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
# updater artifacts: this script archives the app itself below, and
# sign-updates.sh signs the archive, so the signing key never reaches the app's
# build. The updater's public key and endpoint come from the same key file
# sign-updates.sh checks the signature with.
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
# with no macOS metadata files.
rm -f "$archive"
COPYFILE_DISABLE=1 tar -czf "$archive" -C "$bundle_dir" "$RELEASE_APP_NAME.app"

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

# --- The release's files. ---

asset="${RELEASE_APP_NAME// /.}_${version}_universal.app.tar.gz"
cp "$archive" "$out/$asset"
sha256=$(shasum -a 256 "$out/$asset" | awk '{ print $1 }')
cargo run --quiet --locked -p release-tools -- cask \
  --template packaging/homebrew/orc-notes.rb.in --sha256 "$sha256" >"$out/orc-notes.rb"

# The build record sign-updates.sh and publish-macos.sh read, and nothing
# attaches to the release.
commit=$(git rev-parse HEAD)
clean=true
[ -z "$(git status --porcelain)" ] || clean=false
printf 'platform=macos-universal\nversion=%s\ncommit=%s\nclean=%s\ndry_run=%s\n' \
  "$version" "$commit" "$clean" "$dry_run" >"$out/build-info"

rm -rf "$out/sidecar" "$out/tauri.release.conf.json"
echo "Built $RELEASE_APP_NAME $version into ${out#"$root"/}:"
ls -l "$out"
echo "The update isn't signed yet: run \`scripts/release/sign-updates.sh ${out#"$root"/}\`."
