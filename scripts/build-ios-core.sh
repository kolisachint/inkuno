#!/usr/bin/env bash
# Usage: scripts/build-ios-core.sh [debug|release] [--device-only|--sim-only]   (default: debug, both)
#
# Builds the editor core (crates/inkuno-ffi) for the iPhone and the iPhone simulator, generates the
# Swift bindings into the package ios/Packages/InkunoMarkdown and packs the libraries into
# ios/Frameworks/InkunoCore.xcframework. A single-slice
# build (--sim-only in CI, --device-only in the signed release) skips the other target: each job links
# only the slice it runs. Outputs:
#   ios/Packages/InkunoMarkdown/Sources/InkunoCore/InkunoCore.swift   the Swift API (module InkunoCore)
#   ios/Packages/InkunoMarkdown/Sources/InkunoCoreFFI/include/        its C layer (module InkunoCoreFFI)
#   ios/Frameworks/InkunoCore.xcframework                             the code, with no headers: the
#     package defines the C module, and a second definition would clash
# The bindings are checked in (other apps take the package by tag) and CI checks that they match the
# core (scripts/ios-bindings.sh check). Run it on macOS with Xcode installed. These outputs are
# generated: never edit them by hand.
set -euo pipefail
cd "$(dirname "$0")/.."

profile=debug
slices=all
for arg in "$@"; do
    case "$arg" in
    debug | release) profile=$arg ;;
    --device-only) slices=device ;;
    --sim-only) slices=sim ;;
    *)
        echo "usage: scripts/build-ios-core.sh [debug|release] [--device-only|--sim-only]" >&2
        exit 2
        ;;
    esac
done

# xcode-select points at the Command Line Tools on the build machine: use the full Xcode.
if [ -z "${DEVELOPER_DIR:-}" ] && [ -d /Applications/Xcode.app/Contents/Developer ]; then
    export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
fi
export IPHONEOS_DEPLOYMENT_TARGET=17.0

# An empty build_flag passes no argument (bash 3.2, the one macOS ships, rejects "${array[@]}" when empty).
build_flag=
profile_dir=debug
if [ "$profile" = release ]; then
    build_flag=--release
    profile_dir=release
fi

device=aarch64-apple-ios
simulator=aarch64-apple-ios-sim
targets=()
case "$slices" in
all) targets=("$device" "$simulator") ;;
device) targets=("$device") ;;
sim) targets=("$simulator") ;;
esac
for target in "${targets[@]}"; do
    cargo build -p inkuno-ffi --locked --lib --target "$target" ${build_flag:+"$build_flag"}
done

# The bindings are generated from the simulator library when it is built, else the device one: both
# carry the same metadata.
bindings_target=$simulator
if [ "$slices" = device ]; then
    bindings_target=$device
fi
work=target/ios-core
bindings="$work/bindings"
rm -rf "$bindings"
scripts/ios-bindings.sh generate "target/$bindings_target/$profile_dir/libinkuno_ffi.a" "$bindings"
scripts/ios-bindings.sh install "$bindings"

# Only this path is replaced; the framework is rebuilt from scratch.
xcframework=ios/Frameworks/InkunoCore.xcframework
rm -rf "$xcframework"
mkdir -p ios/Frameworks
xcframework_args=()
for target in "${targets[@]}"; do
    xcframework_args+=(-library "target/$target/$profile_dir/libinkuno_ffi.a")
done
xcodebuild -create-xcframework "${xcframework_args[@]}" -output "$xcframework"

echo "built $xcframework ($slices) and the Swift bindings in ios/Packages/InkunoMarkdown ($profile)"
