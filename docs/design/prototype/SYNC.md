# Prototype and app sync

We often draw a change in the HTML prototype first and then build it in the app, or build it in the app and then
draw it in the prototype. This page makes that loop quick: one checklist, one map from each prototype change to
the code, and one name for each screen, shared by the prototype and the app screenshots.

The newest prototype is `inkuno-v6.4.html`. Keep the older ones: each new version links back to the one before it
("Open v6.3").

## Rules

- The prototype is the source for the look. The app code is the source for features the prototype does not draw
  (fonts, line numbers, the scratch folder, config files and the like). When they differ, fix the side that is
  wrong, and say which side won in the prototype's Changes table.
- A feature that the app cannot do yet stays in the prototype only under a "Not in the app yet" heading.
- Each screen has one name. The prototype's `shot(name)` hook, the app's `ui-check.sh --set v6` state and the
  iPhone UI walk use that same name.

## The loop

1. Copy the newest prototype to a new version (`inkuno-v6.5.html`), change the labels (title, brand, frame
   labels, the Version row in iPhone Settings, the Changes tab name) and add an "Open v6.4" link.
2. Read the Changes table of the version you build. For each row, find its line in the map below, or add one.
3. Build it. Add an end-to-end test in `crates/inkuno/src/shell/tests/` (the navigation tests in `navigation.rs`
   show the pattern) and a help row in `shell/keymap.rs` for a new action, then run `make docs`.
4. Take both sets of screenshots and put them side by side (commands below). Look at each pair, light and dark.
5. Fix the app or the prototype, then shoot again. Write each difference you keep in "Known differences".
6. iPhone: the prototype shots are taken here; the app is checked on a Mac (steps below).

## Commands

All from the repository root, on Linux with Xvfb, xdotool and ImageMagick. The prototype is opened in the
WebKitGTK that the system has (a python3 that imports `gi`, with WebKit2 4.1; on Ubuntu that is the system
python, here `python3.12`); no browser download is needed.

```
cargo build -p inkuno
tests/visual/parity/ui-check.sh --set v6 --theme both          # the app: target/visual/v6/app/desktop/<theme>/
xvfb-run -a -s "-screen 0 1700x1100x24" \
  python3 tests/visual/parity/proto-v6-shots.py --theme both   # the prototype: target/visual/v6/proto/<app>/<theme>/
tests/visual/parity/v6-pair.sh light                           # pairs: target/visual/v6/pair/light/index.html
tests/visual/parity/v6-pair.sh dark
```

- One screen only: `ui-check.sh --set v6 --only folder` and `proto-v6-shots.py --only folder`.
- The list of names: `ui-check.sh --set v6 --list` and `proto-v6-shots.py --list`.
- iPhone prototype shots: `proto-v6-shots.py --app iphone`.
- In a browser console on the prototype: `inkunoProto.shot("desktop", "folder")`. An unknown name returns the
  list.
- The app states click fixed points on a 1280x800 window. When a layout moves, set the point with an
  environment variable (`NAV_NOTES_X/Y`, `FOLDER_ROW_X/Y`, `ADDR_X/Y`, `TREE_X`, `TREE_PROJECTS_Y`, `TREE_NOTE_Y`,
  `SET_EDITOR_X/Y`, `SET_FILES_X/Y`) and then change the default in `ui-check.sh`.
- The app opens the vault in `tests/visual/fixtures/v6-vault`, which holds the prototype's notes.

Checks before a pull request:

```
cargo fmt --all -- --check; echo $?
cargo clippy --workspace --all-targets
cargo test --workspace
make docs            # after a new action or key
```

## iPhone on a Mac

```
scripts/build-ios-core.sh debug --sim-only
cd ios && xcodegen generate && open Inkuno.xcodeproj
```

Run on the iPhone 17 Pro simulator (⌘R); ⌘U runs the tests, `NavigatorTests` among them. The UI walk uses the
vault in `ios/InkunoUITests/Fixtures/vault` and saves its screens with `ios/InkunoUITests/export-screenshots.sh`
(`INKUNO_SIM="iPhone 17"` picks another simulator). On a Mac without WebKitGTK, take the prototype shots in a
browser: click the iPhone view, call `inkunoProto.theme('Light')` and `inkunoProto.shot('iphone', NAME)`, and
screenshot `#inkIp`.
Compare them with the iPhone prototype shots (`proto-v6-shots.py --app iphone`).

## Screen names

| Name | Prototype (desktop) | App state (`ui-check.sh --set v6`) |
|---|---|---|
| home | Home tab | window opens on Home, sidebar shown |
| note | Roadmap open | Roadmap opened from the palette |
| notes | Notes page | sidebar row Notes |
| folder | Projects folder page | Notes page, then the Projects row |
| tasks | Tasks tab | palette, "Tasks" |
| palette | Search or go to (Ctrl+L) | Ctrl+L |
| addrmenu | path menu under the address | Roadmap, then the folder in the address |
| focus | focus mode | Roadmap, then Ctrl+. |
| peek | the band slid in over the note | focus, then the pointer at the top edge |
| settings-appearance | Settings, Appearance | Ctrl+, |
| settings-editor | Settings, Editor | Settings, then Editor |
| settings-files | Settings, Files | Settings, then Files |
| menu-folder | right click on Projects in the tree | the same |
| menu-note | right click on Ideas in the tree | the same |

iPhone names: home, notes, folder, note, tasks, search. The iPhone UI walk
(`ios/InkunoUITests/export-screenshots.sh`) is the app side.

## Map: prototype change to code

Desktop numbers are the rows of the v6.2 Changes table.

| # | Change | Desktop code | Test |
|---|---|---|---|
| 1 | One line: the open tab is the address | `shell/history.rs` (`render_addr`), `shell/tabs.rs` | `tests/tabs.rs`, `tests/navigation.rs` |
| 2 | Folder in the address opens the path menu | `shell/history.rs` (`addr_items`, `render_addr_menu`) | `navigation.rs`: the address names the folder |
| 3 | Back and Forward, Ctrl+[ and Ctrl+] | `shell/history.rs` (`History`, `go_history`, `render_hnav`), `actions.rs`, `shell/keymap.rs` | `navigation.rs`: back and forward |
| 4 | Focus mode, the top edge slides the line in | `shell/tabs.rs` (`band-strip`, `render_peek`), `shell/render.rs` | `navigation.rs`: focus mode |
| 5 | Sidebar starts with Home, Notes, Tasks, Search | `shell/sidebar.rs` (quiet top), `inkuno-ui/components/nav_row.rs` | `tests/sidebar.rs` |
| 6 | Notes page and folder pages | `shell/folder_tab.rs` | `navigation.rs`: the notes page |
| 7 | Selected row: accent tint, accent icon and bar | `inkuno-ui/components/nav_row.rs` | `tests/sidebar.rs` |
| 14 | Path menu right under the address tab | `shell/history.rs` (`open_addr_menu`) | `navigation.rs` (the menu's top) |
| – | Search or go to: places first | `views/palette.rs` (`Place`), `shell/palette_open.rs` | `navigation.rs`: search lists the places |
| – | Tasks: "n of m open tasks", due badge | `shell/tasks_tab.rs`, `shell/tasks.rs` | `navigation.rs` |
| – | Home title, New note, Scratch note, Open Tasks | `shell/home.rs` | `tests/home_tasks.rs` |
| – | No ground between the band and the note | `shell/render.rs` | `tests/chrome.rs`, `tests/window.rs` |

iPhone rows (5 to 13): `ios/Inkuno/Model/Navigator.swift` (the place and history model),
`Views/TabBar.swift`, `Views/NoteBar.swift`, `Views/NoteView.swift`, `Views/TreeView.swift`,
`Views/HomeView.swift`, `Views/PaletteSheet.swift`; tests in `ios/InkunoTests/NavigatorTests.swift` and the
walk in `ios/InkunoUITests/InkunoWalkTests.swift`. The v6.4 header spacing (Changes row 23) is
`InkMetrics.pageTopSpacing` / `headerContentSpacing` in `Tokens.swift`, used by `HomeView`, `TasksView`,
`TreeView` and the note editor's top inset; tab roots carry their actions in the title row.

Where the app led and the prototype followed (v6.3): the Editor rows (fonts, formatting bar, line numbers,
revision author, assistant command), the Files rows (scratch folder, open last notes, config files), the
Appearance rows (More themes… in the Theme row, Full width), and the tree menus (Show as a list, Icon…).

## Shared code for other repositories

hoomate draws notes with `crates/inkuno-markdown` (the editor, the read-only `Reader` and the picture viewer)
and, on the iPhone, with the `ios/Packages/InkunoMarkdown` package. The look comes from `crates/inkuno-ui`.
When a change touches these, run `cargo test -p inkuno-markdown -p inkuno-ui`, keep the public names, and say in
the pull request what a downstream app gets. On a Mac, the iPhone app build (below) also builds the package.

## Known differences

- The tree: the app puts the chevron at the left and opens with folders closed; the prototype puts it at the
  right, with counts, and opens Projects. Older than v6; left as is.
- The tree's selected note: the prototype has the accent bar; the app uses the accent wash only.
- The palette: the prototype draws an icon on each row; the app draws none, and it also lists commands such as
  Change vault.
- Linux draws no traffic lights; key hints read "Ctrl+P" in the app and "Ctrl P" in the prototype.
- The Scratch folder Reset button shows in the app only once a folder is chosen.
- Dates, recent notes and counts differ, because the prototype has fixed data and the app reads the fixture
  vault.
- iPhone: no swipe from the right edge to go forward, and open notes are not kept after the app closes (Changes
  row 20 in v6.3).
- iPhone, checked on the iPhone 17 simulator: on pushed pages the toolbar buttons sit in the system's glass
  capsules and Back is a round button with no "Notes" label (iOS 26); the prototype draws bare icons. Since v6.4
  the tab roots hide the system bar: the serif title is the header, its actions (compose, sliders, info) sit bare
  at the right, 16 pt below the safe area and 16 pt above the first content (`InkMetrics.pageTopSpacing` /
  `headerContentSpacing`); an open note's first line is the same 16 pt from the safe area. List rows are taller
  than the prototype's.
