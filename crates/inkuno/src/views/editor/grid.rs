//! Table grid: columns share the page width and cell text
//! wraps, as on the web. The Markdown stays plain text:
//! only the rendering changes.

use std::{
    hash::{Hash, Hasher},
    ops::Range,
    rc::Rc,
    sync::Arc,
};

use gpui::{
    App, Bounds, ContentMask, Corners, Image, ImageFormat, Pixels, Point, Rgba, Size, TextAlign,
    Window, WindowTextSystem, WrappedLine, fill, font, point, px, size,
};

use crate::{
    logic::{markdown as md, prefs::Prefs},
    ui::{assets::sans, figure, theme::Theme},
    views::editor::{Fast, FastMap, MATH_SCALE, RunStyle, layout::INLINE_GAP, text_runs},
};

/// Inner padding of a cell, and stroke thickness.
pub const LINE: Pixels = px(1.);

/// Inner padding of a cell, horizontal and vertical: 12 × 9 at size 15 (`app-ui.md` §3).
pub fn pads(theme: &Theme) -> (Pixels, Pixels) {
    let scale = theme.size / Prefs::SIZE;
    (px(12. * scale), px(9. * scale))
}
/// Text width of a column whose cells are short or empty, and the narrowest
/// it is given: below that, the table scrolls.
const MIN_WIDE: f32 = 48.;
const NARROWEST: f32 = 36.;
/// Room under a table that scrolls sideways: its thin scrollbar sits there, below the last
/// line, and never over a cell.
pub const SCROLL_ROOM: Pixels = px(12.);

/// Room the header's last cell keeps free at its right for the word-wrap switch, which sits at the
/// table's top right corner (`Editor::table_wrap_bounds`): its text never runs under it.
pub fn switch_room(pad_x: Pixels) -> Pixels {
    (super::COPY_SIZE + px(6.) - pad_x - LINE).max(px(0.))
}

/// Characters a column keeps when its words break (a URL, an identifier): the table
/// scrolls sideways only below that.
const SHORT: usize = 6;

/// Text of a cell laid out (on one line, or at its column's width).
pub struct Shape {
    line: Option<WrappedLine>,
    /// Width of the longest unbreakable piece, measured when the text is on one line.
    narrow: Pixels,
    /// Width of its first `SHORT` characters: what a column keeps when its words break.
    short: Pixels,
    /// `\|` written, `|` shown: (byte, written length, shown length), as
    /// for the signs of a line.
    subs: Vec<(usize, usize, usize)>,
    /// Inline formulas drawn over the gap their source left (see `shape`).
    formulas: Vec<Formula>,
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

/// Layouts from the last frame, reused while their text and width
/// do not change: typing in a cell only re-lays out the ones that move.
#[derive(Default)]
pub struct Cache {
    old: FastMap<u64, Rc<Shape>>,
    new: FastMap<u64, Rc<Shape>>,
    /// Whole tables, by hash of their text: a table that does not change
    /// (the cursor or the page moves) is not laid out again.
    tables_old: FastMap<u64, Tables>,
    tables_new: FastMap<u64, Tables>,
}

/// The lines of a table, laid out.
pub type Tables = Rc<Vec<Option<Rc<TableRow>>>>;

impl Cache {
    /// The layouts kept for the next frame do not grow without end when scrolling
    /// a very big table: the lines shown keep theirs.
    pub fn trim(&mut self, limit: usize) {
        if self.new.len() > limit {
            self.new.clear();
        }
    }

    pub fn next_frame(&mut self) {
        self.old = std::mem::take(&mut self.new);
        self.tables_old = std::mem::take(&mut self.tables_new);
    }

    fn shape(&mut self, key: u64, make: impl FnOnce() -> Shape) -> Rc<Shape> {
        let shape = self
            .old
            .remove(&key)
            .or_else(|| self.new.get(&key).cloned())
            .unwrap_or_else(|| Rc::new(make()));
        self.new.insert(key, shape.clone());
        shape
    }
}

/// What, besides the text, changes the layout.
pub struct Look<'a> {
    pub theme: &'a Theme,
    /// Hash of the theme and fonts: it changes the key of every cell.
    pub style: u64,
}

/// Text size of a cell, and its line height: Inter 14/20 at the default body size (`docs/design/typography.md`).
pub fn font_size(theme: &Theme) -> Pixels {
    px(14.) * (theme.size / Prefs::SIZE)
}

pub fn line_height(theme: &Theme) -> Pixels {
    (font_size(theme) * 20. / 14. * theme.leading).round()
}

/// Text byte → shown text byte.
pub fn shown(subs: &[(usize, usize, usize)], i: usize) -> usize {
    let mut shift = 0isize;
    for &(at, src, dst) in subs {
        if i <= at {
            break;
        }
        // Inside a sign: go just after it.
        if i < at + src {
            return (at as isize + shift) as usize + dst;
        }
        shift += dst as isize - src as isize;
    }
    (i as isize + shift) as usize
}

/// Shown text byte → text byte.
pub fn source(subs: &[(usize, usize, usize)], i: usize) -> usize {
    let mut shift = 0isize;
    for &(at, src, dst) in subs {
        let start = (at as isize + shift) as usize;
        if i <= start {
            break;
        }
        if i < start + dst {
            return at + src;
        }
        shift += dst as isize - src as isize;
    }
    (i as isize - shift) as usize
}

/// The characters GPUI's wrapping does not separate from the preceding word.
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '\u{00C0}'..='\u{024F}' | '\u{0400}'..='\u{04FF}')
        || matches!(
            c,
            '-' | '_' | '.' | '\'' | '$' | '%' | '@' | '#' | '^' | '~' | ',' | '=' | ':' | '⋯'
        )
}

/// The pieces wrapping does not cut, as it sees them: a word with
/// the spaces that follow it; each ideogram, each sign stands alone.
fn units(text: &str) -> Vec<Range<usize>> {
    let (mut found, mut start, mut prev) = (Vec::new(), 0, '\0');
    for (i, c) in text.char_indices() {
        if i > 0 && ((!is_word_char(c) && c != ' ') || (prev == ' ' && c != ' ')) {
            found.push(start..i);
            start = i;
        }
        prev = c;
    }
    found.push(start..text.len());
    found
}

/// X of byte `i` in the unwrapped line.
fn x_at(line: &WrappedLine, i: usize) -> Pixels {
    line.unwrapped_layout.x_for_index(i)
}

/// Width of the longest unbreakable piece.
fn longest(line: &WrappedLine) -> Pixels {
    let trimmed = |r: Range<usize>| r.start..line.text[r.clone()].trim_end().len() + r.start;
    let widths = units(&line.text)
        .into_iter()
        .map(trimmed)
        .map(|r| x_at(line, r.end) - x_at(line, r.start));
    widths.fold(px(0.), |a, b| a.max(b))
}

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

/// A cell: its content in the line and its laid-out text.
#[derive(Clone)]
pub struct Cell {
    /// Content, without surrounding spaces (bytes of the line); empty at the end of the line
    /// for a column it does not have.
    pub range: Range<usize>,
    shape: Rc<Shape>,
    align: TextAlign,
    /// Text width: that of the column.
    width: Pixels,
    /// The text does not wrap (very big table): what overflows is cut.
    clip: bool,
}

impl Cell {
    /// The text shown in the cell: its markers are gone off the caret's row.
    #[cfg(test)]
    pub fn shown(&self) -> String {
        self.shape
            .line
            .as_ref()
            .map_or(String::new(), |l| l.text.to_string())
    }

    fn lines(&self) -> i32 {
        self.shape
            .line
            .as_ref()
            .map_or(1, |l| l.wrap_boundaries.len() as i32 + 1)
    }

    /// Width of visual line `k`.
    fn line_width(&self, k: usize) -> Pixels {
        let Some(line) = &self.shape.line else {
            return px(0.);
        };
        let edge = |b: &gpui::WrapBoundary| line.runs()[b.run_ix].glyphs[b.glyph_ix].position.x;
        let start = k
            .checked_sub(1)
            .map_or(px(0.), |k| edge(&line.wrap_boundaries[k]));
        line.wrap_boundaries
            .get(k)
            .map_or(line.unwrapped_layout.width, edge)
            - start
    }

    /// Offset of visual line `k` due to the column's alignment.
    fn shift(&self, k: usize) -> Pixels {
        let room = (self.width - self.line_width(k)).max(px(0.));
        match self.align {
            TextAlign::Left => px(0.),
            TextAlign::Center => room / 2.,
            TextAlign::Right => room,
        }
    }

    /// Position of content byte `i`, from the cell's corner.
    fn position(&self, i: usize, lh: Pixels) -> Point<Pixels> {
        let Some(line) = &self.shape.line else {
            return point(self.shift(0), px(0.));
        };
        let i = shown(&self.shape.subs, i);
        // At a wrap, the cursor is at the start of the next line, not at the end of the previous one.
        let first = |b: &gpui::WrapBoundary| line.runs()[b.run_ix].glyphs[b.glyph_ix].index;
        if let Some(k) = line.wrap_boundaries.iter().position(|b| first(b) == i) {
            return point(self.shift(k + 1), lh * (k + 1) as f32);
        }
        let p = line.position_for_index(i, lh).unwrap_or_default();
        point(
            p.x + self.shift((f32::from(p.y) / f32::from(lh)).round() as usize),
            p.y,
        )
    }

    /// Content byte closest to point `p`, from the cell's corner.
    fn index(&self, p: Point<Pixels>, lh: Pixels) -> usize {
        let Some(line) = &self.shape.line else {
            return 0;
        };
        let k = ((f32::from(p.y) / f32::from(lh)).floor().max(0.) as usize)
            .min(line.wrap_boundaries.len());
        let at = point(p.x - self.shift(k), lh * (k as f32 + 0.5));
        match line.closest_index_for_position(at, lh) {
            Ok(i) | Err(i) => source(&self.shape.subs, i),
        }
    }

    /// Figure of each inline formula of the cell, centred on its visual line.
    fn paint_formulas(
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
    fn grow(&self, lh: Pixels) -> Pixels {
        self.shape
            .formulas
            .iter()
            .fold(px(0.), |grow, f| grow.max(f.size.height - lh))
    }

    /// Bands to tint to select `from..to`: (x, y, width) per visual line.
    fn spans(&self, from: usize, to: usize, lh: Pixels) -> Vec<(Pixels, Pixels, Pixels)> {
        let (a, b) = (self.position(from, lh), self.position(to, lh));
        let row = |p: Point<Pixels>| (f32::from(p.y) / f32::from(lh)).round() as usize;
        (row(a)..=row(b))
            .map(|k| {
                let start = if k == row(a) { a.x } else { self.shift(k) };
                let end = if k == row(b) {
                    b.x
                } else {
                    self.shift(k) + self.line_width(k)
                };
                (start, lh * k as f32, end - start)
            })
            .collect()
    }
}

/// A table line. Rows are lines of the text: bytes are those of the line.
#[derive(Clone)]
pub struct TableRow {
    pub cells: Vec<Cell>,
    /// X of the vertical strokes, from the page's left edge: one more than columns.
    xs: Rc<Vec<Pixels>>,
    /// Visual lines of the tallest cell; 0 for the dash line, which is not seen.
    pub lines: i32,
    header: bool,
    /// Thickness of the stroke above (thicker under the header) and of the one below (last line).
    top: Pixels,
    bottom: Pixels,
    /// Positions of the `|` in the line, and number of cells it writes.
    bars: Vec<usize>,
    written: usize,
    /// Inner padding of the cells (see `pads`).
    pad_x: Pixels,
    pad_y: Pixels,
    /// Room under the last line of a table wider than its page, for the scrollbar.
    scroll: Pixels,
    /// Extra height for the tallest formula of the row, split above and below the text.
    grow: Pixels,
}

impl TableRow {
    pub fn hidden(&self) -> bool {
        self.lines == 0
    }

    /// The table's first line, drawn bold on its tint.
    pub fn is_header(&self) -> bool {
        self.header
    }

    /// Right edge of the text of the last column, from the table's left edge.
    #[cfg(test)]
    pub fn last_text_right(&self) -> Pixels {
        let c = self.cells.len() - 1;
        self.left(c) + self.cells[c].width
    }

    /// Room kept under the line for the scrollbar.
    #[cfg(test)]
    pub fn scroll(&self) -> Pixels {
        self.scroll
    }

    /// Table width, strokes included.
    pub fn total(&self) -> Pixels {
        self.xs.last().map_or(px(0.), |x| *x + LINE)
    }

    /// X of each vertical stroke, from the table's left edge: one more than columns.
    pub fn xs(&self) -> &[Pixels] {
        &self.xs
    }

    /// Left edge of the text of column `c`.
    fn left(&self, c: usize) -> Pixels {
        self.xs[c] + LINE + self.pad_x
    }

    /// Space above the text: half of the row's growth goes above it.
    pub fn pad(&self) -> Pixels {
        self.top + self.pad_y + self.grow / 2.
    }

    /// Line height, for visual lines of `lh`.
    pub fn height(&self, lh: Pixels) -> Pixels {
        if self.hidden() {
            px(0.)
        } else {
            self.pad()
                + lh * self.lines as f32
                + self.pad_y
                + self.grow / 2.
                + self.bottom
                + self.scroll
        }
    }

    /// Column where byte `i` is: that of the `|` before it.
    fn column(&self, i: usize) -> usize {
        let before = self.bars.iter().filter(|&&bar| bar < i).count();
        before.saturating_sub(1).min(self.written.saturating_sub(1))
    }

    /// Visual lines of the cell where byte `i` is.
    pub fn lines_at(&self, i: usize) -> i32 {
        self.cells.get(self.column(i)).map_or(0, Cell::lines)
    }

    /// Position of byte `i`, from the corner of the line's text. In the `|` or
    /// the spaces between cells, that of the neighbouring cell.
    pub fn pos(&self, i: usize, lh: Pixels) -> Point<Pixels> {
        let c = self.column(i);
        let Some(cell) = self.cells.get(c) else {
            return Point::default();
        };
        let p = cell.position(
            i.clamp(cell.range.start, cell.range.end) - cell.range.start,
            lh,
        );
        point(self.left(c) + p.x, p.y)
    }

    /// Byte closest to point `p`, from the corner of the line's text.
    pub fn index_at(&self, p: Point<Pixels>, lh: Pixels) -> usize {
        let Some(last) = self.cells.len().checked_sub(1) else {
            return 0;
        };
        let c = self
            .xs
            .partition_point(|&x| x <= p.x)
            .saturating_sub(1)
            .min(last);
        let cell = &self.cells[c];
        cell.range.start + cell.index(point(p.x - self.left(c), p.y), lh)
    }

    /// Bands to tint to select `from..to`: (x, y, width), from the corner
    /// of the line's text. The `|` and spaces between cells are not tinted.
    pub fn spans(&self, from: usize, to: usize, lh: Pixels) -> Vec<(Pixels, Pixels, Pixels)> {
        let mut found = Vec::new();
        for (c, cell) in self.cells.iter().enumerate() {
            let (a, b) = (from.max(cell.range.start), to.min(cell.range.end));
            if a < b {
                let at = self.left(c);
                found.extend(
                    cell.spans(a - cell.range.start, b - cell.range.start, lh)
                        .into_iter()
                        .map(|(x, y, w)| (at + x, y, w)),
                );
            }
        }
        found
    }

    /// Header background, drawn under the text, over `area` (the visible width of the table, from
    /// the top of the line), its corners following the table's frame: the bottom ones too when `ends` (it is the only line).
    pub fn paint_back(
        &self,
        area: Bounds<Pixels>,
        radius: Pixels,
        ends: bool,
        theme: &Theme,
        window: &mut Window,
    ) {
        if self.header {
            let low = if ends { radius } else { px(0.) };
            let corners = gpui::Corners {
                top_left: radius,
                top_right: radius,
                bottom_right: low,
                bottom_left: low,
            };
            window.paint_quad(fill(area, theme.th).corner_radii(corners));
        }
    }

    /// The cells' text and the strokes, drawn on top.
    pub fn paint_front(
        &self,
        at: Point<Pixels>,
        height: Pixels,
        lh: Pixels,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.hidden() {
            return;
        }
        for (c, cell) in self.cells.iter().enumerate() {
            if let Some(line) = &cell.shape.line {
                let origin = point(at.x + self.left(c), at.y + self.pad());
                let area = Bounds::new(origin, size(cell.width, lh * cell.lines() as f32));
                if cell.clip {
                    window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
                        line.paint(origin, lh, cell.align, Some(area), window, cx)
                            .ok();
                    });
                } else {
                    line.paint(origin, lh, cell.align, Some(area), window, cx)
                        .ok();
                }
                cell.paint_formulas(origin, lh, theme, window, cx);
            }
        }
        let mut rule = |x: Pixels, y: Pixels, w: Pixels, h: Pixels| {
            window.paint_quad(fill(
                Bounds::new(at + point(x, y), size(w, h)),
                theme.table_line,
            ));
        };
        // The table's outer edge is one rounded hairline, drawn over the lines (`Editor::paint`).
        if !self.header {
            rule(px(0.), px(0.), self.total(), self.top);
        }
        // The scrollbar's room under the last line has no column strokes.
        let inner = self.xs.len().saturating_sub(1);
        for x in self.xs.iter().take(inner).skip(1) {
            rule(*x, px(0.), LINE, height - self.scroll);
        }
    }
}

/// A piece of text to lay out. `foot` versions the footnote definitions: adding one restyles
/// every reference, so the cache must not outlive them.
#[allow(clippy::too_many_arguments)]
fn key(
    text: &str,
    wrap: Option<Pixels>,
    bold: bool,
    marked: &Option<Range<usize>>,
    look: &Look,
    foot: u64,
    hide: bool,
    gaps: bool,
) -> u64 {
    let mut hasher = Fast::default();
    (
        text,
        wrap.map(|w| f32::from(w).to_bits()),
        bold,
        marked,
        look.style,
        f32::from(font_size(look.theme)).to_bits(),
        foot,
        hide,
        gaps,
    )
        .hash(&mut hasher);
    hasher.finish()
}

/// Lays out a cell's text, on one line or at width `wrap`. Footnotes keep their source:
/// a defined reference reads as a link, without hiding its brackets (see `footnote_flags`).
/// `hide`: the markers of the text (`**`, backticks, the address of a link…) are not shown,
/// as on the lines of the note that the caret is not on (see `layout::elided`).
/// `gaps`: each inline formula is a gap of spaces as wide as its figure, and the figure is
/// kept in the shape (`Shape::formulas`); a formula that is invalid keeps its source.
#[allow(clippy::too_many_arguments)]
fn shape(
    text_system: &WindowTextSystem,
    text: &str,
    wrap: Option<Pixels>,
    bold: bool,
    marked: &Option<Range<usize>>,
    look: &Look,
    defined: &dyn Fn(&str) -> bool,
    hide: bool,
    gaps: bool,
) -> Shape {
    if text.is_empty() {
        return Shape {
            line: None,
            narrow: px(0.),
            short: px(0.),
            subs: Vec::new(),
            formulas: Vec::new(),
        };
    }
    let mut flags = vec![0u32; text.len()];
    md::inline(text, 0, &mut flags);
    md::footnote_flags(text, &mut flags, defined);
    let mut hidden = if hide {
        super::layout::elided(text, 0, md::Kind::Para, &flags)
    } else {
        Vec::new()
    };
    let placed = if gaps {
        formulas(text_system, text, look)
    } else {
        Vec::new()
    };
    // A marker inside a formula's source is part of the gap, not shown on its own.
    hidden.retain(|&(a, b)| placed.iter().all(|(r, _, _)| b <= r.start || a >= r.end));
    let ranges: Vec<(Range<usize>, usize)> = placed
        .iter()
        .map(|(r, _, spaces)| (r.clone(), *spaces))
        .collect();
    let mut shape = shape_flags(
        text_system,
        text,
        flags,
        wrap,
        bold,
        marked,
        look,
        &hidden,
        &ranges,
    );
    shape.formulas = placed.into_iter().map(|(_, f, _)| f).collect();
    shape
}

/// The inline formulas of `text` that can be drawn: each one's source range, its figure, and the
/// number of spaces of its gap. Display math (`$$`) is drawn inline too. A formula that is
/// invalid, or narrower than a space, is left out and keeps its source.
fn formulas(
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

/// Shapes `text` with its `flags`; the byte ranges of `hidden` are not shown (they are
/// substitutions of nothing, so that the caret and the selection still map through them).
/// Each range of `gaps` (source bytes, and the number of spaces shown for it) is shown as spaces.
#[allow(clippy::too_many_arguments)]
fn shape_flags(
    text_system: &WindowTextSystem,
    text: &str,
    mut flags: Vec<u32>,
    wrap: Option<Pixels>,
    bold: bool,
    marked: &Option<Range<usize>>,
    look: &Look,
    hidden: &[(usize, usize)],
    gaps: &[(Range<usize>, usize)],
) -> Shape {
    if bold {
        flags.iter_mut().for_each(|f| *f |= md::BOLD);
    }
    // `\|` is written so as not to split the cell: show `|`.
    let (mut shown_text, mut styles, mut subs) = (
        String::with_capacity(text.len()),
        Vec::with_capacity(text.len()),
        Vec::new(),
    );
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if let Some((range, spaces)) = gaps.iter().find(|(r, _)| r.contains(&i)) {
            if i == range.start {
                subs.push((range.start, range.len(), *spaces));
                shown_text.push_str(&" ".repeat(*spaces));
                styles.resize(styles.len() + spaces, 0);
            }
            while chars.peek().is_some_and(|&(j, _)| j < range.end) {
                chars.next();
            }
            continue;
        }
        if let Some(&(a, b)) = hidden.iter().find(|&&(a, b)| (a..b).contains(&i)) {
            if i == a {
                subs.push((a, b - a, 0));
            }
            while chars.peek().is_some_and(|&(j, _)| j < b) {
                chars.next();
            }
            continue;
        }
        let mut end = i + c.len_utf8();
        if c == '\\'
            && let Some(&(j, next)) = chars.peek()
        {
            chars.next();
            end = j + next.len_utf8();
            if next == '|' {
                subs.push((i, 2, 1));
                shown_text.push('|');
                styles.push(flags[j]);
                continue;
            }
            shown_text.push(c);
            shown_text.push(next);
        } else {
            shown_text.push(c);
        }
        styles.extend_from_slice(&flags[i..end]);
    }
    let is_marked = |i: usize| {
        marked
            .as_ref()
            .is_some_and(|m| m.contains(&source(&subs, i)))
    };
    let style = RunStyle {
        pending: Default::default(),
        heading: 0,
        soft: false,
        italic: false,
        mono: false,
        tint: None,
        live: true,
        chip: look.theme.chip.is_some(),
        // The table header is semibold, in every theme.
        semi: bold,
    };
    let runs = text_runs(look.theme, &shown_text, &styles, is_marked, &style);
    let short_at = shown_text
        .char_indices()
        .nth(SHORT)
        .map_or(shown_text.len(), |(i, _)| i);
    let line = text_system
        .shape_text(shown_text.into(), font_size(look.theme), &runs, wrap, None)
        .ok()
        .and_then(|lines| lines.into_iter().next());
    let (narrow, short) = line
        .as_ref()
        .filter(|_| wrap.is_none())
        .map_or((px(0.), px(0.)), |l| (longest(l), x_at(l, short_at)));
    Shape {
        line,
        narrow,
        short,
        subs,
        formulas: Vec::new(),
    }
}

/// Alignment asked by a cell of the dash line: `:--`, `:-:` or `--:`.
fn align_of(dashes: &str) -> TextAlign {
    match (
        dashes.starts_with(':'),
        dashes.len() > 1 && dashes.ends_with(':'),
    ) {
        (true, true) => TextAlign::Center,
        (false, true) => TextAlign::Right,
        _ => TextAlign::Left,
    }
}

/// Layout of a table, line by line. `lines`: (start, text) of each line
/// of the table. `None`: the dash line, when the cursor is on it; it then shows
/// as text. Otherwise it is hidden.
/// Lays out a table, its lines wrapped. `foot` versions the footnote definitions in the shape
/// cache; `defined` tells which reference labels have one (see `md::footnote_flags`).
#[allow(clippy::too_many_arguments)]
pub fn build(
    cache: &mut Cache,
    text_system: &WindowTextSystem,
    look: &Look,
    width: Pixels,
    lines: &[(usize, &str)],
    cursor: usize,
    marked: Option<&Range<usize>>,
    foot: u64,
    fit: bool,
    defined: &dyn Fn(&str) -> bool,
) -> Tables {
    // What the layout depends on: the text, the width, the theme, the dash line
    // when the cursor is on it, and the text being composed when it touches the table.
    let touched = lines
        .get(1)
        .is_some_and(|&(at, line)| (at..=at + line.len()).contains(&cursor));
    let (first, last) = (lines[0].0, lines[lines.len() - 1]);
    let composing = marked.filter(|m| m.start <= last.0 + last.1.len() && m.end >= first);
    // The row under the caret shows its markers: the others hide them.
    let live = lines
        .iter()
        .position(|&(at, line)| (at..=at + line.len()).contains(&cursor));
    let mut hasher = Fast::default();
    (
        look.style,
        f32::from(width).to_bits(),
        touched,
        composing.map(|m| (m.start - first.min(m.start), m.end)),
        lines.len(),
        live,
        fit,
    )
        .hash(&mut hasher);
    lines
        .iter()
        .for_each(|(at, line)| (composing.is_some().then_some(at - first), line).hash(&mut hasher));
    // Footnote definitions restyle every reference: a changed set must not reuse the table.
    foot.hash(&mut hasher);
    let key = hasher.finish();
    if let Some(rows) = cache
        .tables_old
        .remove(&key)
        .or_else(|| cache.tables_new.get(&key).cloned())
    {
        cache.tables_new.insert(key, rows.clone());
        return rows;
    }
    let rows: Tables = Rc::new(
        rows(
            cache,
            text_system,
            look,
            width,
            lines,
            cursor,
            marked,
            foot,
            fit,
            defined,
        )
        .into_iter()
        .map(|r| r.map(Rc::new))
        .collect(),
    );
    cache.tables_new.insert(key, rows.clone());
    rows
}

#[allow(clippy::too_many_arguments)]
fn rows(
    cache: &mut Cache,
    text_system: &WindowTextSystem,
    look: &Look,
    width: Pixels,
    lines: &[(usize, &str)],
    cursor: usize,
    marked: Option<&Range<usize>>,
    foot: u64,
    fit: bool,
    defined: &dyn Fn(&str) -> bool,
) -> Vec<Option<TableRow>> {
    let parsed: Vec<(Vec<Range<usize>>, Vec<usize>)> = lines
        .iter()
        .map(|(_, l)| (md::cells(l), md::bars(l)))
        .collect();
    let cols = parsed
        .iter()
        .map(|(cells, _)| cells.len())
        .max()
        .unwrap_or(0)
        .max(1);
    let cell = |r: usize, c: usize| {
        parsed[r]
            .0
            .get(c)
            .cloned()
            .unwrap_or(lines[r].1.len()..lines[r].1.len())
    };
    let text = |r: usize, c: usize| &lines[r].1[cell(r, c)];
    // The dash line is the second, when it has only dashes and `:`.
    let dash = (lines.len() > 1)
        .then(|| {
            (0..parsed[1].0.len())
                .map(|c| text(1, c).to_string())
                .collect::<Vec<_>>()
        })
        .filter(|row| md::is_dashes(row))
        .map(|_| 1);
    let aligns: Vec<TextAlign> = (0..cols)
        .map(|c| {
            dash.filter(|_| c < parsed[1].0.len())
                .map_or(TextAlign::Left, |d| align_of(text(d, c)))
        })
        .collect();
    let shown_rows: Vec<usize> = (0..lines.len()).filter(|&r| Some(r) != dash).collect();

    // Widths: all the text on one line, and the longest word, of each column.
    let mut wide = vec![MIN_WIDE; cols];
    let mut narrow = vec![NARROWEST; cols];
    let mut short = vec![0f32; cols];
    // `alone`: the text as drawn off the caret (formulas as their gaps); `alone_src`: the source,
    // which the row under the caret shows and wraps by.
    let mut alone = vec![vec![px(0.); cols]; lines.len()];
    let mut alone_src = vec![vec![px(0.); cols]; lines.len()];
    // The row under the caret shows its source; the others hide their markers.
    let live = |r: usize| (lines[r].0..=lines[r].0 + lines[r].1.len()).contains(&cursor);
    let (pad_x, pad_y) = pads(look.theme);
    // The header's last cell keeps the word-wrap switch's room free.
    let reserve = switch_room(pad_x);
    let room = |r: usize, c: usize| {
        if r == 0 && c + 1 == cols {
            f32::from(reserve)
        } else {
            0.
        }
    };
    for &r in &shown_rows {
        for c in 0..cols {
            // Measured with the markers shown, whatever row holds the caret: the widths never
            // follow it (the live row shows its source, the others hide their markers when drawn).
            let (text, bold) = (text(r, c), r == 0);
            let source = cache.shape(
                key(text, None, bold, &None, look, foot, false, false),
                || {
                    shape(
                        text_system,
                        text,
                        None,
                        bold,
                        &None,
                        look,
                        defined,
                        false,
                        false,
                    )
                },
            );
            // Formulas take their figure's width, whatever row holds the caret.
            let drawn = if md::maths(text).is_empty() {
                source.clone()
            } else {
                cache.shape(
                    key(text, None, bold, &None, look, foot, false, true),
                    || {
                        shape(
                            text_system,
                            text,
                            None,
                            bold,
                            &None,
                            look,
                            defined,
                            false,
                            true,
                        )
                    },
                )
            };
            if let Some(line) = &source.line {
                alone_src[r][c] = line.unwrapped_layout.width;
            }
            if let Some(line) = &drawn.line {
                alone[r][c] = line.unwrapped_layout.width;
                wide[c] = wide[c].max(f32::from(alone[r][c]) + room(r, c));
                narrow[c] = narrow[c].max(f32::from(drawn.narrow) + room(r, c));
                short[c] = short[c].max(f32::from(drawn.short) + room(r, c));
            }
        }
    }
    let frame = (cols + 1) as f32 * f32::from(LINE) + cols as f32 * 2. * f32::from(pad_x);
    let avail = (f32::from(width) - frame).max(0.);
    // Not fitted, a table keeps the width of its text: it scrolls sideways when wider than the page.
    let widths: Vec<Pixels> = if fit {
        column_widths(&narrow, &wide, &short, avail)
    } else {
        wide.clone()
    }
    .into_iter()
    .map(px)
    .collect();
    let mut xs = vec![px(0.)];
    for w in &widths {
        xs.push(xs[xs.len() - 1] + LINE + pad_x + *w + pad_x);
    }
    let xs = Rc::new(xs);
    // Wider than its page, the table scrolls: its last line keeps room for the bar.
    let scroll = if xs[xs.len() - 1] + LINE > width + px(0.5) {
        SCROLL_ROOM
    } else {
        px(0.)
    };

    let last = shown_rows.last().copied();
    lines
        .iter()
        .enumerate()
        .map(|(r, &(at, line))| {
            let bars = parsed[r].1.clone();
            if Some(r) == dash {
                // Under the cursor, it shows as text: alignments can be changed there.
                return (!(at..=at + line.len()).contains(&cursor)).then(|| TableRow {
                    cells: Vec::new(),
                    xs: xs.clone(),
                    lines: 0,
                    header: false,
                    top: px(0.),
                    bottom: px(0.),
                    bars,
                    written: 0,
                    pad_x,
                    pad_y,
                    scroll: px(0.),
                    grow: px(0.),
                });
            }
            let cells: Vec<Cell> = (0..cols)
                .map(|c| {
                    let range = cell(r, c);
                    let (text, bold) = (&line[range.clone()], r == 0);
                    // In the text being composed (input method), relative to the cell.
                    let here = marked
                        .filter(|m| m.start <= at + range.end && m.end >= at + range.start)
                        .map(|m| {
                            m.start.saturating_sub(at + range.start)
                                ..m.end.saturating_sub(at + range.start)
                        });
                    // A text that fits on its line is not cut: GPUI's measure and wrapping
                    // differ by a few fractions of a pixel.
                    let width = widths[c] - px(room(r, c));
                    // Off the caret the text is wrapped as drawn; the live row as its source.
                    let hide = !live(r);
                    let whole = if hide { alone[r][c] } else { alone_src[r][c] };
                    let wrap = (whole > width).then_some(width);
                    let shape =
                        cache.shape(key(text, wrap, bold, &here, look, foot, hide, hide), || {
                            shape(
                                text_system,
                                text,
                                wrap,
                                bold,
                                &here,
                                look,
                                defined,
                                hide,
                                hide,
                            )
                        });
                    Cell {
                        range,
                        shape,
                        align: aligns[c],
                        width,
                        clip: false,
                    }
                })
                .collect();
            let lh = line_height(look.theme);
            Some(TableRow {
                lines: cells.iter().map(Cell::lines).max().unwrap_or(1),
                grow: cells.iter().fold(px(0.), |g, cell| g.max(cell.grow(lh))),
                cells,
                xs: xs.clone(),
                header: r == 0,
                // A thicker stroke separates the header from the table body.
                top: if dash.is_some() && r == 2 {
                    LINE * 2.
                } else {
                    LINE
                },
                bottom: if Some(r) == last { LINE } else { px(0.) },
                bars,
                written: parsed[r].0.len(),
                pad_x,
                pad_y,
                scroll: if Some(r) == last { scroll } else { px(0.) },
            })
        })
        .collect()
}

// ───────────────────────── Very big tables ─────────────────────────

/// Beyond this number of lines, a table is no longer laid out in one go: its columns
/// come from its first lines, its cells no longer wrap (what overflows
/// is cut), so every line has the same height, and only the lines near the screen
/// get their cells laid out. A 300,000-line table opens as fast
/// as a 3,000-line one.
pub const BIG: usize = 1500;
/// Lines that set the columns of a very big table.
pub const SAMPLE: usize = 300;

/// The columns of a very big table, shared by all its lines.
pub struct Geometry {
    cols: usize,
    widths: Vec<Pixels>,
    xs: Rc<Vec<Pixels>>,
    aligns: Vec<TextAlign>,
    /// Index of the dash line, when there is one.
    dash: Option<usize>,
    pad_x: Pixels,
    pad_y: Pixels,
    /// Room under the last line for the scrollbar (see `SCROLL_ROOM`).
    scroll: Pixels,
}

impl Geometry {
    /// Same columns, same alignments, same dash line.
    pub fn same(&self, other: &Geometry) -> bool {
        self.cols == other.cols
            && self.dash == other.dash
            && self.widths == other.widths
            && *self.xs == *other.xs
            && self
                .aligns
                .iter()
                .zip(&other.aligns)
                .all(|(a, b)| std::mem::discriminant(a) == std::mem::discriminant(b))
    }

    /// Table width, strokes included.
    pub fn total(&self) -> Pixels {
        self.xs.last().map_or(px(0.), |x| *x + LINE)
    }

    /// Space above the text and height of table line `r`, on a single visual
    /// line; `last`: it is the last one. The dash line has no height: in a very big
    /// table, it stays hidden even under the cursor.
    pub fn metrics(&self, r: usize, last: bool, lh: Pixels) -> (Pixels, Pixels) {
        if Some(r) == self.dash {
            return (px(0.), px(0.));
        }
        let top = if self.dash.is_some() && r == 2 {
            LINE * 2.
        } else {
            LINE
        };
        let bottom = if last { LINE + self.scroll } else { px(0.) };
        (
            top + self.pad_y,
            top + self.pad_y + lh + self.pad_y + bottom,
        )
    }
}

/// Sets the columns of a very big table from its first lines. `foot` versions the footnote
/// definitions in the shape cache (measurements do not depend on it).
pub fn geometry(
    cache: &mut Cache,
    text_system: &WindowTextSystem,
    look: &Look,
    width: Pixels,
    lines: &[(usize, &str)],
    foot: u64,
    defined: &dyn Fn(&str) -> bool,
) -> Geometry {
    let parsed: Vec<Vec<Range<usize>>> = lines.iter().map(|(_, l)| md::cells(l)).collect();
    let cols = parsed.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let text = |r: usize, c: usize| {
        parsed[r]
            .get(c)
            .map_or("", |range| &lines[r].1[range.clone()])
    };
    let dash = (lines.len() > 1)
        .then(|| {
            (0..parsed[1].len())
                .map(|c| text(1, c).to_string())
                .collect::<Vec<_>>()
        })
        .filter(|row| md::is_dashes(row))
        .map(|_| 1);
    let aligns = (0..cols)
        .map(|c| {
            dash.filter(|_| c < parsed[1].len())
                .map_or(TextAlign::Left, |d| align_of(text(d, c)))
        })
        .collect();
    let (pad_x, pad_y) = pads(look.theme);
    let reserve = f32::from(switch_room(pad_x));
    let mut wide = vec![MIN_WIDE; cols];
    for r in (0..lines.len()).filter(|&r| Some(r) != dash) {
        for (c, w) in wide.iter_mut().enumerate() {
            let room = if r == 0 && c + 1 == cols { reserve } else { 0. };
            let (text, bold) = (text(r, c), r == 0);
            // Measured with the markers shown, whatever row holds the caret: the shared columns
            // never follow it (see R5 in `rows`); the drawn rows hide them off the live line.
            let one = cache.shape(
                key(text, None, bold, &None, look, foot, false, false),
                || {
                    shape(
                        text_system,
                        text,
                        None,
                        bold,
                        &None,
                        look,
                        defined,
                        false,
                        false,
                    )
                },
            );
            if let Some(line) = &one.line {
                *w = w.max(f32::from(line.unwrapped_layout.width) + room);
            }
        }
    }
    // No wrapping: a column takes the width of its longest text, without exceeding a third
    // of the page (beyond, it is cut), plus a minimum margin.
    let frame = (cols + 1) as f32 * f32::from(LINE) + cols as f32 * 2. * f32::from(pad_x);
    let cap = ((f32::from(width) - frame) / 3.).max(MIN_WIDE * 2.);
    let widths: Vec<Pixels> = wide.into_iter().map(|w| px(w.min(cap))).collect();
    let mut xs = vec![px(0.)];
    for w in &widths {
        xs.push(xs[xs.len() - 1] + LINE + pad_x + *w + pad_x);
    }
    let scroll = if xs[xs.len() - 1] + LINE > width + px(0.5) {
        SCROLL_ROOM
    } else {
        px(0.)
    };
    Geometry {
        cols,
        widths,
        xs: Rc::new(xs),
        aligns,
        dash,
        pad_x,
        pad_y,
        scroll,
    }
}

/// Line `r` of a very big table, its cells on a single line. `foot` and `defined`: as in `build`.
/// `live`: the row holds the caret, so its markers show; the other rows hide them, as in `rows`.
#[allow(clippy::too_many_arguments)]
pub fn big_row(
    cache: &mut Cache,
    text_system: &WindowTextSystem,
    look: &Look,
    geom: &Geometry,
    r: usize,
    last: bool,
    live: bool,
    (at, line): (usize, &str),
    marked: Option<&Range<usize>>,
    foot: u64,
    defined: &dyn Fn(&str) -> bool,
) -> TableRow {
    let (ranges, bars) = (md::cells(line), md::bars(line));
    if Some(r) == geom.dash {
        return TableRow {
            cells: Vec::new(),
            xs: geom.xs.clone(),
            lines: 0,
            header: false,
            top: px(0.),
            bottom: px(0.),
            bars,
            written: 0,
            pad_x: geom.pad_x,
            pad_y: geom.pad_y,
            scroll: px(0.),
            grow: px(0.),
        };
    }
    let cells: Vec<Cell> = (0..geom.cols)
        .map(|c| {
            let range = ranges.get(c).cloned().unwrap_or(line.len()..line.len());
            let (text, bold) = (&line[range.clone()], r == 0);
            let here = marked
                .filter(|m| m.start <= at + range.end && m.end >= at + range.start)
                .map(|m| {
                    m.start.saturating_sub(at + range.start)..m.end.saturating_sub(at + range.start)
                });
            // A footnote keeps its source; the other markers hide off the live row (see `rows`).
            let hide = !live;
            let shape = cache.shape(
                key(text, None, bold, &here, look, foot, hide, false),
                || {
                    shape(
                        text_system,
                        text,
                        None,
                        bold,
                        &here,
                        look,
                        defined,
                        hide,
                        false,
                    )
                },
            );
            // The header's last cell leaves the word-wrap switch its room.
            let width = if r == 0 && c + 1 == geom.cols {
                geom.widths[c] - switch_room(geom.pad_x)
            } else {
                geom.widths[c]
            };
            let clip = shape
                .line
                .as_ref()
                .is_some_and(|l| l.unwrapped_layout.width > width);
            Cell {
                range,
                shape,
                align: geom.aligns[c],
                width,
                clip,
            }
        })
        .collect();
    TableRow {
        lines: 1,
        cells,
        xs: geom.xs.clone(),
        header: r == 0,
        top: if geom.dash.is_some() && r == 2 {
            LINE * 2.
        } else {
            LINE
        },
        bottom: if last { LINE } else { px(0.) },
        bars,
        written: ranges.len(),
        pad_x: geom.pad_x,
        pad_y: geom.pad_y,
        scroll: if last { geom.scroll } else { px(0.) },
        // ponytail: a very big table shows the source of its formulas, and its cells keep their
        // text on one line; drawing them needs the wrapped cells of `rows`.
        grow: px(0.),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn big_rows_hide_their_markers_off_the_live_row(cx: &mut gpui::TestAppContext) {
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
        let text = "| **b** | x |\n| --- | --- |\n| y | z |";
        let mut lines = Vec::new();
        let mut at = 0;
        for line in text.split('\n') {
            lines.push((at, line));
            at += line.len() + 1;
        }
        let defined = |_: &str| false;
        let mut cache = Cache::default();
        let geom = geometry(
            &mut cache,
            &text_system,
            &look,
            px(800.),
            &lines,
            0,
            &defined,
        );
        let row = |cache: &mut Cache, live: bool| {
            big_row(
                cache,
                &text_system,
                &look,
                &geom,
                0,
                false,
                live,
                lines[0],
                None,
                0,
                &defined,
            )
        };
        let (hidden_row, live_row) = (row(&mut cache, false), row(&mut cache, true));
        // The shared columns are measured with the markers shown either way.
        assert_eq!(hidden_row.cells[0].width, live_row.cells[0].width);
        // Off the live row the `**` hides (a substitution to nothing); on it the markers show.
        let subs = |row: &TableRow| row.cells[0].shape.subs.clone();
        assert!(subs(&hidden_row).iter().any(|&(_, _, shown)| shown == 0));
        assert!(subs(&live_row).iter().all(|&(_, _, shown)| shown != 0));
    }

    /// Lines of a table text, with their offsets, as `build` takes them.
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

    #[test]
    fn a_small_table_keeps_its_own_size() {
        // Content narrower than the room: each column keeps its natural width, not the column's.
        let content = vec![100., 50.];
        assert_eq!(
            column_widths(&content, &content, &content, 800.),
            [100., 50.]
        );
    }

    #[test]
    fn splits_where_wrapping_can() {
        assert_eq!(units("un deux"), [0..3, 3..7]);
        assert_eq!(units("a  b"), [0..3, 3..4]);
        // A sign or an ideogram can start a line; a word with its hyphens and apostrophes cannot.
        assert_eq!(units("x(y)"), [0..1, 1..3, 3..4]);
        assert_eq!(units("日本"), [0..3, 3..6]);
        assert_eq!(units("l'état-major"), vec![0..13]);
        assert_eq!(units(""), vec![0..0]);
    }

    #[test]
    fn dashes_give_alignment() {
        assert!(matches!(align_of("---"), TextAlign::Left));
        assert!(matches!(align_of(":--"), TextAlign::Left));
        assert!(matches!(align_of("--:"), TextAlign::Right));
        assert!(matches!(align_of(":-:"), TextAlign::Center));
        assert!(matches!(align_of(":"), TextAlign::Left));
    }

    #[test]
    fn substitutions_map_both_ways() {
        // `a\|b` shows as `a|b`: the `|` sign is worth two written bytes.
        let subs = [(1, 2, 1)];
        assert_eq!(
            (0..=4).map(|i| shown(&subs, i)).collect::<Vec<_>>(),
            [0, 1, 2, 2, 3]
        );
        assert_eq!(
            (0..=3).map(|i| source(&subs, i)).collect::<Vec<_>>(),
            [0, 1, 3, 4]
        );
    }

    /// Hundreds of random tables: columns never exceed what they
    /// ask for, fit in the page when possible, and do not go below their floor.
    #[test]
    fn columns_fit_the_page() {
        let mut seed = 0x2545F4914F6CDD1Du64;
        let mut roll = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n) as f32
        };
        for case in 0..800 {
            let cols = 1 + roll(12) as usize;
            let wide: Vec<f32> = (0..cols).map(|_| MIN_WIDE + roll(900)).collect();
            let narrow: Vec<f32> = wide
                .iter()
                .map(|w| (NARROWEST + roll(200)).min(*w))
                .collect();
            let short: Vec<f32> = narrow.iter().map(|n| (30. + roll(30)).min(*n)).collect();
            let avail = roll(1200);
            let widths = column_widths(&narrow, &wide, &short, avail);
            assert_eq!(widths.len(), cols);
            let total: f32 = widths.iter().sum();
            let floor: f32 = short.iter().sum();
            assert!(
                total <= avail.max(floor) + 0.01,
                "case {case}: {total} for {avail}"
            );
            for (((w, n), s), x) in widths.iter().zip(&narrow).zip(&short).zip(&wide) {
                assert!(*w <= x + 0.01, "case {case}: {w} > {x}");
                assert!(
                    *w >= n.min(*s).min(NARROWEST) - 0.01,
                    "case {case}: {w} < {n}"
                );
            }
            // Everything fits on one line if the page allows it.
            if wide.iter().sum::<f32>() <= avail {
                assert_eq!(widths, wide, "case {case}");
            }
            // If the longest words fit, none is cut.
            if narrow.iter().sum::<f32>() <= avail {
                assert!(
                    widths.iter().zip(&narrow).all(|(w, n)| w + 0.01 >= *n),
                    "case {case}"
                );
            }
        }
    }

    /// A table whose longest words do not fit breaks them, down to a few characters per
    /// column, before it scrolls.
    #[test]
    fn long_words_break_before_the_table_scrolls() {
        // Two columns of a long URL (400 px) and a short one, in 200 px: words break.
        let (narrow, wide, short) = ([400., 400., 30.], [400., 400., 30.], [48., 48., 30.]);
        let widths = column_widths(&narrow, &wide, &short, 200.);
        let total: f32 = widths.iter().sum();
        assert!(total <= 200.01, "{widths:?}");
        assert!(widths[0] >= 48. - 0.01 && widths[2] >= 29.99, "{widths:?}");
        // Even broken to a few characters, the table does not fit: it scrolls, at the floor.
        let widths = column_widths(&[400., 400.], &[400., 400.], &[48., 48.], 60.);
        assert_eq!(widths, [48., 48.]);
        // Words that fit keep their width: nothing breaks.
        let widths = column_widths(&[120., 40.], &[120., 40.], &[48., 40.], 170.);
        assert_eq!(widths, [120., 40.]);
    }
}
