#!/usr/bin/env bash
# Usage: ui-check.sh [--set v2|v6] [--theme light|dark|both] [--only NAME ...] [--list]
#
# --set v6: the v6 screens (home, notes, folder, address menu, focus, settings...), on the
# v6-vault fixture, in a 1280x800 window: the size of the v6 prototype's desktop window, so
# its PNGs pair with proto-v6-shots.py's by name. The default set is the v2 one below.
#
# Drives the real Inkuno desktop app on a virtual X screen (Xvfb) into many UI states, in the
# light theme (Light) and the dark theme (Dark), and screenshots each state.
#
# Env:
#   BIN     the app binary (default: <repo>/target/debug/inkuno). Never built here.
#   OUT     output root (default: the scratchpad's app/ folder); PNGs go to $OUT/<light|dark>/.
#
# Each state runs in a fresh temporary HOME and XDG_CONFIG_HOME (the app restores its layout from
# there), so no state leaks into the next. The user's configuration and vault are never touched.
# Linux only: Xvfb, xdotool, ImageMagick's import and convert. Software Vulkan (lavapipe) when
# installed. The window draws nothing until it gets input, so the mouse is nudged before a shot.
set -uo pipefail

root=$(cd "$(dirname "$0")/../../.." && pwd)
BIN=${BIN:-$root/target/debug/inkuno}
OUT=${OUT:-$root/target/visual/app}
FIXTURES=$root/tests/visual/fixtures
set_name=v2
W=1300
H=940
WIN_X=50
WIN_Y=20

theme_arg=both
list_only=0
only=()
while [ $# -gt 0 ]; do
  case $1 in
    --theme) theme_arg=$2; shift ;;
    --set) set_name=$2; shift ;;
    --list) list_only=1 ;;
    --only) shift; while [ $# -gt 0 ] && [[ $1 != --* ]]; do only+=("$1"); shift; continue; done; continue ;;
    -h|--help) sed -n '2,15p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
  shift
done

if [ "$set_name" = v6 ]; then
  W=1280
  H=800
  OUT=${OUT_V6:-$root/target/visual/v6/app/desktop}
fi

for tool in Xvfb xdotool import convert; do
  command -v "$tool" >/dev/null 2>&1 || { echo "missing tool: $tool" >&2; exit 1; }
done
[ -x "$BIN" ] || { echo "no binary at $BIN" >&2; exit 1; }

case $theme_arg in
  light) themes=(light) ;;
  dark) themes=(dark) ;;
  both) themes=(light dark) ;;
  *) echo "--theme takes light, dark or both" >&2; exit 2 ;;
esac

theme_value() { case $1 in light) echo "Light" ;; dark) echo "Dark" ;; esac; }

# ---------------------------------------------------------------------------------------------
# X server and app lifecycle
# ---------------------------------------------------------------------------------------------
xvfb_pid=""
app_pid=""
tmp_root=$(mktemp -d)
cleanup() {
  [ -n "$app_pid" ] && kill "$app_pid" 2>/dev/null
  [ -n "$xvfb_pid" ] && kill "$xvfb_pid" 2>/dev/null
  wait 2>/dev/null
  rm -rf "$tmp_root"
}
trap cleanup EXIT

start_xvfb() {
  local n=99
  while [ -e "/tmp/.X$n-lock" ] || [ -S "/tmp/.X11-unix/X$n" ]; do n=$((n + 1)); done
  export DISPLAY=:$n
  Xvfb "$DISPLAY" -screen 0 1400x1000x24 -nolisten tcp >"$tmp_root/xvfb.log" 2>&1 &
  xvfb_pid=$!
  for _ in $(seq 100); do
    xdotool getdisplaygeometry >/dev/null 2>&1 && return 0
    sleep 0.2
  done
  echo "Xvfb did not start; log: $tmp_root/xvfb.log" >&2
  exit 1
}

# Software Vulkan when the lavapipe driver is installed.
if [ -f /usr/share/vulkan/icd.d/lvp_icd.json ]; then
  export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
fi

# The window: found by its title, moved and sized as the visual check does.
wid=""
find_window() {
  wid=""
  for _ in $(seq 150); do
    wid=$(xdotool search --name Inkuno 2>/dev/null | tail -n 1 || true)
    [ -n "$wid" ] && return 0
    kill -0 "$app_pid" 2>/dev/null || return 1
    sleep 0.2
  done
  return 1
}

nudge() {
  xdotool mousemove 500 400; sleep 0.4
  xdotool mousemove 600 300; sleep 0.4
}

# Hover, then click: GPUI sets the hover state on a move, and a click alone can miss.
click_at() {
  xdotool mousemove "$1" "$2"; sleep 0.4
  xdotool click 1; sleep 0.6
}

right_click_at() {
  xdotool mousemove "$1" "$2"; sleep 0.4
  xdotool click 3; sleep 0.8
}

key() { xdotool key "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 -- "$1"; sleep 0.6; }

# Opens a note by name through the Find palette (Ctrl+P), as the visual check does.
open_note() {
  key ctrl+p; sleep 0.6
  typ "$1"; sleep 0.6
  key Return; sleep 1.5
}

# The note's H1 is a tall line, hit with or without a tab bar; a click there makes it the
# revealed line, so the lines below render (the same trick as the visual check).
settle_note() {
  key ctrl+Home
  xdotool mousemove 420 92; sleep 0.5
  xdotool click 1; sleep 0.8
}

# Writes the screenshot: the window's own rectangle, cropped from the root.
shot() {
  local file=$1 X Y WIDTH HEIGHT
  eval "$(xdotool getwindowgeometry --shell "$wid")"
  xdotool mousemove 1290 930; sleep 0.6
  import -window root "$tmp_root/full.png"
  mkdir -p "$(dirname "$file")"
  convert "$tmp_root/full.png" -crop "${WIDTH}x${HEIGHT}+${X}+${Y}" +repage "$file"
  # The crop must be the window size the states were designed for.
  [ "$WIDTH" = "$W" ] && [ "$HEIGHT" = "$H" ] || echo "  warning: window is ${WIDTH}x${HEIGHT}, expected ${W}x${H}" >&2
}

# Creates a fresh HOME for the state: the fixtures copied into the vault, the Projects folder,
# and the settings file with the theme. The app writes its own config at the welcome screen.
fresh_home() {
  local theme=$1 home=$tmp_root/home
  rm -rf "$tmp_root/home" "$tmp_root/config" "$tmp_root/run"
  mkdir -p "$home/Documents/Notes/Projects" "$tmp_root/config/inkuno" "$tmp_root/run"
  chmod 700 "$tmp_root/run"
  if [ "$set_name" = v6 ]; then
    # The v6 prototype's own notes (Projects/Week plan, Projects/Inkuno/Roadmap, Reading list...).
    cp -r "$FIXTURES"/v6-vault/. "$home/Documents/Notes/"
    find "$home/Documents/Notes" -name .keep -delete
    printf 'theme=%s\n' "$(theme_value "$theme")" >"$tmp_root/config/inkuno/settings"
    export HOME=$home XDG_CONFIG_HOME=$tmp_root/config XDG_RUNTIME_DIR=$tmp_root/run
    return 0
  fi
  cp "$FIXTURES"/*.md "$home/Documents/Notes/"
  printf '# Week plan\n\n- [ ] Draft the release notes\n- [ ] Review the parser tests\n- [x] Book the review room\n\nSee [[Roadmap]] and [[Projects/Alpha]].\n' >"$home/Documents/Notes/week-plan.md"
  printf '# Alpha\n\nFirst project: the editor rewrite.\n\n- Milestone one\n- Milestone two\n' >"$home/Documents/Notes/Projects/Alpha.md"
  printf '# Beta\n\nSecond project: the sync layer.\n\n- Spike the protocol\n' >"$home/Documents/Notes/Projects/Beta.md"
  printf 'theme=%s\n' "$(theme_value "$theme")" >"$tmp_root/config/inkuno/settings"
  export HOME=$home
  export XDG_CONFIG_HOME=$tmp_root/config
  export XDG_RUNTIME_DIR=$tmp_root/run
}

# Starts the app, waits for its window, sizes it, and gets past the welcome screen.
start_app() {
  "$BIN" >"$tmp_root/app.log" 2>&1 &
  app_pid=$!
  if ! find_window; then
    echo "  no Inkuno window; log: $tmp_root/app.log" >&2
    tail -n 20 "$tmp_root/app.log" >&2
    return 1
  fi
  nudge
  xdotool windowsize "$wid" "$W" "$H" windowmove "$wid" "$WIN_X" "$WIN_Y"; sleep 1
  nudge
  # First run: the welcome screen, its "Start in ~/Documents/Notes" button.
  click_at $((WIN_X + W / 2 + 31)) $((WIN_Y + H / 2 + 15))  # 731 505 in the 1300x940 window
  sleep 3
  nudge
  return 0
}

stop_app() {
  [ -n "$app_pid" ] && kill "$app_pid" 2>/dev/null
  wait "$app_pid" 2>/dev/null
  app_pid=""
}

# ---------------------------------------------------------------------------------------------
# The states. Each is a function that sets the app up; the screenshot is taken after it returns.
# The name is the prototype harness's, so the two sets of PNGs can be compared side by side.
# ---------------------------------------------------------------------------------------------
STATES=(
  01-default
  02-sidebar-hidden
  03-panel-outline
  04-panel-comments
  05-panel-versions
  06-panel-assistant
  07-panel-closed
  08-palette
  09-palette-commands
  10-slash-menu
  11-selection-toolbar
  12-context-menu-file
  13-context-menu-note
  14-settings
  14a-settings-editor
  14b-settings-files
  14c-settings-shortcuts
  14d-settings-about
  15-focus-mode
  16-split
  17-titlebar-hidden
  18-tabs-multiple
  19-empty-pane
  20-toast
  21-line-revealed
  22-home
  23-scratch-section
  24-tasks
  25-home-split
)

setup_01-default()        { open_note mixed; settle_note; key ctrl+b; }  # sidebar hidden at start: show it
setup_02-sidebar-hidden() { setup_01-default; key ctrl+b; }  # hide it again
setup_03-panel-outline()  { setup_01-default; key ctrl+alt+1; }
setup_04-panel-comments() { setup_01-default; key ctrl+alt+2; }
setup_05-panel-versions() { setup_01-default; key ctrl+alt+3; }
setup_06-panel-assistant() { setup_01-default; key ctrl+alt+4; }
setup_07-panel-closed()   { setup_01-default; key ctrl+alt+1; key ctrl+shift+o; }  # open, then close
setup_08-palette()        { setup_01-default; key ctrl+p; typ "week"; }
setup_09-palette-commands() { setup_01-default; key ctrl+p; typ ">"; }
setup_10-slash-menu()     { setup_01-default; key ctrl+End; key Return; key Return; typ "/"; }
setup_11-selection-toolbar() { setup_01-default; xdotool mousemove 300 300; sleep 0.4; xdotool click --repeat 2 --delay 80 1; sleep 0.8; }
setup_12-context-menu-file() { setup_01-default; right_click_at 120 300; }
setup_13-context-menu-note() { setup_01-default; right_click_at 500 500; }
setup_14-settings()       { setup_01-default; key ctrl+comma; sleep 1; }  # settings page nav: screen coordinates = window + (50,20)
setup_14a-settings-editor()    { setup_14-settings; click_at 328 136; sleep 1; }
setup_14b-settings-files()     { setup_14-settings; click_at 328 170; sleep 1; }
setup_14c-settings-shortcuts() { setup_14-settings; click_at 328 206; sleep 1; }  # the Shortcuts nav row (4th)
setup_14d-settings-about()     { setup_14-settings; click_at 328 242; sleep 1; }
setup_15-focus-mode()     { setup_01-default; key F9; }
setup_16-split()          { setup_01-default; key ctrl+backslash; typ "week-plan"; key Return; sleep 1; }
setup_17-titlebar-hidden() { setup_01-default; key ctrl+shift+s; }
setup_18-tabs-multiple()  { setup_01-default; open_note week-plan; open_note Alpha; }
setup_19-empty-pane()     { setup_01-default; key ctrl+backslash; key Escape; }
setup_20-toast()          { setup_01-default; key ctrl+alt+s; sleep 0.5; key Return; sleep 0.4; }
setup_21-line-revealed()  { setup_01-default; key ctrl+Home; key Down; key Down; key Down; key Down; }
# Home, a tab of its own (the palette's Home command): an empty note has no Home over it.
setup_22-home()          { setup_01-default; key ctrl+p; typ ">Home"; key Return; sleep 1; }
setup_24-tasks()         { setup_01-default; key ctrl+p; typ ">Tasks"; key Return; sleep 1; }  # the Tasks tab
setup_25-home-split()    { setup_01-default; key ctrl+backslash; sleep 1; click_at 150 72; sleep 1; click_at 150 72; sleep 1; }  # the sidebar Home row, in the split pane (a first click focuses the pane)
setup_23-scratch-section() { setup_01-default; key ctrl+n; sleep 1; typ "Quick idea: try the outline in focus mode"; sleep 3; }  # a scratch note with text is listed in the sidebar section

# The v6 screens: the names are the prototype's (inkunoProto.shot("desktop", NAME)), see
# docs/design/prototype/SYNC.md. The window opens on Home; Ctrl+B shows the sidebar.
STATES_V6=(
  home note notes folder tasks palette addrmenu focus peek
  settings-appearance settings-editor settings-files menu-folder menu-note
)
v6_start()              { key ctrl+b; sleep 0.5; }
setup_home()            { v6_start; }
setup_note()            { v6_start; open_note Roadmap; settle_note; }
setup_notes()           { v6_start; click_at "${NAV_NOTES_X:-110}" "${NAV_NOTES_Y:-102}"; xdotool mousemove 1200 700; sleep 1; }
setup_folder()          { setup_notes; folder_row_click; }
setup_tasks()           { v6_start; key ctrl+p; typ "Tasks"; key Return; sleep 1; }
setup_palette()         { v6_start; key ctrl+l; sleep 0.6; }
setup_addrmenu()        { setup_note; addr_click; }
setup_focus()           { setup_note; key ctrl+period; sleep 0.6; }
setup_peek()            { setup_focus; for dy in 60 40 24 12 6 3; do xdotool mousemove 700 $((WIN_Y + dy)); sleep 0.2; done; sleep 1; }  # up to the top edge, as a hand does
setup_settings-appearance() { v6_start; key ctrl+comma; sleep 2; }
setup_settings-editor() { setup_settings-appearance; click_at "${SET_EDITOR_X:-328}" "${SET_EDITOR_Y:-136}"; sleep 2; }
setup_settings-files()  { setup_settings-appearance; click_at "${SET_FILES_X:-328}" "${SET_FILES_Y:-170}"; sleep 2; }
setup_menu-folder()     { v6_start; right_click_at "${TREE_X:-110}" "${TREE_PROJECTS_Y:-295}"; }
setup_menu-note()       { v6_start; right_click_at "${TREE_X:-110}" "${TREE_NOTE_Y:-324}"; }
# Points on the screen (window at WIN_X, WIN_Y) that the v6 states click; tuned on the 1280x800 window.
folder_row_click()      { click_at "${FOLDER_ROW_X:-510}" "${FOLDER_ROW_Y:-394}"; sleep 1; }
addr_click()            { click_at "${ADDR_X:-420}" "${ADDR_Y:-40}"; sleep 1; }

run_state() {
  local theme=$1 name=$2
  local file="$OUT/$theme/$name.png"
  fresh_home "$theme"
  start_app || { echo "FAILED start  $theme $name"; stop_app; return 1; }
  "setup_$name" || true
  shot "$file"
  stop_app
  echo "ok  $theme $name -> $file"
}

if [ "$list_only" = 1 ]; then
  if [ "$set_name" = v6 ]; then printf '%s\n' "${STATES_V6[@]}"; else printf '%s\n' "${STATES[@]}"; fi
  exit 0
fi
start_xvfb
for theme in "${themes[@]}"; do
  if [ ${#only[@]} -gt 0 ]; then
    list=("${only[@]}")
  elif [ "$set_name" = v6 ]; then
    list=("${STATES_V6[@]}")
  else
    list=("${STATES[@]}")
  fi
  for name in "${list[@]}"; do
    run_state "$theme" "$name"
  done
done
