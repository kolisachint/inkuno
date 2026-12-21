# iOS app: handoff note

Status: **v1 feature-complete in development builds** (2026-11-24): every v1 screen is built, the
Rust core is linked, and the app runs on the owner's iPhone. Branch `ios-v1`, draft PR #23. Pick up
at "Open items" below.

- Prototype: [`prototypes/v3-ios.html`](prototypes/v3-ios.html), published at
  https://claude.ai/artifact/68n8SgCXhVCDZft9GCEbgh. The decision and complexity table is in
  [`prototypes/README.md`](prototypes/README.md) under "v3-ios".
- Reference: [`ios-platform-map.md`](ios-platform-map.md) (where the iOS code lives),
  [`ios-ui-spec.md`](ios-ui-spec.md) (prototype tokens and the Swift differences) and
  [`ffi-api.md`](ffi-api.md) (the `inkuno-ffi` surface).
- The owner approved the limited v1 scope on 2026-11-24.

## Decisions (owner)

| Area | Decision |
|--|--|
| Devices | iPhone only. iPad later. |
| Stack | Native SwiftUI app. `inkuno-logic` is the shared core, exposed to Swift with UniFFI. |
| Vault | A folder the user picks in the Files app (iCloud Drive, Dropbox, Working Copy…), kept with a security-scoped bookmark. The same folder as the desktop app. |
| Editor | Styled as you type, as on the desktop: only the line being edited shows its Markdown. An accessory bar sits above the keyboard: `/ # [[`, task, indent, outdent, undo, and a "Done" text button that puts the keyboard down. |
| Home | The daily note card, today's and overdue tasks, Recent and "From a month ago". New note is the compose button in the header row; "Open Tasks" switches to the Tasks tab. |
| Navigation | Prototype v6.2: a floating tab bar (Home, Notes, Tasks, Search) with the open-notes button beside it, on every tab page. Each tab keeps its own stack (`Navigator`); a tap on the tab on screen pops it to its first page, or scrolls that page to its top. Search opens the palette with its field focused; Return opens the first result. A note has no top bar: its bottom bar holds Back, the folder (▾ path menu with the other notes there), the note options (sliders) and the open-notes button; it hides on a scroll down and while typing. The open notes (12 at most, most recent first, in memory) show in a sheet of cards, Home first. Settings is under More at the bottom of the Notes tab. Decided 2026-12-18 (v6.2), replacing "No tab bar". Tab roots hide the system bar (v6.4): the serif title row carries its actions, 16 pt from the safe area and 16 pt to the content (`InkMetrics.pageTopSpacing` / `headerContentSpacing`); pushed pages keep the bar. |
| Commands | Pull down, or tap search, to open the palette with notes and `>` commands. Long-press menus replace right-click. |
| Right panel | One bottom sheet with segments: Outline, Comments, Versions, Backlinks. |
| Assistant | Deferred. It needs a local process, which iOS does not allow. |

## Decisions (build, owner-approved 2026-11-24)

| Area | Decision |
|--|--|
| Xcode project | `ios/` folder in this repo, generated with **xcodegen** from `ios/project.yml`. The `.xcodeproj` is NOT committed (gitignored). |
| New dependency | UniFFI approved (no issue needed). |
| App identity | Bundle id `com.inkuno.Inkuno`, iOS 17.0 minimum, iPhone only. |
| First builds | Development builds on the owner's own iPhone (TestFlight later). Simulator builds unsigned. The owner's team is a free Personal Team: device builds expire after 7 days, and the ad-hoc IPA needs a paid Distribution cert — not available yet. |
| Fonts | Bundled Inter (text), JetBrains Mono (code) and STIX Two Math (LaTeX math, inside the Rust core); all three are the defaults and each role is changeable in Settings (text: Hiragino Sans, System SF; code: PlemolJP Console NF when installed, System Mono; math: the core's list). Decided 2026-12-08, replacing the 2026-11-24 system-fonts row. |
| Scratch | As on the desktop: scratch notes live outside the vault, in the app's Application Support/Scratch. |
| CI | the `apple` job in `ci.yml` (build + test) and `release-ios.yml` (packaging). |
| Rust crate | `crates/inkuno-ffi` (lib name `inkuno_ffi`), UniFFI wrapper over the editor slice of `inkuno-logic`. Swift module of the generated bindings: `InkunoCore`. |
| Build script | `scripts/build-ios-core.sh [debug\|release] [--device-only\|--sim-only]` builds both iOS targets (one slice with the flag: CI uses `--sim-only`, the signed release `--device-only`), installs the Swift bindings into the `InkunoMarkdown` package through `scripts/ios-bindings.sh`, and builds the framework `ios/Frameworks/InkunoCore.xcframework` (gitignored, no headers: the package holds them). |
| Markdown package | `ios/Packages/InkunoMarkdown` (SwiftPM): products `InkunoCore` (the generated bindings, checked in; the `fast` CI job fails when they drift from the core) and `InkunoMarkdown` (the styler, figures, pictures, theme tokens, `MarkdownReaderController`, a read-only view with Read, Live and Source, and the file viewers in `FileViewers.swift`: `PictureViewer` with `ImageSource` and `ImageFit`, and `PageWebView` with its network block `PageContentRules`). It holds no Rust: each app links its own static library that contains `inkuno-ffi`, so other apps (hoomate) draw notes the same way. The app keeps the editing controller. |
| Xcode targets | App target + scheme `Inkuno` (sources in `ios/Inkuno/`), unit test target `InkunoTests` (tests in `ios/InkunoTests/`). |

## v1 scope

**Keep:** the Files-folder vault, the live editor, home, tree, Scratch, Today, palette, accessory
bar and slash sheet, links, backlinks, tags and `@date`, Outline, view and resolve comments
(add from a long-press only), version list, save and restore, the pending-changes review sheet,
rendered tables (horizontal scroll), context menus, Settings, Light, Dark and System themes,
Trash restore from the palette.

**Out of v1:** the Compare screen (restore asks for confirmation instead), inline pending-change
washes (pill and sheet only), table cell editing (raw Markdown on the live line), Mermaid and math
rendering (shown as code), tar.gz backup, the other 15 themes, the Assistant. (Focus mode came in with v6.2: the
note options' "Focus: hide everything".)

## What we checked

- `cargo check --target aarch64-apple-ios` and `aarch64-apple-ios-sim` pass for `inkuno-logic`;
  `inkuno-platform` passes for `aarch64-apple-ios` with one unused-import warning
  (`crates/inkuno-platform/src/lib.rs:15`). This was a type check only: linking needs Xcode on a Mac.
- UniFFI wrapper: **medium** effort for the slice the editor needs (markdown classify and blocks,
  lists, tables, dates, search and rank, revision, pending, merge). Notes:
  - Positions are `usize` and `Range<usize>`, which UniFFI cannot export. They need u64 adapters.
  - `wiki::backlinks` and `resolve` return `&Note`. They need a Rust-side vault handle that
    returns owned values.
  - Functions that take closures (`impl Fn`, `&dyn Fn`) need concrete replacements.
- `inkuno-platform` parts that do not fit iOS: `assistant.rs` (child process), `link.rs` (localhost
  door), `notify` watching, and config paths from HOME/XDG. File access in a Files-app folder also
  needs `NSFileCoordinator`.

## Highest risks (do these first)

1. **The live editor**: TextKit 2 styling driven by the Rust parser, with IME and undo. Build a
   throwaway spike first.
2. **The Files-folder vault**: coordinated reads and writes, iCloud files that are not downloaded
   yet, and conflict copies (`Note (conflict DATE).md`).

## Done

- `app-ui.md` §24 records the iPhone UI.
- `crates/inkuno-ffi` exports the editor slice (layout, style runs, lists, indent, dates, search)
  and the vault formats (`VaultIndex`, pending list, revisions, comments, trash names, merge).
- The app: vault picker with bookmark and coordinated IO, home, tree, Scratch, Today, the TextKit 2
  live editor with accessory bar and slash sheet, palette with `>` commands, the panel sheet,
  pending review, block menu with comments, Trash, Settings, icon and launch screen.
- The `apple` job in `ci.yml` runs the core tests and the simulator tests on GitHub (green on PR #23).
- Local device install: `scripts/ios-device.sh` (needs `ios/Local.xcconfig` with `DEVELOPMENT_TEAM`).

## Open items

1. Hand tests on the device: IME (dictation, CJK keyboards), long notes, iCloud placeholders and
   conflict copies, bookmark restore after relaunch.
2. Comments are the core's: the author and UTC time, replies, reply and Resolve come from `inkuno-ffi`
   (`comment_add_by`, `comment_reply`, `comment_resolve`, `all_comments`). Swift only formats the relative
   time. The popover and the panel show the replies. Not yet tested on a device or in the simulator.
3. The core has no date style bit: `@date` is found by a Swift scan.
4. The desktop app still restores trash to the root and ignores the origin record
   (`.inkuno/trash-origin/<name>.txt`). iOS restores to the origin. The record is two lines: the folder
   (vault-relative, `""` for the root), then the item's file number (`systemFileNumber`, which a rename keeps).
   iOS uses the folder only when the number matches the trashed item; otherwise the item restores to the root.
   A record left for a gone item is replaced when a new item gets its trashed name.
5. Keys inside a long-press are via the edit menu: there is no separate context menu for a block.
6. Math and Mermaid stay hidden in the slash sheet.
7. The vault index rebuilds when the palette opens or Home refreshes; no file watching yet.
8. A version's author is "unknown" while the name in Settings (`SettingsView`, `AppearanceKey.authorName`)
   is empty.
9. TestFlight once there is a paid developer account.
