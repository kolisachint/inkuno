//! Changing the text: one undoable edit at a time, applied to every cursor.

use super::*;

/// States of the text that can be restored, oldest to newest. Only the
/// last is kept whole: each of the others only keeps what sets it
/// apart from the next, i.e. a few bytes per keystroke rather than a copy of the note.
#[derive(Default)]
pub(super) struct History {
    pub(super) last: Option<(String, Range<usize>)>,
    /// (start of the difference, its length in the next state, its text here, selection).
    pub(super) earlier: Vec<(usize, usize, String, Range<usize>)>,
}

impl History {
    pub(super) fn push(&mut self, text: String, sel: Range<usize>) {
        if let Some((old, old_sel)) = self.last.replace((text, sel)) {
            let new = self.last.as_ref().unwrap().0.as_bytes();
            let old_bytes = old.as_bytes();
            let mut start = old_bytes
                .iter()
                .zip(new)
                .take_while(|(a, b)| a == b)
                .count();
            while !old.is_char_boundary(start) {
                start -= 1;
            }
            let room = old.len().min(new.len()) - start;
            let mut tail = old_bytes
                .iter()
                .rev()
                .zip(new.iter().rev())
                .take(room)
                .take_while(|(a, b)| a == b)
                .count();
            while !old.is_char_boundary(old.len() - tail) {
                tail -= 1;
            }
            self.earlier.push((
                start,
                new.len() - tail - start,
                old[start..old.len() - tail].to_string(),
                old_sel,
            ));
            if self.earlier.len() >= 200 {
                self.earlier.remove(0);
            }
        }
    }

    pub(super) fn pop(&mut self) -> Option<(String, Range<usize>)> {
        let out = self.last.take()?;
        if let Some((start, len, own, sel)) = self.earlier.pop() {
            let mut text = out.0.clone();
            text.replace_range(start..start + len, &own);
            self.last = Some((text, sel));
        }
        Some(out)
    }
}

impl Editor {
    // ponytail: each undo step (200 max) copies the note once to
    // get the difference; move to an operation log if notes
    // exceed a MB.
    pub(super) fn push_undo(&mut self, boundary: bool) {
        let stale = self
            .last_edit
            .is_none_or(|t| t.elapsed() > Duration::from_millis(600));
        if (boundary || stale) && !self.held {
            self.undo.push(self.content.clone(), self.sel.clone());
        }
        self.redo = History::default();
        self.last_edit = Some(Instant::now());
    }

    /// To call before replacing `range` in the text: the layout will know what moved.
    pub(super) fn damaged(&mut self, range: &Range<usize>) {
        let len = self.content.len();
        let (prefix, suffix) = (range.start, len - range.end);
        self.edited_at = range.start;
        self.dmg = Some(match self.dmg {
            None => Damage {
                old_len: len,
                prefix,
                suffix,
            },
            Some(d) => Damage {
                prefix: d.prefix.min(prefix),
                suffix: d.suffix.min(suffix),
                ..d
            },
        });
    }

    /// Before `range` is replaced by `new_len` bytes (after `damaged`): the word-wrap switches of the
    /// blocks after it move with the text, those of a block inside the range go, and the language
    /// picker, which may point at a fence that is changing, closes.
    pub(super) fn replacing(&mut self, range: &Range<usize>, new_len: usize) {
        let delta = new_len as isize - range.len() as isize;
        let wraps = std::mem::take(&mut self.wraps);
        self.wraps = wraps
            .into_iter()
            .filter_map(|(k, on)| {
                if k < range.start {
                    Some((k, on))
                } else if k >= range.end {
                    Some(((k as isize + delta) as usize, on))
                } else {
                    None
                }
            })
            .collect();
        self.lang = None;
    }

    pub(super) fn changed(&mut self, cx: &mut Context<Self>) {
        // A pending change opens with a line `{--` or `{++`: a text with neither has none, and is not scanned.
        self.pending = if self.content.contains("{--") || self.content.contains("{++") {
            crate::logic::pending::areas(&self.content).into()
        } else {
            Vec::new().into()
        };
        self.bar.swatches = false;
        // Typora-style: the edited line shows its source. A plain cursor move never calls
        // this, so keyboard navigation keeps the rendered markers hidden.
        let at = self
            .dmg
            .map(|d| d.prefix.min(self.content.len()))
            .unwrap_or_else(|| self.cursor());
        self.revealed = Some(self.line_range(at).start);
        self.version += 1;
        self.revision += 1;
        self.marked = None;
        self.copied = None;
        self.grid = None;
        self.ac_index = 0;
        self.goal_x = None;
        self.reveal = true;
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    /// Whether replacing `range` with `text` is refused: in a read-only note every change is, and
    /// otherwise a change is refused because of a pending change, which the person accepts or rejects
    /// first. The pending rule is `logic::pending::refuses`, nothing more.
    pub(super) fn touches_pending(&self, range: &Range<usize>, text: &str) -> bool {
        self.readonly || crate::logic::pending::refuses(&self.content, range.clone(), text)
    }

    /// Whether any of `edits` (each a range of the current text, with its text) is refused. Checked
    /// before the first is made, so a route of several splices is all or nothing.
    pub(super) fn touches_pending_any(&self, edits: &[(Range<usize>, &str)]) -> bool {
        edits
            .iter()
            .any(|(range, text)| self.touches_pending(range, text))
    }

    /// Says that an edit was refused: because the note is a comparison, or because of a pending
    /// change. A message, shown once.
    pub(super) fn refuse_pending(&mut self, cx: &mut Context<Self>) {
        let text = match self.readonly {
            true => tr(
                "This is a comparison: it cannot be changed.",
                "Ceci est une comparaison : elle ne peut pas être modifiée.",
            ),
            false => tr(
                "This change is pending: accept or reject it first.",
                "Ce changement est en attente : acceptez-le ou refusez-le d'abord.",
            ),
        };
        cx.emit(EditorEvent::Notice(text.into()));
    }

    /// Replaces `range` with `text`, keeping the selection as well as possible. Refused when the
    /// range changes a pending change.
    pub(super) fn splice(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        if self.touches_pending(&range, text) {
            return self.refuse_pending(cx);
        }
        self.splice_now(range, text, cx);
    }

    /// `splice` without the guard of the pending changes: the route of an outside change, and of
    /// accept and reject, which change the pending changes themselves.
    pub(super) fn splice_now(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        self.toolbar_off = true;
        self.push_undo(text.contains('\n') || text == " ");
        let scopes = self.scopes_before(&range, text);
        self.damaged(&range);
        self.replacing(&range, text.len());
        self.content.replace_range(range.clone(), text);
        let map = |p: usize| {
            if p <= range.start {
                p
            } else if p >= range.end {
                p + text.len() - range.len()
            } else {
                range.start + text.len()
            }
        };
        self.sel = map(self.sel.start)..map(self.sel.end);
        self.follow(map);
        self.changed(cx);
        if let Some((table, old)) = scopes {
            self.rename_scopes(table, old, cx);
        }
    }

    /// The other cursors follow a change of the text: `map` says where a byte of the old text
    /// lands. Every change calls it (`splice`, or the rewrites of a whole block: a realigned
    /// table, emptied cells, reindented lines), or the other cursors point into the wrong text.
    pub(super) fn follow(&mut self, map: impl Fn(usize) -> usize) {
        self.more
            .iter_mut()
            .for_each(|(sel, _)| *sel = map(sel.start)..map(sel.end));
    }

    /// Makes each cursor do `act`: each in turn becomes the main cursor,
    /// while `splice` keeps the others in place. The whole is a single undo
    /// step, the first one's.
    // ponytail: the column aimed at by Up and Down (`goal_x`) is not kept per cursor: it
    // is recomputed at each step. Keep it per cursor if the drift bothers on lines
    // of uneven lengths.
    pub(super) fn each(
        &mut self,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Context<Self>),
    ) {
        if self.more.is_empty() {
            return act(self, cx);
        }
        self.goal_x = None;
        act(self, cx);
        self.held = true;
        for i in 0..self.more.len() {
            // A gesture that brings back a single cursor (a reloaded note) stops the round.
            if i >= self.more.len() {
                break;
            }
            let swap = |this: &mut Self| {
                std::mem::swap(&mut this.sel, &mut this.more[i].0);
                std::mem::swap(&mut this.reversed, &mut this.more[i].1);
            };
            swap(self);
            self.goal_x = None;
            act(self, cx);
            if i < self.more.len() {
                swap(self);
            }
        }
        self.held = false;
        self.goal_x = None;
        self.tidy();
        cx.notify();
    }

    /// The selected text.
    #[cfg(any(test, feature = "test-support"))]
    pub fn selected_text(&self) -> String {
        self.content[self.sel.clone()].to_string()
    }

    /// Replaces `range` with `text` and puts the cursor right after.
    pub(super) fn edit(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        if self.touches_pending(&range, text) {
            return self.refuse_pending(cx);
        }
        let end = range.start + text.len();
        self.splice(range, text, cx);
        self.sel = end..end;
        self.reversed = false;
    }

    pub(super) fn renumber(&mut self, cx: &mut Context<Self>) {
        if let Some((text, cursor)) = md::renumber(&self.content, self.cursor()) {
            // Renumbering that would change a pending change is left out: the change stays as it is.
            // The edit that led here was refused and said so already; a mark line ends a list, so a
            // renumbering never crosses a change from kept text.
            let span = changed_span(&self.content, &text);
            let inserted = &text[span.start..text.len() - (self.content.len() - span.end)];
            if self.touches_pending(&span, inserted) {
                return;
            }
            self.epoch += 1;
            self.content = text;
            self.edited_at = usize::MAX;
            self.sel = cursor..cursor;
            self.reversed = false;
            self.more.clear();
            self.changed(cx);
        }
    }

    pub fn restore(&mut self, redo: bool, cx: &mut Context<Self>) {
        // A comparison has no history to go back to: its text never changes.
        if self.readonly {
            return;
        }
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        // A step that left the text as it is (an edit refused by a pending change, whose undo step
        // was taken before the refusal) is skipped: undo must show a change.
        let mut popped = from.pop();
        while popped
            .as_ref()
            .is_some_and(|(text, _)| *text == self.content)
        {
            popped = from.pop();
        }
        let Some((text, sel)) = popped else {
            return;
        };
        self.epoch += 1;
        to.push(std::mem::replace(&mut self.content, text), self.sel.clone());
        self.sel = sel;
        self.reversed = false;
        self.more.clear();
        self.last_edit = None;
        self.edited_at = usize::MAX;
        self.dmg = None;
        self.changed(cx);
    }

    pub(super) fn delete(&mut self, m: Motion, cx: &mut Context<Self>) {
        if self.lang.is_some() {
            if m == Motion::Left {
                self.language_back(cx);
            }
            return;
        }
        if self.clear_pick(cx) {
            return;
        }
        if self.grid.is_some() {
            self.grid_typed.pop();
            self.type_grid("", cx);
            return;
        }
        if self.clear_cells(cx) {
            return;
        }
        let range = if self.sel.is_empty() {
            let (c, t) = (self.cursor(), self.plain_target(m, px(0.)));
            let mut range = c.min(t)..c.max(t);
            // In a table, deleting does not cross from one cell to another: that would merge
            // the columns. A `\|` is deleted as one block, as it is shown.
            if let Some((_, k)) = self.table_cells(c) {
                let line = self.line_range(c);
                let bars = md::bars(&self.content[line.clone()]);
                let (from, to) = (
                    line.start + bars[k] + 1,
                    bars.get(k + 1).map_or(line.end, |b| line.start + b),
                );
                range = range.start.max(from)..range.end.min(to);
                if range.is_empty() {
                    return;
                }
                range = self.off_escape(range.start, false)..self.off_escape(range.end, true);
            }
            range
        } else {
            self.sel.clone()
        };
        self.edit(range, "", cx);
        self.renumber(cx);
        self.realign(cx);
    }

    pub(super) fn newline(&mut self, cx: &mut Context<Self>) {
        if self.lang.is_some() {
            return self.language_enter(cx);
        }
        if self.accept_completion(cx) {
            return;
        }
        if let Some((cols, rows)) = self.grid {
            return self.insert_table(cols, rows, cx);
        }
        // In a table: one more row under the cursor's; on a
        // last row left empty, remove it and leave the table.
        // A very big table is not reparsed: Enter adds an empty row under the current one (under the dashes
        // when on the header), without touching the rest.
        if self.sel.is_empty() && self.in_big(self.cursor()) {
            let line = self.line_range(self.cursor());
            let cells = md::cells(&self.content[line.clone()]).len().max(1);
            let after = match self.row_at(self.cursor()).and_then(|r| {
                self.big
                    .iter()
                    .find(|b| b.rows.contains(&r))
                    .map(|b| r - b.rows.start)
            }) {
                Some(0) if line.end < self.content.len() => self.line_range(line.end + 1).end,
                _ => line.end,
            };
            if self.touches_pending(&(after..after), &format!("\n|{}", " |".repeat(cells))) {
                return self.refuse_pending(cx);
            }
            self.push_undo(true);
            self.edit(after..after, &format!("\n|{}", " |".repeat(cells)), cx);
            return self.move_to(after + 3, cx);
        }
        if let Some((range, mut rows, (r, _))) = self.table_at(self.cursor()) {
            if r >= 2 && r + 1 == rows.len() && rows[r].iter().all(String::is_empty) {
                rows.pop();
                let text = format!("{}\n", self.format_table(&range, &rows));
                if self.touches_pending(&range, &text) {
                    return self.refuse_pending(cx);
                }
                self.push_undo(true);
                return self.edit(range, &text, cx);
            }
            let at = r.max(1) + 1;
            rows.insert(at, vec![String::new(); rows[0].len()]);
            return self.set_table(range, &rows, (at, 0), cx);
        }
        if !self.sel.is_empty() {
            return self.edit(self.sel.clone(), "\n", cx);
        }
        let c = self.cursor();
        let lr = self.line_range(c);
        let line = self.content[lr.clone()].to_string();
        let open = self.open_fence(lr.start);
        // Opening a code block: also put the closing fence, as long and of the same kind.
        if let Some((fence, _)) = md::fence_of(&line)
            && open.is_none()
            && c == lr.end
            && !md::blocks(&self.content).iter().any(|b| b.open == lr.start)
        {
            let closing = (fence.ch as char).to_string().repeat(fence.len);
            self.edit(c..c, &format!("\n\n{closing}"), cx);
            return self.move_to(c + 1, cx);
        }
        match md::on_enter(&line, c - lr.start, open) {
            Enter::Insert(text) => self.edit(c..c, &text, cx),
            Enter::Clear => self.edit(lr, "", cx),
        }
        self.renumber(cx);
    }

    pub(super) fn shift_lines(&mut self, indent: bool, cx: &mut Context<Self>) {
        if indent && self.accept_completion(cx) {
            return;
        }
        if self.table_step(indent, cx) {
            return;
        }
        let first = self.line_range(self.sel.start);
        if indent && self.sel.is_empty() {
            let line = &self.content[first.clone()];
            let (kind, _) = md::classify_in(line, self.open_fence(first.start));
            if !matches!(kind, Kind::Bullet | Kind::Ordered | Kind::Task(_)) {
                return self.edit(self.sel.clone(), md::INDENT, cx);
            }
        }
        let block = first.start..self.line_range(self.sel.end).end;
        if self.touches_pending(&block, "") {
            return self.refuse_pending(cx);
        }
        let sel = self.sel.clone();
        let mut deltas = Vec::new();
        let shifted: Vec<String> = self.content[block.clone()]
            .split('\n')
            .map(|l| {
                let new = if indent {
                    format!("{}{l}", md::INDENT)
                } else if let Some(rest) = l.strip_prefix('\t') {
                    rest.to_string()
                } else {
                    let n = l
                        .bytes()
                        .take(md::INDENT.len())
                        .take_while(|&b| b == b' ')
                        .count();
                    l[n..].to_string()
                };
                deltas.push(new.len() as isize - l.len() as isize);
                new
            })
            .collect();
        self.push_undo(true);
        let total: isize = deltas.iter().sum();
        let old = self.content[block.clone()].to_string();
        // A byte keeps its place in its line; one in the removed indent goes to the line's start.
        self.follow(|p| {
            if p < block.start {
                return p;
            }
            if p > block.end {
                return (p as isize + total) as usize;
            }
            let l = old[..p - block.start].matches('\n').count();
            let start = block.start + old.split('\n').take(l).map(|x| x.len() + 1).sum::<usize>();
            let shift: isize = deltas[..l].iter().sum();
            ((start as isize + shift) + ((p - start) as isize + deltas[l]).max(0)) as usize
        });
        self.damaged(&block);
        self.content
            .replace_range(block.clone(), &shifted.join("\n"));
        let start = (sel.start as isize + deltas[0]).max(block.start as isize) as usize;
        let end = (sel.end as isize + total).max(start as isize) as usize;
        self.sel = start..end;
        self.changed(cx);
        self.renumber(cx);
    }

    /// What another program changed in the note while it was typed in (`merge::onto`), put into
    /// the text: a single undo step, the cursors staying in the text around them.
    pub fn absorb(&mut self, edits: &[(Range<usize>, String)], cx: &mut Context<Self>) {
        if edits.is_empty() || self.readonly {
            return;
        }
        self.push_undo(true);
        let held = std::mem::replace(&mut self.held, true);
        for (range, text) in edits.iter().rev() {
            self.splice_now(range.clone(), text, cx);
        }
        self.held = held;
    }
}

/// The bytes of `old` that a rewrite to `new` changes: from the first differing byte to the last,
/// the same at the end of both. Used to guard a rewrite of the whole text.
fn changed_span(old: &str, new: &str) -> Range<usize> {
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let mut start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(start) {
        start -= 1;
    }
    let room = (old.len() - start).min(new.len() - start);
    let mut tail = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(room)
        .take_while(|(x, y)| x == y)
        .count();
    while !old.is_char_boundary(old.len() - tail) {
        tail -= 1;
    }
    start..old.len() - tail
}

#[cfg(test)]
mod tests {
    use super::changed_span;

    #[test]
    fn the_span_of_a_rewrite_is_the_bytes_that_differ() {
        assert_eq!(changed_span("1. a\n2. b\n", "1. a\n3. b\n"), 5..6);
        assert_eq!(changed_span("same", "same"), 4..4);
    }
}
