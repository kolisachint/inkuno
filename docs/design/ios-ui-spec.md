**Status: complete.** The prototype's iPhone UI is fully extracted below. The Swift side was checked for tokens, the tab and note bars, the slash sheet and text sizes. The other Swift views were not read.

**Summary:** The iPhone prototype (`#inkIp`, v6.4) is a 390×844 frame with a serif-titled tab root, a floating 62 pt tab pill, a floating 56 pt note bar and bottom sheets. The app takes colours from the Rust palette, and several values differ from the prototype (section 6).

## 0. Which values win

- The iPhone token CSS is defined twice. The first `#inkIp` block (`inkuno-v6.4.html` ~784–830, blue accent `#3a85f7`) is overridden by later `#inkIp` blocks (~1125–1165, green accent `#2f6f57`). The values below are the effective ones. The later blocks do not redefine every token, so some values come from the earlier block.
- App colours: `crates/inkuno-logic/src/palette.rs` (`LIGHT`, `DARK`), served via `crates/inkuno-ffi/src/palette.rs` (`quietPalette(dark:)`). `ios/Packages/InkunoMarkdown/Sources/InkunoMarkdown/Tokens.swift` only wires them to `InkColor`, `InkType`, `InkMetrics`, `InkRadius`, `InkMotion`.
- Screen logic: `inkuno-v6.4.html` ~3165–4300 (`ink-iphone-js`). Names for `shot()`: ~4355 and the dispatcher at ~4443.

## 1. Design tokens

### 1.1 Colours (prototype effective; Rust palette value in brackets when different)

| Token | Light | Dark | Use |
|---|---|---|---|
| page | #e7e6e1 | #0e100f | behind the phone (not used on the screen) |
| ground | #f7f6f2 [Rust f2f1ec] | #151816 [Rust 131614] | screen and page background, nav bar |
| sheet | #ffffff | #1d211f [Rust 1b1f1d] | cards, rows, sheets, tab pill (82 % alpha) |
| ink | #1c1f1d | #e8ebe8 | body text |
| soft | #646b66 | #a3aba5 | secondary text, section labels |
| faint | #858b86 | #7a837d | ages, counts, markers, chevrons |
| icon | #3c423e [Rust 4a514c] | #c8cec9 [Rust c2c9c4] | row icons |
| line | ink 9 % | ink 9 % (232,240,234) | hairlines, row dividers, card borders |
| hover | ink 4.5 % | ink 5.5 % | pressed or hover wash |
| selected | ink 7 % | ink 8 % | selected tab wash, round button press |
| pressed | ink 10 % | ink 11 % | pressed |
| accent | #2f6f57 [Rust 2c6851] | #7cc4a0 [Rust 8acaaa] | links, nav buttons, active tab, CTA fill |
| on-accent | #ffffff | #0f1f17 | text on accent fill |
| accent-soft | accent 10 % | accent 14 % | today chip, fill tints |
| sel | accent 20 % | accent 24 % | text selection |
| link | #2f6f57 | #93d1b1 | `a.ln` links |
| hl | accent 12 % [Rust 14 %] | accent 16 % | live-line background, comment-search `mark` |
| code-bg | #f3f3ee [Rust f7f7f3] | #202523 | code block, inline code |
| code-line | #e5e6df | #2e3531 | code border |
| gutter | #f4f4ef [Rust f2f2ed] | #1e2321 | line-number gutter |
| th | #f4f4ef | #232926 | table header |
| chip / chip-line | #f1f2ec / #e0e3db | #252b28 / #364039 | `.chip`, `.due` base |
| pop | #fbfbf8 [Rust fdfdfb] | #252b28 [Rust 232825] | popovers |
| quote | #b7c4b9 | #4e5f54 | blockquote bar |
| seg / seg-on | #ecede7 / #ffffff | #232926 [Rust 202523] / #3a433e | segmented control |
| box | ink 30 % | ink 35 % | open task checkbox border |
| field | #8a8d91 (prototype) [Rust cfd2cc] | #6f7174 (prototype) [Rust 3a423d] | text field border; prototype and app differ |
| toast / toast-ink | #1f2622 / #ffffff | #e8ebe8 / #1d211f | toast, "N changes · Review" pill |
| scrim | rgba(0,0,0,.12) | rgba(0,0,0,.45) | sheet scrim |
| menu scrim | rgba(0,0,0,.08) | rgba(0,0,0,.20) | context-menu scrim |
| ctx (menu fill) | rgba(255,255,255,.82) | rgba(44,44,46,.84) | context menu, blur 24 px, saturate 180 % |
| ctx-ink / sep | #1f2225 / rgba(0,0,0,.10) | #e6e6e6 / rgba(255,255,255,.12) | menu text, separators |
| kbd-bg / kbd-acc | #d1d3d9 / #d6d8de | #2b2b2e / #353538 | keyboard body / accessory bar |
| key / key-fn | #ffffff / #aeb1b9 | #5a5a5e / #3a3a3d | keys / shift, delete, 123, return |
| red | #c93a3a | #ff7b72 | destructive text |
| add-ink / add wash | #1f7a43 / rgba(46,160,90,.15) [Rust opaque d2f4dc] | #7fe0a6 / rgba(88,196,138,.16) [Rust opaque 20452b] | pending add |
| del-ink / del wash | #b3322f / rgba(201,58,58,.11) [Rust opaque f8e4e4] | #ff9d96 / rgba(255,123,114,.15) | pending remove |
| comment wash / dot | rgba(232,176,30,.26) / #c98a00 | rgba(232,176,30,.22) / #f0c040 | commented passage, gold dot |
| n / tip / imp / warn / cau | #2f6fd6 / #2f8a57 / #7c4dd6 / #a8650a / #c93a3a | #6ea6ff / #58c48a / #a98bff / #e0a23c / #ff7b72 | alert colours, priority P3/P2/P1 |
| syntax (com, kw, str, num, type, fn) | #8a8d93, #b2565c, #89713a, #9759b3, #3878b1, #5f7e43 | #8d9096, #e06c75, #d8b25c, #c58af9, #6cb6ff, #98c379 | code highlighting |

Swift cross-check: `Tokens.swift` takes every colour from the Rust palette. The alphas match the prototype (hover .045/.055, pill .07/.072, pressed .10/.13, scrim .12/.45). Only the values in brackets differ. The dark `alertTip` is `#7cc4a0` in Rust against `#58c48a` in the prototype.

### 1.2 Fonts
- **Inter**: all UI and body text (prototype `--sans`). Google Fonts link at line 7. App bundles Inter, roman and italic, all weights.
- **JetBrains Mono**: code, the filter field, the diff and the pending lines (`--mono`). App bundles Regular and Bold.
- **Source Serif 4, SemiBold 600 only**: large titles and H1/H2 (`--serif`). App bundles `SourceSerif4-Semibold` (`InkFont.serifFace`).
- Settings offers "System (SF)", "Hiragino Sans", "PlemolJP Console NF", "System Mono (SF Mono)" and "STIX Two Math" (math only, fixed). Only the default families are bundled.

### 1.3 Type scale (prototype effective; base note text 17 pt)

| Role | Size / weight / other |
|---|---|
| Tab-root and pushed large title | Serif 34 / 600, letter-spacing −0.02 em, margin 0 20 16 |
| Home title | Serif 38 / 600, lh 1.08, −0.02 em |
| Home eyebrow (date) | 13 / 600, accent |
| Section label `.sec` | 13 / 600, soft, padding 22 36 8 |
| Home section head `.shead h2` | 20 / 650, −0.015 em; count 500 faint; action 15 accent |
| Row title | 16 / 400; subtitle 13 soft; age 14 faint; chevron 14 faint |
| Card title `.rc b`, `.tcard b` | 15 / 600; `.tcard span` 12.5 soft, lh 1.4, clamp 5 lines |
| Task row | 16 / 400, lh 1.35; source line 13 soft |
| Nav button | 17 / 400 accent (label max 130 pt) |
| Tab label | 10.5 / 600 |
| Note-bar folder label | 15 / 600 |
| Search input | 17; result title 16; result sub 13 soft; group head 12 uppercase, ls .04 em |
| Filter field | mono 16 |
| Sheet title `h3` | 17 / 600 |
| Toast | 14; pill 14 / 600 |
| CTA | 17 / 600, min-height 50 (`.cta.sm`: 15, min 36, radius 10) |
| Segmented | 14, min 30 (wide: 13, min 32) |
| Filter chip | 15 / 500, pill |
| Menu item | 16; icon 19 |
| Keyboard letters | 19; function keys 14; "Done" 16 / 600 |
| Note body | 17 (text size setting), lh 1.65, `p` margin .35 em |
| H1 | 2 em (34) serif 600, lh 1.2, −0.02 em, margin .4 em 0 .3 em |
| H2 | 1.45 em (≈24.7) serif 600, lh 1.25, −0.01 em, margin .9 em 0 .2 em |
| H3 | 1.15 em (≈19.6) Inter 650, margin .8 em 0 .1 em |
| H4–H6 | 1 em (17) Inter 600, margin .7 em 0 0 |
| Code block | .82 em (≈13.9), mono, lh 1.55 |
| Inline code | .86 em mono |

Swift: `InkType.headingPoints` is [32, 23, 18, 16, 15, 15] at a 16 pt base, so at 17 pt it is ≈[34, 24.4, 19.1, 17, 16, 16]. That is close to the prototype except H5/H6. `codePoints` is 14 at base 16, about 14.9 at 17 (prototype 13.9). The Swift body line is 27/16 = 1.69, against 1.65 in the prototype and 1.6 in app-ui.md.

### 1.4 Spacing, metrics, radii, shadows, motion

**Vertical rhythm** (prototype values; Swift names in brackets):
- Status bar 54 pt (system).
- Tab-root title block: `margin-top 70` (= 54 + 16) [`InkMetrics.pageTopSpacing` 16]. Title-to-content gap 16 [`headerContentSpacing` 16].
- Home header padding 70 / 22 / 16.
- Open note: first line 16 pt below the status bar (`.ntop` 54 + doc padding-top 16).

**Horizontal margins:**
- Lists, cards, rows, tab-root title: 20 [`listMarginH` 20].
- Section label: 36. Section head: 24.
- Palette and open-notes grid: 16.
- Note gutter: 22 normal / 30 narrow / 14 wide [`gutterNormal/Narrow/Wide`].

**Other spacing:**
- Row: min-height 44, padding 11 14 [`rowMinHeight` 44, `rowPaddingH` 14].
- Task row: padding 12 14, min-height 52. Note row: padding 12 16.
- Gap between sections: 28 [`listGap` 28].
- Grid gap 10 in the slash sheet (Swift `gridGap` is 12).
- Sheet body padding 4 16 0.

**Radii:**
- Rows group 14 (Swift `rowGroup` is 12).
- Lists `.tlist` / `.nlist` and tab-card 16 [`list`, `card` 16].
- Today card 18 [`today` 18].
- Card 16. CTA 14 [`cta` 14].
- Segmented control 9. Search field 10. Field 10.
- Filter field 13 [`filter` 13].
- Context menu 13. Toast 12.
- Code 10. Table 8. Alert 10. Media 12.
- Task box 7 [`listTaskBox` 7]. Keyboard key 6.
- Pill and floating bars 999 (Capsule).
- Sheet top corners 22.

**Shadows:**
- Menu (light): `0 1px 2px rgba(20,28,23,.05), 0 10px 28px rgba(20,28,23,.08)`. Dark: `0 1px 2px rgba(0,0,0,.3), 0 10px 28px rgba(0,0,0,.4)`.
- Dock (tab and note bars, light): `0 1px 2px rgba(20,28,23,.06), 0 8px 24px rgba(20,28,23,.12)`. Dark: `0 1px 2px rgba(0,0,0,.35), 0 8px 24px rgba(0,0,0,.45)`.
- Tab pill (CSS): `0 1px 2px rgba(0,0,0,.06), 0 10px 30px rgba(0,0,0,.12)`. Swift `FloatingBarBackground` approximates it with a 1 pt shadow plus a 15 pt shadow.

**Motion:**
- Push: 0.32 s, cubic-bezier(.2,.8,.2,1). Page leave: 0.28 s.
- Sheet slide-up 0.3 s. Sheet height 0.25 s.
- Menu pop 0.18 s. Toast 0.2 s. Bar slide 0.25 s.
- Swift `InkMotion`: push 0.32, sheet 0.275, popover 0.18, toast 0.2. Honour Reduce Motion (prototype disables transitions under `prefers-reduced-motion`).

## 2. Screens and names

`inkunoProto.shot('iphone', name)` (or the iPhone section's `shot`) returns the list of names on an unknown name. Names: **home, notes, folder, note, tasks, search**. The Swift walk (`ios/InkunoUITests/export-screenshots.sh`) is not read.

Shared chrome for all frames: status bar (54 pt), tab bar when `TABBED` (every screen except note, compare and onboard), open-notes button beside the tab bar, sheets over a scrim, toast at bottom 96 (318 with keyboard).

### home (Home tab root)
Top to bottom:
1. **Header row** (padding 70 / 22 / 16): eyebrow "Saturday, 21 November" (accent 13/600), serif "Home" 38/600. Compose button (44×44 accent, right, `newnote`).
2. **Daily card** (`.today`, margin 0 20 28, padding 16, radius 18, sheet, border line, menu shadow): a 46 pt ring (stroke 4, `r = 19`, dash = done/total), "x/y" inside; title "Daily note" 17/600; "N of M tasks done · edited <age>" 13 soft; a divider, then the first text line of the note (15 soft, lh 1.45). Tap → note "today".
3. **"Today and overdue N" + "Open Tasks"** (`.shead`). Open Tasks switches to the Tasks tab.
4. **Task list** (`.tlist`, margin 0 20 28, sheet, radius 16): rows of open tasks due today or overdue (`today | overdue`, sorted by due, then priority). Each row: 22 pt box (priority-coloured border), text (inline Markdown), source note title (13 soft), chevron. Empty: "Nothing due today."
5. **"Recent"** head, then **`.nlist`** of up to 4 recent notes (excludes today, newest first). Each: title 16/600, age 13 right, then "Folder · excerpt" (folder accent 500, excerpt 14 soft, one line).
6. **"From a month ago"** (only if any note has age "1 mo"): horizontal cards `.rc` 150 wide, min-height 84, title 15/600, sub "21 October" (hard-coded in the prototype).
7. End padding 40.

Actions: tap task → note opens at that line with a 1.6 s flash. Tap checkbox → toggles, toast "Task done" with Undo. Tap note row → note. Long-press row → note menu. Pull-down over the header (y<230, down ≥60 pt, horizontal <40) → palette.

### notes (Notes tab root, `tree` at path "")
1. Header row (`.large.tabroot`, margin-top 70): serif "Notes" 34/600 and, right, compose (`newnote` at root creates a **Scratch** note) and folder options (`···`, opens folder menu: New note here, New folder here).
2. **Folders** section: rows (folder icon, name, count right, chevron). Only top-level folders, sorted.
3. **Notes** section: top-level non-scratch notes, rows (note icon, title 16, excerpt 13 soft, age, chevron).
4. **Scratch** section: first row "New scratch" (pen icon, accent text), then scratch notes.
5. **More** section: Trash (row with count), Settings.
6. Foot: "N notes in Dropbox › Notes" (13 soft).

Long-press folder → folder menu: New note here, New folder here, sep, Rename, Move…, sep, Move to Trash (red). Long-press note → Rename, Move…, Duplicate, Copy link, sep, Move to Trash (red). Pull-down on the tree does **not** open the palette in the prototype (only Home and note; `onPage` at ~4160).

### folder (`tree` with a path, e.g. Projects)
1. Nav bar (padding 54 top, height 98, sticky): Back button (accent, chevron + parent name, max 130) on the left; compose and folder options on the right.
2. Large title: folder name + "▾" button (`.ltitle`, serif 34) → path menu (Notes › … › folder, each indented 16 per level; then up to 6 notes in that folder for a note; opens that folder in the Notes tab).
3. Same Folders and Notes sections as the root, no Scratch or More. Empty: "This folder is empty. Tap ··· to add a note or a folder." (centered 15 faint).

### note (note editor, no top bar)
Top to bottom:
1. Status bar (system). `.ntop` spacer 54 pt. "Exit focus" pill appears only in focus (top 56, centred, accent 15/600, selected wash, radius 999).
2. **Document** (`.doc`): padding 16 gutter 40, text 17 lh 1.65, blocks as in section 5. Bottom padding 40, then `.endpad`. Scroll area pads 112 (with note bar).
3. **Pending pill** (bottom 94, or 24 when the bar hides): "N changes · Review" (toast colours, 14/600, radius 999, padding 10 16, min-height 40). Hidden while typing and in focus.
4. **Note bar** (`#nbar`, left/right 14, bottom 26, height 56, radius 999, padding 0 6, gap 2, sheet 82 % + blur). Left to right:
   - Back (44 circle, chevron, disabled when the stack has only one note).
   - Folder button (flex 1, 15/600 name + ▾; "Daily" for the daily note, "Scratch" for scratch notes) → path menu.
   - Note options (44 circle, sliders icon) → context menu: "Outline, comments, versions", "Focus: hide everything", sep, Save version, Show Markdown (with ✓ when on), Copy Markdown, Rename, Move…, sep, Move to Trash (red).
   - Open notes (44 circle, two-squares glyph, count in the front square) → open-notes sheet.
5. Keyboard up: the note bar is hidden and the pill moves to bottom 272. The accessory bar (below) takes its place.

Gestures on the note: see section 4.

### tasks (Tasks tab root; pushed when opened from Home)
1. Header (`.large.tabroot`, margin 70): "Tasks" serif 34 and, right, filter syntax button (info icon). Pushed version: nav bar with Back.
2. Filter field (`.fbox`, margin 0 20, min-height 48, radius 13, sheet, search icon, mono 16 input, placeholder "today | overdue"). Focus: accent border with 3 pt accent-soft ring.
3. Hint row: "N of M open tasks" (`fhint`) and "Syntax" button.
4. Chips (horizontal scroll, pill, min-height 44): presets "Today & overdue", "Next 7 days", "Priority 1", "No date", "Travel", "Projects, by priority", "Due vs no date"; plus "Save filter" (appears when the query is new).
5. Results: one list per comma-separated group; group header (mono code + count) when there is more than one group. Rows as in home. Empty "No tasks match."

Filter syntax sheet (full): table of words (today, tomorrow, overdue, 7 days, due before/after/date, no date, p1–p4, #folder, ##folder, @tag, search:, &, |, !, ( )).

### search (palette, `openPal("")`)
- Sheet **full** (780 pt) with the keyboard up (no accessory bar, keyboard body 216 pt, `.kbs`).
- Field (`.palin`, sheet-tint background, radius 10, min-height 40, search icon, 17 pt), placeholder "Search notes, or type > for commands".
- Empty query: group "Recent": first 6 notes (note icon, title, folder sub, age).
- Typed query: group "Names" (title match), then "Content" (body match with `<mark>` snippet), then "Create «q»" when no exact title (no header).
- `>` prefix: commands. This note (Save version, Show outline, Show comments, Show backlinks; only in a note), Formatting (Bold → toast "read-only"), Notes (Today's note, Tasks, New note, Restore from Trash), Window (Accept all / Reject all changes when pending, Settings, Focus when in a note and not in v1).
- Rows: min-height 44, icon 18, title 16, sub 13 soft, age 13 faint. Empty: "No matches" (centred 15 faint).
- Return opens the first result. Tapping a tag in a note opens the palette with the tag text. Pull-down on Home or note opens it.

### Other screens
- **onboard** (first run; `shot()` skips it by calling `openFolder`). Top padding 120, sides 28. 68 pt accent mark (radius 18) with note icon 36 pt white. "Your notes, as plain files." (30 bold, lh 1.15). Body 16 soft. Three rows (22 accent icon, 15 text): "One folder", "Tasks live in your notes", "Nothing locked in". CTA "Choose folder" → files sheet (full): nav Cancel / "Choose Folder" / Open (blue); rows Journal, Projects, Scratch; the current folder "Notes" marked selected.
- **Settings** (pushed; tab bar visible). Large title "Settings" (serif 34). Sections:
  - Notes folder: "Folder — Dropbox › Notes" (row, chevron). Foot: "The same folder as on your Mac. Changes sync through Dropbox."
  - Appearance: Theme seg (Light / Dark / System); "Theme set · Quiet" with Simplified chip; Text size seg (**15 / 16 / 17 / 19**, default 17); Page width seg (Narrow / Normal / Wide).
  - Fonts: Text seg (Inter / System (SF) / Hiragino Sans); Code seg (JetBrains Mono / System Mono (SF Mono) / PlemolJP Console NF); Math row "STIX Two Math".
  - Editor: "Your name" field (right-aligned, max-width 170); "Show Markdown on the live line" switch, default **on**.
  - Files: Trash (count), "Purge saved versions…" (red), "Backup (tar.gz)" (Deferred chip, chevron).
  - About: Version "Prototype v6.4"; "Inkuno for iPhone · Assistant later".
- **Trash** (pushed). Large title "Trash". Rows: note icon, title, folder sub, "Restore" (cta sm). Foot "Restore brings a note back to the folder it came from." "Empty Trash…" (red) → sheet "Delete N items for good?" with Cancel and a red-text confirm.
- **Open notes sheet** (full, "N open notes"): header (17 centred; Done accent 600 right). Grid of 2 columns, gap 12, padding 8 16. Home card first ("Today, tasks and recent notes", no ×). Then the open notes (max 12, most recent first): card 150 tall, radius 16, title 15/600, sub "place · excerpt", × button (26 circle, top right, 44 hit area). Current note has a 2 pt accent outline. Footer: "Swipe along the bottom bar to move between open notes." Tap card → go there; × → close.
- **Panel sheet** (half 430 / full 780; title is the note title at 17/600). Segments (wide seg, 4 equal parts, 13 text): Outline, Comments, Versions, Backlinks.
  - Outline: rows, indent 14 + 16 per level, tap scrolls to the heading. Empty "No headings in this note."
  - Comments: each comment is quote (left bar in comment-gold), "who · time", text, Resolve (cta sm) and Reply. Foot: "Comments are added from a block's long-press menu." Empty "No comments on this note."
  - Versions: "Save version" (cta, full width), then rows (history icon, message 16, time small). Tap → **compare screen** (default; see section 6) with a diff, green adds, red removes, and "Restore this version". Empty "No saved versions yet."
  - Backlinks: notes that link to this note (note icon, title, "Links to …"). Empty "No notes link here yet."
- **Pending review sheet** (half): "N pending changes" (17). Buttons: "Reject all" (seg fill), "Accept all" (accent cta sm). One card per change (radius 12): green Accept background on the left, red Reject on the right, foreground card with old line (mono 13, struck, del-ink), new line (add-ink), Accept and Reject buttons. Swipe more than 90 pt to accept or reject. Foot: "Swipe a change right to accept, left to reject. The note file changes only when you accept."
- **Slash sheet** (half, "Insert block"): 3-column grid of tiles (min-height 76, radius 12, seg fill, icon 22 icon-colour, label 13 centred). Items: Heading, Bullet list, Numbered list, Task, Quote, Code block, Table, Divider, Math block (Deferred), Mermaid diagram (Deferred). Swift `SlashItem` has 11 items, including Math, Mermaid and Backlink (section 6).
- **Editor accessory bar** (`#kbd`, above the keyboard, 44 tall, bg kbd-acc, buttons 40×36 radius 8, icons 20): `/`, `#`, `-` (bullet), task, indent, outdent, undo, spacer, "Done" (accent 16/600, puts the keyboard away and brings the bars back). Keyboard body 262 tall including the bar: letter rows (keys 40 tall, radius 6, 19 pt, key fill, shadow `0 1px 0 rgba(0,0,0,.25)`), shift and delete fn keys, bottom row "123", "space", "return".
- **Comment popover** (`.cpop`, left/right 24, radius 13, blur, menu shadow): quote, "who · time", text, Resolve (cta sm) and Reply.
- **Focus full-screen viewer** for Mermaid and math (`#fsLayer`, sheet fill): header with Done (accent), zoom out, zoom in; pinch 0.5–3×; hint "Pinch to zoom".

## 3. Tab bar, note bar and open-notes button

**Tab bar** (`#tabbar`, `renderDock`, shows when `TABBED`):
- Position: left and right 14, bottom 26, z above the page.
- Layout: a row of two items. Left: the pill (`.tabs`), flex 1, height 62, padding 4, radius 999, border 1 line, fill sheet 82 %, `backdrop-filter: saturate(170%) blur(22px)`, shadow as in 1.4. Right: the open-notes round button (62×62, circle, same fill and blur, count in the bold 9.5 pt label).
- Pill contents: four equal buttons, each a 22 pt icon over a 10.5/600 label: Home (house), Notes (folder), Tasks (checklist), Search (magnifier).
- Active tab: accent text and icon on a `selected` wash (Capsule, full button height). Inactive: soft.
- Press: scale .96.
- Behaviour: tap a tab → switch (each keeps its own stack). Tap the active tab → pop to the root, or scroll to the top. Search → palette with the keyboard up.
- Swift `InkTabBar` (`ios/Inkuno/Views/TabBar.swift`): HStack(4 places, padding 4, frame height 62) + `OpenNotesButton(size: 62, floating: true)`; horizontal padding 14, top 6, bottom 4; icons are SF Symbols (`house`, `folder`, `checkmark.square`, `magnifyingglass`), 20 pt; label 10.5 semibold. Hides while the keyboard is up (`keyboardWillShow` height > 120). Background: `.ultraThinMaterial` + sheet 82 % + hairline 1 pt + two shadows.

**Note bar** (`#nbar`, `renderNbar`; Swift `NoteBar`):
- Left and right 14, bottom 26, height 56, pill, same fill, blur and shadow as the tab bar.
- Back 44 circle; folder label flex 1 (15/600 + ▾, min-height 44); options 44 circle; open-notes 44 circle with count.
- Hides: scroll down past 80 pt with more than 6 pt movement → translate 120 pt and fade (`.barhide`). Shows: scroll up more than 6 pt, or y<40. Hidden while typing (`.kb`). A swipe up from the bottom edge or a tap there (y>780, |dy|<20) brings it back.
- Swipe along the bar (|dx|≥60, |dy|≤50): swipe left → older open note, right → newer (toast "No older open note" / "No newer open note" at the ends).

**Open-notes button**: sized 62 beside the tab bar, 44 inside the note bar; glyph is a front square with the corner of one behind it; count inside.

## 4. Gestures (prototype; `ink-iphone-js` ~4160–4210)

| Gesture | Where | Result |
|---|---|---|
| Tap tab / active tab | tab bar | switch / pop to root or scroll top |
| Pull-down ≥60 pt (within y<230, horizontal <40) | Home, note | open palette |
| Long-press 500 ms (cancel on >10 pt move) | tree row, Home Recent row, block | context menu (note, folder, block) |
| Swipe from left edge (x<24) | any page | Back |
| Swipe from right edge (x>366) | any page | Forward (not in the app; SYNC.md row 20) |
| Horizontal swipe on note bar | note | older/newer open note |
| Tap bottom edge (y>780) when bar hidden | note | show bar |
| Scroll down >6 pt past y 80 | note | hide bar |
| Scroll up >6 pt or y<40 | note | show bar |
| Tap top edge (y<64) in focus | note | show "Exit focus" 3.5 s |
| Tap a block | note | make it the live line (raw Markdown shown); tap again clears it |
| Tap task box | note, Tasks, Home | toggle done, toast with Undo |
| Tap a link | note | `a.ln`: note by file name opens it; URL shows toast (app opens the browser) |
| Tap #tag | note | palette with the tag |
| Tap @today | note | daily note |
| Tap comment passage or gold dot | note | comment popover |
| Tap figure (Mermaid/math) | note | full-screen viewer, pinch zoom |
| Tap table cell | note | cell sheet (prototype only; edits not saved) |
| Drag sheet handle up / down | sheet | half → full; full → half; down on half closes |
| Swipe pending card ±90 pt | pending sheet | accept (right) / reject (left) |
| Return | palette | run first result |

## 5. Live editor: how Markdown is drawn

- Block padding 3 pt top and bottom, `p` margin .35 em, list rows margin .15 em. Nested lists indent 20 pt per level.
- **Live line** (`.b.live`, the block the user tapped, when reveal is on): background `hl` (accent 12 %), 1 pt outline accent 18 %, radius 6, margin 0 −8, padding 3 8. Markers appear in faint mono (`.mk`, 400 weight). Comment source shows (`.cmsrc`). Inline code loses its box. Due and priority chips become plain text (`.dv` hidden).
- **Reveal** (`.doc.reveal`): with "Show Markdown on the live line" on (default on), the marker on the live line is shown.
- Markers elsewhere are hidden (`.mk { display:none }`).
- **Headings:** H1 serif 34/600; H2 serif ≈24.7/600; H3 Inter 650 ≈19.6; H4–H6 17/600. Sizes scale with the text-size setting.
- **Bold** `strong` (700); *italic* `em`; ~~strike~~ `del`.
- **Inline code:** .86 em mono, code-bg, 1 pt code-line border, radius 5, padding 0 4.
- **Code block:** mono .82 em, lh 1.55, padding 10 12, radius 10, code-bg, 1 pt border, horizontal scroll, `white-space: pre`. Syntax colours per the table in 1.1.
- **Links** (`a.ln`): link colour, underline with 35 % blue, offset 3 pt.
- **Tags** `#tag`: accent, weight 500.
- **Due chip** `.due`: 0.78 em, 500, padding 0 6, radius 6, chip background, soft text; today → accent on accent-soft; overdue → red on red 11 %.
- **Priority chip** `.pri`: p1 red, p2 amber, p3 blue (P4 hidden).
- **@today** `.dl`: blue on hl, radius 4, padding 0 3.
- **Tasks:** 20 pt box (radius 7, border 1.5 box colour; priority colours the border). Checked: accent fill, white check 13. Done text: faint with strikethrough. Mouse-free: the box is the tap target.
- **Quote:** 3 pt left bar (quote colour), padding-left 12, soft text, margin .5 em.
- **Bullets:** 6 pt ink dot in an 18 pt column. Numbers: soft, tabular, right aligned.
- **Rules:** 1 pt line, margin 1 em 0.
- **Callouts** `> [!TYPE]`: tinted box (type colour at 10 %), 3 pt left border, padding 10 12 10 14, radius 10, title 600 in type colour. Types: NOTE, TIP, IMPORTANT, WARNING, CAUTION.
- **Tables:** scroll sideways (`.tblwrap`), radius 8, 1 pt tline borders, padding 6 10, font .92 em, nowrap, header on `th`. Cells are tappable.
- **Comments** `<!-- comment -->`: passage with comment wash and a 1.5 pt bottom border in comment-gold; gold dot 7 pt at the right inset (−15).
- **Pending changes** (when not in v1): inserted text `ins.pw` (add wash, add-ink); removed `del.pwd` (del wash, del-ink, struck).
- **Mermaid and math** (non-v1): shown as a card (`figure.media`: sheet, border line, radius 12, padding 10 12 12) with the "Flowchart · tap to view" or "Formula · tap to view" tag and a Deferred chip; the figure is an inline SVG or formula. In v1 scope they show as code.

## 6. Differences to decide (prototype vs app code vs app-ui.md §24)

1. **Palette values — open.** The app takes colours from the Rust palette. Differences from the prototype: light ground #f2f1ec vs #f7f6f2; dark sheet #1b1f1d vs #1d211f; dark ground #131614 vs #151816; accent #2c6851 / #8acaaa vs #2f6f57 / #7cc4a0; icon colours; light code-bg and gutter; dark segment #202523 vs #232926; field border (light #cfd2cc vs #8a8d91; dark #3a423d vs #6f7174); light hl alpha .14 vs .12; dark alert-tip #7cc4a0 vs #58c48a. Prototype SYNC.md says the prototype is the look source; the palette file says it mirrors the desktop. Decide which is canonical.
2. **Text-size options — open.** Prototype Settings: 15 / 16 / 17 / 19. Swift `NoteTextSize`: 14 / 15 / 16 / 17 / 18 (`Appearance.swift:89`, default 17). app-ui.md §24 says 14 / 15 / 16 / 18.
3. **Slash sheet — open.** Prototype: 10 items, Math and Mermaid marked Deferred, no Backlink. Swift `SlashItem` (`SlashSheet.swift:5–6`): 11 items including Math, Mermaid and Backlink, all live. app-ui.md §24 says "No Math, no Mermaid".
4. **Versions tap — done.** Prototype default (`S.v1 = false`) pushes the compare/diff screen with "Restore this version"; app-ui.md §24 says a confirm sheet for v1 and "Compare … out of v1". Swift follows v1: a row asks "Restore “<memo>”?" and restores (`PanelSheet.swift`), with no compare screen.
5. **Mermaid/math — done.** Prototype default draws them as rendered figures with a full-screen viewer; app-ui.md §24 says shown as code in v1. Swift inserts them and renders them: `FigureBlock.swift` detects, `FigureCache.swift` draws, `FigureViewer.swift` is the full-screen viewer.
6. **Pull-down to search — done.** Prototype: Home and note only (`onPage` in `ink-iphone-js`); app-ui.md §24 says Home and the tree. Swift opens the palette on a pull-down in Home (`HomeView.swift`) and the tree (`TreeView.swift`).
7. **Large titles — done.** Prototype: serif 34/600 for tab roots and pushed pages, Home serif 38/600; app-ui.md §24 says "Large nav title 34 pt/700" (Inter-like). Swift follows the prototype: Home at serif 38 (`HomeView.swift`), tab roots at serif 34 (`TreeView.swift`, `TasksView.swift`).
8. **Body line height — open.** Prototype 1.65; app-ui.md 1.6; Swift 27 at 16 (1.69, `InkType.bodyLine`).
9. **Row radius — open.** Prototype `.rows` 14; Swift `InkRadius.rowGroup` 12.
10. **Note-bar hide threshold — open.** Prototype 6 pt; Swift `NoteBarScroll.threshold` 12.
11. **Edge swipe forward — open.** The right-edge forward swipe is in the prototype only (SYNC.md row 20); Swift keeps the back edge swipe (`InteractivePop.swift`). Open notes are not kept after the app closes (same row).
12. **Copy — open.** Settings footers say "Dropbox" in the prototype and "iCloud Drive" in Swift (`SettingsView.swift:41`).
13. **Slash / accessory keys — done.** app-ui.md §24 lists `/ [[ task indent outdent undo`; Swift `AccessoryBar.swift` and the prototype use `-` (bullet) instead of `[[`. The app-ui.md line is stale.
14. **Tab-bar icons — done.** Prototype uses custom 18-unit glyphs; Swift uses SF Symbols. Visual differences are expected; no change needed.
15. **Note-bar and sheet detent — done.** Prototype half 430, full 780 on an 844 frame; Swift uses native `presentationDetents([.medium, .large])` (`PanelSheet.swift`, `PendingSheet.swift`).
16. **Grid gap — open.** Prototype slash grid gap 10; Swift `InkMetrics.gridGap` 12.

## 7. Not verified
- The Swift views for the palette, pending sheet, trash, settings body and the Home row layout were not read in full; their values are taken from the prototype and app-ui.md. The section 6 deltas were checked against the Swift files cited there.
- The prototype's exact cascade was resolved by reading the later `#inkIp` blocks. The line numbers are approximate (±5 lines).
- The prototype and the app were not run. Screenshots, `ui-check.sh` and the iPhone walk were not run.

[Partial result. To continue this subagent, call Agent again with resume_task_id="explore#2".]
