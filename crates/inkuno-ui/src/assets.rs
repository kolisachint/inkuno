//! What ships inside the binary: the Inter and JetBrains Mono text faces, the Source Serif 4
//! SemiBold serif (`serif()`), and the icons (16 px SVG drawn as code).

use std::{
    borrow::Cow,
    sync::{OnceLock, RwLock},
};

use gpui::{App, AssetSource, Hsla, SharedString, div, prelude::*, rgb, svg};

use crate::theme::Theme;
use inkuno_logic::prefs::Prefs;

/// Installed fonts, collected at startup.
pub static FAMILIES: OnceLock<Vec<&'static str>> = OnceLock::new();

/// The bundled faces, registered by `init_fonts` before any choice is made: each chain ends on one.
const BUNDLED_TEXT: &str = "Inter";
const BUNDLED_CODE: &str = "JetBrains Mono";

/// JetBrains Mono at 86% of the size, for inline code beside the sans (`inline_mono`): gpui shapes a
/// line at one size, so the smaller face is a copy whose em is larger (unitsPerEm 1163, not 1000)
/// under its own family name. Made by `scripts/inline_mono_font.py`; same OFL licence, which reserves
/// no font name.
const BUNDLED_INLINE_CODE: &str = "JetBrains Mono Inline";

/// The text face's chain, first installed wins: the bundled Inter, then the system UI font. Inter
/// is always registered, so `.SystemUIFont` is in practice never reached; it stays in the chain as
/// the stated order. Hiragino Sans is not in the chain: it is chosen in the settings when installed.
const TEXT_CHAIN: [&str; 2] = [BUNDLED_TEXT, ".SystemUIFont"];

/// The code face's chain: the bundled JetBrains Mono, always registered. PlemolJP Console NF is not
/// in the chain: it is chosen in the settings when installed (see `mono_draws_cjk`).
const CODE_CHAIN: [&str; 1] = [BUNDLED_CODE];

/// The Japanese monospace face that draws CJK characters itself, so code keeps it for them.
const PLEMOL_CONSOLE: &str = "PlemolJP Console NF";

/// Fonts (text, code) in use: the chosen ones, otherwise the defaults.
static FONTS: RwLock<(&str, &str)> = RwLock::new((BUNDLED_TEXT, BUNDLED_CODE));

/// Inter (text) and JetBrains Mono (code), SIL OFL (`assets/fonts/`, `LICENSE-Inter.txt`
/// and `LICENSE-JetBrains-Mono.txt`), in the binary: the app has its fonts without installing
/// anything. gpui 0.2 cannot pick a weight from a variable font, so Inter ships as eight static
/// cuts (regular, medium, semibold and bold, each with its italic); JetBrains Mono pairs its
/// staged variable regulars with static bolds (one family either way, so bold and semibold keep
/// working). Plex Sans and Plex Mono are no longer bundled nor in the font chains below. Source
/// Serif 4 SemiBold (SIL OFL, `LICENSE-Source-Serif.txt`) is the serif, `BUNDLED_SERIF`. The last
/// four are JetBrains Mono Inline (`BUNDLED_INLINE_CODE`), the same cuts drawn smaller.
pub const FONT_FILES: [&[u8]; 17] = [
    include_bytes!("../assets/fonts/Inter-Regular.otf"),
    include_bytes!("../assets/fonts/Inter-Italic.otf"),
    include_bytes!("../assets/fonts/Inter-Bold.otf"),
    include_bytes!("../assets/fonts/Inter-BoldItalic.otf"),
    include_bytes!("../assets/fonts/Inter-Medium.otf"),
    include_bytes!("../assets/fonts/Inter-MediumItalic.otf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.otf"),
    include_bytes!("../assets/fonts/Inter-SemiBoldItalic.otf"),
    include_bytes!("../assets/fonts/JetBrainsMono[wght].ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Italic[wght].ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-BoldItalic.ttf"),
    include_bytes!("../assets/fonts/SourceSerif4-Semibold.otf"),
    include_bytes!("../assets/fonts/JetBrainsMonoInline[wght].ttf"),
    include_bytes!("../assets/fonts/JetBrainsMonoInline-Italic[wght].ttf"),
    include_bytes!("../assets/fonts/JetBrainsMonoInline-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMonoInline-BoldItalic.ttf"),
];

pub fn sans() -> &'static str {
    FONTS.read().unwrap().0
}

pub fn mono() -> &'static str {
    FONTS.read().unwrap().1
}

/// The face of code inside a line of text (`` `code` `` in a paragraph, a list or a table): the
/// bundled JetBrains Mono drawn at 86% (`BUNDLED_INLINE_CODE`), so it sits at the sans' size as in
/// the prototypes. A code face the user chose is kept at full size: there is no smaller copy of it.
pub fn inline_mono() -> &'static str {
    inline_face(mono())
}

/// The inline face for the code face `face` (see `inline_mono`).
fn inline_face(face: &'static str) -> &'static str {
    if face == BUNDLED_CODE {
        BUNDLED_INLINE_CODE
    } else {
        face
    }
}

/// The bundled serif's family name: Source Serif 4, SemiBold (`SourceSerif4-Semibold.otf`).
pub const BUNDLED_SERIF: &str = "Source Serif 4";

/// The serif face: the bundled Source Serif 4 SemiBold.
pub fn serif() -> &'static str {
    BUNDLED_SERIF
}

/// Whether the code face in use draws CJK itself: only PlemolJP Console NF does (a Japanese
/// monospace), so code keeps its face for such characters and their columns stay aligned.
pub fn mono_draws_cjk() -> bool {
    draws_cjk(mono())
}

/// Whether the code face `face` draws CJK itself (see `mono_draws_cjk`).
fn draws_cjk(face: &str) -> bool {
    face == PLEMOL_CONSOLE
}

/// The bundled fonts have no CJK glyphs, and gpui draws a box for them in an italic or monospace run (the
/// regular and bold sans find a system font): such characters take the upright sans. An installed
/// Hiragino Sans or PlemolJP Console NF does have them; the check does not look at the face in use,
/// and the upright sans draws them with either.
pub fn needs_system_font(c: char) -> bool {
    matches!(c, '\u{2E80}'..='\u{FFEF}' | '\u{20000}'..='\u{3FFFF}')
}

pub fn init_fonts(cx: &mut App) {
    let face = sans();
    inkuno_figures::svg::register_fonts(&FONT_FILES, face, face, mono());
    cx.text_system()
        .add_fonts(FONT_FILES.iter().map(|f| Cow::Borrowed(*f)).collect())
        .ok();
    FAMILIES.get_or_init(|| {
        let mut names = cx.text_system().all_font_names();
        // gpui used to list its special system font itself; the settings still offer it.
        names.push(".SystemUIFont".to_string());
        // The smaller copy of JetBrains Mono is for inline code only, not a face to choose.
        names.retain(|n| n != BUNDLED_INLINE_CODE);
        names.sort();
        names.dedup();
        let names: &'static [String] = names.leak();
        names.iter().map(String::as_str).collect()
    });
}

/// The face a font setting resolves to: the chosen family when `installed` has it, else the first
/// family of `chain` that is installed, else `bundled`. Pure, so the order is tested without a
/// text system.
pub fn pick_font(
    chosen: &str,
    installed: &[&'static str],
    chain: &[&'static str],
    bundled: &'static str,
) -> &'static str {
    let known = |name: &str| installed.iter().copied().find(|i| *i == name);
    known(chosen)
        .or_else(|| chain.iter().find_map(|w| known(w)))
        .unwrap_or(bundled)
}

/// Puts the settings' fonts in use: the chosen one when installed, else the first installed face
/// of `TEXT_CHAIN` or `CODE_CHAIN`, else the bundled one (`BUNDLED_TEXT`, `BUNDLED_CODE`). The
/// formulas' face is handed to `inkuno_figures` the same way (STIX Two Math when none is chosen).
pub fn apply_fonts(prefs: &Prefs) {
    let installed = FAMILIES.get().map_or(&[][..], Vec::as_slice);
    *FONTS.write().unwrap() = (
        pick_font(&prefs.font, installed, &TEXT_CHAIN, BUNDLED_TEXT),
        pick_font(&prefs.mono, installed, &CODE_CHAIN, BUNDLED_CODE),
    );
    inkuno_figures::set_math_font(&prefs.math);
}

/// Icons embedded in the binary (1.2 px strokes on a 16 px grid).
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let shapes = match path {
            "minimize.svg" => r#"<path d="M4 8H12"/>"#,
            "maximize.svg" => r#"<path d="M4.5 4.5H11.5V11.5H4.5Z"/>"#,
            "restore.svg" => {
                r#"<path d="M3.5 6.5H9.5V12.5H3.5Z"/><path d="M10 8.5H12.5V3.5H7.5V6"/>"#
            }
            "close.svg" => r#"<path d="M4.5 4.5L11.5 11.5M11.5 4.5L4.5 11.5"/>"#,
            "copy.svg" => {
                r#"<rect x="6" y="6" width="7.5" height="7.5" rx="1.5"/><path d="M10 4A1.5 1.5 0 0 0 8.5 2.5H4A1.5 1.5 0 0 0 2.5 4V8.5A1.5 1.5 0 0 0 4 10"/>"#
            }
            "check.svg" => r#"<path d="M4 8.5L7 11L12 5"/>"#,
            // Icons of the palette commands and of a table's bar.
            "c-bold.svg" => {
                r#"<path d="M5 3.5H9A2.2 2.2 0 0 1 9 8H5ZM5 8H9.6A2.25 2.25 0 0 1 9.6 12.5H5Z"/>"#
            }
            "c-italic.svg" => r#"<path d="M7 3.5H12M4 12.5H9M9.5 3.5L6.5 12.5"/>"#,
            "c-underline.svg" => r#"<path d="M4.5 3V7.5A3.5 3.5 0 0 0 11.5 7.5V3M3.5 13.5H12.5"/>"#,
            "c-strike.svg" => {
                r#"<path d="M11 4.5C10.5 3.6 9.4 3 8 3C6.3 3 5 3.9 5 5.2C5 6.3 5.9 6.9 7 7.3M3 8.5H13M10.2 9.5C10.7 10 11 10.5 11 11.1C11 12.4 9.7 13.2 8 13.2C6.4 13.2 5.2 12.6 4.7 11.6"/>"#
            }
            "c-highlight.svg" => r#"<path d="M9.5 3L13 6.5L7.5 12H4V8.5ZM3 13.5H13"/>"#,
            "c-heading.svg" => r#"<path d="M3 3.5V12.5M9 3.5V12.5M3 8H9M11.5 8.5L13 7.5V12.5"/>"#,
            "c-text.svg" => r#"<path d="M3.5 4.5V3.5H12.5V4.5M8 3.5V12.5M6.5 12.5H9.5"/>"#,
            "c-quote.svg" => r#"<path d="M3.5 3.5V12.5M6.5 5H12.5M6.5 8H12.5M6.5 11H10.5"/>"#,
            "c-up.svg" => r#"<path d="M8 12.5V3.5M4.5 7L8 3.5L11.5 7"/>"#,
            "c-down.svg" => r#"<path d="M8 3.5V12.5M4.5 9L8 12.5L11.5 9"/>"#,
            "c-left.svg" => r#"<path d="M12.5 8H3.5M7 4.5L3.5 8L7 11.5"/>"#,
            "c-right.svg" => r#"<path d="M3.5 8H12.5M9 4.5L12.5 8L9 11.5"/>"#,
            "c-ins-left.svg" => {
                r#"<rect x="7.5" y="2.5" width="6" height="11" rx="1"/><path d="M2.5 8H5.5M4 6.5V9.5"/>"#
            }
            "c-ins-right.svg" => {
                r#"<rect x="2.5" y="2.5" width="6" height="11" rx="1"/><path d="M10.5 8H13.5M12 6.5V9.5"/>"#
            }
            "c-ins-above.svg" => {
                r#"<rect x="2.5" y="7.5" width="11" height="6" rx="1"/><path d="M8 2.5V5.5M6.5 4H9.5"/>"#
            }
            "c-ins-below.svg" => {
                r#"<rect x="2.5" y="2.5" width="11" height="6" rx="1"/><path d="M8 10.5V13.5M6.5 12H9.5"/>"#
            }
            "c-sort-az.svg" => r#"<path d="M2.5 12L4.5 5L6.5 12M3.2 9.8H5.8M9 5H12.5L9 12H12.5"/>"#,
            "c-sort-za.svg" => r#"<path d="M2.5 5H6L2.5 12H6M9 12L11 5L13 12M9.7 9.8H12.3"/>"#,
            "c-transpose.svg" => {
                r#"<path d="M3.5 3.5H9.5M3.5 3.5V9.5M12.5 6.5V12.5H6.5M11 11L5 5"/>"#
            }
            "c-select-row.svg" => {
                r#"<rect x="2.5" y="6" width="11" height="4" rx="1"/><path d="M2.5 3H13.5M2.5 13H13.5"/>"#
            }
            "c-select-col.svg" => {
                r#"<rect x="6" y="2.5" width="4" height="11" rx="1"/><path d="M3 2.5V13.5M13 2.5V13.5"/>"#
            }
            "c-cut.svg" => {
                r#"<circle cx="4.5" cy="11.5" r="1.8"/><circle cx="11.5" cy="11.5" r="1.8"/><path d="M5.8 10.2L11.5 3M10.2 10.2L4.5 3"/>"#
            }
            "c-paste.svg" => {
                r#"<rect x="3.5" y="3" width="9" height="10.5" rx="1.5"/><path d="M6 3V2.5H10V3M6 7H10M6 10H9"/>"#
            }
            "c-undo.svg" => r#"<path d="M5.5 4L3 6.5L5.5 9M3 6.5H9.5A3 3 0 0 1 9.5 12.5H6"/>"#,
            "c-redo.svg" => r#"<path d="M10.5 4L13 6.5L10.5 9M13 6.5H6.5A3 3 0 0 0 6.5 12.5H10"/>"#,
            "c-comment.svg" => {
                r#"<path d="M3 4A1.5 1.5 0 0 1 4.5 2.5H11.5A1.5 1.5 0 0 1 13 4V9.5A1.5 1.5 0 0 1 11.5 11H7L4 13.5V11H4.5A1.5 1.5 0 0 1 3 9.5Z"/>"#
            }
            "c-outline.svg" => r#"<path d="M3 4H13M5.5 8H13M8 12H13"/>"#,
            // Project artwork: the right panel's toggle, a panel on the window's right third (the `c-split` family).
            "c-rpanel.svg" => {
                r#"<rect x="2.5" y="3.5" width="11" height="9" rx="2"/><path d="M10.5 3.5V12.5"/>"#
            }
            "c-calendar.svg" => {
                r#"<rect x="2.5" y="3.5" width="11" height="10" rx="1.5"/><path d="M2.5 6.5H13.5M5.5 2.5V4.5M10.5 2.5V4.5"/>"#
            }
            "c-split.svg" => {
                r#"<rect x="2.5" y="3" width="11" height="10" rx="1.5"/><path d="M8 3V13"/>"#
            }
            "c-split-down.svg" => {
                r#"<rect x="2.5" y="3" width="11" height="10" rx="1.5"/><path d="M2.5 8H13.5"/>"#
            }
            "c-titlebar.svg" => {
                r#"<rect x="2.5" y="3" width="11" height="10" rx="1.5"/><path d="M2.5 6H13.5"/>"#
            }
            "c-zoom-in.svg" => {
                r#"<circle cx="7" cy="7" r="4.2"/><path d="M10.2 10.2L13 13M5.3 7H8.7M7 5.3V8.7"/>"#
            }
            "c-zoom-out.svg" => {
                r#"<circle cx="7" cy="7" r="4.2"/><path d="M10.2 10.2L13 13M5.3 7H8.7"/>"#
            }
            "c-zoom-reset.svg" => {
                r#"<circle cx="7" cy="7" r="4.2"/><path d="M10.2 10.2L13 13M5.5 7H8.5M5.5 7.01"/>"#
            }
            "c-quit.svg" => r#"<path d="M9.5 3H12.5V13H9.5M6.5 5L3.5 8L6.5 11M3.5 8H10"/>"#,
            // Three strokes: the menu of all commands.
            "menu.svg" => r#"<path d="M3 4.5H13M3 8H13M3 11.5H13"/>"#,
            "info.svg" => r#"<circle cx="8" cy="8" r="5.5"/><path d="M8 7.5V11M8 5V5.2"/>"#,
            "alert.svg" => r#"<path d="M8 2.5L14 13H2ZM8 6.5V9.5M8 11.3V11.5"/>"#,
            "spinner.svg" => r#"<path d="M8 2.5A5.5 5.5 0 1 1 2.5 8"/>"#,
            "tree.svg" => r#"<path d="M3 3.5H10M3 3.5V12H6M3 7.75H6M8.5 7.75H13M8.5 12H13"/>"#,
            "clock.svg" => r#"<circle cx="8" cy="8" r="5.5"/><path d="M8 5V8L10 9.5"/>"#,
            "search.svg" => r#"<circle cx="7" cy="7" r="3.5"/><path d="M9.7 9.7L12.5 12.5"/>"#,
            // Lines of text and a magnifier: searching in the notes' text.
            "find-text.svg" => {
                r#"<path d="M2.5 3.5H12.5M2.5 6.5H7M2.5 9.5H5.5"/><circle cx="10.5" cy="9.5" r="2.5"/><path d="M12.3 11.3L14 13"/>"#
            }
            "plus.svg" => r#"<path d="M8 3.5V12.5M3.5 8H12.5"/>"#,
            // The context menus' own rows: rename, move to, duplicate, open beside.
            "move.svg" => r#"<path d="M2.5 8H13.5M10.5 5L13.5 8L10.5 11M5.5 5L2.5 8L5.5 11"/>"#,
            "duplicate.svg" => {
                r#"<rect x="5.5" y="5.5" width="8" height="8" rx="1.5"/><path d="M10.5 3.5V3A1 1 0 0 0 9.5 2H3.5A1 1 0 0 0 2.5 3V9A1 1 0 0 0 3.5 10H5.5"/>"#
            }
            "external.svg" => {
                r#"<path d="M9 3H13V7M13 3L7.5 8.5M11 9.5V12.5A1 1 0 0 1 10 13.5H3.5A1 1 0 0 1 2.5 12.5V6A1 1 0 0 1 3.5 5H6.5"/>"#
            }
            // Six dots: a block's handle.
            "grip.svg" => {
                r#"<path d="M6 3.5V3.6M10 3.5V3.6M6 8V8.1M10 8V8.1M6 12.5V12.6M10 12.5V12.6" stroke-width="2.2"/>"#
            }
            "help.svg" => {
                r#"<circle cx="8" cy="8" r="5.5"/><path d="M6.4 6.6A1.6 1.6 0 1 1 8 8.4V9.2M8 11.2V11.3"/>"#
            }
            // What a row of the tree is: a folder (shut, open), a note, a picture, a diagram, any other file.
            "folder.svg" => {
                r#"<path d="M2.5 5A1 1 0 0 1 3.5 4H6.5L8 5.5H12.5A1 1 0 0 1 13.5 6.5V11.5A1 1 0 0 1 12.5 12.5H3.5A1 1 0 0 1 2.5 11.5Z"/>"#
            }
            "folder-open.svg" => {
                r#"<path d="M2.5 11.5V4.5A1 1 0 0 1 3.5 3.5H6.5L8 5H11.5A1 1 0 0 1 12.5 6V8M2.5 11.5L4.2 8H14L12.3 12.5H3.5A1 1 0 0 1 2.5 11.5Z"/>"#
            }
            "note.svg" => {
                r#"<path d="M4.5 2.5H9.5L12.5 5.5V13.5H4.5ZM9.5 2.5V5.5H12.5M6.5 8.5H10.5M6.5 11H9.5"/>"#
            }
            "file.svg" => r#"<path d="M4.5 2.5H9.5L12.5 5.5V13.5H4.5ZM9.5 2.5V5.5H12.5"/>"#,
            "image.svg" => {
                r#"<rect x="2.5" y="3.5" width="11" height="9" rx="1"/><circle cx="6" cy="7" r="1"/><path d="M3 12L7 8.5L9.5 11L11 9.5L13.5 12"/>"#
            }
            "diagram.svg" => {
                r#"<rect x="2.5" y="2.5" width="5" height="4.5" rx="1"/><circle cx="11" cy="11" r="2.5"/><path d="M7 4.8H10.5V8.5M5 7V11H8.5"/>"#
            }
            // Project artwork (not Nucleo): the slash menu's quote, divider, formula and date icons.
            "quote.svg" => r#"<path d="M3 5.5H6.5V9L4.5 12M9 5.5H12.5V9L10.5 12"/>"#,
            "rule.svg" => r#"<path d="M2.5 8H13.5"/>"#,
            "comment.svg" => {
                r#"<path d="M3 4.5A1.5 1.5 0 0 1 4.5 3H11.5A1.5 1.5 0 0 1 13 4.5V9.5A1.5 1.5 0 0 1 11.5 11H7.5L5 13V11H4.5A1.5 1.5 0 0 1 3 9.5Z"/>"#
            }
            "math.svg" => r#"<path d="M12.5 3.5H3.5L8 8.2L3.5 12.5H12.5"/>"#,
            "calendar.svg" => {
                r#"<rect x="2.5" y="3.5" width="11" height="10" rx="1.2"/><path d="M2.5 6.5H13.5M5.5 2V4.5M10.5 2V4.5"/>"#
            }
            "chevron-right.svg" => r#"<path d="M6.5 4.5L10 8L6.5 11.5"/>"#,
            "chevron-left.svg" => r#"<path d="M9.5 4.5L6 8L9.5 11.5"/>"#,
            "chevron-down.svg" => r#"<path d="M4.5 6.5L8 10L11.5 6.5"/>"#,
            "tag.svg" => r#"<path d="M6.5 3L5 13M11 3L9.5 13M3.5 6H13M3 10H12.5"/>"#,
            "trash.svg" => {
                r#"<path d="M3 4.5H13M6.5 4.5V3H9.5V4.5M4.5 4.5L5 13H11L11.5 4.5M6.8 7V10.5M9.2 7V10.5"/>"#
            }
            // An arrow toward a disk: a copy put somewhere safe, not an archive box.
            "backup.svg" => {
                r#"<path d="M8 2V8M5.5 5.5L8 8L10.5 5.5"/><rect x="2.5" y="9.5" width="11" height="4" rx="1"/><path d="M11 11.5H11.2"/>"#
            }
            // An arrow coming into a note: a curved arrow read as "undo" next to back and forward.
            "backlink.svg" => {
                r#"<path d="M7 4.5V3.5A1 1 0 0 1 8 2.5H11L13.5 5V12.5A1 1 0 0 1 12.5 13.5H8A1 1 0 0 1 7 12.5V11.5"/><path d="M2.5 8H10M7.5 5.5L10 8L7.5 10.5"/>"#
            }
            "code.svg" => r#"<path d="M5.5 4.5L2.5 8L5.5 11.5M10.5 4.5L13.5 8L10.5 11.5"/>"#,
            "list-bullet.svg" => {
                r#"<path d="M6.5 4H13.5M6.5 8H13.5M6.5 12H13.5M3 4H3.1M3 8H3.1M3 12H3.1"/>"#
            }
            "list-number.svg" => {
                r#"<path d="M7 4H13.5M7 8H13.5M7 12H13.5M2.7 3.6L3.8 3V5.4M2.7 8.4A1 1 0 0 1 4.4 9C4.4 9.7 3 10.4 2.7 11H4.5"/>"#
            }
            // The assistant: a four-point sparkle, drawn for this app.
            "assistant.svg" => {
                r#"<path d="M8 2.5Q8.6 7.4 13.5 8Q8.6 8.6 8 13.5Q7.4 8.6 2.5 8Q7.4 7.4 8 2.5Z"/>"#
            }
            "list-task.svg" => {
                r#"<rect x="2.5" y="2.5" width="3.5" height="3.5" rx="0.8"/><path d="M3.2 4.3L4 5L5.4 3.4M8 4.3H13.5M8 11.7H13.5"/><rect x="2.5" y="10" width="3.5" height="3.5" rx="0.8"/>"#
            }
            // The Tasks place (v6): a ticked box, as in the prototype and the iPhone tab bar.
            "tasks.svg" => {
                r#"<rect x="2.7" y="2.7" width="10.6" height="10.6" rx="2.6"/><path d="M5.4 8L7.2 9.8L10.6 6.4"/>"#
            }
            "table.svg" => {
                r#"<rect x="2.5" y="3" width="11" height="10" rx="1.2"/><path d="M2.5 6.5H13.5M2.5 9.8H13.5M7 3V13"/>"#
            }
            "row-add.svg" => {
                r#"<rect x="2.5" y="2.5" width="11" height="6" rx="1"/><path d="M2.5 5.5H13.5M8 10.6V13.8M6.4 12.2H9.6"/>"#
            }
            "col-add.svg" => {
                r#"<rect x="2.5" y="2.5" width="6" height="11" rx="1"/><path d="M5.5 2.5V13.5M12 6.4V9.6M10.4 8H13.6"/>"#
            }
            "row-del.svg" => {
                r#"<rect x="2.5" y="2.5" width="11" height="6" rx="1"/><path d="M2.5 5.5H13.5M6.4 12.2H9.6"/>"#
            }
            "col-del.svg" => {
                r#"<rect x="2.5" y="2.5" width="6" height="11" rx="1"/><path d="M5.5 2.5V13.5M10.4 8H13.6"/>"#
            }
            "format.svg" => r#"<path d="M4 11.5L8 3L12 11.5M5.4 8.4H10.6M3 14H13"/>"#,
            "link.svg" => {
                r#"<path d="M6.9 9.1A2.4 2.4 0 0 0 10.3 9.1L12.2 7.2A2.4 2.4 0 0 0 8.8 3.8L8 4.6M9.1 6.9A2.4 2.4 0 0 0 5.7 6.9L3.8 8.8A2.4 2.4 0 0 0 7.2 12.2L8 11.4"/>"#
            }
            "heart.svg" => {
                r#"<path d="M8 13C3.5 9.8 2.5 7.6 2.5 5.9A2.6 2.6 0 0 1 8 4.9A2.6 2.6 0 0 1 13.5 5.9C13.5 7.6 12.5 9.8 8 13Z"/>"#
            }
            "pencil.svg" => {
                r#"<path d="M3 13L3.6 10L10.8 2.8L13.2 5.2L6 12.4ZM9.4 4.2L11.8 6.6"/>"#
            }
            "export.svg" => r#"<path d="M8 2.5V10M5 7L8 10L11 7M3 13H13"/>"#,
            "target.svg" => {
                r#"<circle cx="8" cy="8" r="2"/><path d="M8 2.5V5M8 11V13.5M2.5 8H5M11 8H13.5"/>"#
            }
            "file-plus.svg" => {
                r#"<path d="M4 2.5H9L12.5 6V12.5A1 1 0 0 1 11.5 13.5H4.5A1 1 0 0 1 3.5 12.5V3.5A1 1 0 0 1 4.5 2.5Z"/><path d="M8 7.7V11M6.4 9.35H9.6"/>"#
            }
            "folder-plus.svg" => {
                r#"<path d="M2.5 4.5A1 1 0 0 1 3.5 3.5H6.5L8 5H12.5A1 1 0 0 1 13.5 6V11.5A1 1 0 0 1 12.5 12.5H3.5A1 1 0 0 1 2.5 11.5Z"/><path d="M8 7.2V10.4M6.4 8.8H9.6"/>"#
            }
            "unfold.svg" => r#"<path d="M4.5 6.5L8 3.5L11.5 6.5M4.5 9.5L8 12.5L11.5 9.5"/>"#,
            "fold.svg" => r#"<path d="M4.5 3.5L8 6.5L11.5 3.5M4.5 12.5L8 9.5L11.5 12.5"/>"#,
            "expand.svg" => {
                r#"<path d="M9.5 3.5H12.5V6.5M6.5 12.5H3.5V9.5M12.5 3.5L9 7M3.5 12.5L7 9"/>"#
            }
            "shrink.svg" => {
                r#"<path d="M12.5 6.5H9.5V3.5M3.5 9.5H6.5V12.5M9.5 6.5L13 3M6.5 9.5L3 13"/>"#
            }
            "replace-one.svg" => {
                r#"<path d="M2.5 5H7.5"/><path d="M9 3.5H10.5A2.5 2.5 0 0 1 13 6V12M10.8 10L13 12.2L15.2 10"/><path d="M2.5 9.5H7.5" stroke-dasharray="1.5 1.5"/>"#
            }
            "replace-all.svg" => {
                r#"<path d="M2.5 3.5H7.5M2.5 7H7.5M2.5 10.5H7.5"/><path d="M9 3.5H10.5A2.5 2.5 0 0 1 13 6V12M10.8 10L13 12.2L15.2 10"/>"#
            }
            "in-selection.svg" => {
                r#"<path d="M5 3H3.5V13H5M11 3H12.5V13H11"/><path d="M6 6.5H10M6 9.5H9"/>"#
            }
            "theme.svg" => {
                r#"<circle cx="8" cy="8" r="5.5"/><path d="M8 2.5A5.5 5.5 0 0 1 8 13.5Z" fill="black"/>"#
            }
            // Project artwork (not Nucleo): the Settings row's gear, drawn in the set's stroke style
            // on the 16 px grid: a hub and eight teeth.
            "gear.svg" => {
                r#"<circle cx="8" cy="8" r="2.25"/><path d="M8 1.5V3.5M8 12.5V14.5M1.5 8H3.5M12.5 8H14.5M3.3 3.3L4.7 4.7M11.3 11.3L12.7 12.7M3.3 12.7L4.7 11.3M11.3 4.7L12.7 3.3"/>"#
            }
            // Nib of the app mark, `packaging/linux/com.inkuno.Inkuno.svg` (the crafted icon's
            // nib, slit and wave), on a 16 px grid: its 16 px-tuned geometry from the proposal
            // (slit circle r 50, slit width 44 on a 512 grid), ×1/32 here. The slit is a knockout
            // cut into the nib and ends above the tip, so the nib stays joined at the point. The
            // outline is one path (exterior and slit wound oppositely), so no fill rule is needed.
            // The ink stroke is the `logo-ink.svg` layer below: gpui paints each SVG
            // as an alpha mask in one color, so the two colors need two layers.
            "logo.svg" => {
                r##"<path fill="#20232B" d="M3.78 6.59 L5.19 2.69 L10.81 2.69 L12.22 6.59 L8.00 12.66 Z M9.56 6.69 L9.56 6.59 L9.55 6.48 L9.53 6.38 L9.51 6.28 L9.48 6.19 L9.44 6.09 L9.40 6.00 L9.35 5.91 L9.30 5.82 L9.24 5.74 L9.17 5.66 L9.10 5.58 L9.03 5.51 L8.95 5.45 L8.87 5.39 L8.78 5.33 L8.69 5.29 L8.60 5.24 L8.50 5.21 L8.40 5.18 L8.30 5.16 L8.20 5.14 L8.10 5.13 L8.00 5.12 L7.90 5.13 L7.80 5.14 L7.70 5.16 L7.60 5.18 L7.50 5.21 L7.40 5.24 L7.31 5.29 L7.22 5.33 L7.13 5.39 L7.05 5.45 L6.97 5.51 L6.90 5.58 L6.83 5.66 L6.76 5.74 L6.70 5.82 L6.65 5.91 L6.60 6.00 L6.56 6.09 L6.52 6.19 L6.49 6.28 L6.47 6.38 L6.45 6.48 L6.44 6.59 L6.44 6.69 L6.44 6.79 L6.45 6.89 L6.47 6.99 L6.49 7.09 L6.52 7.19 L6.56 7.29 L6.60 7.38 L6.65 7.47 L6.70 7.56 L6.76 7.64 L6.83 7.72 L6.90 7.79 L6.97 7.86 L7.05 7.93 L7.13 7.99 L7.22 8.04 L7.31 8.09 L7.31 8.09 L7.31 10.25 L7.32 10.34 L7.34 10.43 L7.36 10.51 L7.40 10.59 L7.45 10.67 L7.51 10.74 L7.58 10.80 L7.66 10.85 L7.74 10.89 L7.82 10.91 L7.91 10.93 L8.00 10.94 L8.09 10.93 L8.18 10.91 L8.26 10.89 L8.34 10.85 L8.42 10.80 L8.49 10.74 L8.55 10.67 L8.60 10.59 L8.64 10.51 L8.66 10.43 L8.68 10.34 L8.69 10.25 L8.69 8.09 L8.69 8.09 L8.78 8.04 L8.87 7.99 L8.95 7.93 L9.03 7.86 L9.10 7.79 L9.17 7.72 L9.24 7.64 L9.30 7.56 L9.35 7.47 L9.40 7.38 L9.44 7.29 L9.48 7.19 L9.51 7.09 L9.53 6.99 L9.55 6.89 L9.56 6.79 Z"/>"##
            }
            // Cobalt ink wave of `packaging/linux/com.inkuno.Inkuno.svg` (`M108 447 C172 414 216 415
            // 259 429 C315 447 361 444 404 424`, width 52 on a 512 grid, ×1/32 here, round caps).
            // Overlaid on `logo.svg` by `logo`.
            "logo-ink.svg" => {
                r##"<path d="M3.375 13.96875 C5.375 12.9375 6.75 12.96875 8.09375 13.40625 C9.84375 13.96875 11.28125 13.875 12.625 13.25" fill="none" stroke="#4263EB" stroke-width="1.625" stroke-linecap="round"/>"##
            }
            // Icons given to notes and folders.
            _ => match ICON_SET.iter().find(|(file, _)| *file == path) {
                Some((_, shapes)) => shapes,
                None => return Ok(None),
            },
        };
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="black" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">{shapes}</svg>"#
        );
        Ok(Some(Cow::Owned(svg.into_bytes())))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// Icons to give a note, a file or a folder: the drawn file, and its shapes
/// in the 16-unit square of the other icons. The kept name is the file name without `i-` or `.svg`.
pub const ICON_SET: &[(&str, &str)] = &[
    (
        "i-star.svg",
        r#"<path d="M8 2.5L9.7 6.1L13.6 6.6L10.7 9.3L11.5 13.2L8 11.3L4.5 13.2L5.3 9.3L2.4 6.6L6.3 6.1Z"/>"#,
    ),
    (
        "i-heart.svg",
        r#"<path d="M8 13C8 13 2.5 9.8 2.5 6.2A2.8 2.8 0 0 1 8 5A2.8 2.8 0 0 1 13.5 6.2C13.5 9.8 8 13 8 13Z"/>"#,
    ),
    (
        "i-bookmark.svg",
        r#"<path d="M4.5 2.5H11.5V13.5L8 11L4.5 13.5Z"/>"#,
    ),
    (
        "i-flag.svg",
        r#"<path d="M4 13.5V2.5M4 3H12L10 5.75L12 8.5H4"/>"#,
    ),
    (
        "i-pin.svg",
        r#"<path d="M8 14C8 14 3.5 9.8 3.5 6.5A4.5 4.5 0 0 1 12.5 6.5C12.5 9.8 8 14 8 14Z"/><circle cx="8" cy="6.5" r="1.5"/>"#,
    ),
    (
        "i-target.svg",
        r#"<circle cx="8" cy="8" r="5.5"/><circle cx="8" cy="8" r="2.5"/><path d="M8 8V8.1"/>"#,
    ),
    (
        "i-done.svg",
        r#"<circle cx="8" cy="8" r="5.5"/><path d="M5.5 8.2L7.3 10L10.5 6"/>"#,
    ),
    ("i-bolt.svg", r#"<path d="M9 2L4 9H8L7 14L12 7H8Z"/>"#),
    (
        "i-home.svg",
        r#"<path d="M2.5 7.5L8 3L13.5 7.5M4 6.5V13H12V6.5M6.8 13V9.5H9.2V13"/>"#,
    ),
    (
        "i-book.svg",
        r#"<path d="M3.5 3H11.5A1 1 0 0 1 12.5 4V13H4.5A1 1 0 0 1 3.5 12ZM3.5 11.5A1 1 0 0 1 4.5 10.5H12.5M6 5.5H10"/>"#,
    ),
    (
        "i-work.svg",
        r#"<rect x="2.5" y="5" width="11" height="8" rx="1"/><path d="M6 5V3.5H10V5M2.5 8.5H13.5"/>"#,
    ),
    (
        "i-school.svg",
        r#"<path d="M1.5 6.5L8 3.5L14.5 6.5L8 9.5ZM4.5 8V11C4.5 12 6 12.8 8 12.8S11.5 12 11.5 11V8"/>"#,
    ),
    (
        "i-calendar.svg",
        r#"<rect x="2.5" y="3.5" width="11" height="10" rx="1"/><path d="M2.5 6.5H13.5M5.5 2.5V4.5M10.5 2.5V4.5"/>"#,
    ),
    (
        "i-clock.svg",
        r#"<circle cx="8" cy="8" r="5.5"/><path d="M8 5V8L10 9.5"/>"#,
    ),
    (
        "i-inbox.svg",
        r#"<path d="M2.5 9L4.5 3.5H11.5L13.5 9V12.5H2.5ZM2.5 9H6A2 2 0 0 0 10 9H13.5"/>"#,
    ),
    (
        "i-archive.svg",
        r#"<path d="M2.5 3H13.5V6H2.5ZM3.5 6V13H12.5V6M6.5 8.5H9.5"/>"#,
    ),
    (
        "i-idea.svg",
        r#"<path d="M6 11.5H10M6.5 13.5H9.5M5.5 9.5A4 4 0 1 1 10.5 9.5C10 10 10 10.5 10 11.5H6C6 10.5 6 10 5.5 9.5Z"/>"#,
    ),
    (
        "i-rocket.svg",
        r#"<path d="M8 2C10.5 3.5 11.5 6 11 9.5L9.5 11H6.5L5 9.5C4.5 6 5.5 3.5 8 2ZM6.5 11L5 13.5M9.5 11L11 13.5M8 11V13.5"/><circle cx="8" cy="6.5" r="1"/>"#,
    ),
    (
        "i-person.svg",
        r#"<circle cx="8" cy="5.5" r="2.5"/><path d="M3 13.5C3 10.8 5.2 9.5 8 9.5S13 10.8 13 13.5"/>"#,
    ),
    (
        "i-chat.svg",
        r#"<path d="M2.5 3.5H13.5V10.5H7L4.5 13V10.5H2.5Z"/>"#,
    ),
    (
        "i-mail.svg",
        r#"<rect x="2.5" y="3.5" width="11" height="9" rx="1"/><path d="M2.5 4.5L8 8.5L13.5 4.5"/>"#,
    ),
    (
        "i-globe.svg",
        r#"<circle cx="8" cy="8" r="5.5"/><path d="M2.5 8H13.5M8 2.5C6 4.5 6 11.5 8 13.5M8 2.5C10 4.5 10 11.5 8 13.5"/>"#,
    ),
    (
        "i-plane.svg",
        r#"<path d="M14 2L2 7L6.5 9L8.5 14ZM6.5 9L14 2"/>"#,
    ),
    (
        "i-cart.svg",
        r#"<path d="M2 3H4L5.5 10H12L13.5 5H4.5"/><circle cx="6.5" cy="12.5" r="1"/><circle cx="11" cy="12.5" r="1"/>"#,
    ),
    (
        "i-money.svg",
        r#"<circle cx="8" cy="8" r="5.5"/><path d="M9.8 6.2C9.5 5.5 8.8 5.2 8 5.2C7 5.2 6.2 5.7 6.2 6.6C6.2 8.4 9.8 7.6 9.8 9.4C9.8 10.3 9 10.8 8 10.8C7.2 10.8 6.5 10.5 6.2 9.8M8 4V5.2M8 10.8V12"/>"#,
    ),
    (
        "i-chart.svg",
        r#"<path d="M3 13.5V2.5M3 13.5H13.5M5.5 11V8M8 11V5M10.5 11V7"/>"#,
    ),
    (
        "i-code.svg",
        r#"<path d="M5.5 4.5L2.5 8L5.5 11.5M10.5 4.5L13.5 8L10.5 11.5M9 3.5L7 12.5"/>"#,
    ),
    (
        "i-terminal.svg",
        r#"<rect x="2.5" y="3" width="11" height="10" rx="1"/><path d="M5 6.5L7 8L5 9.5M8.5 10H11"/>"#,
    ),
    (
        "i-data.svg",
        r#"<ellipse cx="8" cy="4" rx="4.5" ry="1.8"/><path d="M3.5 4V12C3.5 13 5.5 13.8 8 13.8S12.5 13 12.5 12V4M3.5 8C3.5 9 5.5 9.8 8 9.8S12.5 9 12.5 8"/>"#,
    ),
    (
        "i-tool.svg",
        r#"<path d="M13 4.8A3 3 0 0 1 9 7.6L4.6 12.5A1.2 1.2 0 0 1 3 11L7.6 6.6A3 3 0 0 1 10.6 2.6L8.9 4.3L9.3 6.2L11.2 6.6Z"/>"#,
    ),
    (
        "i-lock.svg",
        r#"<rect x="3.5" y="7" width="9" height="6.5" rx="1"/><path d="M5.5 7V5A2.5 2.5 0 0 1 10.5 5V7"/>"#,
    ),
    (
        "i-key.svg",
        r#"<circle cx="5.5" cy="10.5" r="2.5"/><path d="M7.3 8.7L13 3M11 5L12.5 6.5M9.5 6.5L10.5 7.5"/>"#,
    ),
    (
        "i-music.svg",
        r#"<path d="M6 12V4L12 3V11"/><circle cx="4.5" cy="12" r="1.5"/><circle cx="10.5" cy="11" r="1.5"/>"#,
    ),
    (
        "i-camera.svg",
        r#"<path d="M2.5 5.5H5L6 4H10L11 5.5H13.5V12.5H2.5Z"/><circle cx="8" cy="8.8" r="2"/>"#,
    ),
    (
        "i-gift.svg",
        r#"<rect x="2.5" y="6" width="11" height="2.5"/><path d="M3.5 8.5V13.5H12.5V8.5M8 6V13.5M8 6C8 6 6 6 5.5 4.5C5.2 3.4 7 2.8 8 6ZM8 6C8 6 10 6 10.5 4.5C10.8 3.4 9 2.8 8 6Z"/>"#,
    ),
    (
        "i-cup.svg",
        r#"<path d="M3.5 6H11V10.5A2.5 2.5 0 0 1 8.5 13H6A2.5 2.5 0 0 1 3.5 10.5ZM11 7H12A1.5 1.5 0 0 1 12 10H11M5.5 2.5V4M8.5 2.5V4"/>"#,
    ),
    (
        "i-health.svg",
        r#"<path d="M6.5 2.5H9.5V6.5H13.5V9.5H9.5V13.5H6.5V9.5H2.5V6.5H6.5Z"/>"#,
    ),
    (
        "i-leaf.svg",
        r#"<path d="M3 13C3 7 6 3 13 3C13 10 9 13 3 13ZM3 13L9 7"/>"#,
    ),
    (
        "i-sun.svg",
        r#"<circle cx="8" cy="8" r="2.8"/><path d="M8 1.8V3.2M8 12.8V14.2M1.8 8H3.2M12.8 8H14.2M3.6 3.6L4.6 4.6M11.4 11.4L12.4 12.4M3.6 12.4L4.6 11.4M11.4 4.6L12.4 3.6"/>"#,
    ),
    (
        "i-moon.svg",
        r#"<path d="M13 9.5A5.5 5.5 0 1 1 6.5 3A4.5 4.5 0 0 0 13 9.5Z"/>"#,
    ),
];

/// The app logo: the mark of `packaging/linux/com.inkuno.Inkuno.svg` (nib with a knockout
/// slit, cobalt wave) on a 16 px grid. gpui paints an SVG as an alpha mask in a single color,
/// hence the two layers. The wave is `#4263EB` on every theme; the nib is `#20232B` on a light
/// theme and the theme's text colour on a dark one, where the charcoal would vanish into the
/// ground (see `logo_nib_color`).
///
/// Its only caller is the About page (`shell/settings_tab.rs`).
/// The colour of the logo's nib: the charcoal `#20232B` on a light theme, the theme's text on a
/// dark one. Dark is told as the theme does it: a background under half lightness.
fn logo_nib_color(t: Theme) -> Hsla {
    if t.bg.l < 0.5 {
        t.text
    } else {
        Hsla::from(rgb(0x20232b))
    }
}

pub fn logo(t: Theme) -> impl IntoElement {
    let layer = |path: &'static str, color: Hsla| {
        svg()
            .path(path)
            .absolute()
            .inset_0()
            .flex_none()
            .text_color(color)
    };
    div()
        .size(t.px(15.))
        .flex_none()
        .relative()
        .child(layer("logo.svg", logo_nib_color(t)))
        .child(layer("logo-ink.svg", Hsla::from(rgb(0x4263eb))))
}

#[cfg(test)]
mod tests {
    use super::{
        BUNDLED_CODE, BUNDLED_INLINE_CODE, BUNDLED_TEXT, CODE_CHAIN, FONT_FILES, TEXT_CHAIN,
        draws_cjk, inline_face, logo_nib_color, pick_font,
    };
    use crate::theme::Theme;
    use gpui::{Hsla, WindowAppearance, rgb};
    use inkuno_logic::prefs::Prefs;

    /// The pick order of the default chains: the chosen face when installed, then the chain in
    /// its order, then the bundled face (which is what a machine with none of the chain gets).
    /// The bundled faces come first: Hiragino Sans and PlemolJP Console NF are picked only when
    /// the settings name them.
    #[test]
    fn font_pick_order() {
        let text = |chosen: &str, installed: &[&'static str]| {
            pick_font(chosen, installed, &TEXT_CHAIN, BUNDLED_TEXT)
        };
        let code = |chosen: &str, installed: &[&'static str]| {
            pick_font(chosen, installed, &CODE_CHAIN, BUNDLED_CODE)
        };
        // Nothing from the chains installed: the bundled faces.
        assert_eq!(text("", &[]), "Inter");
        assert_eq!(text("", &["Arial"]), "Inter");
        assert_eq!(code("", &["Arial"]), "JetBrains Mono");
        // Installed but not chosen: the bundled faces still win, Hiragino Sans and PlemolJP included.
        assert_eq!(text("", &["Hiragino Sans", "Inter"]), "Inter");
        assert_eq!(
            code("", &["PlemolJP Console NF", "JetBrains Mono"]),
            "JetBrains Mono"
        );
        assert_eq!(code("", &["PlemolJP Console NF"]), "JetBrains Mono");
        // The system UI font comes after Inter: it is picked only when Inter is missing.
        assert_eq!(text("", &[".SystemUIFont"]), ".SystemUIFont");
        assert_eq!(text("", &[".SystemUIFont", "Inter"]), "Inter");
        // An explicit choice wins when installed, and falls back to the chain when not.
        assert_eq!(text("Arial", &["Arial", "Hiragino Sans", "Inter"]), "Arial");
        assert_eq!(
            text("Hiragino Sans", &["Hiragino Sans", "Inter"]),
            "Hiragino Sans"
        );
        assert_eq!(text("Georgia", &["Hiragino Sans", "Inter"]), "Inter");
        assert_eq!(code("Menlo", &["Menlo", "PlemolJP Console NF"]), "Menlo");
        assert_eq!(
            code("PlemolJP Console NF", &["PlemolJP Console NF"]),
            "PlemolJP Console NF"
        );
        assert_eq!(code("Menlo", &["JetBrains Mono"]), "JetBrains Mono");
        assert_eq!(code(".SystemUIFont", &["JetBrains Mono"]), "JetBrains Mono");
    }

    /// Only the PlemolJP face keeps CJK in code: the other code faces take the upright sans for it.
    #[test]
    fn only_plemol_draws_cjk_in_code() {
        assert!(draws_cjk("PlemolJP Console NF"));
        assert!(!draws_cjk(BUNDLED_CODE));
        assert!(!draws_cjk("Menlo"));
        assert!(CODE_CHAIN.iter().all(|f| !draws_cjk(f)));
    }

    /// The nib keeps its charcoal on a light theme and turns to the text colour on a dark one,
    /// where the charcoal would vanish into the ground.
    #[test]
    fn logo_nib_is_charcoal_on_light_and_text_on_dark() {
        let theme = |name: &str| {
            Theme::of(
                &Prefs::parse(&format!("theme={name}\n")),
                WindowAppearance::Light,
            )
        };
        let charcoal = Hsla::from(rgb(0x20232b));
        let light = theme("Light");
        assert!(light.bg.l >= 0.5, "Light is not a light theme");
        assert_eq!(logo_nib_color(light), charcoal);
        let dark = theme("Dark");
        assert!(dark.bg.l < 0.5, "Dark is not a dark theme");
        assert_eq!(logo_nib_color(dark), dark.text);
        assert_ne!(logo_nib_color(dark), charcoal);
    }

    /// The bundled text and code faces are real font files: Inter (static cuts), JetBrains
    /// Mono (variable regulars, static bolds), the Source Serif 4 serif and JetBrains Mono Inline.
    /// Seventeen non-trivial files, TrueType (`00 01 00 00`) or CFF-flavoured OpenType (`OTTO`).
    #[test]
    fn bundled_fonts_are_real_fonts() {
        assert_eq!(FONT_FILES.len(), 17);
        for (i, f) in FONT_FILES.iter().enumerate() {
            assert!(
                f.len() > 100_000,
                "bundled font {i} is suspiciously small: {} bytes",
                f.len()
            );
            let magic = &f[0..4];
            assert!(
                magic == [0x00, 0x01, 0x00, 0x00] || magic == *b"OTTO",
                "bundled font {i} is neither TrueType nor OpenType"
            );
        }
    }

    /// Every Inter weight the UI asks for resolves to its own cut under the family name "Inter"
    /// (the 3.19 medium and semibold files name themselves "Inter Medium" in name ID 1).
    #[test]
    fn inter_resolves_every_weight() {
        use resvg::usvg::fontdb::{Database, Family, Query, Stretch, Style, Weight};
        let mut db = Database::new();
        FONT_FILES[..8]
            .iter()
            .for_each(|f| db.load_font_data(f.to_vec()));
        for (wanted, italic) in [
            (400, false),
            (500, false),
            (600, false),
            (700, false),
            (500, true),
            (600, true),
            (700, true),
        ] {
            let query = Query {
                families: &[Family::Name("Inter")],
                weight: Weight(wanted),
                stretch: Stretch::Normal,
                style: if italic { Style::Italic } else { Style::Normal },
            };
            let id = db
                .query(&query)
                .unwrap_or_else(|| panic!("no Inter face for weight {wanted} italic {italic}"));
            let face = db.face(id).unwrap();
            assert_eq!(
                face.weight.0, wanted,
                "Inter weight {wanted} italic {italic} resolved to {}",
                face.weight.0
            );
        }
    }

    /// A font file's unitsPerEm, read from its `head` table.
    fn units_per_em(font: &[u8]) -> u16 {
        let be16 = |at: usize| u16::from_be_bytes([font[at], font[at + 1]]);
        let be32 =
            |at: usize| u32::from_be_bytes([font[at], font[at + 1], font[at + 2], font[at + 3]]);
        let head = (0..usize::from(be16(4)))
            .map(|i| 12 + 16 * i)
            .find(|&at| &font[at..at + 4] == b"head")
            .expect("a head table");
        be16(be32(head + 8) as usize + 18)
    }

    /// JetBrains Mono Inline is JetBrains Mono drawn at 86%: each of its four files has the em of its
    /// twin made larger (1000 to 1163), and every weight and slant inline code asks for resolves
    /// under its own family name, so it never stands in for the full-size face.
    #[test]
    fn inline_mono_is_jetbrains_mono_drawn_smaller() {
        use resvg::usvg::fontdb::{Database, Family, Query, Stretch, Style, Weight};
        for (full, inline) in FONT_FILES[8..12].iter().zip(&FONT_FILES[13..17]) {
            assert_eq!(units_per_em(full), 1000);
            assert_eq!(units_per_em(inline), 1163);
            let scale = 1000. / f32::from(units_per_em(inline));
            assert!((scale - 0.86).abs() < 0.001, "inline scale {scale}");
        }
        let mut db = Database::new();
        FONT_FILES[13..]
            .iter()
            .for_each(|f| db.load_font_data(f.to_vec()));
        for (wanted, italic) in [(400, false), (700, false), (400, true), (700, true)] {
            let query = Query {
                families: &[Family::Name(BUNDLED_INLINE_CODE)],
                weight: Weight(wanted),
                stretch: Stretch::Normal,
                style: if italic { Style::Italic } else { Style::Normal },
            };
            assert!(
                db.query(&query).is_some(),
                "no inline face for weight {wanted} italic {italic}"
            );
        }
        assert!(
            db.faces()
                .all(|f| f.families.iter().all(|(n, _)| n != BUNDLED_CODE))
        );
    }

    /// Inline code takes the smaller copy only of the bundled code face; a chosen one stays itself.
    #[test]
    fn inline_code_face_follows_the_code_face() {
        assert_eq!(inline_face(BUNDLED_CODE), BUNDLED_INLINE_CODE);
        assert_eq!(inline_face("Menlo"), "Menlo");
        assert_eq!(inline_face("PlemolJP Console NF"), "PlemolJP Console NF");
    }
}
