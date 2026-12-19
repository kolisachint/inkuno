#!/usr/bin/env bash
# Puts each app shot beside the prototype shot of the same name, for one look per screen.
#
#   tests/visual/parity/v6-pair.sh [light|dark]
#
# Reads  target/visual/v6/app/desktop/<theme>/<name>.png   (ui-check.sh --set v6)
#        target/visual/v6/proto/desktop/<theme>/<name>.png (proto-v6-shots.py)
# Writes target/visual/v6/pair/<theme>/<name>.png (app left, prototype right, half size)
#        target/visual/v6/pair/<theme>/index.html (all pairs on one page)
set -euo pipefail
cd "$(dirname "$0")/../../.."
theme="${1:-light}"
app="target/visual/v6/app/desktop/$theme"
proto="target/visual/v6/proto/desktop/$theme"
out="target/visual/v6/pair/$theme"
mkdir -p "$out"
{
  echo "<!doctype html><meta charset=utf-8><title>v6 pairs ($theme)</title>"
  echo "<style>body{font:14px system-ui;margin:20px}img{max-width:100%;border:1px solid #ccc}</style>"
  echo "<h1>App (left) and prototype (right), $theme</h1>"
} >"$out/index.html"
missing=0
for a in "$app"/*.png; do
  name="$(basename "$a" .png)"
  p="$proto/$name.png"
  if [[ ! -f "$p" ]]; then
    echo "no prototype shot for $name" >&2
    missing=1
    continue
  fi
  convert "$a" "$p" +append -resize 50% "$out/$name.png"
  echo "<h2>$name</h2><img src=\"$name.png\" alt=\"$name\">" >>"$out/index.html"
  echo "ok  $name -> $out/$name.png"
done
exit "$missing"
