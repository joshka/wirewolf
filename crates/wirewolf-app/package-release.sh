#!/bin/bash
# Builds the Mac app that people download: a universal .dmg, signed with the self-signed release
# certificate. docs/releasing-the-app.md says how to release it and why the certificate matters.
#
#   crates/wirewolf-app/package-release.sh [identity]
#
# `identity` replaces the release certificate. `-` tries the packaging without one.
set -euo pipefail

identity="${1:-qwertty-term release signing}"
target=universal-apple-darwin
tauri=3.0.0-alpha.5

cd "$(dirname "$0")"
root="$(cd ../.. && pwd)"
target_dir="${CARGO_TARGET_DIR:-$root/target}"
bundle="$target_dir/$target/release/bundle"

if [ "$(cargo tauri --version 2>/dev/null)" != "tauri-cli $tauri" ]; then
  echo "This needs the same Tauri CLI as CI: cargo install tauri-cli --version $tauri --locked" >&2
  exit 1
fi
# Checked before the build, which takes minutes.
if [ "$identity" != - ] && [[ "$(security find-identity -p codesigning)" != *"\"$identity\""* ]]; then
  echo "There is no \"$identity\" certificate in the keychain. See docs/releasing-the-app.md." >&2
  exit 1
fi

if grep -q '^version https://git-lfs' icons/*; then
  echo "The icons are Git LFS pointers. Run git lfs pull first." >&2
  exit 1
fi

# Panic messages have the paths of the source files. Leave this Mac's home directory out of them.
export RUSTFLAGS="--remap-path-prefix=$HOME=/home"
cargo tauri build --ci --no-bundle --target "$target" -- --locked
APPLE_SIGNING_IDENTITY="$identity" cargo tauri bundle --ci --bundles app --target "$target"

app="$bundle/macos/Wirewolf.app"
version="$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")"

codesign --verify --deep --strict "$app"
requirement="$(codesign -d -r- "$app" 2>/dev/null)"
if [ "$identity" != - ] && [[ "$requirement" != *'certificate leaf = H"'* ]]; then
  # An ad hoc signature has no certificate, and Homebrew would then drop the user's approval.
  echo "$app isn't signed with a certificate." >&2
  exit 1
fi
archs="$(lipo -archs "$app/Contents/MacOS/wirewolf-app")"
if [[ "$archs" != *arm64* || "$archs" != *x86_64* ]]; then
  echo "The app should be for arm64 and x86_64, not $archs." >&2
  exit 1
fi
if grep -qF "$HOME" "$app/Contents/MacOS/wirewolf-app"; then
  echo "The app contains the path $HOME." >&2
  exit 1
fi

# Tauri can make the .dmg too, but it mounts a draft where Finder shows it, and fails if anything has
# that open.
dmg="$bundle/dmg/Wirewolf_${version}_universal.dmg"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/Wirewolf.app"
ln -s /Applications "$stage/Applications"
mkdir -p "$bundle/dmg"
hdiutil create -quiet -ov -volname Wirewolf -fs HFS+ -format UDZO -srcfolder "$stage" "$dmg"

cd "$bundle/dmg"
shasum -a 256 "$(basename "$dmg")" | tee "$dmg.sha256"
