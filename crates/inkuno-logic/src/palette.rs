//! The colours of the two built-in themes, Dark and Light (the Quiet look), as plain data.
//!
//! Two readers. The desktop (`inkuno-ui`, `theme.rs`) builds its `Theme` from `Seeds`: the raw
//! inputs, which it reads from here, then its own contrast rules. The iPhone app reads `Palette`
//! through `inkuno-ffi` (`quietPalette(dark:)`): the colours the desktop paints, resolved for each
//! appearance, plus the few tokens only iOS has. `inkuno-ui`'s tests check that its `Theme` still
//! paints the `Palette` values, so the two cannot drift apart.
//!
//! Colours are `0xRRGGBB`; a colour drawn with an alpha has an `*_alpha` fraction of 1 beside it.

/// The raw inputs of a Quiet theme: what `inkuno-ui` derives its `Theme` from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seeds {
    /// `bg`, `text`, `dim`, `accent`, `code_bg`, `panel`, `border`, in the order of
    /// `inkuno-ui`'s `THEMES`.
    pub seeds: [u32; 7],
    pub link: u32,
    pub ground: u32,
    /// Comment, keyword, string, number, type, call (`inkuno-ui` `syntax` slots).
    pub syntax: [u32; 6],
    pub todo_box: f32,
    pub dots: f32,
    pub quote_bar: u32,
    pub chip: u32,
    pub chip_line: u32,
    pub code_line: u32,
    pub gutter: u32,
    pub gutter_num: u32,
    pub th: u32,
    /// The colour of the table lines and the ring: black in Light, white in Dark.
    pub grid: u32,
    pub table_alpha: f32,
    pub ring_alpha: f32,
    /// NOTE, TIP, IMPORTANT, WARNING, CAUTION, before the desktop's legibility fix.
    pub alerts: [u32; 5],
    pub popover: u32,
    pub caution: u32,
}

/// The raw inputs of Dark, the built-in theme that follows a dark system.
pub const DARK_SEEDS: Seeds = Seeds {
    seeds: [
        0x1b1f1d, 0xe8ebe8, 0x7a837d, 0x7cc4a0, 0x202523, 0x232825, 0x3a423d,
    ],
    link: 0x93d1b1,
    ground: 0x131614,
    syntax: [0x8d9096, 0xe06c75, 0xd8b25c, 0xc58af9, 0x6cb6ff, 0x98c379],
    todo_box: 0.40,
    dots: 0.40,
    quote_bar: 0x4e5f54,
    chip: 0x252b28,
    chip_line: 0x364039,
    code_line: 0x2e3531,
    gutter: 0x1e2321,
    gutter_num: 0x5b645e,
    th: 0x232926,
    grid: 0xffffff,
    table_alpha: 0.12,
    ring_alpha: 0.12,
    alerts: [0x6ea6ff, 0x7cc4a0, 0xa98bff, 0xe0a23c, 0xff7b72],
    popover: 0x232825,
    caution: 0xff7b72,
};

/// The raw inputs of Light, the built-in theme that follows a light system.
pub const LIGHT_SEEDS: Seeds = Seeds {
    seeds: [
        0xffffff, 0x1c1f1d, 0x858b86, 0x2f6f57, 0xf7f7f3, 0xffffff, 0xcfd2cc,
    ],
    link: 0x2f6f57,
    ground: 0xf2f1ec,
    syntax: [0x8d9096, 0xb2565c, 0x89713a, 0x9759b3, 0x3878b1, 0x5f7e43],
    todo_box: 0.40,
    dots: 0.45,
    quote_bar: 0xb7c4b9,
    chip: 0xf1f2ec,
    chip_line: 0xe0e3db,
    code_line: 0xe5e6df,
    gutter: 0xf2f2ed,
    gutter_num: 0xa3a8a3,
    th: 0xf4f4ef,
    grid: 0x000000,
    table_alpha: 0.09,
    ring_alpha: 0.08,
    alerts: [0x2f6fd6, 0x2f8a57, 0x7c4dd6, 0xa8650a, 0xc93a3a],
    popover: 0xfdfdfb,
    caution: 0xc93a3a,
};

/// The alphas of the hover, pressed and pill washes: the text colour at these alphas, in Dark and in
/// every derived theme (`theme.rs` `Theme::of`). Light has its own (`LIGHT.hover_alpha` and the others).
pub const HOVER_ALPHA: f32 = 0.07;
pub const PRESSED_ALPHA: f32 = 0.13;
pub const PILL_ALPHA: f32 = 0.072;

/// Every colour the iPhone app draws the Quiet look with, resolved for one appearance.
///
/// Where the desktop paints a token, its value is here: the seed when the desktop paints the seed,
/// else the colour its contrast rules give (`theme.rs` `Theme::of`; the tests there pin each one).
/// The iPhone-only tokens (`page`, `side_ink_alpha`, `icon`, the segmented control, `field`,
/// the toast, `tint`, `highlight`, `scrim`, `add_ink`, `delete_ink`, `soft`) keep the iPhone's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    // Surfaces
    pub page: u32,
    pub ground: u32,
    pub sheet: u32,

    // Ink
    pub ink: u32,
    pub soft: u32,
    pub faint: u32,
    pub icon: u32,
    /// The sidebar's ink: `ink` at this alpha.
    pub side_ink_alpha: f64,

    // Interaction washes. Hover, pressed and pill are `ink` at their alpha.
    pub line: u32,
    pub hover_alpha: f64,
    pub pressed_alpha: f64,
    pub pill_alpha: f64,

    // Accent and links
    pub accent: u32,
    /// Text and icons drawn on the accent (a filled button or chip): white on the light accent, deep green on the
    /// dark theme's mint, as the prototype's `--on-accent`.
    pub on_accent: u32,
    /// The selection: `selection` at `selection_alpha`.
    pub selection: u32,
    pub selection_alpha: f64,
    pub link: u32,
    pub tint: u32,
    pub highlight: u32,
    pub highlight_alpha: f64,

    // Code, tables, quotes
    pub code_background: u32,
    pub code_line: u32,
    pub gutter: u32,
    pub gutter_number: u32,
    pub table_header: u32,
    /// The table lines: `table_line` at `table_line_alpha`.
    pub table_line: u32,
    pub table_line_alpha: f64,
    pub chip: u32,
    pub chip_line: u32,
    pub popover: u32,
    pub quote: u32,

    // Controls
    pub segment: u32,
    pub segment_on: u32,
    pub field: u32,

    // Syntax highlighting
    pub syntax_comment: u32,
    pub syntax_keyword: u32,
    pub syntax_string: u32,
    pub syntax_number: u32,
    pub syntax_type: u32,
    pub syntax_function: u32,

    // Callout alerts: NOTE, TIP, IMPORTANT, WARNING, CAUTION
    pub alert_note: u32,
    pub alert_tip: u32,
    pub alert_important: u32,
    pub alert_warning: u32,
    pub alert_caution: u32,

    // Toast
    pub toast: u32,
    pub toast_ink: u32,

    // Pending changes: the washes of added and removed lines (opaque, over the sheet), and the
    // iPhone's inks for their text
    pub add_wash: u32,
    pub delete_wash: u32,
    pub add_ink: u32,
    pub delete_ink: u32,

    // Comments: the passage wash (`comment_wash` at `comment_wash_alpha`) and the mark
    pub comment_wash: u32,
    pub comment_wash_alpha: f64,
    pub comment_dot: u32,

    // Scrim, destructive
    pub scrim: u32,
    pub scrim_alpha: f64,
    pub red: u32,
}

/// Dark: the desktop's Dark look, as its contrast rules resolve it.
pub const DARK: Palette = Palette {
    page: 0x0e100f,
    ground: DARK_SEEDS.ground,
    sheet: DARK_SEEDS.seeds[0],
    ink: DARK_SEEDS.seeds[1],
    soft: 0xa3aba5,
    faint: DARK_SEEDS.seeds[2],
    icon: 0xc2c9c4,
    side_ink_alpha: 0.84,
    line: DARK_SEEDS.seeds[2],
    hover_alpha: HOVER_ALPHA as f64,
    pressed_alpha: PRESSED_ALPHA as f64,
    pill_alpha: PILL_ALPHA as f64,
    // The prototype's #7cc4a0, lifted by the desktop's contrast rule (4.5:1 as text on the sheet and the selection).
    accent: 0x8acaaa,
    on_accent: 0x0f1f17,
    selection: DARK_SEEDS.seeds[3],
    selection_alpha: 0.26,
    link: DARK_SEEDS.link,
    // Pre-blended: the accent at 13 % over the sheet.
    tint: 0x28342e,
    highlight: DARK_SEEDS.seeds[3],
    highlight_alpha: 0.16,
    code_background: DARK_SEEDS.seeds[4],
    code_line: DARK_SEEDS.code_line,
    gutter: DARK_SEEDS.gutter,
    gutter_number: DARK_SEEDS.gutter_num,
    table_header: DARK_SEEDS.th,
    table_line: DARK_SEEDS.grid,
    table_line_alpha: DARK_SEEDS.table_alpha as f64,
    chip: DARK_SEEDS.chip,
    chip_line: DARK_SEEDS.chip_line,
    popover: DARK_SEEDS.popover,
    quote: DARK_SEEDS.quote_bar,
    segment: 0x202523,
    segment_on: 0x3a433e,
    field: DARK_SEEDS.seeds[6],
    syntax_comment: DARK_SEEDS.syntax[0],
    syntax_keyword: DARK_SEEDS.syntax[1],
    syntax_string: DARK_SEEDS.syntax[2],
    syntax_number: DARK_SEEDS.syntax[3],
    syntax_type: DARK_SEEDS.syntax[4],
    syntax_function: DARK_SEEDS.syntax[5],
    alert_note: DARK_SEEDS.alerts[0],
    alert_tip: DARK_SEEDS.alerts[1],
    alert_important: DARK_SEEDS.alerts[2],
    alert_warning: DARK_SEEDS.alerts[3],
    alert_caution: DARK_SEEDS.alerts[4],
    toast: 0xe8ebe8,
    toast_ink: 0x1b1f1d,
    add_wash: 0x20452b,
    delete_wash: 0x422322,
    add_ink: 0x7fe0a6,
    delete_ink: 0xff9d96,
    comment_wash: 0xe8b01e,
    comment_wash_alpha: 0.22,
    comment_dot: 0xf0c040,
    scrim: 0x000000,
    scrim_alpha: 0.45,
    red: DARK_SEEDS.caution,
};

/// Light: the desktop's Light look, as its contrast rules resolve it.
pub const LIGHT: Palette = Palette {
    page: 0xe7e6e1,
    ground: LIGHT_SEEDS.ground,
    sheet: LIGHT_SEEDS.seeds[0],
    ink: LIGHT_SEEDS.seeds[1],
    soft: 0x646b66,
    faint: LIGHT_SEEDS.seeds[2],
    icon: 0x4a514c,
    side_ink_alpha: 0.86,
    line: LIGHT_SEEDS.seeds[2],
    hover_alpha: 0.045,
    pressed_alpha: 0.10,
    pill_alpha: 0.07,
    // The prototype's #2f6f57, lifted by the desktop's contrast rule as text (the link too).
    accent: 0x2c6851,
    on_accent: 0xffffff,
    selection: LIGHT_SEEDS.seeds[3],
    selection_alpha: 0.20,
    link: 0x2c6851,
    // Pre-blended: the accent at 10 % over the sheet.
    tint: 0xeaf1ee,
    highlight: LIGHT_SEEDS.seeds[3],
    highlight_alpha: 0.14,
    code_background: LIGHT_SEEDS.seeds[4],
    code_line: LIGHT_SEEDS.code_line,
    gutter: LIGHT_SEEDS.gutter,
    gutter_number: LIGHT_SEEDS.gutter_num,
    table_header: LIGHT_SEEDS.th,
    table_line: LIGHT_SEEDS.grid,
    table_line_alpha: LIGHT_SEEDS.table_alpha as f64,
    chip: LIGHT_SEEDS.chip,
    chip_line: LIGHT_SEEDS.chip_line,
    popover: LIGHT_SEEDS.popover,
    quote: LIGHT_SEEDS.quote_bar,
    segment: 0xecede7,
    segment_on: 0xffffff,
    field: LIGHT_SEEDS.seeds[6],
    syntax_comment: 0x6e7178,
    // The syntax colours as the desktop's contrast rule lifts them on the sheet and the code block.
    syntax_keyword: 0xae4f56,
    syntax_string: 0x826b37,
    syntax_number: 0x9352b0,
    syntax_type: 0x3673a9,
    syntax_function: 0x5a773f,
    alert_note: 0x296ad2,
    alert_tip: 0x2a7b4d,
    alert_important: 0x7c4dd6,
    alert_warning: 0x9e5f09,
    alert_caution: 0xc93a3a,
    toast: 0x1f2622,
    toast_ink: 0xffffff,
    add_wash: 0xd2f4dc,
    delete_wash: 0xf8e4e4,
    add_ink: 0x1f7a43,
    delete_ink: 0xb3322f,
    comment_wash: 0xe8b01e,
    comment_wash_alpha: 0.26,
    comment_dot: 0xc98a00,
    scrim: 0x000000,
    scrim_alpha: 0.12,
    red: LIGHT_SEEDS.caution,
};

/// The palette of the Dark or the Light look.
pub fn quiet(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alphas_are_fractions() {
        for p in [&DARK, &LIGHT] {
            for a in [
                p.side_ink_alpha,
                p.hover_alpha,
                p.pressed_alpha,
                p.pill_alpha,
                p.selection_alpha,
                p.highlight_alpha,
                p.table_line_alpha,
                p.comment_wash_alpha,
                p.scrim_alpha,
            ] {
                assert!((0.0..=1.0).contains(&a), "{a}");
            }
        }
    }

    #[test]
    fn colours_are_rgb() {
        for p in [&DARK, &LIGHT] {
            for c in [
                p.page,
                p.ground,
                p.sheet,
                p.ink,
                p.accent,
                p.red,
                p.syntax_function,
            ] {
                assert!(c <= 0xffffff, "{c:06x}");
            }
        }
    }

    /// WCAG relative luminance of 0xRRGGBB.
    fn luminance(c: u32) -> f64 {
        let lin = |v: u32| {
            let v = f64::from(v & 0xff) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c >> 16) + 0.7152 * lin(c >> 8) + 0.0722 * lin(c)
    }

    #[test]
    fn text_on_the_accent_reads() {
        for p in [&DARK, &LIGHT] {
            let (a, b) = (luminance(p.accent), luminance(p.on_accent));
            let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(
                ratio >= 4.5,
                "{:06x} on {:06x}: {ratio:.2}",
                p.on_accent,
                p.accent
            );
        }
    }

    #[test]
    fn quiet_picks_the_look() {
        assert_eq!(quiet(true), &DARK);
        assert_eq!(quiet(false), &LIGHT);
        assert_eq!(DARK_SEEDS.seeds[0], 0x1b1f1d);
        assert_eq!(LIGHT_SEEDS.seeds[0], 0xffffff);
    }
}
