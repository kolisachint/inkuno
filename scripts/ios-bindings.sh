#!/usr/bin/env bash
# The Swift bindings of the Rust core, checked in to the package ios/Packages/InkunoMarkdown so that
# other apps can take it by tag (see the package's Package.swift).
#
#   scripts/ios-bindings.sh install DIR   copy the bindings that uniffi-bindgen wrote in DIR into the package
#   scripts/ios-bindings.sh check         generate them from the host build of crates/inkuno-ffi and fail
#                                         when the package's copy differs (run by CI on Linux)
set -euo pipefail
cd "$(dirname "$0")/.."

package=ios/Packages/InkunoMarkdown/Sources
install_from() {
    install -m644 "$1/InkunoCore.swift" "$package/InkunoCore/InkunoCore.swift"
    install -m644 "$1/InkunoCoreFFI.h" "$package/InkunoCoreFFI/include/InkunoCoreFFI.h"
    # Named module.modulemap so that SwiftPM and Clang find it in the include folder.
    install -m644 "$1/InkunoCoreFFI.modulemap" "$package/InkunoCoreFFI/include/module.modulemap"
}

generate() {
    # --no-format: the output must not depend on a formatter being installed.
    cargo run -p inkuno-ffi --features bindgen --bin uniffi-bindgen --locked -- \
        generate --language swift --no-format --out-dir "$2" \
        --config crates/inkuno-ffi/uniffi.toml "$1"
}

case "${1:-}" in
install)
    install_from "$2"
    ;;
generate)
    # generate LIBRARY DIR: used by scripts/build-ios-core.sh.
    generate "$2" "$3"
    ;;
check)
    cargo build -p inkuno-ffi --locked --lib
    out=$(mktemp -d)
    generate target/debug/libinkuno_ffi.a "$out"
    install_from "$out"
    if ! git diff --exit-code -- "$package/InkunoCore" "$package/InkunoCoreFFI"; then
        echo "error: the Swift bindings in $package are out of date: run scripts/ios-bindings.sh check and commit them." >&2
        exit 1
    fi
    echo "the Swift bindings match crates/inkuno-ffi"
    ;;
*)
    echo "usage: scripts/ios-bindings.sh install DIR | generate LIBRARY DIR | check" >&2
    exit 2
    ;;
esac
