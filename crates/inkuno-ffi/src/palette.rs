//! The Quiet colours of the iPhone app, from `inkuno_logic::palette` (the desktop's Dark and
//! Light), one record per appearance.
//!
//! Colours are `0xRRGGBB` (`u32`), alphas are fractions of 1 (`f64`). Swift builds its UIColors
//! from them and keeps only the dynamic wiring (`Tokens.swift`).

use inkuno_logic::palette as logic;

/// Every colour of the Quiet look for one appearance. The field names follow `InkColor` in
/// `Tokens.swift`; each `*_alpha` is the alpha of the colour before it.
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub page: u32,
    pub ground: u32,
    pub sheet: u32,
    pub ink: u32,
    pub soft: u32,
    pub faint: u32,
    pub icon: u32,
    pub side_ink_alpha: f64,
    pub line: u32,
    pub hover_alpha: f64,
    pub pressed_alpha: f64,
    pub pill_alpha: f64,
    pub accent: u32,
    pub on_accent: u32,
    pub selection: u32,
    pub selection_alpha: f64,
    pub link: u32,
    pub tint: u32,
    pub highlight: u32,
    pub highlight_alpha: f64,
    pub code_background: u32,
    pub code_line: u32,
    pub gutter: u32,
    pub gutter_number: u32,
    pub table_header: u32,
    pub table_line: u32,
    pub table_line_alpha: f64,
    pub chip: u32,
    pub chip_line: u32,
    pub popover: u32,
    pub quote: u32,
    pub segment: u32,
    pub segment_on: u32,
    pub field: u32,
    pub syntax_comment: u32,
    pub syntax_keyword: u32,
    pub syntax_string: u32,
    pub syntax_number: u32,
    pub syntax_type: u32,
    pub syntax_function: u32,
    pub alert_note: u32,
    pub alert_tip: u32,
    pub alert_important: u32,
    pub alert_warning: u32,
    pub alert_caution: u32,
    pub toast: u32,
    pub toast_ink: u32,
    pub add_wash: u32,
    pub delete_wash: u32,
    pub add_ink: u32,
    pub delete_ink: u32,
    pub comment_wash: u32,
    pub comment_wash_alpha: f64,
    pub comment_dot: u32,
    pub scrim: u32,
    pub scrim_alpha: f64,
    pub red: u32,
}

impl From<&logic::Palette> for Palette {
    fn from(p: &logic::Palette) -> Self {
        Self {
            page: p.page,
            ground: p.ground,
            sheet: p.sheet,
            ink: p.ink,
            soft: p.soft,
            faint: p.faint,
            icon: p.icon,
            side_ink_alpha: p.side_ink_alpha,
            line: p.line,
            hover_alpha: p.hover_alpha,
            pressed_alpha: p.pressed_alpha,
            pill_alpha: p.pill_alpha,
            accent: p.accent,
            on_accent: p.on_accent,
            selection: p.selection,
            selection_alpha: p.selection_alpha,
            link: p.link,
            tint: p.tint,
            highlight: p.highlight,
            highlight_alpha: p.highlight_alpha,
            code_background: p.code_background,
            code_line: p.code_line,
            gutter: p.gutter,
            gutter_number: p.gutter_number,
            table_header: p.table_header,
            table_line: p.table_line,
            table_line_alpha: p.table_line_alpha,
            chip: p.chip,
            chip_line: p.chip_line,
            popover: p.popover,
            quote: p.quote,
            segment: p.segment,
            segment_on: p.segment_on,
            field: p.field,
            syntax_comment: p.syntax_comment,
            syntax_keyword: p.syntax_keyword,
            syntax_string: p.syntax_string,
            syntax_number: p.syntax_number,
            syntax_type: p.syntax_type,
            syntax_function: p.syntax_function,
            alert_note: p.alert_note,
            alert_tip: p.alert_tip,
            alert_important: p.alert_important,
            alert_warning: p.alert_warning,
            alert_caution: p.alert_caution,
            toast: p.toast,
            toast_ink: p.toast_ink,
            add_wash: p.add_wash,
            delete_wash: p.delete_wash,
            add_ink: p.add_ink,
            delete_ink: p.delete_ink,
            comment_wash: p.comment_wash,
            comment_wash_alpha: p.comment_wash_alpha,
            comment_dot: p.comment_dot,
            scrim: p.scrim,
            scrim_alpha: p.scrim_alpha,
            red: p.red,
        }
    }
}

/// The Quiet look for the dark or the light appearance.
#[uniffi::export]
pub fn quiet_palette(dark: bool) -> Palette {
    Palette::from(logic::quiet(dark))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_differ_and_follow_the_logic_palette() {
        let dark = quiet_palette(true);
        let light = quiet_palette(false);
        assert_eq!(dark.sheet, 0x1b1f1d);
        assert_eq!(light.sheet, 0xffffff);
        assert_ne!(dark, light);
        assert_eq!(dark, Palette::from(&logic::DARK));
        assert_eq!(light, Palette::from(&logic::LIGHT));
    }
}
