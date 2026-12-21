//! Layout: lines shaped and placed, redone only where the text changed (`Damage`, `plan`).

use super::listing::{self, Nesting};
use super::*;
use crate::logic::prefs::Prefs;
use crate::ui::assets::{inline_mono, mono_draws_cjk, needs_system_font, serif};
use crate::ui::theme::type_scale as ts;

/// Space kept after the last character of a code line that scrolls sideways.
const CODE_EDGE: f32 = 14.;

/// What the layout depends on, apart from the text: if nothing changed, it is kept.
#[derive(PartialEq)]
pub(super) struct LayoutKey {
    pub(super) version: u64,
    pub(super) width: u32,
    pub(super) size: u32,
    pub(super) cursor: usize,
    pub(super) revealed: Option<usize>,
    /// The selection: a blank line in it is drawn at full height.
    pub(super) span: Range<usize>,
    pub(super) marked: Option<Range<usize>>,
    /// Version of the footnote definitions (see `Editor::foot_hash`): adding one restyles
    /// even distant references.
    pub(super) foot: u64,
}

/// What changed in the text since the last layout: its first `prefix` bytes
/// and its last `suffix` stayed as they were.
#[derive(Clone, Copy)]
pub(super) struct Damage {
    pub(super) old_len: usize,
    pub(super) prefix: usize,
    pub(super) suffix: usize,
}

/// The last layout, to reuse what has not changed.
pub(super) struct Laid {
    pub(super) epoch: u64,
    pub(super) width: u32,
    pub(super) room: u32,
    pub(super) size: u32,
    pub(super) len: usize,
    pub(super) cursor: usize,
    pub(super) revealed: Option<usize>,
    pub(super) span: Range<usize>,
    /// The lines reduced to `$$` (see `listed`).
    pub(super) dollars: Vec<Range<usize>>,
    /// The lines that may underline a setext heading (see `md::setext_level`), by their bytes.
    pub(super) rules: Vec<Range<usize>>,
    /// Length of the front matter.
    pub(super) meta: usize,
    /// Version of the footnote definitions the layout was made with.
    pub(super) foot: u64,
}

/// A zone of the text to lay out again: the lines of the old layout `old` (indices),
/// the text replacing them, from `start` to `stop` (bytes, `stop` included: end of the last line).
pub(super) struct Region {
    pub(super) old: Range<usize>,
    pub(super) start: usize,
    pub(super) stop: usize,
    /// In a very big table: its columns, the rank of the first line in the table and the byte where
    /// the table starts.
    pub(super) big: Option<(Rc<grid::Geometry>, usize, usize)>,
    /// The zone touches the first lines, which set the columns: they must not have changed.
    pub(super) check: bool,
}

/// What is kept from the previous layout, and what is redone.
pub(super) struct Plan {
    pub(super) regions: Vec<Region>,
    /// The lines reduced to `$$` in the new text: the old ones, moved past the edit.
    pub(super) dollars: Vec<Range<usize>>,
    /// The lines that may underline a setext heading, in the new text (see `Laid::rules`).
    pub(super) rules: Vec<Range<usize>>,
    /// Reused lines following `after` (bytes of the old text) shift by `delta`.
    pub(super) after: usize,
    pub(super) delta: isize,
}

/// Reuses `count` lines of the old layout, placed from `y`, their text shifted by `delta`.
pub(super) fn reuse(
    old: &mut std::vec::IntoIter<Row>,
    count: usize,
    delta: isize,
    y: &mut Pixels,
    rows: &mut Vec<Row>,
) {
    let mut by = None;
    for mut row in old.by_ref().take(count) {
        let by = *by.get_or_insert(*y - row.y);
        row.start = (row.start as isize + delta) as usize;
        row.fold = row.fold.shifted(delta);
        row.y += by;
        *y = row.y + row.height;
        rows.push(row);
    }
}

/// The lines of `text` that `holds` for, by their bytes (without the line ending).
fn listed(text: &str, holds: impl Fn(&str) -> bool) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut at = 0;
    for line in text.split('\n') {
        if holds(line) {
            out.push(at..at + line.len());
        }
        at += line.len() + 1;
    }
    out
}

/// `old`, the lines of the previous text that `holds` for (see `listed`), after an edit that replaced its
/// bytes `p..q` by the bytes `p..q + delta` of `text`. The lines the edit does not reach move with it;
/// the lines it reaches are read again from `text`.
fn relisted(
    old: &[Range<usize>],
    text: &str,
    (p, q, delta): (usize, usize, isize),
    holds: impl Fn(&str) -> bool,
) -> Vec<Range<usize>> {
    let z = (q as isize + delta) as usize;
    let mut out: Vec<Range<usize>> = old.iter().filter(|l| l.end < p).cloned().collect();
    // From the start of the line of `p` to the end of the line of the new end of the edit.
    let from = text[..p].rfind('\n').map_or(0, |i| i + 1);
    let to = text[z..].find('\n').map_or(text.len(), |i| z + i);
    let mut at = from;
    for line in text[from..to].split('\n') {
        if holds(line) {
            out.push(at..at + line.len());
        }
        at += line.len() + 1;
    }
    out.extend(
        old.iter()
            .filter(|l| l.start > q)
            .map(|l| (l.start as isize + delta) as usize..(l.end as isize + delta) as usize),
    );
    out
}

/// A very big table: its lines only get their cells near the screen.
pub(super) struct BigBlock {
    /// Indices of its lines.
    pub(super) rows: Range<usize>,
    pub(super) geom: Rc<grid::Geometry>,
    /// Parts of its lines (indices in the table) that have their cells.
    pub(super) mat: Vec<Range<usize>>,
    /// Its lines come from another layout: which ones have their cells is no longer known.
    pub(super) rescan: bool,
    /// Index in the table of the row holding the caret, if it is in it: that row alone shows
    /// its markers (see `grid::big_row`).
    pub(super) live: Option<usize>,
}

/// A table of the note.
/// Where a table's lines are on screen, for its handles and what was grabbed in it.
pub(super) struct Geo {
    /// Start of the table in the text.
    pub(super) start: usize,
    pub(super) frame: Bounds<Pixels>,
    /// X of the vertical lines (one more than columns), y of the horizontal ones
    /// (one more than shown rows: the header, then the body).
    pub(super) xs: Vec<Pixels>,
    pub(super) ys: Vec<Pixels>,
    /// Its commented rows, columns and cells.
    pub(super) notes: Notes,
}

/// A table handle: a column, a row, the corner (the whole table), or the "+" of a line.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Col(usize),
    Row(usize),
    Corner,
    /// The line before column or row `n`: a click there inserts.
    JoinCol(usize),
    JoinRow(usize),
}

impl Geo {
    pub(super) fn cols(&self) -> usize {
        self.xs.len() - 1
    }

    pub(super) fn tall(&self) -> usize {
        self.ys.len() - 1
    }

    /// The column and the row above or beside which `at` is, up to `GRIP_REACH` from the table.
    pub(super) fn near(&self, at: Point<Pixels>) -> Near {
        let f = self.frame;
        // The last line counts for the last column (or row): its "+" shows there.
        let along = |lines: &[Pixels], v: Pixels| {
            (0..lines.len() - 1).find(|&i| {
                v >= lines[i] && (v < lines[i + 1] || (i + 2 == lines.len() && v <= lines[i + 1]))
            })
        };
        let (above, aside) = (
            at.y >= f.top() - GRIP_REACH && at.y <= f.bottom(),
            at.x >= f.left() - GRIP_REACH && at.x <= f.right(),
        );
        Near {
            col: along(&self.xs, at.x).filter(|_| above && at.x >= f.left() && at.x <= f.right()),
            row: along(&self.ys, at.y).filter(|_| aside && at.y >= f.top() && at.y <= f.bottom()),
            corner: at.x >= f.left() - GRIP_REACH
                && at.x <= f.left() + px(16.)
                && at.y >= f.top() - GRIP_REACH
                && at.y <= f.top() + px(16.),
        }
    }

    /// The handles and their zone, in the order used to find the one that gets a click.
    pub(super) fn parts(&self) -> Vec<(Part, Bounds<Pixels>)> {
        let f = self.frame;
        let shown = |x: Pixels| x >= f.left() - px(1.) && x <= f.right() + px(1.);
        // The corner first: it wins over the "+" of the first line, which brushes it.
        let mut parts = vec![(
            Part::Corner,
            Bounds::new(
                f.origin - point(GRIP + GRIP_GAP, GRIP + GRIP_GAP),
                size(GRIP, GRIP),
            ),
        )];
        for (b, &x) in self.xs.iter().enumerate().filter(|(_, x)| shown(**x)) {
            parts.push((
                Part::JoinCol(b),
                Bounds::new(point(x - px(6.), f.top() - px(18.)), size(px(12.), px(16.))),
            ));
        }
        for (b, &y) in self.ys.iter().enumerate().skip(1) {
            parts.push((
                Part::JoinRow(b),
                Bounds::new(
                    point(f.left() - px(18.), y - px(6.)),
                    size(px(16.), px(12.)),
                ),
            ));
        }
        // A badge in the middle of its column (or row), smaller if room is short.
        for c in 0..self.cols() {
            let (from, to) = (self.xs[c].max(f.left()), self.xs[c + 1].min(f.right()));
            let long = GRIP_LONG.min(to - from - px(12.));
            if long >= px(10.) {
                let mid = (from + to) / 2.;
                parts.push((
                    Part::Col(c),
                    Bounds::new(
                        point(mid - long / 2., f.top() - GRIP - GRIP_GAP),
                        size(long, GRIP),
                    ),
                ));
            }
        }
        for r in 0..self.tall() {
            let (from, to) = (self.ys[r], self.ys[r + 1]);
            let long = GRIP_LONG.min(to - from - px(8.));
            if long >= px(10.) {
                let mid = (from + to) / 2.;
                parts.push((
                    Part::Row(r),
                    Bounds::new(
                        point(f.left() - GRIP - GRIP_GAP, mid - long / 2.),
                        size(GRIP, long),
                    ),
                ));
            }
        }
        parts
    }

    /// Handle `part` shows: the pointer is on its column or row, or it holds what was grabbed.
    pub(super) fn visible(&self, part: Part, near: Near, pick: Option<&Pick>) -> bool {
        let (all_rows, all_cols) = pick.map_or((false, false), |p| {
            (p.rows.len() == self.tall(), p.cols.len() == self.cols())
        });
        let held = |hold: bool, n: usize, range: Option<&Range<usize>>| {
            hold && range.is_some_and(|r| r.contains(&n))
        };
        match part {
            Part::Col(c) => near.col == Some(c) || held(all_rows, c, pick.map(|p| &p.cols)),
            Part::Row(r) => near.row == Some(r) || held(all_cols, r, pick.map(|p| &p.rows)),
            Part::Corner => near.corner || (all_rows && all_cols),
            // A "+" only shows under the pointer: its zone, near the handles, is enough.
            Part::JoinCol(_) | Part::JoinRow(_) => {
                near.col.is_some() || near.row.is_some() || near.corner
            }
        }
    }

    /// The line closest to `at`, among those where a column (or a row) can land.
    pub(super) fn boundary(&self, part: Part, at: Point<Pixels>) -> usize {
        let (lines, at, first) = match part {
            Part::Col(_) => (&self.xs, at.x, 0),
            _ => (&self.ys, at.y, 1),
        };
        (first..lines.len())
            .min_by_key(|&b| (f32::from((lines[b] - at).abs()) * 100.) as i64)
            .unwrap_or(first)
    }

    /// The `rows` × `cols` cells, in pixels.
    pub(super) fn cells(&self, rows: &Range<usize>, cols: &Range<usize>) -> Bounds<Pixels> {
        let (x0, x1) = (
            self.xs[cols.start.min(self.cols())],
            self.xs[cols.end.min(self.cols())],
        );
        let (y0, y1) = (
            self.ys[rows.start.min(self.tall())],
            self.ys[rows.end.min(self.tall())],
        );
        Bounds::new(point(x0, y0), size(x1 - x0, y1 - y0))
    }
}

/// The number of rows from `i` that hold a block of `kind` at the depth of the quote of row `i`
/// (see `Row::held`): a block of a quote is not the plain block next to it.
fn run_of(rows: &[Row], i: usize, kind: Kind) -> usize {
    let depth = rows[i].nesting.quote;
    rows[i..]
        .iter()
        .take_while(|r| r.held() == kind && r.nesting.quote == depth)
        .count()
}

/// The end of the `$$` line that closes a formula, the first one after `from` (the end of its opening
/// line); `from` when there is none.
fn dollar_block_end(content: &str, from: usize) -> usize {
    let mut at = from;
    // A `$$` line between the fences of a code block is code, not the end of the formula.
    let mut in_fence = false;
    for line in content[from..].split('\n').skip(1) {
        let end = at + 1 + line.len();
        if md::fence_in(line).is_some() {
            in_fence = !in_fence;
        } else if !in_fence && md::body(line).trim() == "$$" {
            return end;
        }
        at = end;
    }
    from
}

#[cfg(test)]
mod dollar_tests {
    use super::dollar_block_end;

    #[test]
    fn a_dollar_line_inside_a_fence_does_not_close_the_formula() {
        let c = "$$\na\n```\n$$\n```\nb\n$$";
        assert_eq!(dollar_block_end(c, 2), c.len());
        assert_eq!(dollar_block_end("$$\na\n$$\nz", 2), 7);
        assert_eq!(dollar_block_end("$$\na", 2), 2);
    }
}

/// How a code block, a diagram or a formula shows its source off the caret. The span is
/// the block's bytes, from its opening line to the end of its closing one.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Fold {
    /// Not in such a block.
    #[default]
    None,
    /// In such a block, shown with its source: the caret is in it, or nothing is folded.
    Show(Range<usize>),
    /// A code block off the caret: its fence lines show as the chip and the closing edge alone.
    Edges(Range<usize>),
    /// A diagram or a formula off the caret: its rendered view alone.
    Whole(Range<usize>),
}

impl Fold {
    pub(super) fn span(&self) -> Option<&Range<usize>> {
        match self {
            Fold::None => None,
            Fold::Show(span) | Fold::Edges(span) | Fold::Whole(span) => Some(span),
        }
    }

    /// The same folding, its span moved by `delta` bytes: the block lies after an edit above it.
    pub(super) fn shifted(&self, delta: isize) -> Fold {
        let move_span = |span: &Range<usize>| {
            (span.start as isize + delta) as usize..(span.end as isize + delta) as usize
        };
        match self {
            Fold::None => Fold::None,
            Fold::Show(span) => Fold::Show(move_span(span)),
            Fold::Edges(span) => Fold::Edges(move_span(span)),
            Fold::Whole(span) => Fold::Whole(move_span(span)),
        }
    }

    pub(super) fn whole(&self) -> bool {
        matches!(self, Fold::Whole(_))
    }

    pub(super) fn edges(&self) -> bool {
        matches!(self, Fold::Edges(_))
    }
}

/// A laid out logical line (it may take several visual lines).
/// Gap after an inline formula, in em.
pub(super) const INLINE_GAP: f32 = 0.05;

/// Size of a footnote's number off the caret, in the size of the text, and how far it is raised, in em.
const FOOT_SCALE: f32 = 0.75;
const FOOT_RAISE: f32 = 0.35;

/// Spaces standing for an inline formula's figure in the line (no-break, so it never wraps).
const GAP: &str = "                                                                                                                                                                                                                                                                ";

/// A formula drawn over its gap in the line: the offset of its source in the line, its picture, the
/// size on screen, and the room around its box (on the left, before the gap). In a preview strip
/// `at` is instead the strip x in pixels from the column's left edge (its inset included) and
/// `dy` the top of its strip row within the strip.
pub(super) struct Inline {
    pub(super) at: usize,
    pub(super) dy: Pixels,
    pub(super) image: Arc<RenderImage>,
    pub(super) size: Size<Pixels>,
    pub(super) room: Pixels,
}

pub(super) struct Row {
    /// The line shows its source (its markers): the clicked or edited one.
    pub(super) live: bool,
    /// A blank line drawn as the block gap of 9 px, with nothing painted (see `relayout`).
    pub(super) collapsed: bool,
    pub(super) start: usize,
    pub(super) len: usize,
    pub(super) y: Pixels,
    pub(super) pad: Pixels,
    pub(super) lh: Pixels,
    pub(super) height: Pixels,
    pub(super) kind: Kind,
    /// The kind of the block the line holds: its own kind, or for a quote line the kind of its content
    /// (`Code`, `Fence`, `Table`, `Para`…). Read it with `held` where the block matters, not the quote.
    pub(super) inner: Kind,
    /// Where a quote's content starts, from the left of the page (zero outside a quote): the room
    /// of its bars and its box.
    pub(super) inset: Pixels,
    /// Its styled text, shared with the line cache.
    pub(super) shaped: Rc<Shaped>,
    /// Picture the line points to, or figure (diagram, formula) it
    /// ends, drawn below, and its size on screen.
    pub(super) image: Option<(Arc<RenderImage>, Size<Pixels>)>,
    /// What the viewer shows when that image is enlarged (its button appears on hover).
    pub(super) enlarge: Option<Source>,
    /// The image is a diagram or formula drawn here (not a picture of the note): it has no ring.
    pub(super) drawn: bool,
    /// Inline formulas, drawn over their gaps in the line.
    pub(super) inline: Vec<Inline>,
    /// Inline formulas of a live line, drawn in the preview strip under it: each one's x in the
    /// strip (after the caption), its picture and its size on screen.
    pub(super) preview: Vec<Inline>,
    /// The line opens a code block: it carries the copy button.
    pub(super) opens: bool,
    /// Room left under the last line of a table, or inside the fill of a code block or callout.
    pub(super) gap: Pixels,
    /// The line starts / ends a code block, a callout or a quote: its shape is rounded there.
    pub(super) head: bool,
    pub(super) foot: bool,
    /// Color of the `> [!TYPE]` callout the line is part of.
    pub(super) tint: Option<Hsla>,
    /// Table line wider than the page: how far its text is shifted to the left.
    pub(super) dx: Pixels,
    /// Table line shown as a grid: its cells, which wrap.
    pub(super) grid: Option<Rc<TableRow>>,
    /// The figure or the picture of the line cannot be read: what is said under it, in place of the picture.
    pub(super) broken: Option<&'static str>,
    /// The box drawn in place of a picture that is not drawn (loading, not found, not loaded).
    pub(super) frame: Option<Frame>,
    /// Its place in a pending change: the wash of an added or removed line is drawn behind it.
    pub(super) pend: Pend,
    /// The lists and indented code above the line, as the line leaves them (see `listing`).
    pub(super) nesting: Nesting,
    /// The folding of the block the line is in (see `Fold`).
    pub(super) fold: Fold,
    /// Quiet's code gutter: its width, zero outside a numbered code block; and the number of a code line in it
    /// (zero for none).
    pub(super) gutter: Pixels,
    pub(super) number: usize,
    /// What paint reads from the text of the line, found the first time it paints it (see `Row::marks`).
    pub(super) cache: std::cell::OnceCell<LineMarks>,
}

/// The marks of a line's text: its tags, highlights and comments, and the flags of its markers.
#[derive(Default)]
pub(super) struct LineMarks {
    pub(super) tags: Vec<Range<usize>>,
    pub(super) highlights: Vec<(Range<usize>, usize)>,
    pub(super) comments: Vec<(Range<usize>, Range<usize>, Range<usize>)>,
    pub(super) flags: Vec<u32>,
}

impl Row {
    /// The marks of the line, whose text is `text`: read once, then kept with the line, which keeps its text
    /// while it is laid out again unchanged.
    pub(super) fn marks(&self, text: &str) -> &LineMarks {
        self.cache.get_or_init(|| {
            let table = self.held() == Kind::Table;
            LineMarks {
                tags: md::tags(text, table),
                highlights: md::highlights(text, table),
                comments: md::comments(text),
                flags: {
                    let mut flags = md::flags(text, 0);
                    md::task_flags(text, &mut flags);
                    flags
                },
            }
        })
    }

    /// The kind of the block the line holds (see `inner`).
    pub(super) fn held(&self) -> Kind {
        self.inner
    }

    /// The line's own source is not drawn: a folded diagram or formula, or the fence lines of a folded code block.
    pub(super) fn src_hidden(&self) -> bool {
        match self.fold {
            Fold::Whole(_) => true,
            Fold::Edges(_) => self.held() == Kind::Fence,
            _ => false,
        }
    }

    /// Position on screen, relative to the left edge of the page.
    pub(super) fn pos(&self, i: usize) -> Point<Pixels> {
        // A table in a quote is drawn from the quote's inset; its text lines start at the page's edge.
        let inset = if self.grid.is_some() {
            self.inset
        } else {
            px(0.)
        };
        let p = match &self.grid {
            Some(grid) => grid.pos(i.min(self.len), self.lh),
            None => match &self.shaped.lead {
                Some(lead) if i < lead.len => lead
                    .line
                    .as_ref()
                    .and_then(|line| line.position_for_index(i, self.lh))
                    .unwrap_or_default(),
                lead => {
                    let skip = self.shaped.skip;
                    let at = lead.as_ref().map_or(px(0.), |l| l.width);
                    let p = self.shaped.line.as_ref().and_then(|l| {
                        // Bytes of a hidden heading marker sit at the line start.
                        l.position_for_index(
                            self.shown(i.min(self.len)).saturating_sub(skip),
                            self.lh,
                        )
                    });
                    // An empty line has no text to measure: its caret sits after the lead.
                    p.map_or_else(|| point(at, px(0.)), |p| point(p.x + at, p.y))
                }
            },
        };
        point(p.x + inset - self.dx, p.y)
    }

    /// Text byte → displayed text byte.
    pub(super) fn shown(&self, i: usize) -> usize {
        grid::shown(&self.shaped.subs, i)
    }

    /// Displayed text byte → text byte.
    pub(super) fn source(&self, i: usize) -> usize {
        grid::source(&self.shaped.subs, i)
    }

    pub(super) fn image_height(&self) -> Pixels {
        match (&self.image, self.broken, &self.frame) {
            (Some((_, s)), _, _) => {
                s.height.max(COPY_SIZE)
                    + IMAGE_GAP
                    + if self.captioned() { CAPTION } else { px(0.) }
            }
            (None, _, Some(frame)) => frame.size.height + IMAGE_GAP,
            (None, Some(_), None) => BROKEN + IMAGE_GAP,
            _ => px(0.),
        }
    }

    /// A picture drawn off the caret, with its alternative text under it (see `images`).
    pub(super) fn captioned(&self) -> bool {
        self.image.is_some() && !self.drawn && !self.live && self.shaped.picture.is_some()
    }

    /// Room taken under the line by its preview strip: a gap, then its rows (each as tall as its
    /// tallest formula, `dy` being the row's top in the strip).
    pub(super) fn preview_height(&self) -> Pixels {
        self.preview
            .iter()
            .fold(px(0.), |h, p| h.max(p.dy + p.size.height))
            .max(px(0.))
            + if self.preview.is_empty() {
                px(0.)
            } else {
                IMAGE_GAP
            }
    }

    /// Room taken under the line by its picture and its preview strip.
    pub(super) fn below(&self) -> Pixels {
        self.image_height() + self.preview_height()
    }

    /// Top of the picture's band: at least as tall as the enlarge button, so that a tiny
    /// picture's button never lands on the next line.
    pub(super) fn image_top(&self) -> Pixels {
        self.y + self.height - self.gap - self.image_height() + IMAGE_GAP
    }

    pub(super) fn index_at(&self, p: Point<Pixels>) -> usize {
        let p = point(p.x + self.dx, p.y);
        if let Some(grid) = &self.grid {
            return grid.index_at(point(p.x - self.inset, p.y), self.lh);
        }
        if let Some(lead) = &self.shaped.lead {
            // On the marker (first visual line, left of the title), or in the title shifted by it.
            // A decorative marker (a bullet, a box) covers no source: the click goes to the text's start.
            if p.y < self.lh && p.x < lead.width {
                return match &lead.line {
                    Some(line) if lead.len > 0 => line
                        .closest_index_for_position(p, self.lh)
                        .unwrap_or_else(|i| i)
                        .min(lead.len),
                    _ => self.shaped.skip,
                };
            }
            let p = point(p.x - lead.width, p.y);
            return match self
                .shaped
                .line
                .as_ref()
                .map(|l| l.closest_index_for_position(p, self.lh))
            {
                Some(Ok(i) | Err(i)) => self.source(i + self.shaped.skip),
                None => self.shaped.skip,
            };
        }
        match &self.shaped.line {
            Some(l) => match l.closest_index_for_position(p, self.lh) {
                Ok(i) | Err(i) => self.source(i + self.shaped.skip),
            },
            None => self.shaped.skip,
        }
    }

    pub(super) fn visual_rows(&self) -> i32 {
        match &self.grid {
            Some(grid) => grid.lines,
            // A line with no text of its own (a folded figure, a picture alone) still counts as one.
            None => (f32::from(self.height - self.pad - self.below() - self.gap)
                / f32::from(self.lh))
            .round()
            .max(1.) as i32,
        }
    }

    /// Visual lines of what contains byte `i`: the line, or a table cell.
    pub(super) fn lines_at(&self, i: usize) -> i32 {
        self.grid
            .as_ref()
            .map_or_else(|| self.visual_rows(), |grid| grid.lines_at(i))
    }

    /// Quote bars drawn beside the row: one per level of its quote (none outside a quote).
    pub(super) fn bars(&self) -> usize {
        if self.kind == Kind::Quote {
            self.nesting.quote.max(1)
        } else {
            0
        }
    }

    /// A table's dash line, which is not seen.
    pub(super) fn hidden(&self) -> bool {
        self.grid.as_ref().is_some_and(|g| g.hidden())
    }

    /// Width of what is drawn.
    pub(super) fn content_width(&self) -> Pixels {
        match &self.grid {
            Some(grid) => grid.total(),
            None => {
                self.shaped.line.as_ref().map_or(px(0.), |l| l.width())
                    + self.shaped.lead.as_ref().map_or(px(0.), |l| l.width)
            }
        }
    }
}

/// Fast hash (FxHash, mixed at the end): every line of the note is hashed on every
/// frame, and SipHash, the standard library's, spent a third of the time there. The
/// keys only come from the note: no need to resist whoever would choose them.
#[derive(Default)]
pub struct Fast(u64);

impl Fast {
    pub(super) fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for Fast {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.add(u64::from_le_bytes(*word));
        }
        let mut last = [0u8; 8];
        last[..rest.len()].copy_from_slice(rest);
        self.add(u64::from_le_bytes(last) ^ (rest.len() as u64) << 56);
    }

    fn write_u64(&mut self, n: u64) {
        self.add(n);
    }

    fn write_usize(&mut self, n: usize) {
        self.add(n as u64);
    }

    fn finish(&self) -> u64 {
        let mut h = self.0;
        h ^= h >> 33;
        h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
        h ^ (h >> 33)
    }
}

/// The styling of the line with hash `id`, reused from the kept ones, or made by `make`.
pub(super) fn cached_shape(
    map: &mut FastMap<u64, (Rc<Shaped>, u32)>,
    id: u64,
    frame: u32,
    make: impl FnOnce() -> Rc<Shaped>,
) -> Rc<Shaped> {
    if let Some((shape, used)) = map.get_mut(&id) {
        *used = frame;
        return shape.clone();
    }
    let shape = make();
    map.insert(id, (shape.clone(), frame));
    shape
}

pub type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<Fast>>;

/// The marker drawn before the text of a line: a heading's `#` (or a list item's marker, which
/// covers no source: `len` is zero), and the room it takes (the text starts after it).
pub(super) struct Lead {
    /// What is written: `None` for a task's box or a bullet, which are painted (see `check`, `bullet`).
    pub(super) line: Option<WrappedLine>,
    /// Bytes of the line it covers.
    pub(super) len: usize,
    pub(super) width: Pixels,
    /// How far down it is drawn so that its baseline is the title's.
    pub(super) dy: Pixels,
    /// Where the written part is drawn, from the left of the lead (a number is right-aligned).
    pub(super) dx: Pixels,
    pub(super) check: Option<Check>,
    /// A bullet, painted as a shape (see `Bullet`), with its extent from the left of the lead.
    pub(super) bullet: Option<(Bullet, Range<Pixels>)>,
}

/// The shape of a bullet, as GitHub draws them: a disc at the top, a ring below, a square deeper.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Bullet {
    Disc,
    Ring,
    Square,
}

impl Bullet {
    /// The shape of an item at `depth`.
    pub(super) fn at(depth: usize) -> Self {
        match depth {
            0 => Bullet::Disc,
            1 => Bullet::Ring,
            _ => Bullet::Square,
        }
    }
}

/// The box of a task on its first visual line, drawn by paint, and what a click on it does.
pub(super) struct Check {
    /// Byte of the `[` of the box, in the line.
    pub(super) at: usize,
    /// Its horizontal extent, from the left of the lead.
    pub(super) x: Range<Pixels>,
    pub(super) done: bool,
}

/// A footnote reference drawn off the caret as its number: raised, smaller, over the gap its source left.
/// `at` is the offset of the reference in the line, `size` the size of the number.
pub(super) struct Foot {
    pub(super) at: usize,
    pub(super) number: String,
    pub(super) size: Pixels,
    pub(super) raise: Pixels,
}

/// What a line displays, as long as neither it nor its context change.
pub(super) struct Shaped {
    pub(super) line: Option<WrappedLine>,
    /// Source bytes hidden before the shaped text: a heading's `# `, a list item's prefix (`- `, `7. `, `- [ ] `),
    /// shown by `lead` when live or drawn in its place.
    pub(super) skip: usize,
    /// A heading's `#` marker: shaped on its own at the body size, since a line has a single font size.
    pub(super) lead: Option<Lead>,
    /// Signs displayed in place of their ASCII spelling: (start byte,
    /// length in the text, displayed length).
    pub(super) subs: Vec<(usize, usize, usize)>,
    /// Inline formulas drawn over the gap their source left (off the caret): the offset of each
    /// source in the line, its source, whether it is display math, and the scale of its figure.
    pub(super) formulas: Vec<(usize, String, bool, f32)>,
    /// Footnote references drawn off the caret as their numbers (see `Foot`).
    pub(super) foots: Vec<Foot>,
    /// Path of the picture the line points to.
    pub(super) picture: Option<md::Picture>,
}

/// Figure ready to draw (`None`: invalid source) and its size.
pub(super) type Drawing = Option<(Arc<Image>, Size<Pixels>)>;

/// Drawn figures, by key; each with the key of its source alone (without the theme),
/// to show the old version while the new one is drawn.
pub(super) type Figures = FastMap<u64, (u64, Drawing)>;

/// The figure with key `key`, reused from the previous frame or drawn by `make`; if `lazy`,
/// only reused. As long as `make` has nothing (drawing in a background task), the previous version
/// of the same source (`family`), if there is one. With `stale_on_invalid` (the caret is in the
/// figure, editing it), an invalid new source does the same: the last good drawing stays up, no
/// failed entry is kept, and the error shows only once the caller stops asking.
pub(super) fn cached(
    old: &mut Figures,
    kept: &mut Figures,
    (key, family): (u64, u64),
    lazy: bool,
    stale_on_invalid: bool,
    make: impl FnOnce() -> Option<Drawing>,
) -> Drawing {
    if let Some(entry) = old.remove(&key).or_else(|| kept.get(&key).cloned()) {
        kept.insert(key, entry.clone());
        return entry.1;
    }
    if lazy {
        return None;
    }
    let drawing = make();
    let invalid = drawing.as_ref().is_some_and(|d| d.is_none());
    let stale = (drawing.is_none() || (stale_on_invalid && invalid))
        .then(|| {
            old.iter()
                .find(|(_, (f, d))| *f == family && d.is_some())
                .map(|(k, _)| *k)
        })
        .flatten();
    if let Some(stale) = stale
        && let Some(entry) = old.remove(&stale)
    {
        kept.insert(stale, entry.clone());
        return entry.1;
    }
    let drawing = drawing?;
    kept.insert(key, (family, drawing.clone()));
    drawing
}

/// The figure with this key was drawn, and it is invalid (not one that is still being drawn, which has no entry).
fn failed(kept: &Figures, key: u64) -> bool {
    kept.get(&key).is_some_and(|(_, drawing)| drawing.is_none())
}

/// Where a line of the note stands in a pending change (`logic::pending`): an added or a removed
/// line, one of the four marker lines, or none of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pend {
    #[default]
    Plain,
    Added,
    Removed,
    /// A marker line (`{++`, `++}`, `{--`, `--}`): it steps back, dimmed.
    Mark,
}

/// Size of a marker line's text, as a share of the body text.
const MARK_SCALE: f32 = 0.8;
/// The indent of one list level, in em: 24 px at the 15 px body (v2 `.li`, 24 px per level).
pub(super) const LIST_STEP: f32 = 1.6;

/// The pending state of the line that starts at byte `line`, from the areas of the note.
pub(super) fn pend_of(found: &[crate::logic::pending::Area], line: usize) -> Pend {
    for area in found {
        if area.range.start <= line && line < area.range.end {
            return if area.removed.contains(&line) {
                Pend::Removed
            } else if area.added.contains(&line) {
                Pend::Added
            } else {
                Pend::Mark
            };
        }
    }
    Pend::Plain
}

/// What, in a line's style, comes from its nature rather than its text.
pub struct RunStyle {
    /// The level of a heading (1 to 6); 0 for any other line.
    pub heading: u8,
    /// Pending change the line belongs to: a removed line is dimmed and struck through.
    pub pending: Pend,
    /// The text is `soft` (a level 6 heading).
    pub soft: bool,
    pub italic: bool,
    pub mono: bool,
    /// Color of the callout the line is part of.
    pub tint: Option<Hsla>,
    /// The line is the live one (its source shows): Quiet underlines its links only then.
    pub live: bool,
    /// Inline code is drawn as a chip by paint (Quiet), not as a background run.
    pub chip: bool,
    /// Quiet's table header: semibold.
    pub semi: bool,
}

/// The styles of the line `text`, `flags` (one flag word per byte), in one piece
/// as long as nothing changes; `marked`: the byte is in the text being composed.
/// The colours of a run of a task chip (`md::DUE`, `md::P1` to `md::P3`, `md::REPEAT`): its text and
/// the wash of its pill, as the prototype draws them (`docs/design/prototypes/v4.2-desktop.html`): p1
/// red, p2 amber, p3 blue; a due date grey, the accent when it is today, red when it is past. `run` is
/// the text of the run, where the due date is read. `None` for a run that is no chip.
pub fn task_chip(t: &Theme, f: u32, run: &str) -> Option<(Hsla, Hsla)> {
    let tone = |c: Hsla, wash: f32| Some((c, c.opacity(wash)));
    if f & md::P1 != 0 {
        return tone(t.caution, 0.11);
    }
    if f & md::P2 != 0 {
        return tone(t.alert("[!warning]").unwrap_or(t.accent), 0.12);
    }
    if f & md::P3 != 0 {
        return tone(t.alert("[!note]").unwrap_or(t.accent), 0.12);
    }
    let plain = Some((t.soft, t.chip.unwrap_or(t.hover)));
    if f & md::REPEAT != 0 {
        return plain;
    }
    if f & md::DUE == 0 {
        return None;
    }
    let day = (0..run.len().saturating_sub(9)).find_map(|at| {
        run.get(at..at + 10)
            .and_then(crate::logic::tasks::parse_iso)
    });
    let today = crate::platform::clock::today();
    match day {
        Some(day) if day < today => tone(t.caution, 0.11),
        Some(day) if day == today => tone(t.accent, 0.12),
        _ => plain,
    }
}

pub fn text_runs(
    t: &Theme,
    text: &str,
    flags: &[u32],
    marked: impl Fn(usize) -> bool,
    style: &RunStyle,
) -> Vec<TextRun> {
    let mut runs: Vec<TextRun> = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        let (f, m) = (flags[i], marked(i));
        let mut j = i + 1;
        while j < flags.len() && flags[j] == f && marked(j) == m {
            j += 1;
        }
        let color = if style.pending == Pend::Mark {
            t.dim
        } else if style.pending == Pend::Removed {
            t.soft
        } else if f & md::COMMENT != 0 {
            t.syntax[syntax::COMMENT]
        } else if f & md::QUIET != 0 {
            t.soft
        } else if f & md::DIM != 0 {
            t.dim
        } else if f & md::STRING != 0 {
            t.syntax[syntax::STRING]
        } else if f & md::NUMBER != 0 {
            t.syntax[syntax::NUMBER]
        } else if f & md::TYPE != 0 {
            t.syntax[syntax::TYPE]
        } else if f & md::FUNCTION != 0 {
            t.syntax[syntax::FUNCTION]
        } else if f & md::KEYWORD != 0 {
            t.syntax[syntax::KEYWORD]
        } else if let Some((ink, _)) = text.get(i..j).and_then(|run| task_chip(t, f, run)) {
            ink
        } else if f & md::MARK != 0
            && let Some(tint) = style.tint
        {
            t.callout_label(tint)
        } else if f & md::LINK != 0 {
            t.link
        } else if f & (md::TAG | md::MARK) != 0 {
            t.accent
        } else if style.soft {
            t.soft
        } else {
            t.text
        };
        let (code, slanted) = (
            style.mono || f & md::CODE != 0,
            f & md::ITALIC != 0 || style.italic,
        );
        // Links are underlined on the live line only.
        let linked = f & md::LINK != 0 && style.live;
        let underline = (m || linked || f & md::UNDER != 0).then_some(UnderlineStyle {
            thickness: px(1.),
            color: Some(
                if f & md::LINK != 0 { t.link } else { color }.opacity(if f & md::UNDER != 0 {
                    1.
                } else {
                    0.5
                }),
            ),
            wavy: false,
        });
        // `upright`: the characters the app's fonts lack, in the sans, not italic.
        let run = |len: usize, upright: bool| {
            let (code, slanted) = (code && !upright, slanted && !upright);
            TextRun {
                len,
                font: Font {
                    // Titles: H1-H4 semibold, H5-H6 medium (`docs/design/typography.md`).
                    weight: if (1..=4).contains(&style.heading) || style.semi {
                        FontWeight::SEMIBOLD
                    } else if style.heading > 0 {
                        FontWeight::MEDIUM
                    } else if f & md::BOLD != 0 {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    },
                    style: if slanted {
                        FontStyle::Italic
                    } else {
                        FontStyle::Normal
                    },
                    // H1 and H2 are the serif (Source Serif 4, `docs/design/typography.md`); the other titles follow
                    // the chosen sans, in semibold. Code spans stay mono: a code line at the code size, a span
                    // inside a line of text in the inline face, drawn smaller to sit at the sans' size.
                    ..font(if code && style.mono {
                        mono()
                    } else if code {
                        inline_mono()
                    } else if matches!(style.heading, 1 | 2) {
                        serif()
                    } else {
                        sans()
                    })
                },
                color,
                background_color: (f & md::CODE != 0 && !style.chip).then_some(t.code_bg),
                // A single underline for the whole link, brackets included: gpui 0.2 leaves
                // a bit of underline in the margin if the underline changes style
                // right at a wrap.
                underline,
                strikethrough: (f & md::STRIKE != 0 || style.pending == Pend::Removed).then_some(
                    StrikethroughStyle {
                        thickness: px(1.),
                        color: Some(color),
                    },
                ),
            }
        };
        if ((code && !mono_draws_cjk()) || slanted)
            && text
                .get(i..j)
                .is_some_and(|s| s.chars().any(needs_system_font))
        {
            // Cut into pieces of the same kind: with or without such characters.
            let mut piece = (
                i,
                needs_system_font(text[i..].chars().next().unwrap_or(' ')),
            );
            for (k, c) in text[i..j].char_indices() {
                let (k, upright) = (i + k, needs_system_font(c));
                if upright != piece.1 {
                    runs.push(run(k - piece.0, piece.1));
                    piece = (k, upright);
                }
            }
            runs.push(run(j - piece.0, piece.1));
        } else {
            runs.push(run(j - i, false));
        }
        i = j;
    }
    runs
}

/// The lines of the indented code block that starts `rest` (its first line is indented): up to the first
/// line that is not, blank lines at its end not counted.
fn indented_lines(rest: &str) -> usize {
    let (mut count, mut blank) = (0, 0);
    for line in rest.split('\n') {
        if line.trim().is_empty() {
            blank += 1;
        } else if md::indent_columns(line) < 4 {
            break;
        } else {
            count += blank + 1;
            blank = 0;
        }
    }
    count
}

/// The name of a Quiet alert, from its `[!TYPE]` label.
fn alert_name(label: &str) -> &'static str {
    match label.to_ascii_lowercase().as_str() {
        "[!tip]" => tr("Tip", "Astuce"),
        "[!important]" => tr("Important", "Important"),
        "[!warning]" => tr("Warning", "Avertissement"),
        "[!caution]" => tr("Caution", "Attention"),
        _ => tr("Note", "Note"),
    }
}

/// Byte ranges of `line` hidden when it is not the live one, from `marker` on: its inline style
/// markers (`**`, backticks…) and the address of a `[text](url)` link (`[` and `](url)` hide,
/// the label alone stays, Typora-style; the clicked or edited line shows its source again).
/// A picture's markup hides whole: its caption shows its text (see `images`). Bare addresses, tags,
/// comments, callouts and footnote labels stay readable; a checked task keeps its (struck) text; code
/// stays as is. A quote's prefix is hidden here, from `marker`;
/// a list item's prefix is hidden by its layout instead (see `item_prefix`). The caller only asks
/// for the kinds it hides.
pub(super) fn elided(line: &str, marker: usize, kind: Kind, flags: &[u32]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if kind == Kind::Quote {
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        if marker > indent {
            out.push((indent, marker));
        }
    }
    // A checked task dims its text: it stays.
    if matches!(kind, Kind::Task(true)) || md::task_box(line).is_some_and(|(_, done)| done) {
        return out;
    }
    // What stays readable: links, comments, callouts, footnote labels.
    // (A footnote's brackets fade like other markers; only its label is kept.)
    // Of a `[text](url)` link, only the label stays, its `[` and `](url)` hide, relative ones too (the address
    // reads `QUIET`, so the loops below name those bytes explicitly).
    let mut links: Vec<Range<usize>> = Vec::new();
    let mut urls: Vec<Range<usize>> = Vec::new();
    for (r, link) in md::links(line) {
        if matches!(link, md::Link::Footnote(_)) {
            continue;
        }
        if matches!(
            link,
            md::Link::Url(_) | md::Link::Note { .. } | md::Link::Heading(_)
        ) && let Some((text, _)) = md::web_link(&line[r.clone()])
        {
            urls.push(r.start..r.start + text.start);
            urls.push(r.start + text.end..r.end);
        }
        links.push(r);
    }
    let feet: Vec<Range<usize>> = md::footnote_ref(line)
        .into_iter()
        .map(|(r, _)| r.start + 2..r.end - 1)
        .collect();
    let picture = md::picture(line).map(|p| p.range);
    // The earlier CriticMarkup comments show their source; the new form hides its marker (`DIM`).
    let comments: Vec<Range<usize>> = md::comments(line)
        .into_iter()
        .map(|(w, ..)| w)
        .filter(|w| !md::is_html_comment(&line[w.clone()]))
        .collect();
    let callout = md::callout(line);
    let addressed = |i: usize| urls.iter().any(|r| r.contains(&i));
    let kept = |i: usize| {
        (links.iter().any(|r| r.contains(&i))
            || feet.iter().any(|r| r.contains(&i))
            || comments.iter().any(|r| r.contains(&i))
            || callout.as_ref().is_some_and(|r| r.contains(&i)))
            && !addressed(i)
    };
    // A picture's source is hidden whole, its link syntax included.
    let hidden_byte = |i: usize| {
        picture.as_ref().is_some_and(|r| r.contains(&i))
            || (flags[i] & md::DIM != 0
                && flags[i] & md::CODE == 0
                && (flags[i] & md::QUIET == 0 || addressed(i))
                && !kept(i))
    };
    let mut i = marker;
    while i < line.len() {
        if hidden_byte(i) {
            let mut j = i + 1;
            while j < line.len() && hidden_byte(j) {
                j += 1;
            }
            out.push((i, j));
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

impl Editor {
    /// Full layouts and reused layouts, since the start.
    #[cfg(any(test, feature = "test-support"))]
    pub fn layouts(&self) -> (usize, usize, usize) {
        self.counts
    }

    /// The zones to lay out again, when the rest of the last layout can be reused:
    /// the touched text, the line where the cursor was and the one where it is, widened to blocks that
    /// must stay whole (table, quote). `None`: redo everything.
    pub(super) fn plan(&self, width: Pixels, room: Pixels, cursor: usize) -> Option<Plan> {
        let laid = self.laid.as_ref()?;
        let (rows, len) = (&self.rows, self.content.len());
        if laid.epoch != self.epoch
            || laid.width != f32::from(width).to_bits()
            || laid.room != f32::from(room).to_bits()
            || laid.size != self.theme.size.to_bits()
            || self.marked.is_some()
            || self.loading
            || rows.is_empty()
            || self.force_full
        {
            return None;
        }
        // ponytail: the front matter changes the meaning of all its lines as soon as it opens or
        // closes; a keystroke inside it, or one that moves its end, therefore redoes the whole layout.
        // Treat it as a separate zone if long notes with front matter make you wait.
        // Only an edit at or after the old front matter leaves it as it was; a note that does not open
        // with `---` has none, and reading that takes no scan.
        // The closing line keeps its line ending only if the byte before the front matter is still a newline:
        // without one, typing after `---` changes that line (`---x` is no closer), and the note is laid out again.
        let closed = |at: usize| self.content.as_bytes().get(at - 1) == Some(&b'\n');
        let meta = match self.dmg {
            Some(d) if laid.meta > 0 && d.prefix >= laid.meta && closed(laid.meta) => laid.meta,
            _ if !self.content.starts_with("---") => 0,
            _ => md::front_matter(&self.content),
        };
        if meta != laid.meta || self.dmg.is_some_and(|d| d.prefix < meta) {
            return None;
        }
        // A definition added or removed restyles every reference, however far: only a full
        // layout redoes them all (the per-line style ids carry the same version).
        if laid.foot != self.foot_hash() {
            return None;
        }
        // Touched text, in bytes of the old layout (`p..=q`), and its shift.
        let (p, q, delta) = match self.dmg {
            Some(d) => {
                let (prefix, suffix) = (d.prefix.min(laid.len), d.suffix.min(laid.len));
                if d.old_len != laid.len || prefix + suffix > laid.len || prefix + suffix > len {
                    return None;
                }
                (prefix, laid.len - suffix, len as isize - laid.len as isize)
            }
            None if len == laid.len => (0, 0, 0),
            None => return None,
        };
        // A `$$` line that the edit touches, before or after it, may open or close a formula and so change
        // the others: those are laid out in full. The other formulas keep their place.
        let rules = match self.dmg {
            Some(_) => relisted(&laid.rules, &self.content, (p, q, delta), |l| {
                md::setext_level(l).is_some()
            }),
            None => laid.rules.clone(),
        };
        let dollars = if self.dmg.is_some() {
            let z = (q as isize + delta) as usize;
            if laid.dollars.iter().any(|l| l.start <= q && l.end >= p) {
                return None;
            }
            let dollars = relisted(&laid.dollars, &self.content, (p, q, delta), |l| {
                md::body(l).trim() == "$$"
            });
            if dollars.iter().any(|l| l.start <= z && l.end >= p) {
                return None;
            }
            dollars
        } else {
            laid.dollars.clone()
        };
        // A `$$` line in code or in the front matter counts for the formulas' rule but opens and closes
        // nothing: the layout reads the rule from the list only when every `$$` line is a formula's delimiter.
        let delimiters = laid.dollars.iter().all(|l| {
            let i = rows.partition_point(|r| r.start < l.start);
            rows.get(i)
                .is_some_and(|r| r.start == l.start && r.held() == Kind::Para)
        });
        if !delimiters {
            return None;
        }
        let n = rows.len();
        let at = |pos: usize| rows.partition_point(|r| r.start <= pos).saturating_sub(1);
        let mut dirty: Vec<Range<usize>> = Vec::new();
        if self.dmg.is_some() {
            let mut lo = rows.partition_point(|r| r.start + r.len < p);
            let mut hi = rows.partition_point(|r| r.start <= q + 1);
            // A setext heading is its text lines and the underline below them. An edit that touches an
            // underline, or writes one, changes the run above it too: that run is laid again, up to the
            // first row that is not text.
            let run = |k: Kind| matches!(k, Kind::Para | Kind::Heading(_) | Kind::Setext);
            let written = self.dmg.is_some_and(|d| {
                let (a, z) = (d.prefix, len.saturating_sub(d.suffix).max(d.prefix));
                // The new text of the edit, and the line holding it with the one after: a deletion can leave
                // an underline (`- `, `===`) under a text line, which then becomes a heading.
                let start = self
                    .content
                    .get(..a)
                    .map_or(0, |t| t.rfind('\n').map_or(0, |i| i + 1));
                let end = self
                    .content
                    .get(z..)
                    .map_or(len, |t| t.find('\n').map_or(len, |i| z + i));
                let next = self
                    .content
                    .get(end + 1..)
                    .map_or(len, |t| t.find('\n').map_or(len, |i| end + 1 + i));
                self.content
                    .get(a..z)
                    .into_iter()
                    .chain(self.content.get(start..next))
                    .any(|t| t.split('\n').any(|l| md::setext_level(l).is_some()))
            });
            let touched = rows[lo.min(n)..hi.min(n)]
                .iter()
                .any(|r| r.kind == Kind::Setext)
                || rows.get(hi).is_some_and(|r| r.kind == Kind::Setext)
                || written;
            if touched {
                while lo > 0 && run(rows[lo - 1].kind) {
                    lo -= 1;
                }
                while hi < n && run(rows[hi].kind) {
                    hi += 1;
                }
            }
            // Two rows more: a blank line's room (`collapsed`) depends on the line before it, and the
            // block after it on that room.
            dirty.push(lo.min(n - 1)..(hi + 2).max(lo + 1).min(n));
        }
        // The cursor before and the one after: their line does not display the same.
        let now_of = |cursor: usize| {
            if cursor <= p {
                cursor
            } else if (cursor as isize - delta) as usize >= q && cursor as isize - delta >= 0 {
                (cursor as isize - delta) as usize
            } else {
                p
            }
        };
        let now = now_of(cursor);
        // The line after each one is dirty too: a blank line's room (`collapsed`) depends on the caret or the
        // selection, and the block after it on that room.
        let spans = [laid.span.start, laid.span.end].map(|c| c.min(laid.len));
        let now_spans = [self.sel.start, self.sel.end].map(|c| now_of(c).min(laid.len));
        for c in [laid.cursor.min(laid.len), now.min(laid.len)] {
            dirty.push(at(c)..(at(c) + 2).min(n));
        }
        // A blank line inside the selection is drawn in full, and one at its edge is not: a selection that
        // grows or shrinks over several lines changes every line between its old and new edges. Those
        // lines are laid out again, and three more past the end.
        let edges: Vec<usize> = spans.into_iter().chain(now_spans).map(at).collect();
        let (lo, hi) = (
            edges.iter().copied().min().unwrap_or(0),
            edges.iter().copied().max().unwrap_or(0),
        );
        dirty.push(lo..(hi + 4).min(n));
        // The line showing its source changed: the old one renders again, the new one shows its markers.
        for r in [laid.revealed, self.revealed].into_iter().flatten() {
            let r = r.min(laid.len);
            dirty.push(at(r)..(at(r) + 2).min(n));
        }
        // Blocks not to cut: a table holds in one piece (except the inside of a very big one),
        // a quote does not lose its callout's tint.
        let block_of = |i: usize| -> Range<usize> {
            if let Some(b) = self.big.iter().find(|b| b.rows.contains(&i)) {
                return b.rows.clone();
            }
            let (mut a, mut z) = (i, i + 1);
            let (held, quote) = (rows[i].held(), rows[i].nesting.quote);
            let same = |r: &Row| {
                r.held() == Kind::Table && r.nesting.quote == quote && held == Kind::Table
            };
            while a > 0 && same(&rows[a - 1]) {
                a -= 1;
            }
            while z < n && same(&rows[z]) {
                z += 1;
            }
            a..z
        };
        let big_of = |i: usize| self.big.iter().find(|b| b.rows.contains(&i));
        // Bytes of a zone's new text: the start only moves if it is after the touched text; the
        // end, if it is at the end of the touched text or after.
        let touched = self.dmg.is_some();
        let bounds = |r: &Range<usize>| {
            let (first, last) = (&rows[r.start], &rows[r.end - 1]);
            let start = if first.start <= p {
                first.start
            } else {
                (first.start as isize + delta) as usize
            };
            let end = last.start + last.len;
            let stop = if touched && end >= q {
                (end as isize + delta) as usize
            } else {
                end
            };
            (start, stop)
        };
        loop {
            dirty.sort_by_key(|r| r.start);
            let mut merged: Vec<Range<usize>> = Vec::new();
            for r in dirty.drain(..) {
                match merged.last_mut() {
                    Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                    _ => merged.push(r),
                }
            }
            let mut grown = false;
            for r in merged.iter_mut() {
                let before = r.clone();
                let whole = |r: &mut Range<usize>, block: Range<usize>| {
                    r.start = r.start.min(block.start);
                    r.end = r.end.max(block.end);
                };
                for i in before.clone() {
                    // A folded block shows its source or not as a whole: its rows are laid out together.
                    if let Some(span) = rows[i].fold.span() {
                        let block = rows.partition_point(|r| r.start < span.start)
                            ..rows.partition_point(|r| r.start <= span.end).min(n);
                        if rows[block.clone()]
                            .iter()
                            .any(|r| matches!(r.kind, Kind::Code | Kind::Fence))
                        {
                            return None;
                        }
                        whole(r, block);
                    }
                    match rows[i].held() {
                        Kind::Code | Kind::Fence => return None,
                        Kind::Table => match big_of(i) {
                            // Inside a very big table, a line does not depend on the others.
                            Some(b) if i + 1 < b.rows.end => {}
                            _ => whole(r, block_of(i)),
                        },
                        _ => {}
                    }
                }
                // A very big table is cut into independent lines, except its first ones.
                let inside = |i: usize, j: usize| {
                    big_of(i).is_some_and(|b| b.rows.contains(&j) && i + 1 < b.rows.end)
                };
                if r.start > 0
                    && rows[r.start - 1].held() == Kind::Table
                    && !inside(r.start, r.start - 1)
                {
                    whole(r, block_of(r.start - 1));
                }
                // The new text, too, can stick to a neighboring table or quote.
                let (start, stop) = bounds(r);
                if start > stop || stop > len {
                    return None;
                }
                let text = &self.content[start..stop];
                let last = text.rsplit('\n').next().unwrap_or("");
                if r.end < n
                    && rows[r.end].held() == Kind::Table
                    && md::is_table_line(md::body(last))
                    && !inside(r.end - 1, r.end)
                {
                    whole(r, block_of(r.end));
                }
                if r.start > 0 && rows[r.start - 1].kind == Kind::Quote {
                    r.start -= 1;
                }
                if r.end < n && rows[r.end].kind == Kind::Quote {
                    r.end += 1;
                }
                while r.start > 0
                    && rows[r.start].kind == Kind::Quote
                    && rows[r.start - 1].kind == Kind::Quote
                {
                    r.start -= 1;
                }
                while r.end < n
                    && rows[r.end - 1].kind == Kind::Quote
                    && rows[r.end].kind == Kind::Quote
                {
                    r.end += 1;
                }
                // The line after a table gives it its margin: it is redone with it, whether it always was
                // one or becomes one.
                if r.end < n
                    && (rows[r.end - 1].held() == Kind::Table || md::is_table_line(md::body(last)))
                    && rows[r.end].held() != Kind::Table
                {
                    r.end += 1;
                }
                // The lines after the zone read the lists and the code above them: the zone grows
                // until what it leaves is what the old layout had there (see `listing`). A list
                // item's depth thus re-lays only the items it changes the nesting of.
                if r.end < n {
                    let (start, stop) = bounds(&*r);
                    let text = if start <= stop && stop <= len {
                        &self.content[start..stop]
                    } else {
                        ""
                    };
                    // The line of an old row, in the new text: the rows after the zone keep their text.
                    let line = |i: usize| {
                        let s = rows[i].start;
                        let s = if s <= p {
                            s
                        } else {
                            (s as isize + delta) as usize
                        };
                        self.content
                            .get(s..)
                            .and_then(|t| t.split('\n').next())
                            .unwrap_or("")
                    };
                    listing::settle(rows, r, text, line);
                }
                grown |= *r != before;
            }
            dirty = merged;
            if !grown {
                break;
            }
        }
        let mut regions = Vec::new();
        for r in dirty {
            let (start, stop) = bounds(&r);
            // Inside a very big table.
            let block = big_of(r.start).filter(|b| r.end < b.rows.end);
            let big = block.map(|b| {
                (
                    b.geom.clone(),
                    r.start - b.rows.start,
                    rows[b.rows.start].start,
                )
            });
            let check = block.is_some_and(|b| r.start < b.rows.start + grid::SAMPLE);
            // The new text must change nothing in the context of the reused lines: no fence, and, in a very big
            // table, only table lines. A formula zone is whole: its blocks are widened with it (see `Fold`).
            if start > stop || stop > len || (stop < len && self.content.as_bytes()[stop] != b'\n')
            {
                return None;
            }
            let mut lines = 0;
            // What the lines above the new text leave for it (see `listing`).
            let mut nesting = Nesting::before(rows, r.start);
            for l in self.content[start..stop].split('\n') {
                lines += 1;
                if md::fence_in(l).is_some() || (big.is_some() && !md::is_table_line(l)) {
                    return None;
                }
                // An indented line may be code: after a blank line with no list above it, or in
                // the code block above it. Lines that continue a list are not code.
                if nesting.starts_code(l) {
                    return None;
                }
                nesting.advance(l, false);
            }
            // A table going back under the threshold is laid out like a small one: redo everything.
            if let Some(b) = block.filter(|_| big.is_some())
                && b.rows.len() + lines <= r.len() + grid::BIG
            {
                return None;
            }
            regions.push(Region {
                old: r,
                start,
                stop,
                big,
                check,
            });
        }
        Some(Plan {
            regions,
            dollars,
            rules,
            after: if touched { q } else { usize::MAX },
            delta,
        })
    }

    /// What describes each laid out line, to compare two layouts.
    #[cfg(any(test, feature = "test-support"))]
    #[allow(clippy::type_complexity)]
    pub(super) fn signature(
        &self,
    ) -> Vec<(
        usize,
        usize,
        i64,
        i64,
        i64,
        bool,
        Kind,
        i64,
        (bool, bool),
        bool,
        // Depth of the innermost item at or above the line: the nesting the layout reads.
        i64,
        // The folding of the line's block, the kind of the block it holds, and the quote's inset.
        (Fold, Kind, i64),
    )> {
        let px = |v: Pixels| (f32::from(v) * 100.).round() as i64;
        self.rows
            .iter()
            .map(|r| {
                (
                    r.start,
                    r.len,
                    px(r.y),
                    px(r.height),
                    px(r.pad),
                    r.opens,
                    r.kind,
                    px(r.gap),
                    (r.head, r.foot),
                    r.live,
                    r.nesting.innermost(),
                    (r.fold.clone(), r.inner, px(r.inset)),
                )
            })
            .collect()
    }

    /// Each frame: the heavy layout is only redone if the text, the width, the theme
    /// or the cursor changed; otherwise, only what depends on scrolling is recomputed.
    pub(super) fn layout(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        // Footnote definitions first: every reference below depends on them.
        self.feet();
        let key = LayoutKey {
            version: self.version,
            width: f32::from(bounds.size.width).to_bits(),
            size: self.theme.size.to_bits(),
            cursor: self.cursor(),
            revealed: self.revealed,
            span: self.sel.clone(),
            marked: self.marked.clone(),
            foot: self.foot_hash(),
        };
        if self.laid_out.as_ref() != Some(&key) {
            self.laid_out = None;
            // The text at the top of the view, before the layout moves the lines: after it, the view
            // stays on it (`place`). Only a move that asks to be revealed keeps it; a load or a
            // search jump places the view itself.
            self.view_anchor = (self.reveal && !self.reveal_top)
                .then(|| self.top_text())
                .flatten();
            self.relayout(bounds, window, cx);
            // Tests redo the whole layout on the side, to find the reused one in it.
            #[cfg(any(test, feature = "test-support"))]
            if self.compare && !self.force_full {
                let reused = self.signature();
                // Every table of more than `grid::BIG` lines is recorded as very big, and only those.
                let mut i = 0;
                while i < self.rows.len() {
                    let n = self.rows[i..]
                        .iter()
                        .take_while(|r| r.kind == Kind::Table)
                        .count();
                    if n > 0 {
                        let registered = self.big.iter().any(|b| b.rows == (i..i + n));
                        assert_eq!(
                            registered,
                            n > grid::BIG,
                            "table of {n} lines at line {i}, register {:?}",
                            self.big.iter().map(|b| b.rows.clone()).collect::<Vec<_>>()
                        );
                    }
                    i += n.max(1);
                }
                let (laid, big, counts) =
                    (self.laid.take(), std::mem::take(&mut self.big), self.counts);
                self.force_full = true;
                self.relayout(bounds, window, cx);
                self.force_full = false;
                self.counts = counts;
                assert_eq!(reused.len(), self.rows.len(), "number of lines");
                // Positions add up in floats: the order of additions changes the last digit.
                let near = |a: i64, b: i64| (a - b).abs() <= 20;
                for (i, (a, b)) in reused.iter().zip(self.signature()).enumerate() {
                    assert!(
                        a.0 == b.0
                            && a.1 == b.1
                            && near(a.2, b.2)
                            && near(a.3, b.3)
                            && near(a.4, b.4)
                            && a.5 == b.5
                            && a.6 == b.6
                            && near(a.7, b.7)
                            && a.8 == b.8
                            && a.9 == b.9
                            && a.10 == b.10
                            && a.11 == b.11,
                        "line {i}: {a:?} against {b:?}"
                    );
                }
                let _ = (laid, big);
            }
            // A picture still loading changes its line's height: we will come back to it.
            self.laid_out = (!self.loading).then_some(key);
        }
        self.place(bounds, window, cx);
    }

    // ponytail: the layout reuses the lines that did not move (`plan`) and only redoes the touched
    // zones. Everything is redone when the context changes (theme, another note, code block or `$$` touched, text being
    // composed): typing in a note containing a code block or formulas stays proportional to
    // its size. Reuse the code blocks' context, as for quotes, if it gets noticed.
    pub(super) fn relayout(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let t = self.theme;
        let cursor = self.cursor();
        // The main selection, and the revealed line's byte: whether a folded span shows its source is
        // the core's rule (`md::span_live`), the same one iOS folds by (its caret-line rule). The
        // extra cursors do not count: `LayoutKey` and the dirty plan track only `sel`, so a span
        // kept live by one of them would never be laid out again when it goes away. The spans
        // themselves still come from the scans below (a code fence's too, which `md::figures` does
        // not give).
        let carets: Vec<Range<usize>> = vec![self.sel.clone()];
        let revealed_offsets: Vec<usize> = self.revealed.into_iter().collect();
        let width = (bounds.size.width - SIDE * 2.)
            .min(t.page.measure(t.size))
            .max(px(40.));
        // Every wide block (table, code, figure) stays inside the text column: what does not fit
        // scrolls sideways within it.
        let room = width;
        let text_system = window.text_system().clone();
        // What can be reused from the previous layout, when only a few lines changed.
        // The first lines of a very big table set its columns: if they move, redo everything.
        let plan = self.plan(width, room, cursor).filter(|plan| {
            plan.regions.iter().filter(|r| r.check).all(|r| {
                let Some((geom, _, start)) = &r.big else {
                    return true;
                };
                let lines: Vec<(usize, &str)> = self.content[*start..]
                    .split('\n')
                    .scan(*start, |at, l| {
                        let line = (*at, l);
                        *at += l.len() + 1;
                        Some(line)
                    })
                    .take(grid::SAMPLE)
                    .collect();
                let look = grid::Look {
                    theme: &t,
                    style: 0,
                };
                lines.iter().all(|(_, l)| md::is_table_line(l)) && {
                    let foot = self.foot_hash();
                    let keys = self.foot_keys();
                    let defined = |label: &str| {
                        let key = label.to_lowercase();
                        keys.iter().any(|k| k == &key)
                    };
                    grid::geometry(
                        &mut grid::Cache::default(),
                        &text_system,
                        &look,
                        room,
                        &lines,
                        foot,
                        &defined,
                    )
                    .same(geom)
                }
            })
        });
        // A fence without a closing one opens no block (see `md::blocks`). If the fences are odd in
        // number and the line being typed is one, that line is the unpaired one: it waits for its
        // partner, and the blocks after it keep their code. The code blocks of a full layout are
        // found once here; an incremental one holds no fence line.
        let typed = self.line_range(cursor);
        let set_aside = (plan.is_none()
            && self.content.is_char_boundary(self.edited_at)
            && self.line_range(self.edited_at) == typed
            && md::is_fence(&self.content[typed.clone()])
            && self.content.split('\n').filter(|l| md::is_fence(l)).count() % 2 == 1)
            .then_some(typed.start);
        let fenced = if plan.is_some() {
            Vec::new()
        } else {
            md::blocks_with(&self.content, set_aside)
        };
        let incremental = plan.is_some();
        let dollar_at = match &plan {
            Some(plan) => plan.dollars.clone(),
            None => listed(&self.content, |l| md::body(l).trim() == "$$"),
        };
        let mut dollars = dollar_at.len();
        // Whether a `$$` line that opens at `at` has one after it, which makes it a formula's opener: its
        // count when laid out in full, the lines after it when incremental (see `plan`).
        let followed = |at: usize, dollars: usize| {
            if incremental {
                dollar_at.last().is_some_and(|l| l.start > at)
            } else {
                dollars > 0
            }
        };
        // A font without `≠` composes it from a `=` and a misplaced bar: might as well
        // leave `!=`.
        let has_unequal = text_system
            .advance(text_system.resolve_font(&font(sans())), px(16.), '≠')
            .is_ok();
        let mut lang = String::new();
        // Quiet's code gutter: a digit of the code face, and the gutter of a block of `lines` lines (10 px each side).
        let quiet_scale = t.size / Prefs::SIZE;
        let digit = text_system
            .advance(
                text_system.resolve_font(&font(mono())),
                px(13. * quiet_scale),
                '0',
            )
            .map_or(px(8. * quiet_scale), |s| s.width);
        let gutter_of =
            |lines: usize| px(23. * quiet_scale) + digit * lines.max(1).to_string().len() as f32;
        let mut gutter_now = px(0.);
        // Mermaid diagrams and LaTeX formulas: drawn once, reused afterwards.
        let rgb = |c: Hsla| {
            let c = Rgba::from(c);
            [c.r, c.g, c.b].map(|v| (v * 255.) as u8)
        };
        let hex = |c: Hsla| {
            let [r, g, b] = rgb(c);
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        let look = figure::look_of(&t);
        // The formulas' face is part of a figure's key: a new choice draws them again.
        let math = figure::math_font();
        // A figure's key, and the key of its source alone.
        let key = |kind: u8, source: &str| {
            let (mut hasher, mut family) = (Fast::default(), Fast::default());
            (
                kind,
                source,
                &look.bg,
                &look.fill,
                &look.text,
                &look.line,
                &look.font,
                &math,
                t.size.to_bits(),
            )
                .hash(&mut hasher);
            (kind, source).hash(&mut family);
            (hasher.finish(), family.finish())
        };
        let style = {
            let mut hasher = Fast::default();
            (
                key(0, "").0,
                hex(t.accent),
                hex(t.link),
                t.syntax.map(hex),
                mono(),
                has_unequal,
            )
                .hash(&mut hasher);
            hasher.finish()
        };
        // Figures are drawn at the page's largest width, for this screen.
        let job = {
            let (room, density, bg) = (
                f32::from(t.page.measure(t.size)),
                window.scale_factor(),
                rgb(t.bg),
            );
            move |(key, family): (u64, u64), make: Arc<dyn Fn() -> Option<String> + Send + Sync>| {
                Job {
                    key,
                    family,
                    make,
                    room,
                    density,
                    bg,
                }
            }
        };
        let vector = |figure: Option<figure::Figure>| {
            Some(figure.map(|(svg, w, h)| {
                (
                    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes())),
                    size(px(w), px(h)),
                )
            }))
        };
        let mut cells = std::mem::take(&mut self.cells);
        cells.next_frame();
        // Lines of a table already laid out, waiting for their turn in the loop.
        let mut pending: VecDeque<Option<Rc<TableRow>>> = VecDeque::new();
        let empty = Rc::new(Shaped {
            line: None,
            skip: 0,
            lead: None,
            subs: Vec::new(),
            formulas: Vec::new(),
            foots: Vec::new(),
            picture: None,
        });
        let mut shaped = std::mem::take(&mut self.shaped);
        self.frame = self.frame.wrapping_add(1);
        let frame = self.frame;
        let mut old = std::mem::take(&mut self.figures);
        let (mut waiting, before) = (Vec::new(), std::mem::take(&mut self.waiting));
        let mut kept = FastMap::default();
        // Footnote definitions of the text (fresh: `layout` computed them): a definition added
        // or removed restyles every reference, so the style ids below carry their version.
        let foot = self.foot_hash();
        let keys: Vec<String> = self.feet.iter().map(|d| d.label.to_lowercase()).collect();
        let numbers: Vec<(String, usize)> = self
            .feet
            .iter()
            .map(|d| (d.label.to_lowercase(), d.display))
            .collect();
        let defined = |label: &str| {
            let key = label.to_lowercase();
            keys.iter().any(|k| k == &key)
        };
        // Mermaid or `$$` block in progress: its start and its source.
        let mut block: Option<(usize, String)> = None;
        // The block in progress, its bytes and whether it is a diagram or a formula (folded whole).
        let mut fold_span: Option<(Range<usize>, bool)> = None;
        let marked = self.marked.clone();
        let mut rows = Vec::with_capacity(self.rows.len() + 16);
        let mut y = px(0.);
        let mut offset;
        // The opener of the fenced code block in progress, if any.
        let mut in_code: Option<md::Fence> = None;
        // The start of the block the line is in (its opening fence, or its first indented line).
        let mut code_key = 0usize;
        // The block of `code_key` and the widest of its lines so far: wider than the page, it scrolls
        // and keeps room under its last line for the scrollbar.
        let mut code_wide = (usize::MAX, px(0.));
        // The lists and the indented code above the line (see `listing`): each zone starts from the
        // row above it, set before the first line of the zone.
        let mut nesting: Nesting;
        // Front matter: its lines are written faded, monospaced, without being interpreted.
        // An incremental layout has the front matter of the last one (`plan` checked it).
        let meta = match &plan {
            Some(_) => self.laid.as_ref().map_or(0, |l| l.meta),
            None => md::front_matter(&self.content),
        };
        // Setext headings: the text lines above an underline are headings, the underline is markup.
        // Without a line that could underline a heading, there is no setext heading: the pass over the
        // whole text is skipped.
        let rules = match &plan {
            Some(plan) => plan.rules.clone(),
            None => listed(&self.content, |l| md::setext_level(l).is_some()),
        };
        let setext = if rules.is_empty() {
            Vec::new()
        } else {
            md::setext_lines(&self.content)
        };
        // Color of a `[!TYPE]` callout: its tint tells its type.
        let tint_of = |label: &str| {
            if let Some(c) = t.alert(label) {
                return c;
            }
            let h = match label.to_ascii_lowercase().as_str() {
                "[!tip]" | "[!success]" => 0.38,
                "[!important]" => 0.75,
                "[!warning]" => 0.09,
                "[!caution]" | "[!danger]" | "[!error]" => 0.,
                _ => 0.58,
            };
            Hsla {
                h,
                s: 0.7,
                l: 0.5,
                a: 1.,
            }
        };
        let mut tint;
        let mut loading = false;
        let mut big: Vec<BigBlock> = Vec::new();
        let text_len = self.content.len();
        #[cfg(any(test, feature = "test-support"))]
        {
            self.counts.0 += !incremental as usize;
            self.counts.1 += incremental as usize;
        }
        #[cfg(any(test, feature = "test-support"))]
        if let Some(plan) = &plan {
            self.counts.2 += plan.regions.iter().any(|r| r.big.is_some()) as usize;
        }
        let (old_total, old_big) = (self.rows.len(), std::mem::take(&mut self.big));
        let mut old_rows = std::mem::take(&mut self.rows).into_iter();
        let (after, delta) = plan
            .as_ref()
            .map_or((usize::MAX, 0), |p| (p.after, p.delta));
        let regions = plan.map_or_else(
            || {
                vec![Region {
                    old: 0..0,
                    start: 0,
                    stop: text_len,
                    big: None,
                    check: false,
                }]
            },
            |p| p.regions,
        );
        // Very big tables reused as they are: their columns, and the place of their first line.
        let mut carried: Vec<(Rc<grid::Geometry>, usize)> = Vec::new();
        let mut next_old = 0;
        let mut regions = regions.into_iter();
        // Reused lines: first those before the zone, then, at the end, those after it.
        let keep = |upto: usize,
                    next_old: &mut usize,
                    old_rows: &mut std::vec::IntoIter<Row>,
                    y: &mut Pixels,
                    rows: &mut Vec<Row>,
                    carried: &mut Vec<(Rc<grid::Geometry>, usize)>| {
            let count = upto - *next_old;
            let shift = if old_rows.as_slice().first().is_some_and(|r| r.start > after) {
                delta
            } else {
                0
            };
            carried.extend(
                old_big
                    .iter()
                    .filter(|b| (*next_old..upto).contains(&b.rows.start))
                    .map(|b| (b.geom.clone(), rows.len() + b.rows.start - *next_old)),
            );
            reuse(old_rows, count, shift, y, rows);
            *next_old = upto;
        };
        while let Some(region) = {
            let next = regions.next();
            if incremental {
                keep(
                    next.as_ref().map_or(old_total, |r| r.old.start),
                    &mut next_old,
                    &mut old_rows,
                    &mut y,
                    &mut rows,
                    &mut carried,
                );
            }
            next
        } {
            // The zone replaces its old lines.
            old_rows.by_ref().take(region.old.len()).for_each(drop);
            next_old = region.old.end;
            offset = region.start;
            nesting = Nesting::after(&rows);
            tint = None;
            let first_new = rows.len();
            // Zone starting at the first line of a very big table: the table stays recorded.
            if let Some((geom, 0, _)) = &region.big {
                carried.push((geom.clone(), first_new));
            }
            while offset <= region.stop {
                let line = &self.content[offset
                    ..self.content[offset..]
                        .find('\n')
                        .map_or(text_len, |i| offset + i)];
                // Inside a very big table, each line stands alone: same height, no cells.
                if let Some((geom, rank, _)) = &region.big {
                    let (pad, height) =
                        geom.metrics(rank + rows.len() - first_new, false, grid::line_height(&t));
                    // A table line that is not indented ends the list above it (see `Nesting::advance`).
                    nesting.advance(line, false);
                    rows.push(Row {
                        pend: pend_of(&self.pending, offset),
                        live: false,
                        collapsed: false,
                        fold: Fold::None,
                        start: offset,
                        len: line.len(),
                        y,
                        pad,
                        lh: grid::line_height(&t),
                        height,
                        kind: Kind::Table,
                        inner: Kind::Table,
                        inset: px(0.),
                        shaped: empty.clone(),
                        image: None,
                        enlarge: None,
                        drawn: false,
                        inline: Vec::new(),
                        preview: Vec::new(),
                        opens: false,
                        gap: px(0.),
                        head: false,
                        foot: false,
                        tint: None,
                        dx: px(0.),
                        grid: None,
                        broken: None,
                        frame: None,
                        nesting: nesting.clone(),
                        gutter: px(0.),
                        number: 0,
                        cache: Default::default(),
                    });
                    y += height;
                    offset += line.len() + 1;
                    continue;
                }
                let (mut kind, mut marker) = if offset < meta {
                    (Kind::Meta, 0)
                } else {
                    md::classify_marked(&setext, offset, line, in_code)
                };
                // Indented code: four columns (or a tab) after a blank line or at the start, or the next
                // line of such a block. A list item's continuation is not code.
                let code_now = in_code.is_none()
                    && !matches!(kind, Kind::Fence | Kind::Meta)
                    && nesting.starts_code(line);
                if code_now {
                    kind = Kind::Code;
                    marker = 0;
                    if !rows.last().is_some_and(|r| r.kind == Kind::Code) {
                        code_key = offset;
                    }
                }
                // A quote's content is laid out as the line it holds: `body` starts after its markers, and
                // `ikind` is its kind: inside a quoted code block, the block's code or its closing fence.
                let quoted = (kind == Kind::Quote)
                    .then(|| md::quote_in(line, in_code))
                    .flatten();
                let ibase = quoted.map_or(0, |q| q.at);
                let body = &line[ibase..];
                let mut ikind = quoted.map_or(kind, |q| q.inner);
                // The nesting the line itself reads (its depth, its continuation), before it is advanced.
                let above = nesting.clone();
                nesting.advance(line, code_now);
                let mut opens = false;
                let mut drawing = None;
                let mut broken = None;
                let mut enlarge = None;
                let was_in_code = in_code.is_some();
                if ikind == Kind::Fence {
                    let fence = md::fence_in(line);
                    opens =
                        !was_in_code && fenced.binary_search_by_key(&offset, |b| b.open).is_ok();
                    if opens {
                        code_key = offset;
                    }
                    in_code = if opens { fence.map(|(f, _)| f) } else { None };
                    if opens {
                        lang = fence.map_or_else(String::new, |(_, info)| info.to_lowercase());
                        block = (lang == "mermaid").then(|| (offset, String::new()));
                        if let Ok(i) = fenced.binary_search_by_key(&offset, |b| b.open) {
                            fold_span = Some((fenced[i].open..fenced[i].end, lang == "mermaid"));
                        }
                    } else if let Some((start, source)) = block.take() {
                        // A diagram is drawn in a background task, also while it is being edited:
                        // its family is its place (the opening fence's byte), not its source, so the
                        // last drawing of this block stays up — and only one job per block runs —
                        // until the new source's drawing lands. An edit above the block moves its
                        // start and the stale drawing with it is dropped for a frame.
                        let family = {
                            let mut hasher = Fast::default();
                            (0u8, start).hash(&mut hasher);
                            hasher.finish()
                        };
                        let (k, look) = ((key(0, &source).0, family), look.clone());
                        // While the caret is in the block, an invalid intermediate source keeps the
                        // last drawing; the error shows once the caret leaves.
                        let edited = fold_span.as_ref().is_some_and(|(span, _)| {
                            md::span_live(span, &carets, &revealed_offsets)
                        });
                        drawing = cached(&mut old, &mut kept, k, false, edited, || {
                            drawn(
                                job(k, Arc::new(move || figure::mermaid(&source, &look).ok())),
                                &before,
                                &mut waiting,
                                window,
                                cx,
                            )
                        });
                        broken = (!edited && failed(&kept, k.0))
                            .then(|| tr("Unreadable figure", "Figure illisible"));
                    }
                }
                // Quiet's gutter: a fenced block keeps the width of its lines from its opening fence (a Mermaid
                // block keeps none), an indented one from its first line.
                if !matches!(kind, Kind::Code | Kind::Fence) {
                    gutter_now = px(0.);
                } else if kind == Kind::Fence && opens {
                    gutter_now = match fenced
                        .binary_search_by_key(&offset, |b| b.open)
                        .ok()
                        .map(|i| fenced[i])
                    {
                        Some(b) if t.numbered && lang != "mermaid" => gutter_of(
                            self.content[b.open..b.close]
                                .matches('\n')
                                .count()
                                .saturating_sub(1),
                        ),
                        _ => px(0.),
                    };
                } else if kind == Kind::Code
                    && code_now
                    && t.numbered
                    && !rows.last().is_some_and(|r| r.kind == Kind::Code)
                {
                    gutter_now = gutter_of(indented_lines(&self.content[offset..]));
                }
                let gutter_here = if matches!(kind, Kind::Code | Kind::Fence) {
                    gutter_now
                } else {
                    px(0.)
                };
                if kind == Kind::Fence && !opens {
                    gutter_now = px(0.);
                }
                let code = matches!(ikind, Kind::Code | Kind::Fence | Kind::Meta);
                // Formula over several lines, between two `$$` lines.
                let mut math = false;
                if ikind == Kind::Code {
                    if let Some((_, source)) = &mut block {
                        source.push_str(body);
                        source.push('\n');
                    }
                } else if !code && body.trim() == "$$" {
                    math = true;
                    dollars -= 1;
                    match block.take() {
                        Some((start, source)) => {
                            // As for ```: the family is the block's place, so an edited source keeps
                            // its last drawing (see the mermaid above).
                            let family = {
                                let mut hasher = Fast::default();
                                (1u8, start).hash(&mut hasher);
                                hasher.finish()
                            };
                            let k = (key(1, &source).0, family);
                            let edited = fold_span.as_ref().is_some_and(|(span, _)| {
                                md::span_live(span, &carets, &revealed_offsets)
                            });
                            drawing = cached(&mut old, &mut kept, k, false, edited, || {
                                vector(figure::latex(
                                    &source,
                                    true,
                                    rgb(t.text),
                                    t.size * MATH_SCALE,
                                ))
                            });
                            broken = (!edited && failed(&kept, k.0))
                                .then(|| tr("Unreadable formula", "Formule illisible"));
                            enlarge = drawing.is_some().then_some(Source::Formula(source, true));
                        }
                        // As for ```: a `$$` without a closing one opens nothing.
                        None if followed(offset, dollars) => {
                            block = Some((offset, String::new()));
                            let end = dollar_block_end(&self.content, offset + line.len());
                            fold_span = Some((offset..end, true));
                        }
                        None => {}
                    }
                } else if !code && let Some((_, source)) = &mut block {
                    math = true;
                    source.push_str(body);
                    source.push('\n');
                }
                if math {
                    // A formula in a quote keeps the quote's markers; its content is a paragraph.
                    ikind = Kind::Para;
                    if quoted.is_none() {
                        (kind, marker) = (Kind::Para, 0);
                    }
                }
                // A paragraph line after a quoted paragraph is its lazy continuation: it stays in the quote.
                let lazy = kind == Kind::Para
                    && !code
                    && !line.trim().is_empty()
                    && above.open
                    && above.quote > 0;
                if lazy {
                    (kind, marker) = (Kind::Quote, 0);
                }
                // Callout: the `> [!TYPE]` quote and the ones that follow it.
                let own_tint = (kind == Kind::Quote && !lazy && !code)
                    .then(|| md::callout(line))
                    .flatten()
                    .map(|r| tint_of(&line[r]));
                tint = own_tint.or(tint).filter(|_| kind == Kind::Quote);
                let tinted = tint.is_some();
                // A quote's content starts after its bars: 10 px per level beyond the first, and in Quiet a box's
                // padding (14 px from its edge, the box is flush with the text column). The bars sit at -14 px, 10 px apart.
                let quote_base = if kind == Kind::Quote {
                    px(10. * quiet_scale) * nesting.quote.saturating_sub(1) as f32
                        + if tinted {
                            px(14. * quiet_scale)
                        } else {
                            px(0.)
                        }
                } else {
                    px(0.)
                };
                // The checkbox of a task, as an offset of the line (none in code).
                let task = (!code)
                    .then(|| md::task_box(body))
                    .flatten()
                    .map(|(at, done)| (at + ibase, done));
                let last: Option<&mut Row> = rows.last_mut();
                let depth = quoted.map_or(0, |q| q.depth);
                let after_table = last
                    .as_ref()
                    .is_some_and(|r| r.inner == Kind::Table && r.nesting.quote == depth);
                let header = ikind == Kind::Table && !after_table;
                // A table is laid out in one block, at its first line: its columns
                // depend on all its cells.
                if header {
                    let mut at = offset;
                    let block: Vec<(usize, &str)> = self.content[offset..]
                        .split('\n')
                        .take_while(|l| {
                            md::is_table_line(md::body(l)) && md::quote_depth(l) == depth
                        })
                        .map(|l| {
                            at += l.len() + 1;
                            (at - l.len() - 1, l)
                        })
                        .collect();
                    // A very big table: lines all of the same height, no styling yet.
                    if block.len() > grid::BIG && depth == 0 {
                        let look = grid::Look { theme: &t, style };
                        let geom = Rc::new(grid::geometry(
                            &mut cells,
                            &text_system,
                            &look,
                            room,
                            &block[..grid::SAMPLE],
                            foot,
                            &defined,
                        ));
                        let (first, n, lh) = (rows.len(), block.len(), grid::line_height(&t));
                        // The first line's nesting is already read; each next one reads the lines before it.
                        for (k, &(at, text)) in block.iter().enumerate() {
                            if k > 0 {
                                nesting.advance(text, false);
                            }
                            let (pad, height) = geom.metrics(k, k + 1 == n, lh);
                            rows.push(Row {
                                pend: pend_of(&self.pending, at),
                                live: false,
                                collapsed: false,
                                fold: Fold::None,
                                start: at,
                                len: text.len(),
                                y,
                                pad,
                                lh,
                                height,
                                kind: Kind::Table,
                                inner: Kind::Table,
                                inset: px(0.),
                                shaped: empty.clone(),
                                image: None,
                                enlarge: None,
                                drawn: false,
                                inline: Vec::new(),
                                preview: Vec::new(),
                                opens: false,
                                gap: px(0.),
                                head: false,
                                foot: false,
                                tint: None,
                                dx: px(0.),
                                grid: None,
                                broken: None,
                                frame: None,
                                nesting: nesting.clone(),
                                gutter: px(0.),
                                number: 0,
                                cache: Default::default(),
                            });
                            y += height;
                        }
                        big.push(BigBlock {
                            rows: first..first + n,
                            geom,
                            mat: Vec::new(),
                            rescan: false,
                            live: None,
                        });
                        offset = block[n - 1].0 + block[n - 1].1.len() + 1;
                        continue;
                    }
                    let look = grid::Look { theme: &t, style };
                    let fit = self.wraps.get(&block[0].0).copied().unwrap_or(true);
                    pending = grid::build(
                        &mut cells,
                        &text_system,
                        &look,
                        room - quote_base,
                        &block,
                        cursor,
                        marked.as_ref(),
                        foot,
                        fit,
                        &defined,
                    )
                    .iter()
                    .cloned()
                    .collect();
                }
                let grid_row = if ikind == Kind::Table {
                    pending.pop_front().flatten()
                } else {
                    None
                };
                // A body block starts a gap below the line before it: a paragraph, list item, quote or
                // callout line. A blank line, code, a table row, a heading, a formula and the front matter
                // keep their spacing. The gap is part of the row's pad, so the text, its markers and its hits move together.
                // The lines of a callout's body follow its label, and each other, with no gap (v2 `.al` and body lines).
                // Only a quote line goes on under the label: a list or a paragraph after the callout keeps its gap.
                // A `> [!TYPE]` label opens a block of its own, so the next callout keeps its gap too.
                let under_label = kind == Kind::Quote
                    && own_tint.is_none()
                    && last
                        .as_ref()
                        .is_some_and(|r| r.tint.is_some() && r.kind == Kind::Quote);
                // A blank line between blocks is the 9 px gap of v2 and nothing more: drawn collapsed, unless the
                // caret or the selection is on it, or a blank line comes before it (the 2nd and later ones keep
                // their room). A block after a collapsed line takes the gap that line gives, so it adds none.
                let blank_before = last.as_ref().is_some_and(|r| r.collapsed);
                let caret_on = (offset..=offset + line.len()).contains(&cursor)
                    || (self.sel.start < self.sel.end
                        && self.sel.start <= offset + line.len()
                        && self.sel.end > offset);
                let prev_blank = offset > 0
                    && self.content[..offset - 1]
                        .rsplit('\n')
                        .next()
                        .is_some_and(|l| l.trim().is_empty());
                let collapsed = line.trim().is_empty()
                    && ikind == Kind::Para
                    && !code
                    && !math
                    && !prev_blank
                    && !caret_on;
                let block_gap = if offset > 0
                    && !math
                    && !under_label
                    && !blank_before
                    && !line.trim().is_empty()
                    && matches!(
                        kind,
                        Kind::Para | Kind::Bullet | Kind::Ordered | Kind::Task(_) | Kind::Quote
                    )
                    && !matches!(ikind, Kind::Code | Kind::Fence | Kind::Table | Kind::Meta)
                {
                    BLOCK_GAP * (t.size / Prefs::SIZE)
                } else {
                    px(0.)
                };
                // A body line after a table takes the larger of the table's gap and its own block gap, not their sum.
                if ikind != Kind::Table
                    && after_table
                    && let Some(last) = last
                {
                    let gap = TABLE_GAP.max(block_gap);
                    last.gap = gap;
                    last.height += gap;
                    y += gap;
                }
                // Titles: the room above them is their pad (see below), and it does not add a block gap. Sizes and
                // line heights hold for a body of `Prefs::SIZE` px (16): body 16/1.68, titles 32/23/18/16 (`theme::type_scale`),
                // code 20/13, table cells 20/14 (`docs/design/typography.md`).
                let (font_size, pad, leading) = match ikind {
                    // The room above a title is the prototype's (`.b.k-h`, `.n1`, `.n3`).
                    Kind::Heading(1) => (px(ts::H1), px(ts::H1_ROOM), ts::H1_LEADING),
                    Kind::Heading(2) => (px(ts::H2), px(ts::H2_ROOM), ts::H2_LEADING),
                    Kind::Heading(3) => (px(ts::H3), px(ts::H3_ROOM), ts::H3_LEADING),
                    Kind::Heading(4) => (px(ts::H4), px(ts::H4_ROOM), ts::H4_LEADING),
                    Kind::Heading(_) => (px(ts::BODY), px(ts::H5_ROOM), ts::BODY_LEADING),
                    // A setext underline is markup: off the caret it takes no room.
                    Kind::Setext if !self.shows_markers(offset) => (px(1.), px(0.), 1.),
                    Kind::Code | Kind::Fence | Kind::Meta => (px(13.), px(0.), 20. / 13.),
                    Kind::Table => (px(14.), px(0.), 20. / 14.),
                    _ => (px(ts::BODY), px(0.), ts::BODY_LEADING),
                };
                // The sizes above hold for a `Prefs::SIZE` px body text.
                let font_size = font_size * (t.size / Prefs::SIZE);
                // A marker line is drawn smaller, so that a change takes less room.
                let pend = pend_of(&self.pending, offset);
                let font_size = if pend == Pend::Mark {
                    font_size * MARK_SCALE
                } else {
                    font_size
                };
                let pad = if offset == 0 {
                    px(0.)
                } else {
                    pad * (t.size / Prefs::SIZE)
                };
                // The table's gap above already holds this one.
                // A title after a collapsed blank line has the 9 px of that line already: its room is less by them.
                let pad = if blank_before {
                    (pad - BLOCK_GAP * (t.size / Prefs::SIZE)).max(px(0.))
                } else {
                    pad
                };
                let pad = if after_table { pad } else { pad + block_gap };

                // An unchanged line, in the same context, reuses its styling from
                // the previous frame: typing only reprocesses the touched line.
                // Typora-style: only the clicked or edited line shows its source (its markers).
                // A plain cursor move (keyboard, search) does not reveal: it leaves `revealed` alone.
                // Inline formulas are the exception (the core's live rule): a caret or selection on
                // the line makes its `$…$` source show — and step char by char — while the line's
                // other markers stay hidden until it is clicked or edited.
                let live = self.shows_markers(offset);
                let math_live = self.markers != Markers::None
                    && md::span_live(&(offset..offset + line.len()), &carets, &revealed_offsets);
                let composed = marked
                    .clone()
                    .filter(|m| m.start <= offset + line.len() && m.end >= offset);
                // A list item's depth sets its marker's indent: the lines above it tell it.
                let depth = if matches!(ikind, Kind::Bullet | Kind::Ordered | Kind::Task(_)) {
                    above.depth_of(md::indent_columns(body))
                } else {
                    0
                };
                // An indented paragraph after a list item continues it: it hangs at the item's text.
                let cont = (ikind == Kind::Para && !code && !math)
                    .then(|| above.continuation(body))
                    .flatten();
                // A code block's lines wrap when its switch says so; otherwise they scroll.
                let code_wrap =
                    ikind == Kind::Code && self.wraps.get(&code_key).copied().unwrap_or(false);
                let id = {
                    let near = composed
                        .as_ref()
                        .map(|m| (m.start.wrapping_sub(offset), m.end.wrapping_sub(offset)));
                    // Indented code has no language: the one of the last fence does not apply to it.
                    let lang = (kind == Kind::Code && !code_now).then_some(&lang);
                    let mut hasher = Fast::default();
                    // Two halves: thirteen entries do not fit in one hashed tuple.
                    (
                        (
                            style,
                            line,
                            kind,
                            ikind,
                            marker,
                            math,
                            lang,
                            (depth, cont, nesting.quote),
                        ),
                        (
                            live,
                            math_live,
                            near,
                            f32::from(width).to_bits(),
                            f32::from(room).to_bits(),
                            header,
                            tinted,
                            foot,
                            pend,
                            f32::from(gutter_here).to_bits(),
                            code_wrap,
                        ),
                    )
                        .hash(&mut hasher);
                    hasher.finish()
                };
                // A title's lines are closer than the body's, so that it belongs to what follows.
                let lh = (font_size * leading * t.leading).round();
                // Quiet's alert, when not live: its `[!TYPE]` marker is cut, and the line shows an icon and the kind's name.
                // Its text is indented to the box's padding (14 px from its edge, the box is flush with the text column).
                let alert = match own_tint.zip(md::callout(line)) {
                    Some((tint, label)) if !live && kind == Kind::Quote => {
                        Some((tint, label.clone(), label.end))
                    }
                    _ => None,
                };
                let indent = if kind == Kind::Quote {
                    quote_base
                } else if gutter_here > px(0.) && matches!(kind, Kind::Code | Kind::Fence) {
                    gutter_here + px(14. * quiet_scale)
                } else {
                    px(0.)
                };
                let made = if grid_row.is_some() {
                    empty.clone()
                } else {
                    cached_shape(&mut shaped, id, frame, || {
                        let mut formulas: Vec<(Range<usize>, String, bool)> = Vec::new();
                        let mut flags = vec![0u32; line.len()];
                        let list = matches!(ikind, Kind::Bullet | Kind::Ordered | Kind::Task(_));
                        flags[..marker].fill(if list { md::MARK } else { md::DIM });
                        if kind == Kind::Meta {
                            flags.fill(md::DIM | md::QUIET);
                        } else if math {
                            flags[ibase..].fill(if body.trim() == "$$" {
                                md::DIM
                            } else {
                                md::CODE
                            });
                        } else if ikind == Kind::Code {
                            // Indented code has no language: the one of the last fence does not apply to it.
                            // With none given, in plain text or in Mermaid, the block stays as it is.
                            let language = if code_now { "" } else { lang.as_str() };
                            if !matches!(language, "" | "text" | "txt" | "plain" | "mermaid") {
                                md::code(body, language, &mut flags[ibase..]);
                            }
                        } else if !code && ikind != Kind::Rule {
                            md::inline(line, marker, &mut flags);
                            // Footnotes: references without a definition stay literal.
                            md::footnote_flags(line, &mut flags, &defined);
                            // A task's due date, priority and repeat: coloured pills (`task_chip`).
                            md::task_flags(line, &mut flags);
                            // Formulas of the line: their source stays readable, like code, on the caret's line.
                            for (range, source, display) in md::maths(line) {
                                if range.start >= marker && flags[range.start] & md::CODE == 0 {
                                    flags[range.clone()].fill(md::CODE);
                                    formulas.push((range, source.to_string(), display));
                                }
                            }
                        }
                        // A checked task (bullet or ordered) strikes its text. Its checkbox is bold,
                        // like a checkbox in the text or a table.
                        if let Some((at, true)) = task {
                            // The done text is `soft` (`QUIET` takes its colour over `DIM`).
                            let dim = md::DIM | md::QUIET;
                            flags[at + 4..]
                                .iter_mut()
                                .for_each(|f| *f |= md::STRIKE | dim);
                            flags[at..at + 3].iter_mut().for_each(|f| *f |= md::BOLD);
                        }
                        if let Some(label) = md::callout(line).filter(|_| own_tint.is_some()) {
                            // The type is tinted, its `[!` and `]` are markers like any other.
                            let (open, close) = (label.start + 2, label.end - 1);
                            flags[label.clone()].fill(md::DIM);
                            flags[open..close].fill(md::MARK);
                        }
                        // Table: header in bold, `|` and dashes dimmed.
                        // A line never wraps, which would break the grid: a
                        // table wider than the page scrolls horizontally.
                        if ikind == Kind::Table {
                            if header {
                                flags.iter_mut().for_each(|f| *f |= md::BOLD);
                            }
                            md::bars(line)
                                .into_iter()
                                .for_each(|bar| flags[bar] = md::DIM);
                            if body.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
                                flags[ibase..].fill(md::DIM);
                            }
                        }
                        let picture =
                            (!code)
                                .then(|| md::picture(line))
                                .flatten()
                                .inspect(|picture| {
                                    flags[picture.range.clone()]
                                        .iter_mut()
                                        .for_each(|f| *f |= md::DIM);
                                });
                        // Outside the live line, `->`, `!=`… display as signs;
                        // the text itself does not change.
                        let mut signs = if code || live || matches!(ikind, Kind::Rule | Kind::Table)
                        {
                            Vec::new()
                        } else {
                            md::symbols(line, marker, &flags)
                        };
                        signs.retain(|(_, _, sign)| has_unequal || *sign != "≠");
                        // Hidden markers, Typora-style: the block prefix and the inline style
                        // signs, unless the line is live, in code or math, or of a kind that
                        // keeps its source (fences, links, tables, front matter).
                        // A quote's code or table keeps its source: only the quote's markers are hidden off the caret.
                        let prefix_only = !live
                            && kind == Kind::Quote
                            && matches!(ikind, Kind::Code | Kind::Fence | Kind::Table);
                        let hide = !live
                            && !code
                            && !math
                            && !prefix_only
                            && matches!(
                                kind,
                                Kind::Para
                                    | Kind::Heading(_)
                                    | Kind::Quote
                                    | Kind::Bullet
                                    | Kind::Ordered
                                    | Kind::Task(_)
                            );
                        // A list item's prefix (its marker, an ordered task's box) is not shown off-live:
                        // its lead draws the marker, and `skip` hides the source (see `cut`). A
                        // continuation's indent is hidden the same way.
                        let item = hide && (list || cont.is_some());
                        let prefix = if list {
                            ibase + md::item_prefix(body)
                        } else if cont.is_some() {
                            ibase + md::indent_len(body)
                        } else {
                            marker
                        };
                        // Off the caret, each formula's source is a gap of spaces as wide as its figure, and the
                        // figure is drawn over it (`Row::inline`). The gap is plain text, so its style is plain
                        // too. A formula that is invalid, or too wide for the gap, keeps its source.
                        let mut placed = Vec::new();
                        if hide && !math_live && !formulas.is_empty() {
                            let text_system = window.text_system();
                            let space = text_system
                                .advance(text_system.resolve_font(&font(sans())), font_size, ' ')
                                .map_or(f32::from(font_size) * 0.25, |a| f32::from(a.width));
                            let (lh_px, em) = (f32::from(lh), t.size * MATH_SCALE);
                            for (range, source, display) in &formulas {
                                let Some((_, w, h)) = figure::latex(source, *display, [0; 3], em)
                                else {
                                    continue;
                                };
                                // The figure's room is part of its box: the gap takes the formula's own width,
                                // and a figure taller than 1.6 line heights shrinks to that.
                                let scale = (1.6 * lh_px / h).min(1.);
                                let room = figure::FORMULA_ROOM * em;
                                let width = (w - 2. * room) * scale + INLINE_GAP * t.size;
                                let spaces = (width / space).round() as usize;
                                if spaces == 0 || spaces > GAP.len() / 2 {
                                    continue;
                                }
                                placed.push((
                                    range.clone(),
                                    spaces,
                                    source.clone(),
                                    *display,
                                    scale,
                                ));
                            }
                            for (range, _, _, _, _) in &placed {
                                flags[range.clone()].fill(0);
                            }
                            signs.retain(|(at, len, _)| {
                                !placed
                                    .iter()
                                    .any(|(r, ..)| *at < r.end && r.start < at + len)
                            });
                            signs.extend(placed.iter().map(|(range, spaces, ..)| {
                                (range.start, range.len(), &GAP[..spaces * 2])
                            }));
                            signs.sort_unstable_by_key(|sign| sign.0);
                        }
                        // Off the caret, a footnote reference is its number, raised and smaller, drawn over a gap of
                        // spaces as wide as the number (`Shaped::foots`); its brackets go with the gap. A reference
                        // the note does not define stays literal, and so does the definition's own marker.
                        let mut foots = Vec::new();
                        if hide && !numbers.is_empty() {
                            let text_system = window.text_system();
                            let face = text_system.resolve_font(&font(sans()));
                            let space = text_system
                                .advance(face, font_size, ' ')
                                .map_or(f32::from(font_size) * 0.25, |a| f32::from(a.width));
                            let small = font_size * FOOT_SCALE;
                            let def = md::footnote_def(line).map(|(_, marker, _)| marker);
                            for (range, label) in md::footnote_ref(line) {
                                if def
                                    .as_ref()
                                    .is_some_and(|m| m.start <= range.start && range.end <= m.end)
                                {
                                    continue;
                                }
                                let key = label.to_lowercase();
                                let Some(number) = numbers
                                    .iter()
                                    .find(|(k, n)| *k == key && *n > 0)
                                    .map(|(_, n)| *n)
                                else {
                                    continue;
                                };
                                let text = number.to_string();
                                let width: f32 = text
                                    .chars()
                                    .map(|c| {
                                        text_system
                                            .advance(face, small, c)
                                            .map_or(f32::from(small) * 0.5, |a| f32::from(a.width))
                                    })
                                    .sum();
                                let spaces = (width / space).ceil() as usize;
                                if spaces == 0 || spaces > GAP.len() / 2 {
                                    continue;
                                }
                                flags[range.clone()].fill(0);
                                signs.push((range.start, range.len(), &GAP[..spaces * 2]));
                                foots.push(Foot {
                                    at: range.start,
                                    number: text,
                                    size: small,
                                    raise: font_size * FOOT_RAISE,
                                });
                            }
                            signs.sort_unstable_by_key(|sign| sign.0);
                        }
                        // On the caret's line the source shows, and its formulas are kept for the
                        // preview strip under the line (`Row::preview`). No measuring pass here: the
                        // strip caps each formula from its rendered size, as it draws it.
                        let placed: Vec<(usize, String, bool, f32)> =
                            if placed.is_empty() && math_live {
                                formulas
                                    .iter()
                                    .map(|(range, source, display)| {
                                        (range.start, source.clone(), *display, 1.)
                                    })
                                    .collect()
                            } else {
                                placed
                                    .into_iter()
                                    .map(|(range, _, source, display, scale)| {
                                        (range.start, source, display, scale)
                                    })
                                    .collect()
                            };
                        let elide = if hide {
                            elided(line, prefix, kind, &flags)
                        } else if prefix_only && marker > md::indent_len(line) {
                            vec![(md::indent_len(line), marker)]
                        } else {
                            Default::default()
                        };
                        let mut shown = Cow::Borrowed(line);
                        let mut subs = Vec::new();
                        if !signs.is_empty() || !elide.is_empty() {
                            // Substitutions and hidden markers, in text order: both map through
                            // `subs`, so hit-testing, the selection and finding keep working on
                            // text bytes (see `source`).
                            let (mut text, mut styles, mut done) = (String::new(), Vec::new(), 0);
                            let (mut si, mut ei) = (0, 0);
                            while si < signs.len() || ei < elide.len() {
                                let cut = elide
                                    .get(ei)
                                    .map(|e| e.0)
                                    .is_some_and(|c| signs.get(si).is_none_or(|s| c < s.0));
                                if cut {
                                    let (a, b) = elide[ei];
                                    ei += 1;
                                    if a < done {
                                        continue;
                                    }
                                    text.push_str(&line[done..a]);
                                    styles.extend_from_slice(&flags[done..a]);
                                    subs.push((a, b - a, 0));
                                    done = b;
                                } else if si < signs.len() {
                                    let (at, len, sign) = signs[si];
                                    si += 1;
                                    if at < done {
                                        continue;
                                    }
                                    text.push_str(&line[done..at]);
                                    styles.extend_from_slice(&flags[done..at]);
                                    text.push_str(sign);
                                    styles.resize(text.len(), flags[at]);
                                    subs.push((at, len, sign.len()));
                                    done = at + len;
                                }
                            }
                            text.push_str(&line[done..]);
                            styles.extend_from_slice(&flags[done..]);
                            shown = Cow::Owned(text);
                            flags = styles;
                        }
                        let is_marked =
                            |i: usize| composed.as_ref().is_some_and(|m| m.contains(&(offset + i)));

                        let style = RunStyle {
                            pending: pend,
                            heading: match ikind {
                                Kind::Heading(level) => level,
                                _ => 0,
                            },
                            soft: matches!(ikind, Kind::Heading(5 | 6)),
                            // Quotes stay upright in the one layout.
                            italic: false,
                            mono: code && ikind != Kind::Meta,
                            tint: own_tint,
                            live,
                            chip: t.chip.is_some() && !math,
                            semi: false,
                        };
                        // The source before the text: a heading's `#` (its lead shows it when live), a
                        // list item's prefix (hidden off-live: its lead draws the marker instead).
                        let cut = match kind {
                            Kind::Heading(_) => marker,
                            // Off the caret the underline's whole source is hidden (its marker is all of it).
                            Kind::Setext if !live => marker,
                            // A quote's markers are elided with its inner prefix (see `elided`); an alert's label is cut.
                            // The label's end is a text byte: `shown` maps it past the markers and signs cut before it.
                            Kind::Quote => alert.as_ref().map_or(0, |a| grid::shown(&subs, a.2)),
                            _ if item => prefix,
                            _ => 0,
                        };
                        let runs = text_runs(
                            &t,
                            &shown[cut..],
                            &flags[cut..],
                            |i| is_marked(i + cut),
                            &style,
                        );
                        let shape =
                            |text: &str, size: Pixels, runs: &[TextRun], wrap: Option<Pixels>| {
                                window
                                    .text_system()
                                    .shape_text(text.to_string().into(), size, runs, wrap, None)
                                    .ok()
                                    .and_then(|lines| lines.into_iter().next())
                            };
                        let marker_style = RunStyle {
                            pending: pend,
                            heading: 0,
                            soft: false,
                            italic: false,
                            mono: false,
                            tint: None,
                            live: true,
                            chip: false,
                            semi: false,
                        };
                        let mut lead = if let Some(parent) = cont.filter(|_| item) {
                            // A continuation hangs at the text of the item it belongs to. Its source
                            // indent is hidden (`cut`); nothing is drawn.
                            // ponytail: a wide number of the parent (`100.`) pushes its text further
                            // right; its continuation lines do not follow it yet.
                            let em = px(t.size);
                            Some(Lead {
                                line: None,
                                len: 0,
                                width: em * LIST_STEP * (parent + 1) as f32 + quote_base,
                                dy: px(0.),
                                dx: px(0.),
                                check: None,
                                bullet: None,
                            })
                        } else if item {
                            // A list item's marker sits right-aligned, 0.5em before its text, in the gutter of its
                            // depth: a gutter is LIST_STEP em, and it grows for a number too wide for it.
                            // A bullet is a shape, a number a glyph (its text colour), a task's box is painted.
                            let em = px(t.size);
                            let gutter = em * LIST_STEP;
                            // A 17 px box and 5 px bullets at size 15 (`app-ui.md` §3); the gutter logic stays.
                            let scale = t.size / Prefs::SIZE;
                            let (gap, side, dot) = (em * 0.5, px(17. * scale), em * 0.35);
                            let bullet_side = px(5. * scale);
                            let glyph_style = RunStyle {
                                pending: pend,
                                heading: 0,
                                soft: false,
                                italic: false,
                                mono: false,
                                tint: None,
                                live: true,
                                chip: false,
                                semi: false,
                            };
                            let label = (ikind == Kind::Ordered).then(|| {
                                let source = body[md::indent_len(body)..marker - ibase].trim_end();
                                md::number_label(source, depth)
                            });
                            let text = label.as_ref().and_then(|s| {
                                shape(
                                    s,
                                    font_size,
                                    &text_runs(&t, s, &vec![0; s.len()], |_| false, &glyph_style),
                                    None,
                                )
                            });
                            let number = match (&text, &label) {
                                (Some(l), Some(s)) => {
                                    l.position_for_index(s.len(), lh).map_or(px(0.), |p| p.x)
                                }
                                _ => px(0.),
                            };
                            let bullet = (ikind == Kind::Bullet).then(|| Bullet::at(depth));
                            // The width of the marker: a shape, a number, or a box (after a number
                            // for an ordered task, with `dot` between them).
                            let mark = match ikind {
                                Kind::Bullet => dot,
                                Kind::Ordered => number,
                                _ => side,
                            };
                            // The text starts after the marker's gap; the gutter grows to fit a wider marker.
                            let text_at =
                                gutter * (depth + 1) as f32 + (mark + gap - gutter).max(px(0.));
                            let right = text_at - gap;
                            // An ordered task: its number keeps the place of the other numbers of its depth
                            // (right-aligned before the gap, or further left for a wide one), then its box,
                            // then its text. A bullet task's box sits right-aligned before its text.
                            let (text_at, check, number_right) = match (ikind, task) {
                                (Kind::Ordered, Some((at, done))) => {
                                    let number_right =
                                        (gutter * (depth + 1) as f32 - gap).max(number);
                                    let from = number_right + dot;
                                    let text_at = from + side + gap;
                                    let check = Check {
                                        at,
                                        x: from..from + side,
                                        done,
                                    };
                                    (text_at, Some(check), number_right)
                                }
                                (_, Some((at, done))) => {
                                    // The box stands flush in the gutter of its depth; its text is a gutter further.
                                    let from = gutter * depth as f32;
                                    let check = Check {
                                        at,
                                        x: from..from + side,
                                        done,
                                    };
                                    (text_at, Some(check), from - dot)
                                }
                                (_, None) => (text_at, None, right),
                            };
                            // A quote's bars come first: the item and its marker sit after them.
                            Some(Lead {
                                line: text,
                                len: 0,
                                width: text_at + quote_base,
                                dy: px(0.),
                                dx: number_right - number + quote_base,
                                check: check.map(|c| Check {
                                    at: c.at,
                                    x: c.x.start + quote_base..c.x.end + quote_base,
                                    done: c.done,
                                }),
                                bullet: bullet.map(|shape| {
                                    (shape, right - bullet_side + quote_base..right + quote_base)
                                }),
                            })
                        } else if let Some((tint, label, _)) = alert.clone() {
                            // The icon's room (16 px and 6 px of gap, from 14 px in), then the kind's name, semibold.
                            let name = alert_name(&line[label]);
                            let name_at = px(36. * quiet_scale);
                            let runs = [TextRun {
                                len: name.len(),
                                font: Font {
                                    weight: FontWeight::SEMIBOLD,
                                    ..font(sans())
                                },
                                color: tint,
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            }];
                            let text = shape(name, px(14. * quiet_scale), &runs, None);
                            let width = name_at + text.as_ref().map_or(px(0.), |l| l.width());
                            Some(Lead {
                                line: text,
                                len: 0,
                                width,
                                dy: px(0.),
                                dx: name_at,
                                check: None,
                                bullet: None,
                            })
                        } else if indent > px(0.) {
                            // A box's text, or a code block's, begins past its gutter (none outside Quiet).
                            Some(Lead {
                                line: None,
                                len: 0,
                                width: indent,
                                dy: px(0.),
                                dx: px(0.),
                                check: None,
                                bullet: None,
                            })
                        } else {
                            // The live line shows its `# ` marker; the others hide it (see `elided`).
                            (cut > 0 && live)
                                .then(|| {
                                    shape(
                                        &shown[..cut],
                                        px(t.size),
                                        &text_runs(
                                            &t,
                                            &shown[..cut],
                                            &flags[..cut],
                                            is_marked,
                                            &marker_style,
                                        ),
                                        None,
                                    )
                                })
                                .flatten()
                                .map(|line| Lead {
                                    width: line.position_for_index(cut, lh).map_or(px(0.), |p| p.x),
                                    line: Some(line),
                                    len: cut,
                                    dy: px(0.),
                                    dx: px(0.),
                                    check: None,
                                    bullet: None,
                                })
                        };
                        // A callout's text keeps 14 px from the box's right edge too.
                        let right = if tinted && kind == Kind::Quote {
                            px(14. * quiet_scale)
                        } else {
                            px(0.)
                        };
                        // A code line does not wrap: a block wider than the page scrolls sideways.
                        let wrap = (ikind != Kind::Table && (ikind != Kind::Code || code_wrap))
                            .then(|| width - right - lead.as_ref().map_or(px(0.), |l| l.width));
                        let line = shape(&shown[cut..], font_size, &runs, wrap);
                        // A heading's `#` sits on the title's baseline (a list marker is at the body size: none).
                        if let Some(lead) = &mut lead
                            && (lead.len > 0 || alert.is_some())
                            && let Some(glyph) = &lead.line
                        {
                            // An empty title has no metrics of its own: those of a letter will do.
                            let probe = if shown[cut..].is_empty() {
                                shape(
                                    "x",
                                    font_size,
                                    &text_runs(&t, "x", &[0], |_| false, &style),
                                    None,
                                )
                            } else {
                                None
                            };
                            if let Some(title) = probe.as_ref().or(line.as_ref()) {
                                let baseline = |l: &WrappedLine| {
                                    (lh - (l.ascent() + l.descent())) / 2. + l.ascent()
                                };
                                lead.dy = baseline(title) - baseline(glyph);
                            }
                        }
                        Rc::new(Shaped {
                            line,
                            // Offsets before a hidden marker still address the text.
                            skip: cut,
                            lead,
                            subs,
                            formulas: placed,
                            foots,
                            picture,
                        })
                    })
                };
                // The inline formulas, each over its gap in the line (none on the caret's line).
                // ponytail: an inline formula has no "enlarge" button yet: the button sits beside a figure
                // under its line, and a formula in its sentence has no such place.
                // On the caret's line the formulas preview in a strip under it, side by side after
                // the caption (like iOS's), at most the column wide apiece; off it, over their gaps.
                let mut inline = Vec::new();
                let mut preview = Vec::new();
                // The strip's left edge and where its formulas start (past the caption): the one
                // left offset the fit below and paint use (`row.inset` there is this `quote_base`).
                let strip_gap = px(8.) * (t.size / Prefs::SIZE);
                let strip_start = quote_base + px(52.) * (t.size / Prefs::SIZE) + strip_gap;
                let mut strip_x = strip_start;
                let mut strip_top = px(0.);
                let mut strip_row = px(0.);
                for (at, source, display, scale) in &made.formulas {
                    // The family is the formula's place, so an edited source keeps its last preview
                    // while the caret is on the line (see the mermaid above).
                    let place = {
                        let mut hasher = Fast::default();
                        (1 + *display as u8, offset + *at).hash(&mut hasher);
                        hasher.finish()
                    };
                    let k = (key(1 + *display as u8, source).0, place);
                    let drawn = cached(&mut old, &mut kept, k, false, math_live, || {
                        vector(figure::latex(
                            source,
                            *display,
                            rgb(t.text),
                            t.size * MATH_SCALE,
                        ))
                    });
                    broken = broken.or((!math_live && failed(&kept, k.0))
                        .then(|| tr("Unreadable formula", "Formule illisible")));
                    let Some((image, s)) = drawn else {
                        continue;
                    };
                    let Some(rendered) = image.use_render_image(window, cx) else {
                        loading = true;
                        continue;
                    };
                    if math_live {
                        // Capped from the rendered size, as over a gap: at most 1.6 line heights,
                        // at most a row of its own past the caption. One that does not fit the
                        // current row starts the next strip row (like iOS).
                        let fit = ((width - strip_start).max(px(0.)) / s.width)
                            .min((lh * 1.6 / s.height).min(1.));
                        let size = size(s.width * fit, s.height * fit);
                        if strip_x > strip_start && strip_x + size.width > width {
                            strip_top += strip_row + strip_gap;
                            strip_x = strip_start;
                            strip_row = px(0.);
                        }
                        preview.push(Inline {
                            // The strip x rides in `at` (whole pixels, from the column's left
                            // edge, its inset included): a preview is laid out, not addressed by
                            // a text byte like an inline formula.
                            at: f32::from(strip_x) as usize,
                            dy: strip_top,
                            image: rendered,
                            size,
                            room: px(0.),
                        });
                        strip_x += size.width + strip_gap;
                        strip_row = strip_row.max(size.height);
                    } else {
                        inline.push(Inline {
                            at: *at,
                            dy: px(0.),
                            image: rendered,
                            size: size(s.width * *scale, s.height * *scale),
                            room: px(figure::FORMULA_ROOM * t.size * MATH_SCALE * scale),
                        });
                    }
                }
                // A figure taller than the line makes the line taller, centred on its text.
                let grow = inline
                    .iter()
                    .fold(px(0.), |grow, i| grow.max(i.size.height - lh));
                // ponytail: one picture per line, looked up in the note's folder, at the
                // vault root, then by its name in the whole vault. A web picture is fetched
                // first, and drawn in a box while it loads (`images`).
                let fetched = made
                    .picture
                    .as_ref()
                    .filter(|p| md::is_remote(&p.src))
                    .map(|p| fetch(&p.src, window, cx));
                let mut pending = matches!(fetched, Some(Fetch::Loading));
                let file = match (&made.picture, &fetched) {
                    (_, Some(Fetch::Ready(path))) => Some(path.clone()),
                    (Some(picture), None) => find_picture(&self.dirs, &self.images, &picture.src),
                    _ => None,
                };
                let svg = file
                    .as_ref()
                    .is_some_and(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")));
                // The picture wins over a formula on the same line: it is what is drawn.
                enlarge = file
                    .as_ref()
                    .map(|f| {
                        if svg {
                            Source::File(f.clone(), None)
                        } else {
                            Source::Raster(f.clone())
                        }
                    })
                    .or(enlarge);
                // An SVG is redrawn in the theme's colors, and every time its file
                // changes: its date is part of its key. It is made readable
                // (HTML text, `light-dark()`).
                if svg
                    && let Some(file) = &file
                    && let Ok(stamp) = fs::metadata(file).and_then(|m| m.modified())
                {
                    let (k, family) = (
                        key(3, &format!("{}{stamp:?}", file.display())).0,
                        key(3, &file.display().to_string()).1,
                    );
                    let (path, dark) = (file.clone(), look.dark);
                    let own = cached(&mut old, &mut kept, (k, family), false, false, || {
                        let make = move || {
                            let text = fs::read_to_string(&path).ok()?;
                            Some(svg::readable(&text, dark))
                        };
                        drawn(
                            job((k, family), Arc::new(make)),
                            &before,
                            &mut waiting,
                            window,
                            cx,
                        )
                    });
                    broken = broken
                        .or(failed(&kept, k).then(|| tr("Unreadable figure", "Figure illisible")));
                    drawing = own.or(drawing);
                }
                let file_is_none = file.is_none();
                pending |= svg && drawing.is_none() && broken.is_none();
                let found = file.is_some();
                let image = file.filter(|_| drawing.is_none() && !svg).and_then(|file| {
                    let loaded =
                        window.use_asset::<ImgResourceLoader>(&Resource::Path(file.into()), cx);
                    loading |= loaded.is_none();
                    pending |= loaded.is_none();
                    // Not an image this app reads: reported, and the box says so.
                    let image = match loaded? {
                        Ok(image) => image,
                        Err(_) => {
                            broken = Some(tr("Unreadable image", "Image illisible"));
                            return None;
                        }
                    };
                    let natural = |d: gpui::DevicePixels| d.0 as f32;
                    let (w, h) = (natural(image.size(0).width), natural(image.size(0).height));
                    let attrs = made
                        .picture
                        .as_ref()
                        .map_or((None, None), |p| (p.width, p.height));
                    let (w, h) = fit((w, h), attrs, f32::from(width));
                    Some((image, size(px(w), px(h))))
                });
                let image = image.or_else(|| {
                    let (image, s) = drawing?;
                    let rendered = image.use_render_image(window, cx);
                    loading |= rendered.is_none();
                    pending |= rendered.is_none();
                    let image = rendered?;
                    // An SVG picture of the note is sized as the rasters are; a figure (formula, diagram) is not.
                    let (w, h) = match &made.picture {
                        Some(picture) => fit(
                            (f32::from(s.width), f32::from(s.height)),
                            (picture.width, picture.height),
                            f32::from(width),
                        ),
                        None => {
                            let scale = ((width - quote_base) / s.width).min(1.);
                            (f32::from(s.width * scale), f32::from(s.height * scale))
                        }
                    };
                    Some((image, size(px(w), px(h))))
                });
                let enlarge = enlarge.filter(|_| image.is_some());
                // A diagram or a formula drawn here, not a picture of the note: it has no ring.
                let drawn = file_is_none && image.is_some();
                // The box in place of a picture that is not drawn: loading, not found, or not read.
                let frame = made
                    .picture
                    .as_ref()
                    .filter(|_| image.is_none())
                    .map(|picture| {
                        let small = (f32::from(width).min(360.), 48.);
                        let (said, (w, h)) = match (&fetched, found) {
                            _ if pending => ("", loading_size(f32::from(width))),
                            (Some(Fetch::Failed), _) => {
                                (tr("Image not loaded", "Image non chargée"), small)
                            }
                            (_, false) => (tr("Image not found", "Image introuvable"), small),
                            _ => (tr("Image not loaded", "Image non chargée"), small),
                        };
                        Frame {
                            size: size(px(w), px(h)),
                            alt: alt_of(picture),
                            said,
                        }
                    });

                let text_height = made.line.as_ref().map_or(lh, |l| l.size(lh).height);
                // A code block and a callout have room inside their fill, above the first line and under the last.
                let (head, foot) = match (kind, ikind) {
                    (_, Kind::Fence) => (!was_in_code, was_in_code || !opens),
                    // Indented code: the first line of the block and the last one get the room.
                    (Kind::Code, _) if !was_in_code => (
                        !rows.last().is_some_and(|r| r.kind == Kind::Code),
                        self.content
                            .get(offset + line.len() + 1..)
                            .and_then(|rest| rest.split('\n').next())
                            .is_none_or(|next| {
                                next.trim().is_empty() || md::indent_columns(next) < 4
                            }),
                    ),
                    // A quote's code and table lines: the quote's own corners stay out of them.
                    (Kind::Quote, Kind::Code | Kind::Table) => (false, false),
                    (Kind::Quote, _) => {
                        let next = self
                            .content
                            .get(offset + line.len() + 1..)
                            .and_then(|rest| rest.split('\n').next())
                            .unwrap_or("");
                        // The quote goes on with a quote line of its own (a callout starts another) or a lazy line.
                        let next_kind = md::classify(next, false).0;
                        let goes_on = (next_kind == Kind::Quote && md::callout(next).is_none())
                            || (nesting.open && next_kind == Kind::Para && !next.trim().is_empty());
                        (
                            own_tint.is_some()
                                || !rows.last().is_some_and(|r| r.kind == Kind::Quote),
                            !goes_on,
                        )
                    }
                    _ => (false, false),
                };
                // The room inside a block's fill: a code block has v2's 4 px above its lines and 10 px
                // below them (`.src` padding); a callout keeps the block room on both sides.
                let s = t.size / Prefs::SIZE;
                let (room_above, room_below) = if matches!(kind, Kind::Code | Kind::Fence) {
                    (px(4.) * s, px(10.) * s)
                } else if tinted {
                    (CALLOUT_ROOM * s, CALLOUT_ROOM * s)
                } else {
                    (px(0.), px(0.))
                };
                let (above, below) = (
                    if head { room_above } else { px(0.) },
                    if foot { room_below } else { px(0.) },
                );
                let (pad, lh, height) = match &grid_row {
                    Some(grid) => {
                        let lh = grid::line_height(&t);
                        (grid.pad(), lh, grid.height(lh))
                    }
                    None => (pad + above, lh, pad + above + text_height),
                };
                // Off the caret, a folded block keeps none of its source: a diagram or a formula is its view
                // alone, and a code block its chip and its closing edge.
                let fold = match &fold_span {
                    None => Fold::None,
                    Some((span, whole)) => {
                        let shown = md::span_live(span, &carets, &revealed_offsets);
                        if shown {
                            Fold::Show(span.clone())
                        } else if *whole {
                            Fold::Whole(span.clone())
                        } else if ikind == Kind::Fence {
                            Fold::Edges(span.clone())
                        } else {
                            Fold::Show(span.clone())
                        }
                    }
                };
                if fold_span
                    .as_ref()
                    .is_some_and(|(span, _)| span.end <= offset + line.len())
                {
                    fold_span = None;
                }
                // A line that is only a picture shows the picture alone off the caret: its text line is not drawn.
                let alone = !live
                    && kind == Kind::Para
                    && made.picture.as_ref().is_some_and(|p| {
                        line[..p.range.start].trim().is_empty()
                            && line[p.range.end..].trim().is_empty()
                    });
                let (pad, height) = if collapsed {
                    (px(0.), BLOCK_GAP * s)
                } else if fold.whole() || alone || (fold.edges() && ikind == Kind::Fence && !opens)
                {
                    (px(0.), px(0.))
                } else if fold.edges() && opens {
                    // The strip's band: the room above its box, and the chip, switch and copy button on one
                    // centre line inside it, in place of the fence line.
                    (px(0.), super::strip_height(&t, s))
                } else {
                    (pad, height)
                };
                let (pad, height) = (pad + grow / 2., height + grow);
                let mut row = Row {
                    live,
                    collapsed,
                    fold: fold.clone(),
                    start: offset,
                    len: line.len(),
                    y,
                    pad,
                    lh,
                    height,
                    kind,
                    inner: ikind,
                    inset: quote_base,
                    shaped: made,
                    image,
                    enlarge,
                    drawn,
                    inline,
                    preview,
                    opens,
                    gap: below,
                    head,
                    foot,
                    tint,
                    dx: px(0.),
                    grid: grid_row,
                    broken,
                    frame,
                    pend,
                    nesting: nesting.clone(),
                    gutter: gutter_here,
                    number: 0,
                    cache: Default::default(),
                };
                if row.kind == Kind::Code && !row.fold.whole() {
                    if code_wide.0 != code_key {
                        code_wide = (code_key, px(0.));
                    }
                    code_wide.1 = code_wide.1.max(row.content_width());
                }
                if row.foot
                    && matches!(row.kind, Kind::Code | Kind::Fence)
                    && code_wide.0 == code_key
                    && code_wide.1 + px(CODE_EDGE) > width + px(0.5)
                {
                    row.gap += grid::SCROLL_ROOM;
                }
                let height = row.height + row.below() + row.gap;
                rows.push(Row { height, ..row });
                y += height;
                offset += line.len() + 1;
            }
        }
        // Quiet's code lines are numbered from 1 in their block (a block opens on its `head` row).
        let mut number = 0;
        for row in rows.iter_mut() {
            if row.head {
                number = 0;
            }
            if row.kind == Kind::Code && row.gutter > px(0.) {
                number += 1;
                row.number = number;
            }
        }
        if let Some(last) = rows
            .last_mut()
            .filter(|r| r.kind == Kind::Table && r.gap == px(0.))
        {
            last.gap = TABLE_GAP;
            last.height += TABLE_GAP;
            y += TABLE_GAP;
        }
        self.rows = rows;
        self.rows_revision = self.revision;
        // Reused very big tables: their lines are no longer the ones that were styled.
        for (geom, first) in carried {
            let end = first
                + self.rows[first..]
                    .iter()
                    .take_while(|r| r.kind == Kind::Table)
                    .count();
            big.push(BigBlock {
                rows: first..end,
                geom,
                mat: Vec::new(),
                rescan: true,
                live: None,
            });
        }
        big.sort_by_key(|b| b.rows.start);
        self.big = big;
        self.big_style = style;
        self.total_y = y;
        if incremental {
            kept.extend(old.drain());
        }
        // A figure no longer requested (other theme, changed source) is no longer awaited.
        for job in before {
            if !waiting.iter().any(|w| w.id() == job.id()) {
                cx.remove_asset::<Job>(&job);
            }
        }
        self.loading = loading || !waiting.is_empty();
        self.waiting = waiting;
        // Figures no longer in use free their image and its room on the graphics card,
        // unless a kept figure has the same one (same source, back to the same theme).
        let used: Vec<u64> = kept
            .values()
            .filter_map(|(_, d)| Some(d.as_ref()?.0.id()))
            .collect();
        for (_, (_, drawing)) in old {
            if let Some((image, _)) = drawing.filter(|(image, _)| !used.contains(&image.id())) {
                if let Some(render) = image.clone().get_render_image(window, cx) {
                    window.drop_image(render).ok();
                }
                image.remove_asset(cx);
            }
        }
        self.figures = kept;
        self.dmg = None;
        self.laid = Some(Laid {
            epoch: self.epoch,
            span: self.sel.clone(),
            width: f32::from(width).to_bits(),
            room: f32::from(room).to_bits(),
            size: t.size.to_bits(),
            len: text_len,
            cursor,
            revealed: self.revealed,
            dollars: dollar_at,
            rules,
            meta,
            foot,
        });
        // Lines no longer in use (deleted, changed) go when they outnumber the note.
        if shaped.len() > self.rows.len() * 2 + 256 {
            shaped.retain(|_, (_, used)| *used == frame);
        }
        self.shaped = shaped;
        self.cells = cells;
        self.width = width;
        self.room = room;
        self.opening = (0..self.rows.len())
            .filter(|&i| self.rows[i].opens)
            .collect();
        self.code_meta.clear();
        let mut i = 0;
        while i < self.rows.len() {
            let n = run_of(&self.rows, i, Kind::Code);
            // A folded diagram or formula is drawn whole: no scrollbar over it.
            if n > 0 && !self.rows[i].fold.whole() {
                let wide = self.rows[i..i + n]
                    .iter()
                    .map(Row::content_width)
                    .fold(px(0.), |a, b| a.max(b));
                let (first, last) = (&self.rows[i], &self.rows[i + n - 1]);
                self.code_meta.push(TableMeta {
                    range: first.start..last.start + last.len,
                    rows: i..i + n,
                    wide,
                });
            }
            i += n.max(1);
        }
        self.table_meta.clear();
        let mut i = 0;
        while i < self.rows.len() {
            let n = run_of(&self.rows, i, Kind::Table);
            if n > 0 {
                let wide = match self.big.iter().find(|b| b.rows.start == i) {
                    Some(block) => block.geom.total(),
                    None => self.rows[i..i + n]
                        .iter()
                        .map(Row::content_width)
                        .fold(px(0.), |a, b| a.max(b)),
                };
                let (first, last) = (&self.rows[i], &self.rows[i + n - 1]);
                self.table_meta.push(TableMeta {
                    range: first.start..last.start + last.len,
                    rows: i..i + n,
                    wide,
                });
            }
            i += n.max(1);
        }
    }

    /// Gives their cells to the lines of very big tables that are near the screen or the cursor,
    /// and removes them from those that moved away.
    pub(super) fn materialize(&mut self, bounds: Bounds<Pixels>, window: &mut Window) {
        if self.big.is_empty() {
            return;
        }
        // Footnote definitions, for the cells shaped below (see `footnote_flags`).
        self.feet();
        let foot = self.foot_hash();
        let keys = self.foot_keys();
        let defined = |label: &str| {
            let key = label.to_lowercase();
            keys.iter().any(|k| k == &key)
        };
        let (cursor, t) = (self.cursor(), self.theme);
        let at = self.row_at(cursor);
        let look = grid::Look {
            theme: &t,
            style: self.big_style,
        };
        let (page, top) = (bounds.size.height, self.scroll_y - self.top);
        let (lo, hi) = (top - page * 2., top + page * 3.);
        let text_system = window.text_system().clone();
        let mut cells = std::mem::take(&mut self.cells);
        for b in 0..self.big.len() {
            let range = self.big[b].rows.clone();
            let n = range.len();
            let rows = &self.rows[range.clone()];
            let (from, to) = (
                rows.partition_point(|r| r.y + r.height < lo),
                rows.partition_point(|r| r.y <= hi),
            );
            let mut want = vec![0..3.min(n), from..to.max(from)];
            if let Some(k) = at.filter(|c| range.contains(c)).map(|c| c - range.start) {
                want.push(k.saturating_sub(40)..(k + 41).min(n));
            }
            // The live row shows its markers: when the caret changes rows, those two rows lose
            // their cells, and the table is re-laid below.
            let cur = at.filter(|c| range.contains(c)).map(|c| c - range.start);
            if cur != self.big[b].live {
                for k in self.big[b].live.into_iter().chain(cur) {
                    self.rows[range.start + k].grid = None;
                }
                self.big[b].live = cur;
                self.big[b].rescan = true;
            }
            if want == self.big[b].mat && !self.big[b].rescan {
                continue;
            }
            let wanted = |k: usize| want.iter().any(|w| w.contains(&k));
            if std::mem::take(&mut self.big[b].rescan) {
                // Lines from another layout: which ones have their cells is no longer known.
                for k in (0..n).filter(|&k| !wanted(k)) {
                    self.rows[range.start + k].grid = None;
                }
            }
            for old in std::mem::take(&mut self.big[b].mat) {
                for k in old.filter(|&k| !wanted(k)) {
                    self.rows[range.start + k].grid = None;
                }
            }
            let geom = self.big[b].geom.clone();
            for k in want.iter().flat_map(|w| w.clone()) {
                let row = &mut self.rows[range.start + k];
                if row.grid.is_none() {
                    let text = &self.content[row.start..row.start + row.len];
                    let built = grid::big_row(
                        &mut cells,
                        &text_system,
                        &look,
                        &geom,
                        k,
                        k + 1 == n,
                        at == Some(range.start + k),
                        (row.start, text),
                        self.marked.as_ref(),
                        foot,
                        &defined,
                    );
                    row.grid = Some(Rc::new(built));
                }
            }
            self.big[b].mat = want;
        }
        cells.trim(20_000);
        self.cells = cells;
    }

    /// The text at the top of the view, and how far it is below the view's top: the first line that
    /// ends below the scroll position.
    pub(super) fn top_text(&self) -> Option<(usize, Pixels)> {
        let r = self
            .rows
            .partition_point(|row| row.y + row.height <= self.scroll_y)
            .min(self.rows.len().checked_sub(1)?);
        let row = &self.rows[r];
        Some((row.start, row.y - self.scroll_y))
    }

    /// What depends on scrolling and the window size, and is redone every frame:
    /// view, table frames, clickable zones.
    pub(super) fn place(&mut self, bounds: Bounds<Pixels>, window: &mut Window, _: &mut App) {
        // The file's line numbers: the index of the text, rebuilt only when the text moves.
        // The gutter's index is only read while the numbers show; it is rebuilt then, if the text moved since.
        if self.theme.line_numbers && self.lines.0 != self.version {
            let hidden = crate::logic::review::hidden(&self.pending);
            self.lines = (self.version, FileLines::new(&self.content, &hidden));
        }
        let reveal = std::mem::take(&mut self.reveal);
        let to_top = std::mem::take(&mut self.reveal_top);
        // A narrow note (the pane, not the page measure, sets its width) that reaches under the window buttons starts lower.
        // Only the geometry counts, so the text never jumps while it is typed. ponytail: a long first line of a wide note
        // can still pass under them; that is worth no gap at the top of every note.
        let narrow = self.width + SIDE * 2. >= bounds.size.width;
        let text_right = bounds.left() + (bounds.size.width + self.width) / 2.;
        self.top = if narrow && self.pill.is_some_and(|left| text_right > left) {
            PILL_CLEAR
        } else {
            TOP.max(self.strip)
        };
        // A fold opening or closing under the caret changes the height of the lines above it: the
        // view moves with the text it was showing, not to the caret (which jumped to the top before).
        if let Some((at, offset)) = self.view_anchor.take()
            && let Some(r) = self.row_at(at)
        {
            self.scroll_y = self.rows[r].y - offset;
        }
        if reveal {
            let c = self.cursor();
            if let Some(r) = self.row_at(c) {
                let row = &self.rows[r];
                let top = self.top + row.y + row.pad + row.pos(c - row.start).y;
                let margin = px(24.);
                if to_top || top - self.scroll_y < margin {
                    self.scroll_y = top - margin;
                } else if top + row.lh - self.scroll_y > bounds.size.height - FOOTER - margin {
                    self.scroll_y = top + row.lh - bounds.size.height + FOOTER + margin;
                }
            }
        }
        let max_scroll = (self.top + self.total_y - bounds.size.height * 0.4).max(px(0.));
        self.scroll_y = self.scroll_y.max(px(0.)).min(max_scroll);
        self.origin = point(
            bounds.left() + (bounds.size.width - self.width) / 2.,
            bounds.top() + self.top - self.scroll_y,
        );
        self.viewport = bounds;
        self.materialize(bounds, window);
        // The pointer areas that change no text (the copy and view buttons, the hand, the big
        // figures) stay in a comparison too: it is read-only, not inert.
        self.view_hitbox = Some(window.insert_hitbox(bounds, HitboxBehavior::Normal));
        self.copy_hitboxes = self
            .opening
            .iter()
            .map(|&i| &self.rows[i])
            .map(|r| {
                (
                    r.start,
                    window.insert_hitbox(self.copy_bounds(r), HitboxBehavior::Normal),
                )
            })
            .collect();
        self.view_hitboxes = self
            .opening
            .iter()
            .map(|&i| &self.rows[i])
            .filter(|r| self.views(r))
            .map(|r| {
                (
                    r.start,
                    window.insert_hitbox(self.view_bounds(r), HitboxBehavior::Normal),
                )
            })
            .collect();
        self.big_hitboxes = self
            .rows
            .iter()
            .filter_map(|r| {
                Some((
                    r.start,
                    window.insert_hitbox(self.big_bounds(r)?, HitboxBehavior::Normal),
                ))
            })
            .collect();
        // The table picker is an edit: a comparison has none.
        let grid = self
            .grid
            .filter(|_| !self.readonly)
            .and_then(|_| self.popup_at(Self::grid_size()));
        self.grid_hitbox = grid.map(|at| {
            window.insert_hitbox(Bounds::new(at, Self::grid_size()), HitboxBehavior::Normal)
        });
        self.frames(reveal, window);
    }

    /// The frame of each code block of the layout: its lines keep their length and scroll
    /// sideways when the block is wider than the page; the gutter stays where it is.
    fn code_frames(&mut self, reveal: bool, scrolled: &HashMap<usize, Pixels>) {
        let (cursor, width) = (self.cursor(), self.width);
        for meta in &self.code_meta {
            let (start, end) = (meta.range.start, meta.range.end);
            let wide = meta.wide;
            let inset = self.rows[meta.rows.start].inset;
            let width = width - inset;
            // Less than half a pixel over is rounding, not a block to scroll (as in the layout).
            let over = wide + px(CODE_EDGE) - width;
            let overflow = if over > px(0.5) { over } else { px(0.) };
            let mut dx = scrolled
                .get(&start)
                .copied()
                .unwrap_or_default()
                .max(px(0.))
                .min(overflow);
            if reveal && (start..=end).contains(&cursor) {
                let at = self
                    .row_at(cursor)
                    .unwrap_or(meta.rows.start)
                    .clamp(meta.rows.start, meta.rows.end - 1);
                let row = &self.rows[at];
                // Where the cursor would be without scrolling.
                let x = row.pos(cursor - row.start).x + row.dx;
                let margin = px(24.);
                if x - dx < margin {
                    dx = x - margin;
                } else if x - dx > width - margin {
                    dx = x - width + margin;
                }
                dx = dx.max(px(0.)).min(overflow);
            }
            if overflow > px(0.) {
                self.table_x.insert(start, dx);
            }
            if self.rows[meta.rows.start].dx != dx {
                self.rows[meta.rows.clone()]
                    .iter_mut()
                    .for_each(|r| r.dx = dx);
            }
            let (first, last) = (&self.rows[meta.rows.start], &self.rows[meta.rows.end - 1]);
            let top = first.y;
            let frame = Bounds::new(
                self.origin + point(inset, top),
                size(width, last.y + last.height - last.gap - top),
            );
            if overflow > px(0.) {
                // Same thin bar as a table's: its length is the share of the block that shows. It
                // sits in the room the layout keeps under the block's last line (its closing fence,
                // when shown), centered there: never over the code.
                let foot = self
                    .rows
                    .get(meta.rows.end)
                    .filter(|r| r.kind == Kind::Fence && r.foot)
                    .unwrap_or(last);
                let bottom = self.origin.y + foot.y + foot.height;
                let thumb = (width * (width / (wide + px(CODE_EDGE)))).max(px(24.));
                let at = (width - thumb) * (dx / overflow);
                let bar = Bounds::new(
                    point(frame.left() + at, bottom - foot.gap / 2. - px(3.)),
                    size(thumb, px(6.)),
                );
                self.thumbs.push(ScrollBar {
                    thumb: bar,
                    frame,
                    start,
                    overflow,
                });
            }
            self.code_boxes.push((start..end, frame));
        }
    }

    /// The frame of each table of the layout, and the zones of its handles.
    fn frames(&mut self, reveal: bool, window: &mut Window) {
        let (cursor, room) = (self.cursor(), self.room);
        // Frame of each table: its lines, at the width of the longest without
        // going past the page; beyond that, it scrolls and follows the cursor.
        let scrolled = std::mem::take(&mut self.table_x);
        self.tables.clear();
        self.geos.clear();
        self.thumbs.clear();
        self.code_boxes.clear();
        self.code_frames(reveal, &scrolled);
        let starts: Vec<usize> = self.table_meta.iter().map(|m| m.range.start).collect();
        let marks = self.note_marks(&starts);
        for meta in &self.table_meta {
            let (start, end) = (meta.range.start, meta.range.end);
            let wide = meta.wide;
            // A table in a quote is drawn in the room the quote leaves.
            let inset = self.rows[meta.rows.start].inset;
            let room = room - inset;
            let frame_w = wide.min(room);
            // Less than half a pixel over is rounding, not a table to scroll (as in `grid`).
            let overflow = if wide > room + px(0.5) {
                wide - room
            } else {
                px(0.)
            };
            let mut dx = scrolled
                .get(&start)
                .copied()
                .unwrap_or_default()
                .max(px(0.))
                .min(overflow);
            if reveal && (start..=end).contains(&cursor) {
                let at = self
                    .row_at(cursor)
                    .unwrap_or(meta.rows.start)
                    .clamp(meta.rows.start, meta.rows.end - 1);
                let row = &self.rows[at];
                // Where the cursor would be without scrolling.
                let x = row.pos(cursor - row.start).x + row.dx;
                let margin = px(24.);
                if x - dx < margin {
                    dx = x - margin;
                } else if x - dx > frame_w - margin {
                    dx = x - frame_w + margin;
                }
                dx = dx.max(px(0.)).min(overflow);
            }
            if overflow > px(0.) {
                self.table_x.insert(start, dx);
            }
            if self.rows[meta.rows.start].dx != dx {
                self.rows[meta.rows.clone()]
                    .iter_mut()
                    .for_each(|r| r.dx = dx);
            }
            let (first, last) = (&self.rows[meta.rows.start], &self.rows[meta.rows.end - 1]);
            let top = first.y + first.pad;
            let frame = Bounds::new(
                self.origin + point(inset, top),
                size(frame_w, last.y + last.height - last.gap - top),
            );
            if overflow > px(0.) {
                // Its length is the share of the table that shows; its place, the scroll.
                let thumb = (frame_w * (frame_w / wide)).max(px(24.));
                let at = (frame_w - thumb) * (dx / overflow);
                let bar = Bounds::new(
                    point(frame.left() + at, frame.bottom() - px(10.)),
                    size(thumb, px(6.)),
                );
                self.thumbs.push(ScrollBar {
                    thumb: bar,
                    frame,
                    start,
                    overflow,
                });
            }
            self.tables.push((start..end, frame));
            // A very big table has no handles: its gestures do not rewrite it as a whole.
            let big = self.big.iter().any(|b| b.rows.start == meta.rows.start);
            if let Some(grid) = first.grid.as_ref().filter(|_| !big) {
                let xs = grid.xs().iter().map(|x| frame.left() - dx + *x).collect();
                let lines = self.rows[meta.rows.clone()]
                    .iter()
                    .filter(|r| !r.hidden())
                    .map(|r| self.origin.y + r.y);
                let mut ys: Vec<Pixels> =
                    std::iter::once(frame.top()).chain(lines.skip(1)).collect();
                ys.push(frame.bottom());
                self.geos.push(Geo {
                    start,
                    frame,
                    xs,
                    ys,
                    notes: marks.get(&start).cloned().unwrap_or_default(),
                });
            }
        }
        if self.readonly {
            return;
        }
        let bars = self.tables.iter().flat_map(|(_, frame)| plus_bars(*frame));
        self.table_hitboxes = bars
            .map(|bar| window.insert_hitbox(bar, HitboxBehavior::Normal))
            .collect();
        self.handles.hitboxes = self.handle_bounds().map(|(grip, plus)| {
            (
                window.insert_hitbox(grip, HitboxBehavior::Normal),
                plus.map(|plus| window.insert_hitbox(plus, HitboxBehavior::Normal)),
            )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_knows_its_pending_change() {
        let text = "a\n{--\nold\n--}\n{++\nnew\n++}\nb\n";
        let found = crate::logic::pending::areas(text);
        let at = |needle: &str| pend_of(&found, text.find(needle).unwrap());
        assert_eq!(at("a\n"), Pend::Plain);
        assert_eq!(at("{--"), Pend::Mark);
        assert_eq!(at("old"), Pend::Removed);
        assert_eq!(at("--}"), Pend::Mark);
        assert_eq!(at("{++"), Pend::Mark);
        assert_eq!(at("new"), Pend::Added);
        assert_eq!(at("++}"), Pend::Mark);
        assert_eq!(at("b\n"), Pend::Plain);
    }
    use crate::logic::prefs::Prefs;
    use gpui::WindowAppearance;

    /// The runs of `text` as `(piece, italic, mono)`, `flags` the same on every byte.
    fn pieces(text: &str, flag: u32, style: RunStyle) -> Vec<(String, bool, bool)> {
        let t = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (mut at, flags) = (0, vec![flag; text.len()]);
        text_runs(&t, text, &flags, |_| false, &style)
            .iter()
            .map(|r| {
                let piece = text[at..at + r.len].to_string();
                at += r.len;
                (
                    piece,
                    r.font.style == FontStyle::Italic,
                    r.font.family == mono() || r.font.family == inline_mono(),
                )
            })
            .collect()
    }

    fn plain() -> RunStyle {
        RunStyle {
            pending: Pend::Plain,
            heading: 0,
            soft: false,
            italic: false,
            mono: false,
            tint: None,
            live: true,
            chip: false,
            semi: false,
        }
    }

    /// Code inside a line of text takes the inline face (JetBrains Mono drawn smaller, so it sits at
    /// the sans' size); a code line keeps the code face at the code size.
    #[test]
    fn inline_code_takes_the_smaller_face_and_code_lines_the_full_one() {
        let t = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let family = |flag: u32, style: RunStyle| {
            text_runs(&t, "x", &[flag], |_| false, &style)[0]
                .font
                .family
                .clone()
        };
        assert_eq!(family(md::CODE, plain()), inline_mono());
        assert_eq!(
            family(
                0,
                RunStyle {
                    mono: true,
                    ..plain()
                }
            ),
            mono()
        );
        assert_eq!(
            family(
                md::CODE,
                RunStyle {
                    mono: true,
                    ..plain()
                }
            ),
            mono()
        );
        assert_ne!(
            inline_mono(),
            mono(),
            "the bundled code face has a smaller copy"
        );
    }

    #[test]
    fn characters_missing_from_the_app_fonts_leave_the_italic_and_the_monospace() {
        // Italic: the CJK pieces are upright, the Latin ones keep their slant; every byte is in one run.
        let got = pieces("abc 中文 def", md::ITALIC, plain());
        assert_eq!(
            got,
            [
                ("abc ".into(), true, false),
                ("中文".into(), false, false),
                (" def".into(), true, false)
            ]
        );
        // Monospace (inline code, then a code block): the same, the piece in the sans.
        for (flag, style) in [
            (md::CODE, plain()),
            (
                0,
                RunStyle {
                    mono: true,
                    ..plain()
                },
            ),
        ] {
            let got = pieces("a漢b", flag, style);
            assert_eq!(
                got,
                [
                    ("a".into(), false, true),
                    ("漢".into(), false, false),
                    ("b".into(), false, true)
                ]
            );
        }
        // Edges: one character, only CJK, CJK at both ends, a quote (italic by its kind), Japanese, Korean, a second plane.
        assert_eq!(
            pieces("中", md::ITALIC, plain()),
            [("中".into(), false, false)]
        );
        assert_eq!(pieces("中a日", md::ITALIC, plain()).len(), 3);
        assert_eq!(
            pieces("かな한글𠀀", md::ITALIC, plain()),
            [("かな한글𠀀".into(), false, false)]
        );
        assert_eq!(
            pieces(
                "引用 中",
                0,
                RunStyle {
                    italic: true,
                    ..plain()
                }
            ),
            [
                ("引用".into(), false, false),
                (" ".into(), true, false),
                ("中".into(), false, false)
            ]
        );
        // Nothing to cut: one run, unchanged; a plain run with CJK stays as it was.
        assert_eq!(
            pieces("abc", md::ITALIC, plain()),
            [("abc".into(), true, false)]
        );
        assert_eq!(
            pieces("中文 abc", 0, plain()),
            [("中文 abc".into(), false, false)]
        );
        assert_eq!(pieces("", md::ITALIC, plain()), []);
    }

    /// The source ranges `elided` hides on a non-live line, as text.
    fn hidden(line: &str) -> Vec<&str> {
        let (kind, marker) = md::classify(line, false);
        let flags = md::flags(line, marker);
        elided(line, md::item_prefix(line), kind, &flags)
            .into_iter()
            .map(|r| &line[r.0..r.1])
            .collect()
    }

    #[test]
    fn non_live_lines_hide_their_markers() {
        // Inline style signs go; their text stays.
        assert_eq!(hidden("Hello **bold**!"), ["**", "**"]);
        assert_eq!(hidden("a *it* and _it_"), ["*", "*", "_", "_"]);
        assert_eq!(hidden("a ~~gone~~ b"), ["~~", "~~"]);
        assert_eq!(hidden("a ==hl== b"), ["==", "=="]);
        assert_eq!(hidden("a <u>u</u> b"), ["<u>", "</u>"]);
        assert_eq!(hidden("a `code` b"), ["`", "`"]);
        // Unmatched signs are text: they stay.
        assert_eq!(hidden("a * b"), Vec::<&str>::new());
        assert_eq!(hidden("a -> b"), Vec::<&str>::new());
        // A quote's prefix goes. A list item's prefix is drawn as a lead instead (see `item_prefix`),
        // so only the inline markers of its text are hidden here.
        assert_eq!(hidden("- item **b**"), ["**", "**"]);
        assert_eq!(hidden("  - nested"), Vec::<&str>::new());
        assert_eq!(hidden("1. first"), Vec::<&str>::new());
        assert_eq!(hidden("> quote"), ["> "]);
        // Nested quote markers hide whole, off the live line (one bar per level is drawn).
        assert_eq!(hidden("> > deep"), ["> > "]);
        assert_eq!(hidden("  > > # Title"), ["> > # "]);
        // A list marker in a quote hides with the quote's prefix; the item draws as a list.
        assert_eq!(hidden("> - item"), ["> - "]);
        assert_eq!(hidden("> 1. deux"), ["> 1. "]);
        assert_eq!(hidden("- [ ] open"), Vec::<&str>::new());
        // A checked task keeps its struck text, bullet or number.
        assert_eq!(hidden("- [x] done"), Vec::<&str>::new());
        assert_eq!(hidden("1. [x] done"), Vec::<&str>::new());
        // A heading keeps its title (its `# ` goes with the lead, not here).
        assert_eq!(hidden("# Title **b**"), ["**", "**"]);
        // A `[text](url)` link shows its label alone off-live; the clicked or edited
        // line shows its source again. Bare addresses, wikilinks, tags, comments and
        // callouts keep their source; a picture hides it (see below).
        assert_eq!(
            hidden("[t](https://example.com)"),
            ["[", "](https://example.com)"]
        );
        assert_eq!(hidden("see https://example.com here"), Vec::<&str>::new());
        // A relative link hides its markers the same way: to a note, to a heading of this one.
        assert_eq!(
            hidden("[t](sub/Note%20A.md#Titre)"),
            ["[", "](sub/Note%20A.md#Titre)"]
        );
        assert_eq!(hidden("[t](../n.md)"), ["[", "](../n.md)"]);
        assert_eq!(hidden("[t](#titre)"), ["[", "](#titre)"]);
        assert_eq!(hidden("see [[note]] here"), Vec::<&str>::new());
        assert_eq!(hidden("a #tag b"), Vec::<&str>::new());
        // A picture's source hides off the caret; its caption shows its text instead.
        assert_eq!(hidden("![a](p.png)"), ["![a](p.png)"]);
        assert_eq!(
            hidden("see ![](https://e.org/p.png) here"),
            ["![](https://e.org/p.png)"]
        );
        assert_eq!(hidden("a {==t==}{>>c<<} b"), Vec::<&str>::new());
        // The new comment: its marker is hidden off the live line, its passage stays.
        assert_eq!(hidden("a t<!-- comment: c --> b"), ["<!-- comment: c -->"]);
        // Headings and tasks carry it too: off the live line the marker is hidden whatever the line is.
        assert!(
            hidden("## Tasks<!-- comment: Split this? -->")
                .contains(&"<!-- comment: Split this? -->")
        );
        assert!(
            hidden("- [ ] Settings page<!-- comment: Add it. -->")
                .contains(&"<!-- comment: Add it. -->")
        );
        assert!(!hidden("## Tasks<!-- comment: Split this? -->").contains(&"Tasks"));
        // The new form with a reply, off the live line: the whole marker hides, its multi-byte `↳`,
        // apostrophe and accents with it; the passage and the final dot stay.
        let replied = "Sec. 3<!-- comment @Ana 2026-11-24T09:12Z: Trop long ? ↳ @Bo 2026-11-24T09:40Z: d'accord, à raccourcir -->.";
        let marker = "<!-- comment @Ana 2026-11-24T09:12Z: Trop long ? ↳ @Bo 2026-11-24T09:40Z: d'accord, à raccourcir -->";
        assert_eq!(hidden(replied), [marker]);
        // A long one wraps onto a second visual row; the hidden marker is the same, whatever the width.
        let long = format!(
            "Une phrase de passage assez longue pour qu'elle passe la largeur de la colonne.<!-- comment @Ana 2026-11-24T09:12Z: {} ↳ @Bo 2026-11-24T09:40Z: d'accord, à raccourcir -->.",
            "Ce commentaire est très long, il occupe plusieurs lignes à l'écran, et il continue "
                .repeat(4)
        );
        let long_marker = &long[long.find("<!--").unwrap()..long.rfind("-->").unwrap() + 3];
        assert_eq!(hidden(&long), [long_marker]);
        assert_eq!(hidden("> [!NOTE] hi"), ["> "]);
        // An inline checkbox is not a block marker: it stays.
        assert_eq!(hidden("do [ ] it"), Vec::<&str>::new());
    }

    #[test]
    fn hidden_markers_still_map_both_ways() {
        // `- [ ] done` hides its six marker bytes: display 0 is the line start, the rest shifts.
        let subs = [(0, 6, 0)];
        assert_eq!(
            (0..=8).map(|i| grid::shown(&subs, i)).collect::<Vec<_>>(),
            [0, 0, 0, 0, 0, 0, 0, 1, 2]
        );
        assert_eq!(
            (0..=2).map(|i| grid::source(&subs, i)).collect::<Vec<_>>(),
            [0, 7, 8]
        );
    }

    /// A note exercising every hidden kind, and the kinds that keep their source.
    fn note() -> &'static str {
        "# Title\n\
         \n\
         Hello **bold** and *italic*.\n\
         \n\
         - item one\n\
         - [ ] task open\n\
         - [x] task done\n\
         \n\
         1. first\n\
         \n\
         > quote here\n\
         \n\
         [our](https://example.com) link\n\
         \n\
         `code` bit\n\
         \n\
         | a | b |\n\
         |---|---|\n\
         | c | d |\n\
         \n\
         ```\n\
         fenced\n\
         ```\n\
         \n\
         ---"
    }

    /// The displayed text of the row starting at `start` (lead included), and whether it shows its source.
    fn displayed(editor: &Editor, start: usize) -> (String, bool) {
        let row = editor.rows.iter().find(|r| r.start == start).unwrap();
        let mut text = String::new();
        if let Some(l) = row.shaped.lead.as_ref()
            && let Some(glyph) = &l.line
        {
            text.push_str(&glyph.text);
            // A list item's marker is set off from its text; a heading's `# ` has its own space.
            if l.len == 0 {
                text.push(' ');
            }
        }
        if let Some(l) = row.shaped.line.as_ref() {
            text.push_str(&l.text);
        }
        (text, row.live)
    }

    #[gpui::test]
    fn a_fold_opening_under_the_caret_keeps_the_view(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        // Enough lines above and below the diagram to scroll in a test window.
        let fill = (0..40).map(|i| format!("line {i}\n")).collect::<String>();
        let text = format!("{fill}```mermaid\ngraph TD\nA-->B\nC-->D\n```\n{fill}");
        // Below the diagram, at the start of the line after its closing fence.
        let below = text.find("```\nline 0").unwrap() + 4;
        editor.update(cx, |e, cx| e.load(text.clone(), below, cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        // Scroll the diagram into view, a little below the top.
        let start = text.find("```mermaid").unwrap();
        editor.update(cx, |e, _| {
            let r = e.rows.iter().find(|r| r.start == start).unwrap();
            e.scroll_y = (r.y - px(60.)).max(px(0.));
        });
        let before = editor.read_with(cx, |e, _| e.scroll_y);
        assert!(f32::from(before) > 0., "scrolled");
        // Up, onto the closing fence: the diagram's lines open (they were one image), which pushes
        // the caret's line down by their height. The view stays where it was.
        editor.update(cx, |e, cx| e.go(Motion::Up, false, cx));
        draw(cx);
        let after = editor.read_with(cx, |e, _| e.scroll_y);
        assert!(
            (f32::from(after) - f32::from(before)).abs() < 2.,
            "view moved: {before:?} -> {after:?}"
        );
        // The caret is on a line of the diagram, and visible.
        let (caret, view) = editor.read_with(cx, |e, _| {
            let r = e.row_at(e.cursor()).unwrap();
            (e.rows[r].y + e.rows[r].pad, e.viewport.size.height)
        });
        assert!(caret >= after && caret - after < view, "caret in view");
    }

    #[gpui::test]
    fn arrows_land_on_a_folded_diagrams_body_lines(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        // 0 above, 1 blank, 2 fence, 3..5 body, 6 fence, 7 blank, 8 below.
        let text = "above\n\n```mermaid\ngraph TD\nA-->B\nC-->D\n```\n\nbelow\n";
        editor.update(cx, |e, cx| e.load(text.to_string(), 0, cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        let lines = starts(text);
        let line = |cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| {
                lines
                    .iter()
                    .position(|l| *l == e.line_range(e.cursor()).start)
                    .unwrap()
            })
        };
        let go = |cx: &mut gpui::VisualTestContext, m: Motion| {
            editor.update(cx, |e, cx| e.go(m, false, cx));
            draw(cx);
        };
        // Down into the folded diagram: its first body line, source showing — not the fence.
        go(cx, Motion::Down);
        assert_eq!(line(cx), 1);
        go(cx, Motion::Down);
        assert_eq!(line(cx), 3, "first body line");
        let whole = editor.read_with(cx, |e, _| {
            e.rows
                .iter()
                .find(|r| r.start == lines[3])
                .unwrap()
                .fold
                .whole()
        });
        assert!(!whole, "the source shows");
        // Then every source line in turn, fence and all, out the bottom.
        for want in [4, 5, 6, 7] {
            go(cx, Motion::Down);
            assert_eq!(line(cx), want);
        }
        // Up out of the folded diagram: its last body line first.
        go(cx, Motion::Down);
        assert_eq!(line(cx), 8);
        go(cx, Motion::Up);
        assert_eq!(line(cx), 7);
        go(cx, Motion::Up);
        assert_eq!(line(cx), 5, "last body line");
        for want in [4, 3, 2, 1, 0] {
            go(cx, Motion::Up);
            assert_eq!(line(cx), want);
        }
    }

    #[gpui::test]
    fn clicking_a_folded_formula_lands_on_the_clicked_line(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        // 0 above, 1 blank, 2 $$, 3..5 body, 6 $$, 7 blank, 8 below.
        let text = "above\n\n$$\nx^2\n+ y^2\n= z^2\n$$\n\nbelow\n";
        editor.update(cx, |e, cx| e.load(text.to_string(), 0, cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        let lines = starts(text);
        // A point in the drawn formula, `frac` of the way down its image.
        let spot = |cx: &mut gpui::VisualTestContext, frac: f32| {
            editor.read_with(cx, |e, _| {
                let row = e.rows.iter().find(|r| r.start == lines[6]).unwrap();
                let (_, s) = row.image.as_ref().expect("the formula is drawn");
                e.origin + point(e.width / 2., row.image_top() + s.height * frac)
            })
        };
        // The caret's line after clicking there.
        let clicked = |cx: &mut gpui::VisualTestContext, frac: f32| {
            // Back above the block, so it folds again before the click.
            editor.update(cx, |e, cx| e.place_cursor(0, cx));
            draw(cx);
            let at = spot(cx, frac);
            cx.simulate_click(at, gpui::Modifiers::none());
            cx.run_until_parked();
            draw(cx);
            editor.read_with(cx, |e, _| {
                lines
                    .iter()
                    .position(|l| *l == e.line_range(e.cursor()).start)
                    .unwrap()
            })
        };
        assert_eq!(clicked(cx, 0.85), 5, "low in the image: the last body line");
        assert_eq!(
            clicked(cx, 0.1),
            3,
            "high in the image: the first body line"
        );
        assert_eq!(clicked(cx, 0.5), 4, "midway: the middle body line");
    }

    #[gpui::test]
    fn inline_math_previews_under_the_live_line(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        let text = "Euler $e^{i\\pi}$ and $x^2$.\n\nplain".to_string();
        editor.update(cx, |e, cx| e.load(text.clone(), text.len(), cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        let strip = |cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| {
                let r = e.rows.iter().find(|r| r.start == 0).unwrap();
                (
                    r.inline.len(),
                    r.preview.len(),
                    r.preview_height(),
                    r.height,
                )
            })
        };
        // Off the caret: the formulas draw over their gaps, no strip.
        let (inline, preview, strip_h, _) = strip(cx);
        assert_eq!((inline, preview), (2, 0));
        assert_eq!(strip_h, px(0.));
        // On the line (a plain keyboard move): the source shows and both formulas preview under it.
        editor.update(cx, |e, cx| e.place_cursor(8, cx));
        draw(cx);
        let (inline, preview, strip_h, height) = strip(cx);
        assert_eq!(
            (inline, preview),
            (0, 2),
            "every formula of the line previews"
        );
        assert!(strip_h > px(0.), "the strip takes room: {strip_h:?}");
        // The previews sit side by side after the caption, inside the row.
        let xs = editor.read_with(cx, |e, _| {
            e.rows[0]
                .preview
                .iter()
                .map(|p| (p.at, p.size.width))
                .collect::<Vec<_>>()
        });
        assert!(
            xs[0].0 > 0 && xs[1].0 > xs[0].0 + f32::from(xs[0].1) as usize,
            "{xs:?}"
        );
        assert!(height > px(20.), "the line grew by the strip: {height:?}");
    }

    #[gpui::test]
    fn a_diagram_keeps_its_drawing_while_it_is_edited(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        // 0 fence, 1..3 body, 4 fence, 5 blank, 6 below.
        let text = "```mermaid\ngraph TD\nA-->B\nC-->D\n```\n\nbelow\n".to_string();
        editor.update(cx, |e, cx| e.load(text.clone(), text.len(), cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
        };
        draw(cx);
        cx.run_until_parked();
        draw(cx);
        let drawing = |cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| {
                let lines = starts(&e.content);
                let r = e.rows.iter().find(|r| r.start == lines[4]).unwrap();
                (r.image.is_some(), r.image_height())
            })
        };
        let (drawn, height) = drawing(cx);
        assert!(drawn && height > px(0.), "the diagram is drawn folded");
        // Step inside and type: the source changed and its new drawing is still being made, but
        // the last one stays under the source — the preview does not vanish mid-edit.
        let body_end = text.find("A-->B").unwrap() + 4;
        editor.update(cx, |e, cx| {
            e.place_cursor(body_end, cx);
            e.edit(body_end..body_end, "2", cx);
        });
        draw(cx);
        let (drawn, height) = drawing(cx);
        assert!(
            drawn && height > px(0.),
            "still drawn while editing: {height:?}"
        );
    }

    /// A live line with more formulas than its strip row holds wraps them onto further strip
    /// rows, each row inside the column, starting again at the caption's offset.
    #[gpui::test]
    fn a_live_lines_preview_strip_wraps_onto_further_rows(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        let mut text = r"$\frac{a}{b}+\gamma^2$ ".repeat(16);
        text.push_str("tail\n\nplain");
        editor.update(cx, |e, cx| e.load(text.clone(), text.len(), cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        // On the line: every formula previews, wrapping when the row fills.
        editor.update(cx, |e, cx| e.place_cursor(8, cx));
        draw(cx);
        let (preview, strip_h, width) = editor.read_with(cx, |e, _| {
            let r = e.rows.iter().find(|r| r.start == 0).unwrap();
            (
                r.preview
                    .iter()
                    .map(|p| (p.at, p.dy, p.size.width, p.size.height))
                    .collect::<Vec<_>>(),
                r.preview_height(),
                e.width,
            )
        });
        assert_eq!(preview.len(), 16, "every formula previews: {preview:?}");
        let rows: Vec<Pixels> = preview.iter().map(|p| p.1).collect();
        let mut distinct = rows.clone();
        distinct.dedup();
        assert!(
            distinct.len() >= 2,
            "the strip wrapped onto further rows: {preview:?}"
        );
        assert!(
            preview
                .iter()
                .all(|(at, _, w, _)| *at as f32 + f32::from(*w) <= f32::from(width) + 1.),
            "every row stays inside the column (width {width:?}): {preview:?}"
        );
        // A new row starts again at the first row's offset, and the strip took the rows' room.
        let first_at = preview[0].0;
        let second_row = preview.iter().find(|p| p.1 != px(0.)).unwrap();
        assert_eq!(second_row.0, first_at);
        let tallest = preview.iter().map(|p| p.3).max().unwrap();
        assert!(strip_h > tallest + IMAGE_GAP, "strip room {strip_h:?}");
    }

    /// An invalid intermediate formula keeps its last drawing while the caret is in the block;
    /// the error shows only once the caret leaves.
    #[gpui::test]
    fn an_edited_formula_keeps_its_drawing_until_the_caret_leaves(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        // 0 `$$`, 1 body, 2 `$$`, 3 blank, 4 below.
        let text = "$$\nx^2\n$$\n\nbelow\n".to_string();
        editor.update(cx, |e, cx| e.load(text.clone(), text.len(), cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        draw(cx);
        let state = |cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| {
                let lines = starts(&e.content);
                let r = e.rows.iter().find(|r| r.start == lines[2]).unwrap();
                (r.image.is_some(), e.unreadable())
            })
        };
        let (drawn, unreadable) = state(cx);
        assert!(
            drawn && unreadable.is_empty(),
            "the formula is drawn folded"
        );
        // Step inside and make the source invalid: the last drawing stays, no error yet.
        let body = text.find("x^2").unwrap();
        editor.update(cx, |e, cx| {
            e.place_cursor(body + 1, cx);
            e.edit(body..body + 3, r"\frac{1}{", cx);
        });
        draw(cx);
        let (drawn, unreadable) = state(cx);
        assert!(drawn, "the last drawing stays up while editing");
        assert!(
            unreadable.is_empty(),
            "no error while the caret is in the block: {unreadable:?}"
        );
        // The caret leaves (and the edited line is no longer revealed): the error shows.
        let below = editor.read_with(cx, |e, _| e.content.len());
        editor.update(cx, |e, cx| {
            e.revealed = None;
            e.place_cursor(below, cx);
        });
        draw(cx);
        let (drawn, unreadable) = state(cx);
        assert!(!drawn, "no drawing off the caret: {unreadable:?}");
        assert_eq!(unreadable, ["Unreadable formula"]);
    }

    /// Start of each line of `text`, in order.
    #[gpui::test]
    fn inline_math_shows_its_source_on_the_carets_line(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        let text = "Euler $e^{i\\pi}$ and **bold**.\n\nplain".to_string();
        editor.update(cx, |e, cx| e.load(text.clone(), text.len(), cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        let lines = starts(&text);
        let shown =
            |cx: &mut gpui::VisualTestContext| editor.read_with(cx, |e, _| displayed(e, lines[0]));
        let inline =
            |cx: &mut gpui::VisualTestContext| editor.read_with(cx, |e, _| e.rows[0].inline.len());
        // Off the caret the formula is drawn over its gap: the source is not in the line.
        let (off, live) = shown(cx);
        assert!(!live && !off.contains('$'), "off the caret: {off:?}");
        assert_eq!(inline(cx), 1, "drawn over its gap");
        // A plain keyboard move onto the line (no click, no edit) shows the source, char by char:
        // every byte of the line round-trips through its screen positions, the formula included.
        editor.update(cx, |e, cx| e.place_cursor(lines[0] + 8, cx));
        draw(cx);
        let (on, live) = shown(cx);
        assert!(!live, "the line's other markers stay rendered");
        assert!(on.contains("$e^{i\\pi}$"), "source shows: {on:?}");
        assert!(!on.contains("**"), "bold markers stay hidden: {on:?}");
        assert_eq!(inline(cx), 0, "nothing drawn over the source");
        // Every byte of the formula's source is addressable: the arrows step through it.
        let formula = text.find("$e^{i\\pi}$").unwrap();
        let roundtrip = editor.read_with(cx, |e, _| {
            (formula..formula + "$e^{i\\pi}$".len())
                .map(|i| e.index_at(e.point_of(i).unwrap()))
                .collect::<Vec<_>>()
        });
        assert_eq!(
            roundtrip,
            (formula..formula + "$e^{i\\pi}$".len()).collect::<Vec<_>>()
        );
        // Moving away hides it again.
        editor.update(cx, |e, cx| e.place_cursor(lines[2] + 1, cx));
        draw(cx);
        let (off, _) = shown(cx);
        assert!(!off.contains('$'), "off again: {off:?}");
        assert_eq!(inline(cx), 1);
    }

    /// Several cursors do not keep a formula live: only the main selection (and the revealed line)
    /// decides, as on iOS. Clearing the extra cursors (Escape) and moving then lays out exactly
    /// what a full layout would (the reuse comparison in `layout` asserts it on every frame).
    #[gpui::test]
    fn several_cursors_do_not_keep_a_formula_live(cx: &mut gpui::TestAppContext) {
        let text = "one $zz$ here\ntwo $zz$ there\nplain end\n".to_string();
        let (editor, cx) = laid_out(cx, &text);
        let lines = starts(&text);
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        let shown = |cx: &mut gpui::VisualTestContext, line: usize| {
            editor.read_with(cx, |e, _| displayed(e, lines[line]))
        };
        // Select the first `zz`, then its next occurrence: two cursors, one per line. (No line is
        // revealed: reached by keyboard, as Cmd+D is.)
        let first = text.find("zz").unwrap();
        editor.update(cx, |e, cx| {
            e.revealed = None;
            e.move_to(first, cx);
            e.select_to(first + 2, cx);
            e.select_next(cx);
        });
        draw(cx);
        assert_eq!(editor.read_with(cx, |e, _| e.cursors()), 2);
        // Only the main selection's line shows its source; the extra cursor's line folds.
        assert!(
            shown(cx, 1).0.contains("$zz$"),
            "main cursor's line: {:?}",
            shown(cx, 1)
        );
        assert!(
            !shown(cx, 0).0.contains('$'),
            "extra cursor's line folds: {:?}",
            shown(cx, 0)
        );
        // Escape back to one cursor, then a plain move: the reused layout must match a full one.
        editor.update(cx, |e, cx| {
            e.more.clear();
            cx.notify();
        });
        draw(cx);
        editor.update(cx, |e, cx| e.place_cursor(lines[2] + 1, cx));
        draw(cx);
        assert!(!shown(cx, 0).0.contains('$') && !shown(cx, 1).0.contains('$'));
    }

    #[gpui::test]
    fn a_blank_line_between_blocks_is_a_nine_pixel_gap(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        // Lines: 0 "First", 1 blank, 2 "Second", 3 and 4 blank, 5 "Third", 6 blank, 7 "## Head", 8 "Tail".
        let text = "First\n\nSecond\n\n\nThird\n\n## Head\nTail".to_string();
        editor.update(cx, |e, cx| e.load(text.clone(), 0, cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        let lines = starts(&text);
        let at = |l: usize| lines[l];
        let row = |cx: &mut gpui::VisualTestContext, l: usize| {
            editor.read_with(cx, |e, _| {
                let r = e.rows.iter().find(|r| r.start == at(l)).unwrap();
                (r.height, r.pad, r.collapsed)
            })
        };
        // The first blank line between two blocks is the 9 px gap; the next one keeps its full line.
        let (gap, _, collapsed) = row(cx, 1);
        assert!(
            collapsed && (f32::from(gap) - 9.).abs() < 0.01,
            "gap {gap:?}"
        );
        let (full, _, collapsed) = row(cx, 4);
        assert!(!collapsed && f32::from(full) > 15., "second blank {full:?}");
        // A title after a collapsed blank has its room less the 9 px of that line: 22 - 9.
        let (_, pad, _) = row(cx, 7);
        assert!((f32::from(pad) - 13.).abs() < 0.01, "title room {pad:?}");
        // A click in the collapsed row places the caret on that line, and the line opens.
        let spot = editor.read_with(cx, |e, _| {
            let r = e.rows.iter().find(|r| r.start == at(1)).unwrap();
            e.origin + point(px(0.), r.y + px(4.))
        });
        cx.simulate_click(spot, gpui::Modifiers::none());
        cx.run_until_parked();
        draw(cx);
        assert_eq!(editor.read_with(cx, |e, _| e.cursor()), at(1));
        let (open, _, collapsed) = row(cx, 1);
        assert!(!collapsed && f32::from(open) > 15., "caret line {open:?}");
        // Moved off it, the gap closes again.
        let spot = editor.read_with(cx, |e, _| e.point_of(at(2) + 2).unwrap());
        cx.simulate_click(spot, gpui::Modifiers::none());
        cx.run_until_parked();
        draw(cx);
        let (gap, _, collapsed) = row(cx, 1);
        assert!(
            collapsed && (f32::from(gap) - 9.).abs() < 0.01,
            "after moving off {gap:?}"
        );
    }

    /// A list right after a callout, with no blank line between, keeps its block gap: only the callout's
    /// own body lines follow its label with none.
    #[gpui::test]
    fn a_list_after_a_callout_keeps_its_gap(cx: &mut gpui::TestAppContext) {
        let text = "> [!NOTE]\n> note\n- bullet\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let pad = |cx: &mut gpui::VisualTestContext, l: usize| {
            editor.read_with(cx, |e, _| {
                e.rows.iter().find(|r| r.start == lines[l]).unwrap().pad
            })
        };
        // The body line of the callout stays under its label.
        assert!(
            f32::from(pad(cx, 1)).abs() < 0.01,
            "callout body {:?}",
            pad(cx, 1)
        );
        // The bullet is a block of its own: the gap, not touching the box.
        let gap = pad(cx, 2);
        assert!(
            (f32::from(gap) - f32::from(BLOCK_GAP)).abs() < 0.01,
            "bullet after callout {gap:?}"
        );
    }

    /// Selecting over blank lines draws them in full, and a selection that moves on over them keeps
    /// the layout of a full pass: select all, shift-click back up, then shift-click down again.
    #[gpui::test]
    fn a_selection_over_blank_lines_opens_and_closes_them(cx: &mut gpui::TestAppContext) {
        let text = "One\n\nTwo\n\nThree\n\nFour\n\nFive";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        let collapsed = |cx: &mut gpui::VisualTestContext, l: usize| {
            editor.read_with(cx, |e, _| {
                e.rows
                    .iter()
                    .find(|r| r.start == lines[l])
                    .unwrap()
                    .collapsed
            })
        };
        assert!(collapsed(cx, 1) && collapsed(cx, 3) && collapsed(cx, 5) && collapsed(cx, 7));
        // Select all: every blank line is inside the selection, so none is collapsed.
        editor.update(cx, |e, cx| {
            e.move_to(0, cx);
            e.select_to(text.len(), cx);
        });
        cx.run_until_parked();
        draw(cx);
        assert!(
            !collapsed(cx, 1) && !collapsed(cx, 3) && !collapsed(cx, 5) && !collapsed(cx, 7),
            "select all opens the blank lines"
        );
        // Shift-click on "Two" shrinks the selection: the blank line after "Two" closes again.
        editor.update(cx, |e, cx| e.move_to(0, cx));
        draw(cx);
        let spot = editor.read_with(cx, |e, _| e.point_of(lines[2]).unwrap());
        cx.simulate_click(spot, gpui::Modifiers::shift());
        cx.run_until_parked();
        draw(cx);
        assert!(!collapsed(cx, 1) && collapsed(cx, 3), "shift-click up");
        // A shift-click further down, from the start, extends over the blank lines of "Three" and "Four".
        editor.update(cx, |e, cx| e.move_to(0, cx));
        draw(cx);
        let spot = editor.read_with(cx, |e, _| e.point_of(lines[6]).unwrap());
        cx.simulate_click(spot, gpui::Modifiers::shift());
        cx.run_until_parked();
        draw(cx);
        assert!(
            !collapsed(cx, 1) && !collapsed(cx, 3) && !collapsed(cx, 5) && collapsed(cx, 7),
            "shift-click down"
        );
    }

    fn starts(text: &str) -> Vec<usize> {
        let mut out = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                out.push(i + 1);
            }
        }
        out
    }

    #[gpui::test]
    fn markers_hide_until_the_line_is_clicked_or_edited(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        let text = note().to_string();
        editor.update(cx, |e, cx| e.load(text.clone(), 0, cx));
        cx.run_until_parked();
        // A real frame: the editor lays itself out while painting.
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        // Nothing is live after a load: markers and link addresses hide; fences, bare
        // addresses and tables keep their source.
        let shown = |cx: &mut gpui::VisualTestContext, lines: &[usize]| {
            editor.read_with(cx, |e, _| {
                (0..lines.len())
                    .map(|l| displayed(e, lines[l]))
                    .collect::<Vec<_>>()
            })
        };
        let lines = starts(&text);
        let at = |line: usize| lines[line];
        let rows = shown(cx, &lines);
        // The cursor's line starts out live; every other line hides its markers.
        assert_eq!(rows[0], ("# Title".to_string(), true));
        assert_eq!(rows[2], ("Hello bold and italic.".to_string(), false));
        assert_eq!(rows[4], ("item one".to_string(), false));
        assert_eq!(rows[5], ("task open".to_string(), false));
        assert_eq!(rows[6], ("task done".to_string(), false));
        assert_eq!(rows[8], ("1. first".to_string(), false));
        assert_eq!(rows[10], ("quote here".to_string(), false));
        assert_eq!(rows[12], ("our link".to_string(), false));
        assert_eq!(rows[14], ("code bit".to_string(), false));
        // Tables keep their source in their cells (phase 3): no hidden bytes, drawn as a grid.
        for l in [16, 17, 18] {
            let (grid, subs) = editor.read_with(cx, |e, _| {
                let r = e.rows.iter().find(|r| r.start == at(l)).unwrap();
                (r.grid.is_some(), r.shaped.subs.len())
            });
            assert!(grid && subs == 0, "table line {l}");
        }
        assert_eq!(rows[20], ("```".to_string(), false));
        assert_eq!(rows[23], (String::new(), false));
        assert_eq!(rows[24], ("---".to_string(), false));
        // Clicking the bold line reveals it; the others keep hiding.
        let bold_middle = editor.read_with(cx, |e, _| e.point_of(at(2) + 8).unwrap());
        cx.simulate_click(bold_middle, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(editor.read_with(cx, |e, _| e.revealed), Some(at(2)));
        draw(cx);
        let rows = shown(cx, &lines);
        assert_eq!(rows[2], ("Hello **bold** and *italic*.".to_string(), true));
        assert_eq!(rows[0], ("Title".to_string(), false));
        assert_eq!(rows[4], ("item one".to_string(), false));
        // Clicking the link line reveals its address; the others keep hiding.
        let link_middle = editor.read_with(cx, |e, _| e.point_of(at(12) + 1).unwrap());
        cx.simulate_click(link_middle, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(editor.read_with(cx, |e, _| e.revealed), Some(at(12)));
        draw(cx);
        let rows = shown(cx, &lines);
        assert_eq!(
            rows[12],
            ("[our](https://example.com) link".to_string(), true)
        );
        assert_eq!(rows[2], ("Hello bold and italic.".to_string(), false));
        // Clicking back on the bold line hides the link address again.
        cx.simulate_click(bold_middle, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(editor.read_with(cx, |e, _| e.revealed), Some(at(2)));
        draw(cx);
        let rows = shown(cx, &lines);
        assert_eq!(rows[2], ("Hello **bold** and *italic*.".to_string(), true));
        assert_eq!(rows[12], ("our link".to_string(), false));
        // A plain keyboard move does not reveal: the cursor is on the title, still rendered.
        editor.update(cx, |e, cx| e.place_cursor(at(0) + 2, cx));
        draw(cx);
        let rows = shown(cx, &lines);
        assert_eq!(rows[0], ("Title".to_string(), false));
        assert_eq!(rows[2], ("Hello **bold** and *italic*.".to_string(), true));
        // Typing reveals the edited line.
        editor.update(cx, |e, cx| e.edit(at(0) + 7..at(0) + 7, "!", cx));
        draw(cx);
        let edited = editor.read_with(cx, |e, _| e.text().to_string());
        let lines = starts(&edited);
        let at = |line: usize| lines[line];
        let rows = shown(cx, &lines);
        assert_eq!(rows[0], ("# Title!".to_string(), true));
        assert_eq!(rows[2], ("Hello bold and italic.".to_string(), false));
        // Hit-testing works on text bytes: display and source round-trip on a hidden line.
        // (Bytes sharing the display position of an elision edge map to its start, as with `\|`.)
        let roundtrip = editor.read_with(cx, |e, _| {
            let row = e.rows.iter().find(|r| r.start == at(4)).unwrap();
            (3..row.len - 1)
                .map(|i| {
                    let p = e.point_of(at(4) + i).unwrap();
                    e.index_at(p)
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(
            roundtrip,
            (3..editor.read_with(cx, |e, _| e
                .rows
                .iter()
                .find(|r| r.start == at(4))
                .unwrap()
                .len
                - 1))
                .map(|i| at(4) + i)
                .collect::<Vec<_>>()
        );
        // The text itself never changes: clipboard and find read the source.
        editor.update(cx, |e, cx| {
            e.move_to(at(4), cx);
            e.select_to(
                at(4) + e.rows.iter().find(|r| r.start == at(4)).unwrap().len,
                cx,
            );
        });
        assert_eq!(
            editor.read_with(cx, |e, _| e.selected_text().to_string()),
            "- item one"
        );
        assert_eq!(editor.read_with(cx, |e, _| e.text().to_string()), edited);
    }

    /// A note with footnotes, for the test below.
    fn footed() -> &'static str {
        "See [^a] and [^a] again.\n\
         \n\
         | a | b |\n\
         |---|---|\n\
         | [^a] | x |\n\
         \n\
         But [^x] stays.\n\
         \n\
         [^a]: the note.\n"
    }

    #[gpui::test]
    fn footnote_markers_hide_and_ctrl_click_jumps(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        let text = footed().to_string();
        let at = |line: usize| starts(&text)[line];
        editor.update(cx, |e, cx| e.load(text.clone(), 0, cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        let shown = |cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| {
                (0..9).map(|l| displayed(e, at(l))).collect::<Vec<_>>()
            })
        };
        // The cursor's line starts out live: it shows its source.
        assert_eq!(shown(cx)[0], ("See [^a] and [^a] again.".to_string(), true));
        // Plain-clicking another line reveals it; the footnote line hides its markers.
        let plain = editor.read_with(cx, |e, _| e.point_of(at(6) + 2).unwrap());
        cx.simulate_click(plain, gpui::Modifiers::none());
        cx.run_until_parked();
        draw(cx);
        let rows = shown(cx);
        // Defined references hide their brackets off-live: each is its number, raised, over a gap.
        assert_eq!(rows[0], ("See \u{a0} and \u{a0} again.".to_string(), false));
        let numbers = editor.read_with(cx, |e, _| {
            let r = e.rows.iter().find(|r| r.start == at(0)).unwrap();
            r.shaped
                .foots
                .iter()
                .map(|f| f.number.clone())
                .collect::<Vec<_>>()
        });
        assert_eq!(numbers, ["1", "1"]);
        // An undefined reference stays literal, even revealed.
        assert_eq!(rows[6], ("But [^x] stays.".to_string(), true));
        // The definition shows its label where it is.
        assert_eq!(rows[8], ("a: the note.".to_string(), false));
        // Tables keep their source: no hidden bytes, drawn as a grid.
        for l in [2, 3, 4] {
            let (grid, subs) = editor.read_with(cx, |e, _| {
                let r = e.rows.iter().find(|r| r.start == at(l)).unwrap();
                (r.grid.is_some(), r.shaped.subs.len())
            });
            assert!(grid && subs == 0, "table line {l}");
        }
        // Ctrl+clicking a reference jumps to its definition, without revealing it.
        let held = editor.read_with(cx, |_, cx| gpui::Modifiers::secondary_key(cx));
        let first = text.find("[^a]").unwrap();
        let middle = editor.read_with(cx, |e, _| e.point_of(first + 2).unwrap());
        cx.simulate_click(middle, held);
        cx.run_until_parked();
        assert_eq!(editor.read_with(cx, |e, _| e.caret()), at(8));
        assert_eq!(editor.read_with(cx, |e, _| e.revealed), Some(at(6)));
        // Ctrl+clicking the definition's label cycles through its references, the table
        // cell included.
        let second = text[first + 1..].find("[^a]").unwrap() + first + 1;
        let third = text.find("| [^a]").unwrap() + 2;
        for want in [first, second, third, first] {
            draw(cx);
            let label = editor.read_with(cx, |e, _| e.point_of(at(8) + 2).unwrap());
            cx.simulate_click(label, held);
            cx.run_until_parked();
            assert_eq!(editor.read_with(cx, |e, _| e.caret()), want);
        }
        // Ctrl+clicking an undefined reference is a plain click: no jump.
        let missing = text.find("[^x]").unwrap() + 2;
        let spot = editor.read_with(cx, |e, _| e.point_of(missing).unwrap());
        cx.simulate_click(spot, held);
        cx.run_until_parked();
        assert_eq!(editor.read_with(cx, |e, _| e.caret()), missing);
        assert_eq!(editor.read_with(cx, |e, _| e.revealed), Some(at(6)));
        // The pointer turns into a hand over defined footnotes only, with Ctrl held.
        draw(cx);
        let hand_at = |at: usize| {
            let spot = editor.read_with(cx, |e, _| e.point_of(at).unwrap());
            editor.read_with(cx, |e, cx| e.hand_at(spot, held, cx))
        };
        assert_eq!(hand_at(first + 2), Some(CursorStyle::PointingHand));
        assert_eq!(hand_at(at(8) + 2), Some(CursorStyle::PointingHand));
        assert_eq!(hand_at(missing), None);
        assert_eq!(
            editor.read_with(cx, |e, cx| e.hand_at(
                e.point_of(first + 2).unwrap(),
                gpui::Modifiers::none(),
                cx
            )),
            None
        );
    }

    #[gpui::test]
    fn footnote_definitions_restyle_distant_references(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        let text = "See [^a] here.\n".to_string();
        editor.update(cx, |e, cx| e.load(text.clone(), 0, cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        let shown = || editor.read_with(cx, |e, _| displayed(e, 0).0);
        // Without a definition the reference stays literal.
        assert_eq!(shown(), "See [^a] here.".to_string());
        // Adding the definition restyles the distant reference: its brackets hide.
        editor.update(cx, |e, cx| {
            e.move_to(0, cx);
            e.edit(0..0, "[^a]: the note.\n\n", cx);
        });
        draw(cx);
        let edited = editor.read_with(cx, |e, _| e.text().to_string());
        assert_eq!(edited, "[^a]: the note.\n\nSee [^a] here.\n");
        let at = starts(&edited);
        assert_eq!(
            editor.read_with(cx, |e, _| displayed(e, at[2]).0),
            "See \u{a0} here.".to_string()
        );
    }

    #[gpui::test]
    fn marker_lines_are_drawn_smaller_and_the_lines_below_keep_their_place(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let body = theme.size;
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        let text = "a\n{--\nold\n--}\n{++\nnew\n++}\nb\n".to_string();
        let at = starts(&text);
        editor.update(cx, |e, cx| e.load(text.clone(), 0, cx));
        cx.run_until_parked();
        let draw = |cx: &mut gpui::VisualTestContext| {
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
        };
        draw(cx);
        // Height, line height and font size of the row that starts at `start`.
        let metrics = |cx: &mut gpui::VisualTestContext, start: usize| {
            editor.read_with(cx, |e, _| {
                let r = e.rows.iter().find(|r| r.start == start).unwrap();
                let font = r.shaped.line.as_ref().unwrap().font_size();
                (f32::from(r.height), f32::from(r.lh), f32::from(font))
            })
        };
        let (body_h, body_lh, body_font) = metrics(cx, at[0]);
        assert_eq!(body_font, body);
        assert_eq!(
            body_lh,
            (body * crate::ui::theme::type_scale::BODY_LEADING).round()
        );
        assert_eq!(body_h, body_lh);
        // A marker line is 0.8 of a body line, to a pixel of rounding.
        for line in [1, 3, 4, 6] {
            let (h, lh, font) = metrics(cx, at[line]);
            assert!(
                (font - body * 0.8).abs() < 0.01,
                "marker {line} font {font}"
            );
            assert!(
                (lh - body_lh * 0.8).abs() <= 1.0,
                "marker {line} line height {lh}"
            );
            // A marker line is a body block: its gap sits above the line, and it has no room of its own.
            assert_eq!(
                h,
                lh + f32::from(BLOCK_GAP),
                "marker {line} has no room of its own"
            );
        }
        // A changed text line is drawn at the body size.
        assert_eq!(metrics(cx, at[2]).2, body);
        // The caret goes onto a marker line, and the lines below sit at the sum of the rows above.
        editor.update(cx, |e, cx| e.move_to(at[1] + 2, cx));
        assert_eq!(editor.read_with(cx, |e, _| e.caret()), at[1] + 2);
        let rows = editor.read_with(cx, |e, _| {
            e.rows
                .iter()
                .map(|r| (f32::from(r.y), f32::from(r.height)))
                .collect::<Vec<_>>()
        });
        let mut above = 0.;
        for (k, (y, height)) in rows.iter().enumerate() {
            assert!(
                (y - above).abs() < 0.01,
                "row {k} starts at {y}, not {above}"
            );
            above += height;
        }
    }

    #[gpui::test]
    fn a_table_and_a_figure_inside_a_change_carry_its_wash(cx: &mut gpui::TestAppContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        let text = "{++\n| x | y |\n|---|---|\n| 1 | 2 |\n++}\n{--\n$$\nx^2\n$$\n--}\n| k |\n|---|\n| v |\n"
            .to_string();
        let at = starts(&text);
        editor.update(cx, |e, cx| e.load(text.clone(), 0, cx));
        cx.run_until_parked();
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
        // The pending state of the rows whose line starts in `from..to`.
        let pends = |cx: &mut gpui::VisualTestContext, from: usize, to: usize| {
            editor.read_with(cx, |e, _| {
                e.rows
                    .iter()
                    .filter(|r| (from..to).contains(&r.start))
                    .map(|r| r.pend)
                    .collect::<Vec<_>>()
            })
        };
        let added = pends(cx, at[1], at[4]);
        assert!(
            added.len() >= 3 && added.iter().all(|p| *p == Pend::Added),
            "{added:?}"
        );
        let removed = pends(cx, at[6], at[9]);
        assert!(
            removed.len() >= 3 && removed.iter().all(|p| *p == Pend::Removed),
            "{removed:?}"
        );
        let kept = pends(cx, at[10], text.len());
        assert!(
            kept.len() >= 3 && kept.iter().all(|p| *p == Pend::Plain),
            "{kept:?}"
        );
    }

    /// Lays out `text` in an editor, with its first line live (the cursor is there) and the
    /// others not: what the tests of list items look at.
    #[gpui::test]
    fn markers_show_on_no_line_in_read_and_every_line_in_source(cx: &mut gpui::TestAppContext) {
        let text = "# Title\n\nHello **bold**.\n\n- item\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = [0, text.find("Hello").unwrap(), text.find("- item").unwrap()];
        let shown = |cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| lines.map(|l| displayed(e, l).1))
        };
        // The editor: only the cursor's line, the first.
        assert_eq!(shown(cx), [true, false, false]);
        editor.update(cx, |e, cx| e.set_markers(Markers::None, cx));
        redraw(cx);
        assert_eq!(shown(cx), [false, false, false]);
        editor.update(cx, |e, cx| e.set_markers(Markers::All, cx));
        redraw(cx);
        assert_eq!(shown(cx), [true, true, true]);
        assert_eq!(
            editor.read_with(cx, |e, _| displayed(e, lines[1]).0),
            "Hello **bold**."
        );
    }

    fn laid_out<'a>(
        cx: &'a mut gpui::TestAppContext,
        text: &str,
    ) -> (gpui::Entity<Editor>, &'a mut gpui::VisualTestContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(theme, cx));
        editor.update(cx, |e, cx| e.load(text.to_string(), 0, cx));
        cx.run_until_parked();
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
        (editor, cx)
    }

    /// Lays out the editor again after a change of its switches.
    fn redraw(cx: &mut gpui::VisualTestContext) {
        cx.run_until_parked();
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
    }

    /// A block's word-wrap switch follows the block through an edit above it, goes when the note
    /// is loaded again, and the language picker closes when its fence changes.
    #[gpui::test]
    fn wrap_switches_and_the_language_picker_follow_their_block(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n\n```text\nshort\n```\n";
        let (editor, cx) = laid_out(cx, text);
        let open = text.find("```text").unwrap();
        editor.update(cx, |e, cx| e.toggle_wrap(open, false, cx));
        editor.update(cx, |e, cx| e.open_language(open, cx));
        editor.update(cx, |e, cx| e.splice(0..0, "More\n", cx));
        editor.read_with(cx, |e, _| {
            assert_eq!(e.wraps.get(&open), None);
            assert_eq!(e.wraps.get(&(open + 5)), Some(&true));
            assert!(e.lang.is_none(), "the picker closes on an edit");
        });
        editor.update(cx, |e, cx| e.load(text.to_string(), 0, cx));
        editor.read_with(cx, |e, _| assert!(e.wraps.is_empty()));
    }

    /// A code block's long line scrolls by default; its switch wraps it, and back.
    #[gpui::test]
    fn a_code_block_scrolls_or_wraps_by_its_switch(cx: &mut gpui::TestAppContext) {
        let long = "x".repeat(400);
        let text = format!("Intro\n\n```text\nshort\n{long}\n```\n");
        let (editor, cx) = laid_out(cx, &text);
        let open = text.find("```text").unwrap();
        let long_at = text.find(&long).unwrap();
        let short_at = text.find("short").unwrap();
        // (height of the long line, its width, width of the page)
        let state = |editor: &gpui::Entity<Editor>, cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| {
                let row = |start| e.rows.iter().find(|r| r.start == start).unwrap();
                (
                    row(long_at).height,
                    row(long_at).content_width(),
                    e.width,
                    row(short_at).height,
                )
            })
        };
        let (tall, wide, page, short) = state(&editor, cx);
        assert_eq!(tall, short, "scrolls: one line");
        assert!(wide > page, "scrolls: wider than the page");
        editor.update(cx, |e, cx| e.toggle_wrap(open, false, cx));
        redraw(cx);
        let (tall, wide, page, short) = state(&editor, cx);
        assert!(tall > short, "wraps: several lines");
        assert!(wide <= page + px(0.5), "wraps: inside the page");
        editor.update(cx, |e, cx| e.toggle_wrap(open, false, cx));
        redraw(cx);
        let (tall, _, _, short) = state(&editor, cx);
        assert_eq!(tall, short, "back to scrolling");
    }

    /// A table fits its page by default, cutting its words; its switch lets it scroll sideways.
    #[gpui::test]
    fn a_table_fits_or_scrolls_by_its_switch(cx: &mut gpui::TestAppContext) {
        let head: Vec<String> = (0..12).map(|k| format!("alpha_beta_gamma_{k}")).collect();
        let row: Vec<String> = (0..12).map(|k| format!("delta_epsilon_{k}")).collect();
        let text = format!(
            "Intro\n\n| {} |\n|{}\n| {} |\n",
            head.join(" | "),
            "---|".repeat(12),
            row.join(" | ")
        );
        let (editor, cx) = laid_out(cx, &text);
        let at = text.find('|').unwrap();
        // (frame width, room of the page, width of the table's text)
        let wide = |editor: &gpui::Entity<Editor>, cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| {
                let (range, frame) = e.tables.first().unwrap();
                assert_eq!(range.start, at);
                (frame.size.width, e.room, e.table_meta[0].wide)
            })
        };
        let (frame, page, _) = wide(&editor, cx);
        assert!(frame <= page + px(0.5), "fits: {frame:?} in {page:?}");
        editor.update(cx, |e, cx| e.toggle_wrap(at, true, cx));
        redraw(cx);
        let (_, page, text) = wide(&editor, cx);
        assert!(text > page, "scrolls: {text:?} wider than {page:?}");
    }

    /// The thumb of a table's bar drags the table sideways: a press on it, a move and a release scroll
    /// the table to where the pointer is, one pixel of pointer for the overflow's share of the bar's
    /// room, clamped to its overflow; a move after the release changes nothing.
    #[gpui::test]
    fn a_bar_thumb_drags_its_table_sideways(cx: &mut gpui::TestAppContext) {
        let cells: Vec<String> = (0..12).map(|k| format!("alpha_beta_gamma_{k}")).collect();
        let text = format!(
            "Intro\n\n| {} |\n|{}\n| {} |\n",
            cells.join(" | "),
            "---|".repeat(12),
            cells.join(" | ")
        );
        let (editor, cx) = laid_out(cx, &text);
        let at = text.find('|').unwrap();
        editor.update(cx, |e, cx| e.toggle_wrap(at, true, cx));
        redraw(cx);
        // The bar's grip, the room the thumb moves in, and the table's overflow.
        let (grip, room, overflow) = editor.read_with(cx, |e, _| {
            let bar = e
                .thumbs
                .iter()
                .find(|b| b.start == at)
                .expect("the table's bar");
            let room = bar.frame.size.width - bar.thumb.size.width;
            (Editor::grip(&bar.thumb).center(), room, bar.overflow)
        });
        let offset = |cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| e.table_x.get(&at).copied().unwrap_or_default())
        };
        assert_eq!(offset(cx), px(0.));
        cx.simulate_mouse_down(grip, gpui::MouseButton::Left, gpui::Modifiers::none());
        let pulled = grip + point(px(50.), px(0.));
        cx.simulate_mouse_move(pulled, gpui::MouseButton::Left, gpui::Modifiers::none());
        redraw(cx);
        let moved = offset(cx);
        let want = (px(50.) * (overflow / room)).min(overflow);
        assert!((moved - want).abs() < px(1.), "{moved:?} for {want:?}");
        // Past the end of the bar, the table stops at its overflow.
        // Moves reach the editor while the pointer is in it: its right edge stands for the far end.
        let (left, right) = editor.read_with(cx, |e, _| (e.viewport.left(), e.viewport.right()));
        let far = point(right - px(2.), grip.y);
        cx.simulate_mouse_move(far, gpui::MouseButton::Left, gpui::Modifiers::none());
        redraw(cx);
        assert_eq!(offset(cx), overflow);
        cx.simulate_mouse_up(far, gpui::MouseButton::Left, gpui::Modifiers::none());
        // Released: the pointer no longer moves the table.
        let back = point(left + px(2.), grip.y);
        cx.simulate_mouse_move(back, gpui::MouseButton::Left, gpui::Modifiers::none());
        redraw(cx);
        assert_eq!(offset(cx), overflow);
    }

    /// Every table and code block stays inside the text column, whatever the window, the zoom and
    /// the word-wrap switches: what does not fit scrolls inside the column, its bar in a room of its
    /// own under the last line, and the table's switch never covers its header's text.
    #[gpui::test]
    fn wide_blocks_stay_in_the_text_column(cx: &mut gpui::TestAppContext) {
        let ten: Vec<String> = (1..=10).map(|k| format!("Column {k}")).collect();
        let many: Vec<String> = (0..22).map(|k| format!("alpha_beta_gamma_{k}")).collect();
        let table = |cells: &[String]| {
            format!(
                "| {} |\n|{}\n| {} |\n",
                cells.join(" | "),
                "---|".repeat(cells.len()),
                cells.join(" | ")
            )
        };
        let url = "| Link | Note |\n|---|---|\n| https://example.com/a/very/long/path/that/goes/on/and/on/without/any/spaces/at/all/and/more/and/more | short |\n";
        let text = format!(
            "Intro\n\n{}\n{url}\n{}\n```text\n{}\n```\n\nEnd\n",
            table(&ten),
            table(&many),
            "x".repeat(300)
        );
        let (editor, cx) = laid_out(cx, &text);
        let starts: Vec<usize> = editor.read_with(cx, |e, _| {
            e.table_meta.iter().map(|m| m.range.start).collect()
        });
        assert_eq!(starts.len(), 3);
        for (width, zoom) in [
            (1400., 15.),
            (900., 15.),
            (500., 15.),
            (1400., 32.),
            (700., 11.),
        ] {
            cx.simulate_resize(size(px(width), px(900.)));
            editor.update(cx, |e, cx| {
                let theme = Theme {
                    size: zoom,
                    ..e.theme
                };
                e.set_theme(theme, cx)
            });
            for wrap in [true, false] {
                redraw(cx);
                editor.read_with(cx, |e, _| {
                    let (left, right) = (e.origin.x, e.origin.x + e.width);
                    let what = format!("window {width}, size {zoom}, wrap {wrap}");
                    assert_eq!(e.room, e.width, "{what}");
                    assert!(e.width <= px(width) - SIDE * 2. + px(0.5), "{what}");
                    assert!(
                        e.thumbs.len() >= 2,
                        "{what}: the wide table and the code scroll"
                    );
                    for (_, frame) in e.tables.iter().chain(&e.code_boxes) {
                        assert!(
                            frame.left() >= left - px(0.5) && frame.right() <= right + px(0.5),
                            "{what}: {frame:?} outside {left:?}..{right:?}"
                        );
                    }
                    for (meta, (_, frame)) in e.table_meta.iter().zip(&e.tables) {
                        let rows = &e.rows[meta.rows.clone()];
                        let head = rows[0].grid.as_ref().unwrap();
                        let last = rows.iter().rev().find_map(|r| r.grid.as_ref()).unwrap();
                        let scrolls = meta.wide > frame.size.width + px(0.5);
                        // The switch never covers the header's text: at the end of a table that fits,
                        // or of one scrolled to its end.
                        let switch = Editor::table_wrap_bounds(frame);
                        let end =
                            frame.left() + head.last_text_right() - (meta.wide - frame.size.width);
                        assert!(end <= switch.left(), "{what}: {end:?} under {switch:?}");
                        // A table that scrolls keeps room for its bar under its last line.
                        let bar = e.thumbs.iter().find(|b| b.frame == *frame).map(|b| b.thumb);
                        assert_eq!(bar.is_some(), scrolls, "{what}");
                        assert_eq!(last.scroll() > px(0.), scrolls, "{what}");
                        if let Some(bar) = bar {
                            assert!(
                                bar.top() >= frame.bottom() - last.scroll()
                                    && bar.bottom() <= frame.bottom(),
                                "{what}: {bar:?} in {frame:?}"
                            );
                        }
                    }
                    // The code block's bar sits under its last line of code.
                    let code = e.rows.iter().rfind(|r| r.kind == Kind::Code).unwrap();
                    let bottom = e.origin.y + code.y + code.height - code.gap;
                    for bar in e
                        .thumbs
                        .iter()
                        .filter(|b| e.code_boxes.iter().any(|(_, c)| *c == b.frame))
                    {
                        assert!(
                            bar.thumb.top() >= bottom,
                            "{what}: {:?} over the code ({bottom:?})",
                            bar.thumb
                        );
                    }
                });
                // Wrap off for every table, then back on.
                editor.update(cx, |e, cx| {
                    for at in &starts {
                        e.toggle_wrap(*at, true, cx);
                    }
                });
            }
        }
    }

    /// A block quote: every marker hides off the live line, each level draws its bar (10 px apart) and its
    /// content is laid out after the bars as its own kind (a bullet, a number, a heading, a lazy line in the quote).
    #[gpui::test]
    fn quote_levels_draw_bars_and_hide_their_markers(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n\n> > deep text\n>\n> - item\n> 1. one\n> # Head\n> para\nlazy\n\nafter\n\n> [!note]\n> - in alert";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let size = editor.read_with(cx, |e, _| e.theme.size);
        // The indent of one level beyond the first, as the layout computes it.
        let step = px(10. * (size / Prefs::SIZE));
        let row = |cx: &mut gpui::VisualTestContext, line: usize| {
            editor.read_with(cx, |e, _| {
                let r = e.rows.iter().find(|r| r.start == lines[line]).unwrap();
                (
                    r.kind,
                    r.bars(),
                    r.shaped
                        .lead
                        .as_ref()
                        .map(|l| (l.width, l.bullet.is_some())),
                    r.lh,
                )
            })
        };
        let shown = |cx: &mut gpui::VisualTestContext, line: usize| {
            editor.read_with(cx, |e, _| displayed(e, lines[line]))
        };
        // Two levels: two bars, and the text starts one step after the outer bar's place.
        let (kind, bars, lead, _) = row(cx, 2);
        assert_eq!((kind, bars), (Kind::Quote, 2));
        assert_eq!(lead.map(|(w, _)| w), Some(step));
        assert_eq!(shown(cx, 2), ("deep text".to_string(), false));
        // A bare `>` is a quote line with nothing in it: its bar stays, its marker hides.
        assert_eq!(row(cx, 3).1, 1);
        assert_eq!(shown(cx, 3), (String::new(), false));
        // Items and headings in a quote: a bullet is drawn, numbers and titles keep their text.
        let (_, bars, lead, _) = row(cx, 4);
        assert_eq!((bars, lead.map(|(_, bullet)| bullet)), (1, Some(true)));
        assert_eq!(shown(cx, 4), ("item".to_string(), false));
        assert_eq!(shown(cx, 5), ("1. one".to_string(), false));
        let (kind, bars, _, title) = row(cx, 6);
        assert_eq!(
            (kind, bars, shown(cx, 6)),
            (Kind::Quote, 1, ("Head".to_string(), false))
        );
        assert!(
            title > row(cx, 7).3,
            "a heading in a quote has the title's line height"
        );
        // A paragraph line after a quoted paragraph is lazy: it stays in the quote.
        assert_eq!(row(cx, 8).0, Kind::Quote);
        assert_eq!(
            (row(cx, 8).1, shown(cx, 8)),
            (1, ("lazy".to_string(), false))
        );
        // A blank line ends the quote; the list in the alert keeps its bullet.
        assert_eq!(row(cx, 9).0, Kind::Para);
        assert_eq!(row(cx, 9).1, 0);
        let (kind, bars, lead, _) = row(cx, 13);
        assert_eq!(
            (kind, bars, lead.map(|(_, bullet)| bullet)),
            (Kind::Quote, 1, Some(true))
        );
        assert_eq!(shown(cx, 13), ("in alert".to_string(), false));
        // The live line shows its source, markers and all, with its bars.
        editor.update(cx, |e, _| e.revealed = Some(lines[2]));
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
        assert_eq!(shown(cx, 2), ("> > deep text".to_string(), true));
        assert_eq!(row(cx, 2).1, 2);
    }

    /// A code block, a table and a formula inside a quote or an alert are laid out as at top level: the
    /// code is the quote's content and folds its fences off the caret, the table is a grid in the room
    /// the quote leaves, and the formula folds whole. The live line shows its markers.
    #[gpui::test]
    fn nested_blocks_are_laid_out_as_at_top_level(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n\n> ```rust\n> fn main() {}\n> ```\n\n> [!NOTE]\n> | a | b |\n> | --- | --- |\n> | 1 | 2 |\n\n> [!WARNING]\n> $$\n> a^2\n> $$\n\nafter";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        // Line 2 opens the quoted block, 3 is its code, 4 closes it; 6 to 9 are an alert and its table;
        // 11 to 14 an alert and its formula.
        let row = |cx: &mut gpui::VisualTestContext, line: usize| {
            editor.read_with(cx, |e, _| {
                let r = e.rows.iter().find(|r| r.start == lines[line]).unwrap();
                (
                    r.kind,
                    r.inner,
                    r.fold.clone(),
                    r.grid.is_some(),
                    r.inset,
                    r.opens,
                )
            })
        };
        let shown = |cx: &mut gpui::VisualTestContext, line: usize| {
            editor.read_with(cx, |e, _| displayed(e, lines[line]))
        };
        // The opening fence: a quoted fence, folded to its chip; the code is the quote's content.
        let (kind, inner, fold, _, inset, opens) = row(cx, 2);
        assert_eq!((kind, inner, opens), (Kind::Quote, Kind::Fence, true));
        assert!(fold.edges(), "the fence folds off the caret: {fold:?}");
        assert_eq!(inset, px(0.), "a plain quote's content starts at its bar");
        let (kind, inner, _, _, _, _) = row(cx, 3);
        assert_eq!((kind, inner), (Kind::Quote, Kind::Code));
        assert_eq!(shown(cx, 3), ("fn main() {}".to_string(), false));
        let (kind, inner, fold, _, _, opens) = row(cx, 4);
        assert_eq!((kind, inner, opens), (Kind::Quote, Kind::Fence, false));
        assert!(fold.edges());
        // The code block is a block of the layout, as at top level: its lines are one frame.
        editor.read_with(cx, |e, _| {
            assert!(
                e.code_meta
                    .iter()
                    .any(|m| m.range == (lines[3]..lines[3] + "> fn main() {}".len()))
            );
        });
        // The alert's table: a grid, in the room the alert's box leaves (its inset is the box's padding).
        let (kind, inner, _, grid, inset, _) = row(cx, 7);
        assert_eq!((kind, inner), (Kind::Quote, Kind::Table));
        assert!(
            grid && inset > px(0.),
            "the table is a grid inside the alert"
        );
        for line in 8..=9 {
            assert!(row(cx, line).3, "line {line} of the table is a grid row");
        }
        editor.read_with(cx, |e, _| {
            assert_eq!(e.tables.len(), 1, "one table frame, inside the alert");
            assert!(
                e.tables[0].1.left() > e.origin.x,
                "its frame starts at the alert's inset"
            );
        });
        // The alert's formula: its `$$` lines fold whole, and the body is a paragraph of the quote.
        let (kind, inner, fold, _, _, _) = row(cx, 12);
        assert_eq!((kind, inner), (Kind::Quote, Kind::Para));
        assert!(fold.whole(), "a formula folds to its figure: {fold:?}");
        assert!(row(cx, 14).2.whole());
        // The live line shows its source, the quote's markers too.
        editor.update(cx, |e, _| e.revealed = Some(lines[3]));
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
        assert_eq!(shown(cx, 3), ("> fn main() {}".to_string(), true));
    }

    /// Each item's hidden prefix, its lead's source bytes (none: decorative), its glyph, its bullet's
    /// shape, its box (its `[` and whether it is checked) and its width: the text starts there.
    #[gpui::test]
    fn list_items_draw_their_markers(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n- a\n  - b\n7. c\n10. d\n1) e\n- [ ] f\n- [x] g\n1. [ ] h\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let em = px(editor.read_with(cx, |e, _| e.theme.size));
        let items = editor.read_with(cx, |e, _| {
            lines[1..9]
                .iter()
                .map(|&start| {
                    let row = e.rows.iter().find(|r| r.start == start).unwrap();
                    let lead = row.shaped.lead.as_ref().unwrap_or_else(|| {
                        panic!(
                            "row at {start}: kind {:?}, live {}, skip {}, len {}",
                            row.kind, row.live, row.shaped.skip, row.len
                        )
                    });
                    (
                        row.shaped.skip,
                        lead.len,
                        lead.line.as_ref().map(|l| l.text.to_string()),
                        lead.bullet.as_ref().map(|(shape, _)| *shape),
                        lead.check.as_ref().map(|c| (c.at, c.done)),
                        lead.width,
                    )
                })
                .collect::<Vec<_>>()
        });
        let glyph = |s: &str| Some(s.to_string());
        // Bullets are shapes that change with the depth: a disc, a ring, then a square. The text
        // starts at LIST_STEP em (24 px) per level (two spaces of indent is one level).
        assert_eq!(
            items[0],
            (2, 0, None, Some(Bullet::Disc), None, em * LIST_STEP)
        );
        assert_eq!(
            items[1],
            (4, 0, None, Some(Bullet::Ring), None, em * LIST_STEP * 2.)
        );
        // A number keeps its delimiter, and fits its gutter.
        assert_eq!(
            (items[2].0, items[2].1, items[2].2.clone()),
            (3, 0, glyph("7."))
        );
        // Its text starts at the gutter, or a little past it when the number is wider than the room.
        assert!(items[2].5 >= em * LIST_STEP && items[2].5 < em * LIST_STEP + px(2.));
        assert_eq!(items[3].0, 4);
        assert_eq!(items[3].2, glyph("10."));
        assert!(items[3].5 >= em * LIST_STEP);
        assert_eq!(items[4].0, 3);
        assert_eq!(items[4].2, glyph("1)"));
        // A task's box is painted in place of a bullet; the box holds the `[` of its source.
        // Its text starts at the gutter, a half pixel past it: the box and its gap are wider by that.
        assert_eq!(items[5].0, 6);
        assert_eq!(items[5].4, Some((2, false)));
        assert_eq!(items[6].0, 6);
        assert_eq!(items[6].4, Some((2, true)));
        assert!(items[5].5 >= em * LIST_STEP && items[5].5 < em * LIST_STEP + px(2.));
        assert!(items[6].5 >= em * LIST_STEP && items[6].5 < em * LIST_STEP + px(2.));
        // An ordered task: a number, then its box. The number is too wide for the gutter, which grows.
        assert_eq!(items[7].0, 7);
        assert_eq!(items[7].2, glyph("1."));
        assert_eq!(items[7].4, Some((3, false)));
        assert!(items[7].5 > em * LIST_STEP);
    }

    /// Ordered items count in roman numerals one level down and in letters below, from the source
    /// number; the source itself stays, and the live line shows it.
    #[gpui::test]
    fn nested_ordered_items_count_in_roman_and_letters(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n3. a\n   3. b\n      3) c\n- x\n  3. d\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let labels = editor.read_with(cx, |e, _| {
            [1, 2, 3, 5]
                .iter()
                .map(|&i| {
                    let row = e.rows.iter().find(|r| r.start == lines[i]).unwrap();
                    row.shaped
                        .lead
                        .as_ref()
                        .unwrap()
                        .line
                        .as_ref()
                        .unwrap()
                        .text
                        .to_string()
                })
                .collect::<Vec<_>>()
        });
        // Depth 0 is decimal, depth 1 roman (also under a bullet), depth 2 letters.
        assert_eq!(labels, ["3.", "iii.", "c)", "iii."]);
    }

    /// A line indented under an item is its continuation: its indent is hidden and its text starts
    /// at the text of the item, at the depth of that item.
    #[gpui::test]
    fn a_continuation_hangs_at_its_item_text(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n- a\n  more of a\n  - b\n      more of b\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let (under_a, under_b) = editor.read_with(cx, |e, _| {
            let row = |i: usize| e.rows.iter().find(|r| r.start == lines[i]).unwrap();
            let a = row(2);
            let b = row(4);
            let lead_a = a.shaped.lead.as_ref().unwrap();
            let lead_b = b.shaped.lead.as_ref().unwrap();
            assert_eq!((lead_a.len, lead_a.line.is_none()), (0, true));
            assert_eq!(a.shaped.skip, 2, "the indent is hidden");
            (
                (
                    lead_a.width,
                    a.live,
                    a.shaped.line.as_ref().map(|l| l.text.to_string()),
                ),
                (lead_b.width, b.shaped.skip),
            )
        });
        let em = px(editor.read_with(cx, |e, _| e.theme.size));
        // The text of `- a` starts at LIST_STEP em; of `  - b`, one level further, at twice that.
        assert_eq!(under_a.0, em * LIST_STEP);
        assert_eq!(under_a.2.as_deref(), Some("more of a"));
        assert_eq!(under_b.0, em * LIST_STEP * 2.);
        assert_eq!(under_b.1, 6);
    }

    /// An ordered task keeps its number where the numbers of its depth are (right-aligned before the
    /// gap); its box and its text follow. The plain items keep their text at the gutter.
    #[gpui::test]
    fn an_ordered_task_keeps_its_number_in_the_gutter(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n1. plain\n1. [ ] task\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let (plain, task) = editor.read_with(cx, |e, _| {
            let lead = |start: usize| {
                let row = e.rows.iter().find(|r| r.start == start).unwrap();
                let lead = row.shaped.lead.as_ref().unwrap();
                (
                    lead.dx,
                    lead.width,
                    lead.check.as_ref().map(|c| c.x.clone()),
                )
            };
            (lead(lines[1]), lead(lines[2]))
        });
        let em = px(editor.read_with(cx, |e, _| e.theme.size));
        let (gutter, gap) = (em * LIST_STEP, em * 0.5);
        // The plain item: its text at the gutter, its number right-aligned before the gap. A number
        // too wide for the room before the gap pushes its text a little past the gutter.
        assert!(
            plain.1 >= gutter && plain.1 < gutter + px(2.),
            "text at {:?}",
            plain.1
        );
        // The same number, in the same place.
        assert_eq!(task.0, plain.0);
        // The box is after the number, and the text after the box.
        let plain_right = plain.1 - gap;
        let check = task.2.clone().expect("a box");
        assert!(check.start > plain_right, "box {check:?} under the number");
        assert!(task.1 > check.end, "text {:?} before its box", task.1);
    }

    /// Off the caret, a code block shows its chip and its code: its fence lines draw nothing, the closing
    /// one takes no line of its own. The caret in the block brings the fences back.
    #[gpui::test]
    fn a_code_block_folds_its_fences_off_the_caret(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n\n```rust\nfn x() {}\n```\n\nOutro\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let row = |e: &Editor, start: usize| {
            let r = e.rows.iter().find(|r| r.start == start).unwrap();
            (r.src_hidden(), r.height, r.lh)
        };
        editor.read_with(cx, |e, _| {
            let (open, code, close) = (row(e, lines[2]), row(e, lines[3]), row(e, lines[4]));
            assert!(open.0 && close.0, "fences hidden off the caret");
            assert!(!code.0, "the code shows");
            assert!(
                close.1 < close.2,
                "the closing fence takes no line: {:?}",
                close.1
            );
        });
        editor.update(cx, |e, cx| e.move_to(lines[3], cx));
        cx.run_until_parked();
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
        editor.read_with(cx, |e, _| {
            let (open, close) = (row(e, lines[2]), row(e, lines[4]));
            assert!(
                !open.0 && !close.0,
                "the caret in the block shows its fences"
            );
        });
    }

    /// Off the caret, a formula keeps its view alone: its `$$` lines and its source draw nothing.
    #[gpui::test]
    fn a_formula_folds_its_source_off_the_caret(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n\n$$\nx^2\n$$\n\nOutro\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let hidden = |e: &Editor| {
            [lines[2], lines[3], lines[4]].map(|start| {
                e.rows
                    .iter()
                    .find(|r| r.start == start)
                    .unwrap()
                    .src_hidden()
            })
        };
        editor.read_with(cx, |e, _| assert_eq!(hidden(e), [true; 3]));
        editor.update(cx, |e, cx| e.move_to(lines[3], cx));
        cx.run_until_parked();
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
        editor.read_with(cx, |e, _| assert_eq!(hidden(e), [false; 3]));
    }

    /// An edit above a formula moves its fold span with it: the reused lines keep the span a full layout gives.
    #[gpui::test]
    fn a_formula_fold_moves_with_an_edit_above_it(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n\nUn.\n\nDeux.\n\nTrois.\n\n$$\nx^2\n$$\n\nOutro\n";
        let (editor, cx) = laid_out(cx, text);
        let (_, reused, _) = editor.read_with(cx, |e, _| e.layouts());
        editor.update(cx, |e, cx| e.edit(5..5, "abc", cx));
        cx.run_until_parked();
        redraw(cx);
        // Far from the edit, the formula's lines are reused, shifted by the three bytes typed.
        let (_, reused2, _) = editor.read_with(cx, |e, _| e.layouts());
        assert_eq!(reused2, reused + 1, "the formula is reused");
        let edited = "Introabc\n\nUn.\n\nDeux.\n\nTrois.\n\n$$\nx^2\n$$\n\nOutro\n";
        let span = (
            edited.find("$$").unwrap(),
            edited.find("\n\nOutro").unwrap(),
        );
        editor.read_with(cx, |e, _| {
            let folds: Vec<&Fold> = e
                .rows
                .iter()
                .map(|r| &r.fold)
                .filter(|f| f.whole())
                .collect();
            assert_eq!(folds.len(), 3, "the formula's three lines: {folds:?}");
            for fold in folds {
                assert_eq!(fold.span(), Some(&(span.0..span.1)), "stale span: {fold:?}");
            }
        });
    }

    /// Off the caret, a line that is only a picture draws the picture alone: its source is hidden and its text
    /// line takes no height. On the caret, the source shows again above the picture's box.
    #[gpui::test]
    fn a_picture_alone_draws_only_the_picture_off_the_caret(cx: &mut gpui::TestAppContext) {
        // Not found in the note's folder: its box is drawn in place of the picture.
        let text = "Intro\n\n![Vue du lac](lac.png)\n\nOutro\n";
        let (editor, cx) = laid_out(cx, text);
        let line = starts(text)[2];
        // (text shown, height of the text line)
        let state = |e: &Editor| {
            let r = e.rows.iter().find(|r| r.start == line).unwrap();
            (displayed(e, line).0, r.height - r.image_height() - r.gap)
        };
        editor.read_with(cx, |e, _| {
            assert_eq!(state(e), (String::new(), px(0.)));
        });
        editor.update(cx, |e, cx| {
            e.revealed = Some(line);
            e.move_to(line + 2, cx);
        });
        cx.run_until_parked();
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
        editor.read_with(cx, |e, _| {
            let (shown, height) = state(e);
            assert_eq!(shown, "![Vue du lac](lac.png)");
            assert!(height > px(0.), "{height:?}");
        });
    }

    /// Off the caret, every inline formula of a line hides its source, and is drawn over the gap
    /// it leaves in the sentence; on the caret, the source shows, nothing draws over it, and the
    /// formulas preview in the strip under the line.
    #[gpui::test]
    fn inline_formulas_fold_their_source_and_draw_in_the_line(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n\nSoit $x^2$ et $E = mc^2$ ici.\n\nOutro\n";
        let (editor, cx) = laid_out(cx, text);
        let line = starts(text)[2];
        // (formulas, cut spans, figures drawn in the line)
        let state = |e: &Editor| {
            let r = e.rows.iter().find(|r| r.start == line).unwrap();
            (r.shaped.formulas.len(), r.shaped.subs.len(), r.inline.len())
        };
        editor.read_with(cx, |e, _| {
            let (formulas, cut, drawn) = state(e);
            assert_eq!(
                (formulas, cut, drawn),
                (2, 2, 2),
                "both formulas, their sources cut"
            );
            let r = e.rows.iter().find(|r| r.start == line).unwrap();
            assert!(r.image.is_none(), "no figure under the line");
            assert!(r.inline.iter().all(|i| f32::from(i.size.height) > 0.));
        });
        // Typing or clicking on the line reveals it (a plain cursor move does not).
        editor.update(cx, |e, cx| {
            e.revealed = Some(line);
            e.move_to(line + 2, cx);
        });
        cx.run_until_parked();
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
        editor.read_with(cx, |e, _| {
            assert_eq!(
                state(e),
                (2, 0, 0),
                "the caret's line shows its source; its formulas are kept for the preview strip"
            );
            let r = e.rows.iter().find(|r| r.start == line).unwrap();
            assert_eq!(r.preview.len(), 2, "both formulas preview under the line");
        });
    }

    /// The cells of a table hide their markers off the caret's row, as the body lines do; the row
    /// under the caret shows its source.
    #[gpui::test]
    fn table_cells_hide_their_markers_off_the_caret_row(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n\n| a | b | c |\n| --- | --- | --- |\n| **bold** | `code` | [x](https://e.org) |\n";
        let (editor, cx) = laid_out(cx, text);
        let row = starts(text)[4];
        let cells = |cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| {
                let r = e.rows.iter().find(|r| r.start == row).unwrap();
                r.grid
                    .as_ref()
                    .unwrap()
                    .cells
                    .iter()
                    .map(|c| c.shown())
                    .collect::<Vec<_>>()
            })
        };
        // The caret is on the first line: the table's markers are hidden.
        assert_eq!(cells(cx), ["bold", "code", "x"]);
        editor.update(cx, |e, cx| e.move_to(row + 3, cx));
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
        assert_eq!(cells(cx), ["**bold**", "`code`", "[x](https://e.org)"]);
    }

    /// A click on the drawn box of a task checks it. A click on the rest of the marker puts the
    /// caret at the start of the item's text, not at the line's start.
    #[gpui::test]
    fn a_drawn_box_checks_its_task(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n- [ ] f\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let (box_click, marker_click, start) = editor.read_with(cx, |e, _| {
            let row = e.rows.iter().find(|r| r.start == lines[1]).unwrap();
            let lead = row.shaped.lead.as_ref().unwrap();
            let check = lead.check.as_ref().unwrap();
            let origin = e.point_of(row.start).unwrap();
            // The text starts `lead.width` right of the line's start: the box is left of it.
            let left = origin.x - lead.width;
            let y = origin.y;
            (
                point(left + (check.x.start + check.x.end) / 2., y),
                // Between the box and the text: the rest of the marker.
                point(left + check.x.end + px(3.), y),
                row.start,
            )
        });
        // The box first: a click on it does not reveal the line, so its box is still drawn.
        cx.simulate_click(box_click, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            editor.read_with(cx, |e, _| e.text().to_string()),
            "Intro\n- [x] f\n"
        );
        cx.simulate_click(marker_click, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            editor.read_with(cx, |e, _| e.text().to_string()),
            "Intro\n- [x] f\n"
        );
        assert_eq!(
            editor.read_with(cx, |e, _| e.cursor()),
            start + 6,
            "after the marker, at the item's text"
        );
    }

    /// Hovering a task shows its block handle, which must not cover the drawn box: a click on the
    /// box after the hover still checks the task (it is not taken for a grip drag).
    #[gpui::test]
    fn a_drawn_box_checks_a_hovered_task(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n- [ ] f\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let (box_at, text_at) = editor.read_with(cx, |e, _| {
            let row = e.rows.iter().find(|r| r.start == lines[1]).unwrap();
            let lead = row.shaped.lead.as_ref().unwrap();
            let check = lead.check.as_ref().unwrap();
            // The point of the line's start is the text's start: the box is left of it.
            let text = e.point_of(row.start).unwrap();
            let y = text.y;
            (
                point(text.x - lead.width + (check.x.start + check.x.end) / 2., y),
                point(text.x + px(4.), y),
            )
        });
        editor.update(cx, |e, cx| e.aim_block(text_at, cx));
        cx.run_until_parked();
        let grip = editor.read_with(cx, |e, _| e.handle_bounds().map(|(grip, _)| grip));
        let grip = grip.expect("hovering the task shows its handle");
        assert!(
            !grip.contains(&box_at),
            "the handle does not cover the drawn box"
        );
        cx.simulate_click(box_at, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            editor.read_with(cx, |e, _| e.text().to_string()),
            "Intro\n- [x] f\n"
        );
    }

    /// Shift- and Alt-click on a task's box extend a selection and add a cursor: they do not check the task.
    #[gpui::test]
    fn shift_and_alt_clicks_on_a_box_leave_the_task_alone(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n- [ ] f\n";
        let (editor, cx) = laid_out(cx, text);
        let lines = starts(text);
        let box_at = editor.read_with(cx, |e, _| {
            let row = e.rows.iter().find(|r| r.start == lines[1]).unwrap();
            let lead = row.shaped.lead.as_ref().unwrap();
            let check = lead.check.as_ref().unwrap();
            let text = e.point_of(row.start).unwrap();
            point(
                text.x - lead.width + (check.x.start + check.x.end) / 2.,
                text.y,
            )
        });
        // Alt-click adds a cursor on the box's line, and leaves the box as it is.
        cx.simulate_click(box_at, gpui::Modifiers::alt());
        cx.run_until_parked();
        assert_eq!(
            editor.read_with(cx, |e, _| e.text().to_string()),
            text,
            "alt-click leaves the box"
        );
        assert!(
            editor.read_with(cx, |e, _| e.cursors() > 1),
            "alt-click adds a cursor"
        );
        // Shift-click extends the selection to the box, and leaves the box as it is.
        editor.update(cx, |e, cx| e.move_to(0, cx));
        cx.run_until_parked();
        cx.simulate_click(box_at, gpui::Modifiers::shift());
        cx.run_until_parked();
        assert_eq!(
            editor.read_with(cx, |e, _| e.text().to_string()),
            text,
            "shift-click leaves the box"
        );
        assert!(
            editor.read_with(cx, |e, _| e.sel.start < e.sel.end),
            "shift-click extends the selection"
        );
    }

    /// An item's depth comes from the items above it: indenting the one above moves the item
    /// below it to the top level, and its bullet changes, though its own line is not edited.
    #[gpui::test]
    fn an_item_follows_the_indent_of_the_items_above(cx: &mut gpui::TestAppContext) {
        let text = "Intro\n- a\n  - b\n";
        let (editor, cx) = laid_out(cx, text);
        // The bullet shape of the item starting at `start`.
        let shape = |cx: &mut gpui::VisualTestContext, start: usize| {
            editor.read_with(cx, |e, _| {
                let row = e.rows.iter().find(|r| r.start == start).unwrap();
                row.shaped.lead.as_ref().unwrap().bullet.as_ref().unwrap().0
            })
        };
        let first_item = starts(text)[1];
        assert_eq!(shape(cx, starts(text)[2]), Bullet::Ring);
        editor.update(cx, |e, cx| e.edit(first_item..first_item, "  ", cx));
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
        let edited = editor.read_with(cx, |e, _| e.text().to_string());
        assert_eq!(shape(cx, starts(&edited)[2]), Bullet::Disc);
    }

    /// The second visual line of a long item starts where its text starts, under the first.
    #[gpui::test]
    fn a_wrapped_item_hangs_under_its_text(cx: &mut gpui::TestAppContext) {
        let text = format!("Intro\n- {}\n", "word ".repeat(150));
        let (editor, cx) = laid_out(cx, &text);
        let start = starts(&text)[1];
        let (width, second, under) = editor.read_with(cx, |e, _| {
            let row = e.rows.iter().find(|r| r.start == start).unwrap();
            let lead = row.shaped.lead.as_ref().unwrap();
            let second = (row.shaped.skip..row.len)
                .find(|&i| row.pos(i).y >= row.lh)
                .expect("the item wraps");
            // A point just right of the text's edge, on the second line: the text there starts
            // at the edge of the text, not of the line (gpui reports a wrap byte at the end above).
            let under = row.index_at(point(lead.width + px(1.), row.lh * 1.5));
            (lead.width, second, under)
        });
        assert!(
            under <= second,
            "the second line is not under the text: {under} after {second}, text at {width:?}"
        );
    }

    /// The kind of the line starting at `start`, as the layout has it.
    fn kind_at(
        editor: &gpui::Entity<Editor>,
        cx: &mut gpui::VisualTestContext,
        start: usize,
    ) -> Kind {
        editor.read_with(cx, |e, _| {
            e.rows.iter().find(|r| r.start == start).unwrap().kind
        })
    }

    /// A display formula elsewhere in the note does not lay the whole note out again: a keystroke in a
    /// paragraph beside it is laid out from its own lines.
    #[gpui::test]
    fn typing_beside_a_formula_is_laid_out_incrementally(cx: &mut gpui::TestAppContext) {
        let text = "# Titre\n\nUn paragraphe.\n\n$$\na^2 + b^2 = c^2\n$$\n\nFin.\n";
        let (editor, cx) = laid_out(cx, text);
        let (full, reused, _) = editor.read_with(cx, |e, _| e.layouts());
        let end = text.find("paragraphe.").unwrap() + "paragraphe.".len();
        editor.update(cx, |e, cx| e.edit(end..end, "x", cx));
        redraw(cx);
        editor.update(cx, |e, cx| e.edit(end + 1..end + 1, "y", cx));
        redraw(cx);
        let (full2, reused2, _) = editor.read_with(cx, |e, _| e.layouts());
        assert_eq!(full2, full, "the formula forced a full layout");
        assert_eq!(reused2, reused + 2, "two reused layouts");
    }

    /// The `$$` typed above a formula opens a block of its own, and the note is laid out in full.
    #[gpui::test]
    fn typing_a_formula_opener_lays_the_note_out_in_full(cx: &mut gpui::TestAppContext) {
        let text = "Un paragraphe.\n\nSuite.\n\n$$\na^2 + b^2 = c^2\n$$\n";
        let (editor, cx) = laid_out(cx, text);
        let (full, _, _) = editor.read_with(cx, |e, _| e.layouts());
        let at = text.find("Suite.").unwrap();
        editor.update(cx, |e, cx| e.edit(at..at, "$$\n", cx));
        redraw(cx);
        let (full2, _, _) = editor.read_with(cx, |e, _| e.layouts());
        assert!(
            full2 > full,
            "the typed `$$` changes the blocks after it: {full} then {full2}"
        );
    }

    /// Removing the closing `$$` of a formula lays the note out in full: the opener left alone is no
    /// longer a formula.
    #[gpui::test]
    fn removing_a_formula_closer_lays_the_note_out_in_full(cx: &mut gpui::TestAppContext) {
        let text = "Un paragraphe.\n\n$$\na^2 + b^2 = c^2\n$$\n\nFin.\n";
        let (editor, cx) = laid_out(cx, text);
        let (full, _, _) = editor.read_with(cx, |e, _| e.layouts());
        let closer = text.rfind("$$").unwrap();
        editor.update(cx, |e, cx| e.edit(closer..closer + 3, "", cx));
        redraw(cx);
        let (full2, _, _) = editor.read_with(cx, |e, _| e.layouts());
        assert!(full2 > full, "a `$$` line was touched: {full} then {full2}");
    }

    /// A setext underline typed under a paragraph makes it a heading, and removing it makes the
    /// paragraph again.
    #[gpui::test]
    fn a_setext_underline_follows_its_text(cx: &mut gpui::TestAppContext) {
        let text = "Titre\n\nSuite\n";
        let (editor, cx) = laid_out(cx, text);
        let suite = starts(text)[2];
        let end = text.len();
        assert_eq!(kind_at(&editor, cx, suite), Kind::Para);
        editor.update(cx, |e, cx| e.edit(end..end, "===\n", cx));
        redraw(cx);
        assert_eq!(
            kind_at(&editor, cx, suite),
            Kind::Heading(1),
            "the underline makes a heading"
        );
        assert_eq!(
            kind_at(&editor, cx, end),
            Kind::Setext,
            "the underline is markup"
        );
        editor.update(cx, |e, cx| e.edit(end..end + 4, "", cx));
        redraw(cx);
        assert_eq!(
            kind_at(&editor, cx, suite),
            Kind::Para,
            "no underline, no heading"
        );
    }

    /// A line typed above an existing rule turns the rule into an underline, and removing that line
    /// turns it back into a rule.
    #[gpui::test]
    fn a_line_typed_above_a_rule_makes_it_an_underline(cx: &mut gpui::TestAppContext) {
        let text = "Un\n\n---\n";
        let (editor, cx) = laid_out(cx, text);
        let rule = starts(text)[2];
        assert_ne!(kind_at(&editor, cx, rule), Kind::Setext);
        editor.update(cx, |e, cx| e.edit(3..3, "x", cx));
        redraw(cx);
        assert_eq!(
            kind_at(&editor, cx, 0),
            Kind::Heading(2),
            "the line above the rule"
        );
        assert_eq!(kind_at(&editor, cx, rule + 1), Kind::Setext);
        editor.update(cx, |e, cx| e.edit(3..4, "", cx));
        redraw(cx);
        assert_eq!(
            kind_at(&editor, cx, 0),
            Kind::Para,
            "the line removed again"
        );
        assert_ne!(kind_at(&editor, cx, rule), Kind::Setext);
    }

    /// Front matter changes what its lines mean: a keystroke in the body after it is laid out from its own
    /// lines, one in the front matter lays the note out in full.
    #[gpui::test]
    fn typing_after_the_front_matter_is_laid_out_incrementally(cx: &mut gpui::TestAppContext) {
        let text = "---\ntitle: x\n---\n\nUn paragraphe.\n\nFin.\n";
        let (editor, cx) = laid_out(cx, text);
        let (full, reused, _) = editor.read_with(cx, |e, _| e.layouts());
        let end = text.find("Fin.").unwrap() + "Fin.".len();
        editor.update(cx, |e, cx| e.edit(end..end, "x", cx));
        redraw(cx);
        let (full2, reused2, _) = editor.read_with(cx, |e, _| e.layouts());
        assert_eq!(full2, full, "the body after the front matter");
        assert_eq!(reused2, reused + 1);
        let at = text.find("title").unwrap() + "title".len();
        editor.update(cx, |e, cx| e.edit(at..at, "s", cx));
        redraw(cx);
        let (full3, _, _) = editor.read_with(cx, |e, _| e.layouts());
        assert!(full3 > full2, "the front matter is laid out in full");
    }

    /// A closing `---` with no line ending is still the end of the front matter; typing after it
    /// ends the front matter, and the note is laid out in full, as a full layout gives.
    #[gpui::test]
    fn typing_after_an_unterminated_closer_is_laid_out_in_full(cx: &mut gpui::TestAppContext) {
        let text = "---\na: b\n---";
        let (editor, cx) = laid_out(cx, text);
        let (full, reused, _) = editor.read_with(cx, |e, _| e.layouts());
        editor.update(cx, |e, cx| e.edit(text.len()..text.len(), "x", cx));
        redraw(cx);
        let (full2, reused2, _) = editor.read_with(cx, |e, _| e.layouts());
        assert_eq!(full2, full + 1, "the front matter is not kept");
        assert_eq!(reused2, reused, "no reuse across the closer");
    }

    /// The marks a line keeps are those its text gives, whatever it was read for.
    #[gpui::test]
    fn a_line_keeps_the_marks_of_its_text(cx: &mut gpui::TestAppContext) {
        let text = "Intro\nUn #tag et ==surligne== ici\n";
        let (editor, cx) = laid_out(cx, text);
        editor.read_with(cx, |e, _| {
            let start = starts(text)[1];
            let row = e.rows.iter().find(|r| r.start == start).unwrap();
            let line = &e.text()[row.start..row.start + row.len];
            let marks = row.marks(line);
            assert_eq!(marks.tags, md::tags(line, false));
            assert_eq!(marks.highlights, md::highlights(line, false));
            assert_eq!(marks.highlights.len(), 1);
            assert_eq!(marks.tags.len(), 1);
        });
    }
}
