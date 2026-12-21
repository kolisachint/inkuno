//! Cursors and selections: moving, extending, several cursors at once.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    Home,
    End,
    DocStart,
    DocEnd,
    PageUp,
    PageDown,
}

impl Editor {
    #[cfg(any(test, feature = "test-support"))]
    pub fn caret(&self) -> usize {
        self.cursor()
    }

    /// Puts the cursor at byte `at` (the nearest valid one).
    #[cfg(any(test, feature = "test-support"))]
    pub fn place_cursor(&mut self, at: usize, cx: &mut Context<Self>) {
        let at = self.clamp(at);
        self.move_to(at, cx);
    }

    /// Places the cursor at `at`; with `top`, its line goes up to the top of the view (a heading keeps
    /// its section under it), otherwise it scrolls just enough to be seen.
    pub fn jump(&mut self, at: usize, top: bool, cx: &mut Context<Self>) {
        self.more.clear();
        self.move_to(self.clamp(at), cx);
        self.reveal_top = top;
    }

    /// Selects a passage, the way the Comments view flashes a comment's text. The caret stays at its end.
    pub fn select_passage(&mut self, passage: Range<usize>, cx: &mut Context<Self>) {
        self.more.clear();
        self.sel = self.clamp(passage.start)..self.clamp(passage.end);
        self.reversed = false;
        self.reveal = true;
        self.reveal_top = false;
        cx.notify();
    }

    /// The end of a flash: the selection is the passage still (the person did not move on), so the
    /// caret goes back to `back`.
    pub fn flash_end(&mut self, passage: Range<usize>, back: usize, cx: &mut Context<Self>) {
        if self.sel == (self.clamp(passage.start)..self.clamp(passage.end)) {
            self.jump(back, false, cx);
        }
    }

    pub(super) fn cursor(&self) -> usize {
        if self.reversed {
            self.sel.start
        } else {
            self.sel.end
        }
    }

    pub(super) fn clamp(&self, mut i: usize) -> usize {
        i = i.min(self.content.len());
        while !self.content.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    pub(super) fn line_range(&self, at: usize) -> Range<usize> {
        let start = self.content[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = self.content[at..]
            .find('\n')
            .map_or(self.content.len(), |i| at + i);
        start..end
    }

    pub(super) fn move_to(&mut self, to: usize, cx: &mut Context<Self>) {
        self.bar.swatches = false;
        self.bar.open = false;
        self.toolbar_text = false;
        self.sel = to..to;
        self.reversed = false;
        self.goal_x = None;
        self.grid = None;
        self.reveal = true;
        cx.notify();
    }

    pub(super) fn select_to(&mut self, to: usize, cx: &mut Context<Self>) {
        self.toolbar_off = false;
        if self.reversed {
            self.sel.start = to
        } else {
            self.sel.end = to
        }
        if self.sel.end < self.sel.start {
            self.reversed = !self.reversed;
            self.sel = self.sel.end..self.sel.start;
        }
        self.goal_x = None;
        self.reveal = true;
        cx.notify();
    }

    /// Number of cursors, the main one included.
    #[cfg(any(test, feature = "test-support"))]
    pub fn cursors(&self) -> usize {
        self.more.len() + 1
    }

    /// Sorts the other cursors in text order, and removes those touching another one.
    pub(super) fn tidy(&mut self) {
        self.more.sort_by_key(|(sel, _)| sel.start);
        let (mut kept, main): (Vec<(Range<usize>, bool)>, _) = (Vec::new(), self.sel.clone());
        let touch = |a: &Range<usize>, b: &Range<usize>| a.start <= b.end && b.start <= a.end;
        for cursor in std::mem::take(&mut self.more) {
            if !touch(&cursor.0, &main) && kept.last().is_none_or(|last| !touch(&last.0, &cursor.0))
            {
                kept.push(cursor);
            }
        }
        self.more = kept;
    }

    /// Alt+click: one more cursor at byte `at`, which becomes the main one. Not in a
    /// table, which has its own gestures.
    pub(super) fn add_cursor(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.table_at(at).is_some() || self.table_at(self.sel.start).is_some() {
            return self.move_to(at, cx);
        }
        self.more.push((self.sel.clone(), self.reversed));
        self.move_to(at, cx);
        self.tidy();
    }

    /// Selects the word under the cursor; then, on each call, the next occurrence of the
    /// selection gets one more cursor (it is searched in a loop, case matters).
    pub(super) fn select_next(&mut self, cx: &mut Context<Self>) {
        if self.sel.is_empty() {
            let word = self.unit_at(self.sel.start, false);
            self.move_to(word.start, cx);
            return self.select_to(word.end, cx);
        }
        let text = self.content[self.sel.clone()].to_string();
        let taken =
            |at: usize| self.sel.start == at || self.more.iter().any(|(sel, _)| sel.start == at);
        let after = self.content[self.sel.end..]
            .match_indices(&text)
            .map(|(i, _)| i + self.sel.end);
        let before = self.content[..self.sel.start]
            .match_indices(&text)
            .map(|(i, _)| i);
        let Some(at) = after.chain(before).find(|at| !taken(*at)) else {
            return;
        };
        self.more.push((self.sel.clone(), self.reversed));
        self.move_to(at, cx);
        self.select_to(at + text.len(), cx);
        self.tidy();
    }

    pub(super) fn row_at(&self, i: usize) -> Option<usize> {
        self.rows.partition_point(|r| r.start <= i).checked_sub(1)
    }

    /// Neighbouring visible line: a table's dash line is skipped, and a step into a folded figure
    /// (`Fold::Whole`: a diagram or a formula off the caret) lands on its first body line going
    /// down, its last going up — the fence lines and the zero-height rows between are not stepped
    /// on, so one Down opens the source at its first line instead of pinning the caret to the
    /// opening, and PageUp/PageDown over a folded block count only the lines they land on.
    /// Already inside the block (its source is showing, mid-page-move), the next body line is the
    /// neighbour, and past the last body line the step leaves the block.
    pub(super) fn neighbour(&self, from: usize, down: bool) -> Option<usize> {
        let step = |r: usize| if down { Some(r + 1) } else { r.checked_sub(1) };
        let mut r = step(from)?;
        loop {
            while self.rows.get(r)?.hidden() {
                r = step(r)?;
            }
            let row = &self.rows[r];
            if !row.fold.whole() {
                return Some(r);
            }
            let Some(span) = row.fold.span() else {
                return Some(r);
            };
            // The block's rows: the contiguous run sharing this span. `a` is its opening line,
            // `b` its closing one; body lines lie between them.
            let (mut a, mut b) = (r, r);
            while a > 0 && self.rows[a - 1].fold.span() == Some(span) {
                a -= 1;
            }
            while b + 1 < self.rows.len() && self.rows[b + 1].fold.span() == Some(span) {
                b += 1;
            }
            if a == b {
                return Some(r);
            }
            if down {
                if (a..=b).contains(&from) {
                    if r < b {
                        return Some(r);
                    }
                    r = step(b)?;
                    continue;
                }
                return Some(if b >= a + 2 { a + 1 } else { a });
            }
            if (a..=b).contains(&from) {
                if r > a {
                    return Some(r);
                }
                r = step(a)?;
                continue;
            }
            return Some(if b >= a + 2 { b - 1 } else { b });
        }
    }

    pub(super) fn vertical(&self, from: usize, down: bool, gx: Pixels) -> usize {
        let Some(r) = self.row_at(from) else {
            return from;
        };
        let row = &self.rows[r];
        let v = (f32::from(row.pos(from - row.start).y) / f32::from(row.lh)).round() as i32;
        // In a cell, move down visual line after visual line, then go to the next line.
        let (r, v) = if down {
            if v + 1 < row.lines_at(from - row.start) {
                (r, v + 1)
            } else if let Some(next) = self.neighbour(r, true) {
                (next, 0)
            } else {
                return self.content.len();
            }
        } else if v > 0 {
            (r, v - 1)
        } else if let Some(prev) = self.neighbour(r, false) {
            (prev, self.rows[prev].visual_rows() - 1)
        } else {
            return 0;
        };
        let row = &self.rows[r];
        self.clamp(row.start + row.index_at(point(gx, row.lh * (v as f32 + 0.5))))
    }

    pub(super) fn go(&mut self, m: Motion, select: bool, cx: &mut Context<Self>) {
        // Table picker: the arrows set its size.
        if let Some((cols, rows)) = &mut self.grid {
            match m {
                Motion::Left => *cols = (*cols - 1).max(1),
                Motion::Right => *cols = (*cols + 1).min(GRID_MAX.0),
                Motion::Up => *rows = (*rows - 1).max(1),
                Motion::Down => *rows = (*rows + 1).min(GRID_MAX.1),
                _ => self.grid = None,
            }
            self.grid_typed.clear();
            return cx.notify();
        }
        if self.lang.is_some() {
            if matches!(m, Motion::Up | Motion::Down) {
                return self.language_step(m == Motion::Down, cx);
            }
            self.lang = None;
        }
        if !select
            && matches!(m, Motion::Up | Motion::Down)
            && let Some((_, items)) = self.completion()
        {
            let n = items.len();
            let i = self.ac_index.min(n - 1);
            self.ac_index = if m == Motion::Down {
                (i + 1) % n
            } else {
                (i + n - 1) % n
            };
            cx.notify();
            return;
        }
        let c = self.cursor();
        let gx = self.goal_x.unwrap_or_else(|| {
            self.row_at(c).map_or(px(0.), |r| {
                let row = &self.rows[r];
                row.pos(c.saturating_sub(row.start)).x
            })
        });
        let to = match m {
            Motion::Left if !select && !self.sel.is_empty() => self.sel.start,
            Motion::Right if !select && !self.sel.is_empty() => self.sel.end,
            _ => self.target(m, gx),
        };
        if select {
            self.select_to(to, cx)
        } else {
            self.move_to(to, cx)
        }
        if matches!(
            m,
            Motion::Up | Motion::Down | Motion::PageUp | Motion::PageDown
        ) {
            self.goal_x = Some(gx);
        }
    }
}
