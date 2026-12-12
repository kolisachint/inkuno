#!/usr/bin/env bash
# Usage: scripts/bundle-macos.sh <binary> <version> <output.dmg>
#
# Wraps the binary in Inkuno.app, signs it "ad hoc" (no Apple Developer account, so no
# notarization: see docs/user/src/install.md for opening it the first time), then puts it in a .dmg
# with a shortcut to Applications. Run it on macOS.
set -euo pipefail
cd "$(dirname "$0")/.."

bin=${1:?usage: scripts/bundle-macos.sh <binary> <version> <output.dmg>}
ver=${2:?}
out=${3:?}

stage=$(mktemp -d)
icon_out=$(mktemp -d)
trap 'rm -rf "$stage" "$icon_out"' EXIT
app="$stage/Inkuno.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
install -m755 "$bin" "$app/MacOS/inkuno"
# App icon source is packaging/macos/Inkuno.iconset (from the brand kit, macos/Inkuno.iconset).
# Regenerate Inkuno.icns on macOS after touching the iconset:
#   iconutil -c icns packaging/macos/Inkuno.iconset -o packaging/macos/Inkuno.icns
# macOS 11 to 15 read this .icns (CFBundleIconFile): the light icon only, whatever the theme.
cp packaging/macos/Inkuno.icns "$app/Resources/Inkuno.icns"
# macOS 26 and later read Assets.car (CFBundleIconName), which follows the system's icon look:
# light, dark, clear or tinted. It is compiled from packaging/macos/Inkuno.icon, the Icon Composer
# file (colours in icon.json, layers drawn by scripts/render-app-icons.py). It needs Xcode 26 or
# later; with an older Xcode the app ships with the .icns alone, unless INKUNO_REQUIRE_ASSETS_CAR=1
# (CI and releases) makes that an error.
assets_car=false
if xcrun actool packaging/macos/Inkuno.icon --compile "$icon_out" \
    --output-format human-readable-text --notices --warnings --errors \
    --output-partial-info-plist "$icon_out/partial.plist" \
    --app-icon Inkuno --include-all-app-icons \
    --enable-on-demand-resources NO --development-region en \
    --target-device mac --minimum-deployment-target 26.0 --platform macosx \
    && [ -s "$icon_out/Assets.car" ]; then
    cp "$icon_out/Assets.car" "$app/Resources/Assets.car"
    assets_car=true
elif [ "${INKUNO_REQUIRE_ASSETS_CAR:-0}" = 1 ]; then
    echo "error: actool could not compile packaging/macos/Inkuno.icon (Xcode 26 or later needed)" >&2
    exit 1
else
    echo "warning: no Assets.car (needs Xcode 26+): macOS 26 shows the light icon only" >&2
fi
# The user guide, readable without the binary: the same pages `inkuno guide` prints
# (docs/user/src), with the screenshots (docs/assets). No binary blobs are stored:
# they are copied from the sources at bundle time.
mkdir -p "$app/Resources/Guide/img"
cp docs/user/src/*.md "$app/Resources/Guide/"
cp docs/assets/screenshot-*.png "$app/Resources/Guide/img/"
# Guide pages (e.g. agents.md) also reference SVGs: the diagrams under
# docs/user/src/img/ plus brand SVGs under docs/assets.
cp docs/user/src/img/*.svg "$app/Resources/Guide/img/"
cp docs/assets/*.svg "$app/Resources/Guide/img/"
sed "s/@VERSION@/$ver/g" packaging/macos/Info.plist >"$app/Info.plist"
if [ "$assets_car" = true ]; then
    /usr/libexec/PlistBuddy -c "Add :CFBundleIconName string Inkuno" "$app/Info.plist"
fi
plutil -lint "$app/Info.plist" >/dev/null
codesign --force --sign - "$stage/Inkuno.app"
ln -s /Applications "$stage/Applications"

mkdir -p "$(dirname "$out")"
# hdiutil sometimes fails at random ("Resource busy") on the runners: three tries.
for try in 1 2 3; do
    hdiutil create -volname Inkuno -srcfolder "$stage" -ov -format UDZO "$out" >/dev/null && break
    [ "$try" = 3 ] && exit 1
    sleep 5
done
echo "bundled $out"
