//! Figures: Mermaid diagrams and LaTeX formulas, rendered as SVG. The engine lives in
//! `inkuno-figures` (gpui-free, shared with the iPhone core); this module re-exports it and adds
//! the look of a desktop theme.

pub use inkuno_figures::{
    FORMULA_ROOM, Figure, Look, STIX_TWO_MATH, latex, math_font, math_font_names, mermaid, png,
    sharpen,
};

/// The look of a desktop theme: its colours as `#rrggbb`, and the text face in use.
pub fn look_of(t: &crate::theme::Theme) -> Look {
    let hex = |c: gpui::Hsla| {
        let c = gpui::Rgba::from(c);
        let [r, g, b] = [c.r, c.g, c.b].map(|v| (v * 255.) as u8);
        format!("#{r:02x}{g:02x}{b:02x}")
    };
    Look::themed(
        t.bg.l < 0.5,
        &hex(t.bg),
        &hex(t.code_bg),
        &hex(t.text),
        &hex(t.line),
        crate::assets::sans(),
    )
}
