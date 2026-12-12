#!/usr/bin/env bash
# Usage: scripts/package-ios-ipa.sh OUT_DIR
#
# Builds the iPhone app for devices in Release, unsigned, and packs it as OUT_DIR/inkuno-ios-unsigned.ipa.
# An unsigned .ipa does not install by itself: a sideloading tool (Sideloadly, AltStore, SideStore) signs it
# with your Apple ID on the way to the iPhone. A free Apple ID gives a 7-day signature. No team id, no
# certificate and no provisioning profile are needed here, so CI can build it on every run.
# Run on macOS with Xcode and xcodegen. BUILD_NUMBER (optional) sets CURRENT_PROJECT_VERSION.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ $# -ne 1 ]; then
    echo "usage: scripts/package-ios-ipa.sh OUT_DIR" >&2
    exit 2
fi
out=$1

# xcode-select may point at the Command Line Tools: use the full Xcode.
if [ -z "${DEVELOPER_DIR:-}" ] && [ -d /Applications/Xcode.app/Contents/Developer ]; then
    export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
fi

mkdir -p "$out"
out_abs=$(cd "$out" && pwd)

scripts/build-ios-core.sh release --device-only
(cd ios && xcodegen generate)

derived=ios/build/Device
xcodebuild -quiet -project ios/Inkuno.xcodeproj -scheme Inkuno -configuration Release \
    -sdk iphoneos -destination 'generic/platform=iOS' \
    -derivedDataPath "$derived" \
    COMPILER_INDEX_STORE_ENABLE=NO \
    CURRENT_PROJECT_VERSION="${BUILD_NUMBER:-1}" \
    CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO CODE_SIGN_IDENTITY="" DEVELOPMENT_TEAM="" \
    build

built="$derived/Build/Products/Release-iphoneos/Inkuno.app"
if [ ! -x "$built/Inkuno" ]; then
    echo "package-ios-ipa: no app at $built" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/Payload"
cp -R "$built" "$work/Payload/"
ipa="$out_abs/inkuno-ios-unsigned.ipa"
rm -f "$ipa"
(cd "$work" && zip -qry "$ipa" Payload)
echo "$out/inkuno-ios-unsigned.ipa"
