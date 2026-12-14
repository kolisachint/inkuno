# Typography — North Star + Step Plan

> Companion to `docs/design/app-ui.md` §3 (tokens) and §14 (this step's proposal).
> Nothing here changes code by itself — see `app-ui.md` §1 for the flow.

## 1. North-star tokens

Desktop note, V4.2 (owner decision, 2026-12-10; the prototype `docs/design/prototypes/v4.2-desktop.html`
is the reference for the CSS). The body is 16 px; the UI chrome keeps its size.

| Role | Face | Size (px @1x) | Line-height / spacing |
|------|------|---------------|------------------------|
| Body (paragraph, list item, task, quote line) | Inter Regular | 16 | 27/16 (1.68) |
| Block gap | — | 9 px above each body block (paragraph, list item, quote or callout line) | — |
| H1 | Source Serif 4 SemiBold (600) | 32 | 1.3; room above 6 px |
| H2 | Source Serif 4 SemiBold (600) | 23 | 1.3; room above 22 px |
| H3 | Inter SemiBold (600) | 18 | 1.33; room above 16 px |
| H4 | Inter SemiBold (600) | 16 | 1.4; room above 16 px |
| H5 / H6 | Inter Medium (500); H6 soft colour | 16 (the body) | the body's line; room above 22 px |
| Inline code (in body, lists, tables) | JetBrains Mono Regular | 0.86 of the line (13 on a 15 body): see below | follows the line |
| Inline code (in a heading) | JetBrains Mono Regular | 0.86 of the heading's size | follows the heading |
| Code blocks | JetBrains Mono Regular | 13 | 20/13 (≈1.54) |
| Table cells, table rows (source) | Inter Regular | 14 | 20/14 (≈1.43) |
| Table header | Inter SemiBold (600) | 14 | 20/14 |
| Quote, list, task, footnote text | Inter Regular, as body | 16 | as body |
| Metadata, front matter, footnote lines | Inter Regular, `soft` token | 13 | 20/13 |
| Metadata (counts, hints) | Inter | 12 | `soft` token, WCAG AA 4.5:1 |
| Measure | — | **800 px** at body 16 | follows zoom (`Page::measure`) |

Sizes scale with the text size preference (`t.size / 16`, `Prefs::SIZE`). The table's values are
`theme::type_scale` (`crates/inkuno-ui/src/theme.rs`); the editor reads them in
`crates/inkuno-markdown/src/editor/layout.rs`.

**Current line.** The line the caret is on has a 2 px accent bar in the left margin, 14 px from the
text and inset 4 px top and bottom (the prototype's `.b.live::before`). It is drawn in
`crates/inkuno-markdown/src/editor/paint.rs` while the editor has focus.

**Sidebar rows** are 30 px high and the tab is 28 px, both as the prototype's CSS (`.row`, `.tab`). Weights are the static Inter cuts;
gpui 0.2.2 has no letter-spacing, so headings get no tracking.

**iOS follows the same tokens (2026-12-08, owner).** The iPhone note editor draws this table as
the desktop does, so both look the same: `ios/Inkuno/Theme/Tokens.swift` (`InkType`) and
`ios/Inkuno/Editor/MarkdownStyler.swift` hold the values. Line heights are absolute (body 23 on 15,
code and table 20, headings their size times their leading), not a multiple of the font, which
was 1.6 and made body lines about 1.94 em. The block gap is 9 px above each body block, a heading
takes the title room of the desktop, and a blank line between blocks is only that gap unless the
caret is on it. The default note text size is 15 for a new install (`NoteTextSize.defaultValue`);
a stored size is read as it was. Known difference: iOS sets table cells in JetBrains Mono, not
Inter, because its column padding counts monospace columns. Inline code is 0.86 of its line on
both platforms.

**Inline code is 0.86 of its line (2026-12-13, owner: at the line's size it looked bigger than
Inter).** The prototypes draw it at 0.86 em (`code.ic`). On iOS the styler sets the span's size
(`InkType.inlineCodeScale`), in body text, headings and table cells. gpui shapes a whole line at
one font size (`TextRun` carries no size), so the desktop bundles JetBrains Mono Inline: copies of
the four JetBrains Mono files whose em is 1163 units, not 1000, so the same glyphs draw at 86% of
the line's size (`scripts/inline_mono_font.py`, standard library only; `inline_mono` in
`crates/inkuno-ui/src/assets.rs`). Code lines keep the full face at the code size. A code face the
user chose has no smaller copy, so its inline code stays the size of the line.

Principles: variable fonts, **bundled locally** with OFL licence notices
(no download, no system dependency), **user-changeable later** via the
existing `font` / `mono` prefs overrides (`apply_fonts`, `crates/inkuno-ui/src/assets.rs:67`;
`crates/inkuno-logic/src/prefs.rs:7-8`).

## 2. Where Inkuno is today (verified)

**Decision (2026-12-08, owner, final): the default font stack, on desktop and iOS, is Inter for
text, JetBrains Mono for code and STIX Two Math for LaTeX formulas, all bundled.** Each is
changeable in Settings (`font`, `mono`, `math`). Hiragino Sans and PlemolJP Console NF are no
longer preferred defaults (commit `c9ae309` made them so; undone here): they are offered in the
choice lists when installed, and used only when chosen.
iOS uses the same defaults: the bundled Inter, JetBrains Mono and STIX Two Math, with the same
Settings pickers. The Swift side (`ios/`, `FontSettings`) applies the choices, and the Rust core
exposes them through `math_font_names` and `set_math_font` in `inkuno-ffi`.

- Bundled faces: **Inter** (text, body, headings and page titles) and **JetBrains Mono** (code
  blocks, inline code, and any monospace use), both under `crates/inkuno-ui/assets/fonts/` with
  OFL notices. **STIX Two Math** (formulas) is embedded by the `latex-rust` crate
  (`MathFont::stix_two_math()`); its OFL notice is `crates/inkuno-ui/assets/fonts/LICENSE-STIX-Two-Math.txt`.
  - Inter: eight static cuts (`Inter-Regular.otf`, `Inter-Italic.otf`, `Inter-Medium.otf`,
    `Inter-MediumItalic.otf`, `Inter-SemiBold.otf`, `Inter-SemiBoldItalic.otf`, `Inter-Bold.otf`,
    `Inter-BoldItalic.otf`; Inter 3.19 desktop OTFs). gpui 0.2 cannot pick a weight from a variable font, so each weight is a static file.
  - JetBrains Mono: variable regulars (`JetBrainsMono[wght].ttf`,
    `JetBrainsMono-Italic[wght].ttf`) plus static `JetBrainsMono-Bold.ttf` and
    `JetBrainsMono-BoldItalic.ttf`.
- All fourteen files are listed in `FONT_FILES` (`crates/inkuno-ui/src/assets.rs`) and
  registered by `init_fonts`.
- Exposed as `sans()` / `mono()` in `crates/inkuno-ui/src/assets.rs`. Titles draw
  with `sans()` in semibold (`crates/inkuno-markdown/src/editor/layout.rs`); code spans use `mono()`.
- The chains (`TEXT_CHAIN`, `CODE_CHAIN`, `crates/inkuno-ui/src/assets.rs`) are bundled-first:
  text is Inter, then the system UI font; code is JetBrains Mono. `apply_fonts` picks each face:
  the family chosen in prefs (`font` / `mono`, `crates/inkuno-logic/src/prefs.rs`) if installed,
  else the first installed face of its chain, else the bundled face. The formulas' face is
  handed to `inkuno_figures::set_math_font(&prefs.math)` by the same call: the chosen family
  when it has an OpenType `MATH` table, else STIX Two Math (`crates/inkuno-figures/src/math.rs`).
  The iOS core exports the same choice (`set_math_font`, `math_font_names` in `inkuno-ffi`).
- Plex Sans and Plex Mono are no longer bundled nor in any chain; they match only for people who
  have them installed and choose them.
- The serif is Source Serif 4 SemiBold (SIL OFL, `SourceSerif4-Semibold.otf`, licence in
  `LICENSE-Source-Serif.txt`), in `FONT_FILES` (`crates/inkuno-ui/src/assets.rs`) and in the iOS
  resources. Its family is `assets::serif()` (`BUNDLED_SERIF`, "Source Serif 4"). H1 and H2 are drawn
  in it (`layout.rs`, the run's font, weight semibold). See §5, question 5.
- Page widths are Narrow 560 / **Normal 800** / Wide 960 / Full
  (`crates/inkuno-ui/src/theme.rs:47-56`), width follows zoom
  (`Page::measure`, `crates/inkuno-ui/src/theme.rs:44-54`), default Normal
  (`Page::of` fallback `crates/inkuno-ui/src/theme.rs:34`, `crates/inkuno-logic/src/prefs.rs:28`).
  800 px landed 2026-11-08 as the Normal measure (option (a) in `app-ui.md` §14).

## 3. Bundling proof (this step) — historical

> **Historical, resolved.** This was the staging step. Its outcome is live now (§2), and
> the names below no longer exist in the code: `InterVariable*.ttf` were replaced by the
> static Inter cuts, `INTER_FILES` / `JETBRAINS_MONO_FILES` were folded into `FONT_FILES`,
> and the test `north_star_fonts_are_bundled` is now `bundled_fonts_are_real_fonts`
> (`crates/inkuno-ui/src/assets.rs:518`). The blocker for flipping the default (P1) is
> resolved too: static bold cuts ship next to the variables. P2 (the `theme.rs` tokens) is not.

Staged in `crates/inkuno-ui/assets/fonts/`, SIL OFL with licence notices alongside:

| File | Bytes | Source |
|------|-------|--------|
| `InterVariable.ttf` (upright) | 879 708 | Inter 4.1 release zip (`github.com/rsms/inter`) |
| `InterVariable-Italic.ttf` | 910 252 | Inter 4.1 release zip |
| `JetBrainsMono[wght].ttf` (upright) | 300 144 | `JetBrains/JetBrainsMono` `fonts/variable` |
| `JetBrainsMono-Italic[wght].ttf` | 308 832 | `JetBrains/JetBrainsMono` `fonts/variable` |
| `LICENSE-Inter.txt` / `LICENSE-JetBrains-Mono.txt` | OFL 1.1 | same upstreams |
| Plex files + `LICENSE-IBM-Plex.txt` | unchanged | still the active default |

Wired in `crates/inkuno-ui/src/assets.rs:326-343` as `INTER_FILES` / `JETBRAINS_MONO_FILES`
(`include_bytes!`, compile-verified paths), deliberately **not** added to
`FONT_FILES` (`crates/inkuno-ui/src/assets.rs:22`): Plex stays the default until the token
flip. `cargo test north_star_fonts_are_bundled`
(`crates/inkuno-ui/src/assets.rs:355`) asserts the four files are non-trivial TrueType.

Why staged, not flipped:

P1. **gpui 0.2 cannot embolden a variable font** (`crates/inkuno-ui/src/assets.rs:10-12`;
   book `troubleshooting.md#bold-text-is-not-bold`). Flipping the default to
   variable-only Inter/JetBrains Mono would lose bold until the text engine
   learns synthetic bold or static bold cuts ship next to the variables.
2. **The size/weight tokens live in `theme.rs`** (tabs crew's file) — the flip
   (family swap + any weight-token adjustments) goes with the token change,
   not with the bundling.

## 4. 800 px measure — migration path (LANDED 2026-11-08: option (a), adjust Normal 720 → 800)

Landed per the user's final call (option (a) in `app-ui.md` §14): Normal is now
800, no new width variant. The edit list below is the landing record
(`app-ui.md` §10.4 lock released for this change):

1. `crates/inkuno-ui/src/theme.rs:47-56` — `Page::measure`: change the `Normal` base
   (option (a)), or add a variant + key + label (option (b):
   `Page::ALL` line 20, `key()` line 24, `label()` line 37, `of()` line 34).
2. `crates/inkuno-ui/src/theme.rs:530-537` — test `page_width_follows_the_text_size`:
   `px(720.)` → `px(800.)`, `px(1440.)` → `px(1600.)`.
3. `crates/inkuno-markdown/src/editor/mod.rs:181` — `MAX_WIDTH: px(720.)` → `px(800.)`
   (initial `width`/`room`, lines 489-490, follow automatically).
4. `crates/inkuno-markdown/src/editor/table.rs:120-128` — `table_room` / `table_lead` need no
   logic change (room derives from pane, lead centers on the measure), but
   `crates/inkuno-markdown/src/editor/mod.rs:795-805` (`tables_get_room_by_setting`) hard-codes
   the 720 arithmetic (`table_lead(..., px(952.), text)` 116 → 76): update.
5. `crates/inkuno/src/shell/tests/window.rs:423`
   (`window_buttons_leave_the_header_and_the_title_clear`) — the button-row
   overlap asserts (lines 459-460) are measure-independent; the narrow/wide
   branch (line 480: `pane.size.width < editor::MAX_WIDTH + px(48.)`) adapts
   automatically (threshold 768 → 848; all six `(window, panel)` cases keep
   their branch — re-run to confirm, no assert edits expected). Same for the
   tabs/comment clearance asserts (lines 539-542).
6. `crates/inkuno/src/shell/tests/end_to_end/md_tables.rs:167-188` — Column-mode wrap test:
   a wider measure moves the wrap points, so the magic offsets
   (`start + 140`, `start + 80`, `start + 40`) will need re-tuning; re-run and
   adjust (wrap concern from `app-ui.md` §10.4).
7. Page-width pref needs no key change under option (a):
   `crates/inkuno-logic/src/prefs.rs:15,28,36,53` (`page` key round-trips),
   `crates/inkuno/src/shell/settings.rs:34,41` (`Setting::Page` list renders labels).
   Under option (b), add the key + label + `Page::of` round-trip.
8. Book follow-ups: done. The book named bundled Plex in `settings.md`,
   `compatibility.md` and `introduction.md`; those now say Inter and JetBrains Mono.

## 5. Open questions

1. **800 px: adjust Normal or add a width?** → decided: option (a), landed 2026-11-08 (`app-ui.md` §14).
2. **Bold story for variable fonts** → resolved: static bold cuts ship next to the
   variables (§2), so bold works without a gpui upgrade.
3. **CJK fallback chain** (`crates/inkuno-ui/src/assets.rs:46-49`: `needs_system_font` sends
   CJK characters to a system font; Plex, Inter and JetBrains Mono have no CJK glyphs) —
   still TBD beyond that routing.
4. **Weight tokens** (`semibold` headings? medium UI?) ship with the
   `theme.rs` flip, not here.
5. **Serif for H1/H2** → resolved (V4.2, 2026-12-10): the IBM Plex Serif files were replaced by
   Source Serif 4 SemiBold (`assets::serif()`), and H1 and H2 are drawn in it.
6. **iOS is not yet on the 16 px body.** The desktop default moved to 16 px (`Prefs::SIZE`);
   `ios/Inkuno/Theme/Tokens.swift` still holds the 15 px table above.
