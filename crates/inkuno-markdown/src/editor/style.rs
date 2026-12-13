//! Inline styles and line kinds: bold, italic, highlight…, lists, tasks, checkboxes.

use super::*;

impl Editor {
    /// The selection's lines (or the cursor's) written in style `to`: a single undo
    /// step, the selection keeps its text. A line the selection only touches
    /// at its start is not part of it.
    pub fn restyle(&mut self, to: ListStyle, cx: &mut Context<Self>) {
        let sel = self.sel.clone();
        let first = self.line_range(sel.start);
        let touches = !sel.is_empty() && self.content[..sel.end].ends_with('\n');
        let block = first.start
            ..self
                .line_range(if touches { sel.end - 1 } else { sel.end })
                .end;
        if self.in_code(first.start) || block.is_empty() {
            return;
        }
        let old = self.content[block.clone()].to_string();
        let (new, spans) = md::restyle(&old, to);
        if new == old {
            return;
        }
        if self.touches_pending(&block, &new) {
            return self.refuse_pending(cx);
        }
        // Position `at` after the change: in a line's content, it follows it; in its
        // marker, it goes to the start of the new content.
        let moved = |at: usize| {
            let at = at.clamp(block.start, block.end) - block.start;
            let (mut before, mut after) = (0, 0);
            for ((was, now), &(was_at, now_at)) in old.split('\n').zip(new.split('\n')).zip(&spans)
            {
                if at <= before + was.len() {
                    let within = at - before;
                    return block.start
                        + after
                        + if within >= was_at {
                            now_at + within - was_at
                        } else {
                            within.min(now_at)
                        };
                }
                before += was.len() + 1;
                after += now.len() + 1;
            }
            block.start + new.len()
        };
        let sel = moved(sel.start)..moved(sel.end);
        let shift = new.len() as isize - old.len() as isize;
        self.follow(|p| {
            if p > block.end {
                (p as isize + shift) as usize
            } else if p < block.start {
                p
            } else {
                moved(p)
            }
        });
        self.push_undo(true);
        self.damaged(&block);
        self.replacing(&block, new.len());
        self.content.replace_range(block, &new);
        self.sel = sel;
        self.changed(cx);
        self.renumber(cx);
    }

    /// Text, bullets, numbered, tasks, then text: the cursor's line (the first of the
    /// selection) says where we are, and the whole selection moves to the next.
    pub(super) fn cycle_list(&mut self, cx: &mut Context<Self>) {
        let line = self.line_range(self.sel.start);
        let kind = md::classify_in(&self.content[line.clone()], self.open_fence(line.start)).0;
        let next = match kind {
            Kind::Bullet => ListStyle::Ordered,
            Kind::Ordered => ListStyle::Task,
            Kind::Task(_) => ListStyle::Text,
            _ => ListStyle::Bullet,
        };
        self.restyle(next, cx);
    }

    /// Checks or unchecks the `[ ]` box that starts at byte `at`. An open repeating task (`every
    /// Friday`) moves its due date to the next day instead, and stays open.
    pub(super) fn flip_box(&mut self, at: usize, cx: &mut Context<Self>) {
        let today = crate::platform::clock::today();
        let (range, text) = edits::flip_box_on(&self.content, at, today);
        if self.touches_pending(&range, &text) {
            return self.refuse_pending(cx);
        }
        self.push_undo(true);
        self.splice(range, &text, cx);
    }

    /// Checkbox under the pointer: its start. It is on the pointer's visual line,
    /// between its two edges, and not in a code block.
    pub(super) fn checkbox_at(&self, pos: Point<Pixels>) -> Option<usize> {
        let row = &self.rows[self.row_at(self.index_at(pos))?];
        if matches!(row.kind, Kind::Code | Kind::Fence) {
            return None;
        }
        let line = &self.content[row.start..row.start + row.len];
        let local = point(
            pos.x - self.origin.x,
            pos.y - self.origin.y - row.y - row.pad,
        );
        // The box drawn in the margin of a task (its first visual line): its source is hidden.
        if let Some(check) = row.shaped.lead.as_ref().and_then(|l| l.check.as_ref()) {
            let x = local.x + row.dx;
            if x >= check.x.start && x <= check.x.end && local.y >= px(0.) && local.y < row.lh {
                return Some(row.start + check.at);
            }
        }
        md::checkboxes(line, 0).into_iter().find_map(|b| {
            let (from, to) = (row.pos(b.start), row.pos(b.end));
            let inside = local.x >= from.x
                && local.x <= to.x
                && local.y >= from.y
                && local.y < from.y + row.lh;
            (inside && from.y == to.y).then_some(row.start + b.start)
        })
    }

    pub(super) fn toggle_task(&mut self, cx: &mut Context<Self>) {
        let lr = self.line_range(self.cursor());
        let line = &self.content[lr.clone()];
        let (kind, marker) = md::classify_in(line, self.open_fence(lr.start));
        let at = lr.start + marker;
        // A box written in the text or in a cell, under the cursor or in its cell.
        let c = self.cursor();
        let cell = self.table_cells(c).map(|(cells, k)| cells[k].clone());
        let near = |b: &Range<usize>| match &cell {
            Some(cell) => b.start + lr.start >= cell.start && b.end + lr.start <= cell.end,
            None => (b.start + lr.start..=b.end + lr.start).contains(&c),
        };
        if !self.in_code(lr.start) && !matches!(kind, Kind::Task(_) | Kind::Bullet) {
            if let Some(b) = md::checkboxes(line, 0).into_iter().find(near) {
                return self.flip_box(lr.start + b.start, cx);
            }
            // A cell without a box gets one.
            if let Some(cell) = cell {
                let text = if cell.is_empty() { "[ ]" } else { "[ ] " };
                if self.touches_pending(&(cell.start..cell.start), text) {
                    return self.refuse_pending(cx);
                }
                self.push_undo(true);
                self.edit(cell.start..cell.start, text, cx);
                return self.realign(cx);
            }
        }
        // A task's box, bullet or ordered, flips as a click on it does.
        if !self.in_code(lr.start)
            && let Some((box_at, _)) = md::task_box(line)
        {
            return self.flip_box(lr.start + box_at, cx);
        }
        if kind == Kind::Bullet {
            self.splice(at..at, "[ ] ", cx);
            if self.sel.end == at {
                self.move_to(at + 4, cx);
            }
        }
    }

    /// The spans `mark` wraps: the text of each line of the selection, without edge whitespace
    /// and bullet, without code blocks; the text of each cell on a table line, whatever the
    /// selection covers (a `|` is never inside a span), or of each cell a handle took; the lone
    /// cursor, outside a code block, is one, empty.
    pub(super) fn mark_parts(&self) -> Vec<Range<usize>> {
        if let Some(cells) = self.pick_cells() {
            return cells
                .into_iter()
                .filter_map(|c| self.trimmed(c.start, c.end))
                .collect();
        }
        edits::mark_parts(&self.content, self.sel.clone())
    }

    /// `a..b` without its edge whitespace; `None` if nothing is left.
    pub(super) fn trimmed(&self, a: usize, b: usize) -> Option<Range<usize>> {
        edits::trimmed(&self.content, a, b)
    }

    /// The signs of style `flag` around `part` (text bytes), if it is wholly inside a span of that style.
    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn cut(
        &self,
        part: &Range<usize>,
        flag: u32,
    ) -> Option<(Range<usize>, Range<usize>)> {
        edits::cut(&self.content, part, flag)
    }

    /// Puts style `flag` on the selection, or removes it when everything it holds already has it
    /// (see `md::unmark`). A lone cursor puts both signs and sits between them. Over
    /// several lines or cells, each gets its own signs, only where it lacks them: a style does
    /// not run from one line to the next, nor across a `|`.
    pub(super) fn mark(&mut self, flag: u32, cx: &mut Context<Self>) {
        self.aligned(cx, |this, cx| {
            let parts = this.mark_parts();
            let Some(marked) = edits::mark(&this.content, &parts, flag) else {
                return;
            };
            let splices: Vec<(Range<usize>, &str)> = marked
                .splices
                .iter()
                .map(|(range, text)| (range.clone(), text.as_str()))
                .collect();
            if this.touches_pending_any(&splices) {
                return this.refuse_pending(cx);
            }
            this.push_undo(true);
            for (range, text) in splices {
                this.splice(range, text, cx);
            }
            // Signs put in: the selection goes from the first part to the last, signs outside.
            // Signs taken off: it followed the splices.
            if let Some(sel) = marked.sel {
                this.sel = sel;
                this.reversed = false;
            }
        });
    }
}
