#!/usr/bin/env bash
# Runs the InkunoUITests walk on the iPhone 17 Pro simulator and copies its screenshots to one folder.
#
# Usage: [INKUNO_SIM="iPhone 17"] ios/InkunoUITests/export-screenshots.sh [output-dir]     (default: /tmp/inkuno-ios/shots)
# INKUNO_SIM overrides the simulator name (default: iPhone 17 Pro).
#
# The result bundle is kept at ios/build/InkunoUITests.xcresult. The screenshots are named after the
# attachments in the walk: 00-onboarding-light.png, 01-home-light.png, ... The export runs even when
# the tests fail, so the screens that were reached can be looked at; the exit status is the test's.
set -euo pipefail

ios_dir="$(cd "$(dirname "$0")/.." && pwd)"
out_dir="${1:-/tmp/inkuno-ios/shots}"
sim="${INKUNO_SIM:-iPhone 17 Pro}"
bundle="$ios_dir/build/InkunoUITests.xcresult"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"

cd "$ios_dir"
rm -rf "$bundle"
mkdir -p "$ios_dir/build"

status=0
xcodegen generate >/dev/null
xcodebuild -project Inkuno.xcodeproj -scheme Inkuno -derivedDataPath DerivedData \
    -destination "platform=iOS Simulator,name=$sim" \
    -only-testing:InkunoUITests -resultBundlePath "$bundle" \
    CODE_SIGNING_ALLOWED=NO test || status=$?

export_dir="$(mktemp -d)"
xcrun xcresulttool export attachments --path "$bundle" --output-path "$export_dir" >/dev/null

python3 "$ios_dir/../scripts/copy-ui-screenshots.py" "$export_dir" "$out_dir"

rm -rf "$export_dir"
exit "$status"
