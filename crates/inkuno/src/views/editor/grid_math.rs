//! The math of the table grid: the widths of its columns (`column_widths`), and the formulas its cells
//! hold. A formula is read from the text (`formulas`), shaped as a figure in the gap its source left, and
//! drawn there (`Cell::paint_formulas`); a row grows to fit the tallest one (`Cell::grow`).

use std::{ops::Range, sync::Arc};

use gpui::{
    App, Bounds, Corners, Image, ImageFormat, Pixels, Point, Rgba, Size, Window, WindowTextSystem,
    font, point, px, size,
};

use crate::{
    logic::markdown as md,
    ui::{assets::sans, figure, theme::Theme},
    views::editor::{MATH_SCALE, layout::INLINE_GAP},
};

use super::grid::{Cell, Look, NARROWEST, font_size, line_height};

/// The shared level `l` of columns between `floors` and `sizes` (each one is
/// `l` clamped to its bounds) that makes their sum `avail`, or 0 if even the floors overflow.
fn level(floors: &[f32], sizes: &[f32], avail: f32) -> f32 {
    let take = |l: f32| {
        floors
            .iter()
            .zip(sizes)
            .map(|(f, s)| l.clamp(*f, *s))
            .sum::<f32>()
    };
    let (mut low, mut high) = (0., sizes.iter().copied().fold(0., f32::max));
    for _ in 0..40 {
        let mid = (low + high) / 2.;
        if take(mid) > avail {
            high = mid
        } else {
            low = mid
        }
    }
    low
}

/// Content width of each column, like an HTML table: all the text on one
/// line if the page allows it; otherwise short columns keep their width and long ones
/// share the rest, without going below their longest word; and if even the words do not
/// fit, they break, down to `short` (a few characters) each. Beyond that, the table is
/// wider than the page and scrolls. `narrow`: longest word; `wide`: text on one line.
pub fn column_widths(narrow: &[f32], wide: &[f32], short: &[f32], avail: f32) -> Vec<f32> {
    let total = |v: &[f32]| v.iter().sum::<f32>();
    if total(wide) <= avail {
        return wide.to_vec();
    }
    let narrow: Vec<f32> = narrow.iter().zip(wide).map(|(n, w)| n.min(*w)).collect();
    if total(&narrow) <= avail {
        // One shared level for the columns that need it: short ones keep their width,
        // long ones share the rest, without going below their longest word.
        let l = level(&narrow, wide, avail);
        return narrow
            .iter()
            .zip(wide)
            .map(|(n, w)| l.clamp(*n, *w))
            .collect();
    }
    // Lower the widest columns to one shared level, like water in vessels.
    let l = level(&vec![0.; narrow.len()], &narrow, avail);
    if l >= NARROWEST {
        return narrow.iter().map(|n| n.min(l)).collect();
    }
    // The longest words do not fit: they break inside their cells, down to `short`.
    let short: Vec<f32> = short.iter().zip(&narrow).map(|(s, n)| s.min(*n)).collect();
    let l = level(&short, &narrow, avail);
    narrow
        .iter()
        .zip(&short)
        .map(|(n, s)| l.clamp(*s, *n))
        .collect()
}

/// An inline formula of a cell, drawn over the gap its source left.
pub struct Formula {
    /// Offset of its source in the cell's text.
    at: usize,
    image: Arc<Image>,
    /// Size on screen, scaled to at most 1.6 line heights.
    size: Size<Pixels>,
    /// Room before its box, where the gap starts (the figure has room on each side).
    room: Pixels,
}

impl Cell {
    /// Figure of each inline formula of the cell, centred on its visual line.
    pub(super) fn paint_formulas(
        &self,
        origin: Point<Pixels>,
        lh: Pixels,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) {
        for f in &self.shape.formulas {
            let Some(image) = f.image.clone().use_render_image(window, cx) else {
                continue;
            };
            let p = self.position(f.at, lh);
            // The math axis sits a little under the middle of the line, as in the line layout.
            let top = origin.y + p.y + lh / 2. + px(0.2 * theme.size) - f.size.height / 2.;
            let at = Bounds::new(point(origin.x + p.x - f.room, top), f.size);
            window
                .paint_image(at, at, Corners::default(), image, 0, false)
                .ok();
        }
    }

    /// Height the cell's formulas need over one line: the row grows by it.
    pub(super) fn grow(&self, lh: Pixels) -> Pixels {
        self.shape
            .formulas
            .iter()
            .fold(px(0.), |grow, f| grow.max(f.size.height - lh))
    }
}

/// The inline formulas of `text` that can be drawn: each one's source range, its figure, and the
/// number of spaces of its gap. Display math (`$$`) is drawn inline too. A formula that is
/// invalid, or narrower than a space, is left out and keeps its source.
pub(super) fn formulas(
    text_system: &WindowTextSystem,
    text: &str,
    look: &Look,
) -> Vec<(Range<usize>, Formula, usize)> {
    let found = md::maths(text);
    if found.is_empty() {
        return Vec::new();
    }
    // Same figure as the line layout: the formula's size, its gap and its scale (`layout`, `Inline`).
    let (lh, em) = (
        f32::from(line_height(look.theme)),
        look.theme.size * MATH_SCALE,
    );
    let space = text_system
        .advance(
            text_system.resolve_font(&font(sans())),
            font_size(look.theme),
            ' ',
        )
        .map_or(f32::from(font_size(look.theme)) * 0.25, |a| {
            f32::from(a.width)
        });
    let colour = {
        let c = Rgba::from(look.theme.text);
        [c.r, c.g, c.b].map(|v| (v * 255.) as u8)
    };
    found
        .into_iter()
        .filter_map(|(range, source, _)| {
            // Inline-sized even as `$$`.
            let (svg, w, h) = figure::latex(source, false, colour, em)?;
            let scale = (1.6 * lh / h).min(1.);
            let room = figure::FORMULA_ROOM * em;
            let width = (w - 2. * room) * scale + INLINE_GAP * look.theme.size;
            let spaces = (width / space).round() as usize;
            if spaces == 0 {
                return None;
            }
            let figure = Formula {
                at: range.start,
                image: Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes())),
                size: size(px(w * scale), px(h * scale)),
                room: px(room * scale),
            };
            Some((range, figure, spaces))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::grid::{Cache, build, shape};
    use super::*;
    use crate::logic::prefs::Prefs;

    /// The lines of a table text, with the byte each one starts at.
    fn table_lines(text: &str) -> Vec<(usize, &str)> {
        let mut lines = Vec::new();
        let mut at = 0;
        for line in text.split('\n') {
            lines.push((at, line));
            at += line.len() + 1;
        }
        lines
    }

    #[gpui::test]
    fn a_formula_in_a_cell_is_drawn_for_its_source(cx: &mut gpui::TestAppContext) {
        use super::super::Editor;
        use gpui::WindowAppearance;
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (_editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        let look = Look {
            theme: &theme,
            style: 0,
        };
        let text_system = cx.update(|window, _| window.text_system().clone());
        // Wider than a column's floor (`MIN_WIDE`), and far wider as a figure than its source is not.
        let formula = r"$\sum_{i=1}^{n} i^2 = \frac{n(n+1)(2n+1)}{6}$";
        let text = format!("| a | b |\n| --- | --- |\n| {formula} | y |");
        let lines = table_lines(&text);
        let defined = |_: &str| false;
        let mut cache = Cache::default();
        let mut laid_out = |cursor: usize| {
            build(
                &mut cache,
                &text_system,
                &look,
                px(800.),
                &lines,
                cursor,
                None,
                0,
                false,
                &defined,
            )
        };
        // The caret on the header: the body row is off the caret, so its formula is drawn.
        let rows = laid_out(0);
        let body = rows[2].as_ref().unwrap();
        let cell = &body.cells[0];
        assert_eq!(cell.shape.formulas.len(), 1);
        assert!(!cell.shown().contains('$'));
        assert!(cell.shown().trim().is_empty());
        // The column is as wide as the formula's gap, not as the source it hides.
        let width_of = |text: &str, hide: bool| {
            shape(
                &text_system,
                text,
                None,
                false,
                &None,
                &look,
                &defined,
                hide,
                hide,
            )
            .line
            .unwrap()
            .unwrapped_layout
            .width
        };
        let source_width = width_of(formula, false);
        let drawn_width = width_of(formula, true);
        assert!(drawn_width < source_width);
        assert!((cell.width - drawn_width).abs() < px(0.5));
        // The caret on the body row: its source shows, and no figure is drawn; the column
        // keeps the formula's width.
        let rows = laid_out(lines[2].0 + 1);
        let live = &rows[2].as_ref().unwrap().cells[0];
        assert!(live.shape.formulas.is_empty());
        assert_eq!(live.shown(), formula);
        assert!((live.width - cell.width).abs() < px(0.5));
    }

    #[gpui::test]
    fn a_tall_formula_grows_its_row_by_at_most_six_tenths_of_a_line(cx: &mut gpui::TestAppContext) {
        use super::super::Editor;
        use gpui::WindowAppearance;
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (_editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        let look = Look {
            theme: &theme,
            style: 0,
        };
        let text_system = cx.update(|window, _| window.text_system().clone());
        let text = "| a |\n| --- |\n| $\\frac{a}{b}$ |\n| $\\frac{a$ |";
        let lines = table_lines(text);
        let defined = |_: &str| false;
        let mut cache = Cache::default();
        let rows = build(
            &mut cache,
            &text_system,
            &look,
            px(800.),
            &lines,
            0,
            None,
            0,
            false,
            &defined,
        );
        let lh = line_height(&theme);
        let fraction = rows[2].as_ref().unwrap();
        assert!(fraction.grow > px(0.));
        assert!(f32::from(fraction.grow) <= 0.6 * f32::from(lh) + 0.5);
        // A formula that does not parse keeps its source, and the row keeps its height.
        let broken = rows[3].as_ref().unwrap();
        assert!(broken.cells[0].shape.formulas.is_empty());
        assert_eq!(broken.grow, px(0.));
        assert!(broken.cells[0].shown().contains('$'));
    }
}
