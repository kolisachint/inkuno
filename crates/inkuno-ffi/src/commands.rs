//! The editing commands of the note's bars and menus: Bold, Italic and the other styles, Heading,
//! a line turned into a task, a task's box flipped, the block menu's Copy, Duplicate and Delete,
//! the Insert block sheet, the changed part of an edit, and the link under a tap. The rules are the
//! desktop editor's (`inkuno_logic::edits`, `inkuno_logic::slash`); each command returns one
//! `TextEdit`, so the app applies it as one undo step.

use std::ops::Range;

use inkuno_logic::block::{self, Turn};
use inkuno_logic::edits;
use inkuno_logic::markdown as md;
use inkuno_logic::slash;

use crate::editing::TextEdit;
use crate::lines::{LinkInfo, line_links};
use crate::text::{byte_offset, offset_utf16};

/// An inline style of the formatting commands.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineStyle {
    /// `**bold**`
    Bold,
    /// `*italic*`
    Italic,
    /// `<u>underline</u>`
    Underline,
    /// `~~strike~~`
    Strike,
    /// `==highlight==`
    Highlight,
    /// `` `code` ``
    Code,
}

impl InlineStyle {
    fn flag(self) -> u32 {
        match self {
            InlineStyle::Bold => md::BOLD,
            InlineStyle::Italic => md::ITALIC,
            InlineStyle::Underline => md::UNDER,
            InlineStyle::Strike => md::STRIKE,
            InlineStyle::Highlight => md::HIGHLIGHT,
            InlineStyle::Code => md::CODE,
        }
    }
}

/// What a line can become (see `turn_line`).
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockTurn {
    Text,
    Heading { level: u8 },
    Bullet,
    Ordered,
    Task,
    Quote,
    Code,
}

impl From<BlockTurn> for Turn {
    fn from(turn: BlockTurn) -> Self {
        match turn {
            BlockTurn::Text => Turn::Text,
            BlockTurn::Heading { level } => Turn::Heading(level.clamp(1, 6)),
            BlockTurn::Bullet => Turn::Bullet,
            BlockTurn::Ordered => Turn::Ordered,
            BlockTurn::Task => Turn::Task,
            BlockTurn::Quote => Turn::Quote,
            BlockTurn::Code => Turn::Code,
        }
    }
}

/// The checkbox of a task line (see `task_box`): where its marker starts (after the indent), where
/// its `[` is, and whether it is checked. UTF-16 offsets in the line.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct TaskBox {
    pub glyph_utf16: u64,
    pub box_utf16: u64,
    pub checked: bool,
}

/// A block of the Insert block sheet: its name (`h1`, `todo`, `code`…, the desktop's `/` command),
/// its title, the Markdown it writes, and where the caret goes in it.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct SlashBlock {
    pub id: String,
    pub title: String,
    pub markdown: String,
    pub caret_utf16: u64,
}

/// The changed part between two texts (see `edit_span`): everything before `prefix_utf16` and
/// after the change is the same in both. `touches_fence`: the change, with two characters around
/// it, holds a code fence in either text, which changes how every later line reads.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct EditSpan {
    pub prefix_utf16: u64,
    pub old_end_utf16: u64,
    pub new_end_utf16: u64,
    pub touches_fence: bool,
}

/// The byte selection of the UTF-16 one, in order.
fn selection(text: &str, start_utf16: u64, end_utf16: u64) -> Range<usize> {
    let (a, b) = (byte_offset(text, start_utf16), byte_offset(text, end_utf16));
    a.min(b)..a.max(b)
}

/// The edit that turns `old` into `new` (its smallest replacement), selecting `sel` (bytes of `new`).
fn edit_between(old: &str, new: &str, sel: Range<usize>) -> TextEdit {
    let (range, replacement) = block::diff(old, new);
    TextEdit {
        start_utf16: offset_utf16(old, range.start),
        end_utf16: offset_utf16(old, range.end),
        replacement,
        selection_start_utf16: offset_utf16(new, sel.start),
        selection_end_utf16: offset_utf16(new, sel.end),
    }
}

/// An edit that changes nothing and selects `sel` (bytes of `text`).
fn unchanged(text: &str, sel: Range<usize>) -> TextEdit {
    edit_between(text, text, sel)
}

/// The edit of one splice of `text`, selecting `sel` (bytes of the new text).
fn spliced(text: &str, splice: edits::Splice, sel: Range<usize>) -> TextEdit {
    let new = edits::apply(text, std::slice::from_ref(&splice));
    edit_between(text, &new, sel)
}

/// Bold, Italic and the other styles on the selection `start_utf16..end_utf16`, as the desktop
/// does them: the style goes on each line's text (without its marker), or each table cell's; it
/// comes off when everything selected already has it; a cursor gets both signs and sits between
/// them. Nothing changes in a code block.
#[uniffi::export]
pub fn toggle_style(
    text: String,
    start_utf16: u64,
    end_utf16: u64,
    style: InlineStyle,
) -> TextEdit {
    let sel = selection(&text, start_utf16, end_utf16);
    let parts = edits::mark_parts(&text, sel.clone());
    let Some(marked) = edits::mark(&text, &parts, style.flag()) else {
        return unchanged(&text, sel);
    };
    let new = edits::apply(&text, &marked.splices);
    let after = marked.sel.unwrap_or_else(|| {
        edits::follow(&marked.splices, sel.start)..edits::follow(&marked.splices, sel.end)
    });
    edit_between(&text, &new, after)
}

/// The line of `start_utf16` turned into `turn`: a heading, a list item, a task, a quote, a code
/// block or plain text (the desktop's Turn into). A blank line gets the bare marker. The selection
/// keeps its place in the line's text. Nothing changes in a code block.
#[uniffi::export]
pub fn turn_line(text: String, start_utf16: u64, end_utf16: u64, turn: BlockTurn) -> TextEdit {
    let sel = selection(&text, start_utf16, end_utf16);
    match edits::turn_line(&text, sel.clone(), turn.into()) {
        Some(line) => spliced(&text, (line.range, line.text), line.sel),
        None => unchanged(&text, sel),
    }
}

/// Heading `level` on the line of `start_utf16`, or plain text again when it already is a heading
/// of that level (see `turn_line`).
#[uniffi::export]
pub fn toggle_heading(text: String, start_utf16: u64, end_utf16: u64, level: u8) -> TextEdit {
    let sel = selection(&text, start_utf16, end_utf16);
    match edits::toggle_heading(&text, sel.clone(), level.clamp(1, 6)) {
        Some(line) => spliced(&text, (line.range, line.text), line.sel),
        None => unchanged(&text, sel),
    }
}

/// The checkbox of `line` when it is a task: a bullet task (`- [ ] `) or an ordered one
/// (`1. [x] `). `None` for another line.
#[uniffi::export]
pub fn task_box(line: String) -> Option<TaskBox> {
    let (at, checked) = md::task_box(&line)?;
    Some(TaskBox {
        glyph_utf16: offset_utf16(&line, md::indent_len(&line)),
        box_utf16: offset_utf16(&line, at),
        checked,
    })
}

/// Checks or unchecks the box of the task line starting at `line_start_utf16`. The selection of
/// the edit is the caret after the box's mark. `None` when the line is not a task, or is code.
#[uniffi::export]
pub fn toggle_task(text: String, line_start_utf16: u64) -> Option<TextEdit> {
    let at = byte_offset(&text, line_start_utf16);
    let splice = edits::flip_task(&text, at)?;
    let caret = splice.0.end;
    Some(spliced(&text, splice, caret..caret))
}

/// `toggle_task` as a tick on `today_iso` (`2026-11-23`) does it: an open repeating task
/// (`every Friday`) moves its due date to the next day and its box stays open. With a day it
/// cannot read, the box flips as `toggle_task` flips it.
#[uniffi::export]
pub fn complete_task(text: String, line_start_utf16: u64, today_iso: String) -> Option<TextEdit> {
    let Some(today) = inkuno_logic::tasks::parse_iso(&today_iso) else {
        return toggle_task(text, line_start_utf16);
    };
    let at = byte_offset(&text, line_start_utf16);
    let splice = edits::flip_task_on(&text, at, today)?;
    let caret = splice.0.start + splice.1.len();
    Some(spliced(&text, splice, caret..caret))
}

/// The text of the whole lines the selection touches (the block menu's Copy), without the final
/// line break. A selection ending at the start of a line does not take it.
#[uniffi::export]
pub fn selected_lines_text(text: String, start_utf16: u64, end_utf16: u64) -> String {
    let sel = selection(&text, start_utf16, end_utf16);
    text[edits::selected_lines(&text, sel)].to_string()
}

/// Duplicate: a copy of the lines the selection touches right after them, the caret at the start
/// of the copy.
#[uniffi::export]
pub fn duplicate_lines(text: String, start_utf16: u64, end_utf16: u64) -> TextEdit {
    let sel = selection(&text, start_utf16, end_utf16);
    let (splice, caret) = edits::duplicate_lines(&text, sel);
    spliced(&text, splice, caret..caret)
}

/// Delete: the lines the selection touches go, with their line break (or the one before them,
/// for the last line of the note); the caret where they were.
#[uniffi::export]
pub fn delete_lines(text: String, start_utf16: u64, end_utf16: u64) -> TextEdit {
    let sel = selection(&text, start_utf16, end_utf16);
    let (splice, caret) = edits::delete_lines(&text, sel);
    spliced(&text, splice, caret..caret)
}

/// The blocks the Insert block sheet offers, in order (see `inkuno_logic::slash::templates`).
#[uniffi::export]
pub fn slash_blocks() -> Vec<SlashBlock> {
    slash::templates()
        .into_iter()
        .map(|t| SlashBlock {
            id: t.name.to_string(),
            title: t.title.to_string(),
            caret_utf16: offset_utf16(&t.markdown, t.caret),
            markdown: t.markdown,
        })
        .collect()
}

/// Inserts the sheet's block `block_id` (a `SlashBlock`'s `id`) at the line of `caret_utf16`: into
/// it when it is empty, else on a new line after it. The caret goes where the block wants it. An
/// unknown block changes nothing.
#[uniffi::export]
pub fn insert_block(text: String, caret_utf16: u64, block_id: String) -> TextEdit {
    let at = byte_offset(&text, caret_utf16);
    let Some(block) = slash::templates().into_iter().find(|t| t.name == block_id) else {
        return unchanged(&text, at..at);
    };
    let (splice, caret) = edits::insert_block(&text, at, &block.markdown, block.caret);
    spliced(&text, splice, caret..caret)
}

/// The body of the code block holding line `line` (0-based, the fences included): its lines
/// between the fences, joined by line breaks, what its copy button copies. `None` when the line
/// is in no closed block.
#[uniffi::export]
pub fn code_block_body(text: String, line: u64) -> Option<String> {
    edits::code_body(&text, line as usize)
}

/// The changed part between `old` and `new`, in UTF-16 units: what the editor restyles after an
/// edit, whatever made it (typing, paste, undo).
#[uniffi::export]
pub fn edit_span(old: String, new: String) -> EditSpan {
    let (prefix, old_end, new_end) = edits::span(&old, &new);
    EditSpan {
        prefix_utf16: offset_utf16(&old, prefix),
        old_end_utf16: offset_utf16(&old, old_end),
        new_end_utf16: offset_utf16(&new, new_end),
        touches_fence: edits::touches_fence(&old, &new, prefix, old_end, new_end),
    }
}

/// Where the UTF-16 `position` of the old text lands in the new text of `span`: unchanged before
/// the change, moved by its length after it, at its new end inside it.
#[uniffi::export]
pub fn edit_span_map(span: EditSpan, position: u64) -> u64 {
    if position <= span.prefix_utf16 {
        position
    } else if position >= span.old_end_utf16 {
        position + span.new_end_utf16 - span.old_end_utf16
    } else {
        span.new_end_utf16
    }
}

/// The link of `line` (see `line_links`) that holds the UTF-16 column `col_utf16`, if any.
#[uniffi::export]
pub fn link_at(line: String, col_utf16: u64) -> Option<LinkInfo> {
    line_links(line)
        .into_iter()
        .find(|link| col_utf16 >= link.start_utf16 && col_utf16 < link.start_utf16 + link.len_utf16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lines::LinkKind;

    /// Applies an edit (UTF-16 in, UTF-16 out) to `text`, as the Swift side does.
    fn apply(text: &str, edit: &TextEdit) -> String {
        let start = byte_offset(text, edit.start_utf16);
        let end = byte_offset(text, edit.end_utf16);
        format!("{}{}{}", &text[..start], edit.replacement, &text[end..])
    }

    fn sel(edit: &TextEdit) -> (u64, u64) {
        (edit.selection_start_utf16, edit.selection_end_utf16)
    }

    #[test]
    fn bold_wraps_the_selection_and_unwraps_it() {
        let edit = toggle_style("hello world".into(), 6, 11, InlineStyle::Bold);
        assert_eq!(apply("hello world", &edit), "hello **world**");
        assert_eq!(sel(&edit), (8, 13));
        let edit = toggle_style("**hi**".into(), 0, 6, InlineStyle::Bold);
        assert_eq!((apply("**hi**", &edit), sel(&edit)), ("hi".into(), (0, 2)));
        let edit = toggle_style("**hi**".into(), 2, 4, InlineStyle::Bold);
        assert_eq!((apply("**hi**", &edit), sel(&edit)), ("hi".into(), (0, 2)));
    }

    #[test]
    fn a_cursor_gets_the_pair_with_the_caret_between() {
        let edit = toggle_style("ab".into(), 1, 1, InlineStyle::Bold);
        assert_eq!((apply("ab", &edit), sel(&edit)), ("a****b".into(), (3, 3)));
    }

    #[test]
    fn italic_inside_bold_adds_its_own_pair() {
        let edit = toggle_style("**hi**".into(), 2, 4, InlineStyle::Italic);
        assert_eq!(apply("**hi**", &edit), "***hi***");
        assert_eq!(sel(&edit), (3, 5));
    }

    #[test]
    fn styles_count_in_utf16() {
        let text = "😀 word";
        let edit = toggle_style(text.into(), 3, 7, InlineStyle::Italic);
        assert_eq!(apply(text, &edit), "😀 *word*");
        assert_eq!(sel(&edit), (4, 8));
    }

    #[test]
    fn heading_toggles_on_the_caret_line() {
        let edit = toggle_heading("a\nb".into(), 2, 2, 1);
        assert_eq!(
            (edit.start_utf16, edit.end_utf16, edit.replacement.as_str()),
            (2, 2, "# ")
        );
        assert_eq!(sel(&edit), (4, 4));
        let edit = toggle_heading("# b".into(), 3, 3, 1);
        assert_eq!((apply("# b", &edit), sel(&edit)), ("b".into(), (1, 1)));
    }

    #[test]
    fn task_turns_the_line_and_keeps_the_selection() {
        let edit = turn_line("milk".into(), 0, 4, BlockTurn::Task);
        assert_eq!(apply("milk", &edit), "- [ ] milk");
        assert_eq!(sel(&edit), (6, 10));
        let edit = turn_line("".into(), 0, 0, BlockTurn::Task);
        assert_eq!((apply("", &edit), sel(&edit)), ("- [ ] ".into(), (6, 6)));
    }

    #[test]
    fn the_task_box_is_found_and_flipped() {
        assert_eq!(
            task_box("  - [x] done".into()),
            Some(TaskBox {
                glyph_utf16: 2,
                box_utf16: 4,
                checked: true
            })
        );
        assert_eq!(task_box("1. [ ] one".into()).map(|b| b.box_utf16), Some(3));
        assert_eq!(task_box("- plain".into()), None);
        let text = "a\n- [ ] b";
        let edit = toggle_task(text.into(), 2).unwrap();
        assert_eq!(apply(text, &edit), "a\n- [x] b");
        assert_eq!(toggle_task(text.into(), 0), None);
        let text = "a\n- [ ] b every day due:2026-12-11";
        let edit = complete_task(text.into(), 2, "2026-12-11".into()).unwrap();
        assert_eq!(apply(text, &edit), "a\n- [ ] b every day due:2026-12-12");
        let edit = complete_task("- [ ] b".into(), 0, "2026-12-11".into()).unwrap();
        assert_eq!(apply("- [ ] b", &edit), "- [x] b");
    }

    #[test]
    fn the_block_menu_works_on_whole_lines() {
        assert_eq!(
            selected_lines_text("one\ntwo\nthree".into(), 1, 5),
            "one\ntwo"
        );
        let edit = duplicate_lines("one\ntwo".into(), 1, 1);
        assert_eq!(
            (apply("one\ntwo", &edit), sel(&edit)),
            ("one\none\ntwo".into(), (4, 4))
        );
        let edit = delete_lines("one\ntwo\nthree".into(), 5, 5);
        assert_eq!(apply("one\ntwo\nthree", &edit), "one\nthree");
        let edit = delete_lines("one\ntwo".into(), 6, 6);
        assert_eq!(
            (apply("one\ntwo", &edit), sel(&edit)),
            ("one".into(), (3, 3))
        );
    }

    #[test]
    fn insert_block_writes_the_sheets_markdown() {
        let edit = insert_block("".into(), 0, "todo".into());
        assert_eq!(apply("", &edit), "- [ ] ");
        let edit = insert_block("Note".into(), 4, "code".into());
        assert_eq!(apply("Note", &edit), "Note\n```\n\n```");
        assert_eq!(sel(&edit), (8, 8));
        let edit = insert_block("x".into(), 1, "nope".into());
        assert_eq!(apply("x", &edit), "x");
        let ids: Vec<String> = slash_blocks().into_iter().map(|b| b.id).collect();
        assert!(ids.starts_with(&["h1".to_string(), "h2".into(), "h3".into()]));
    }

    #[test]
    fn code_block_body_is_between_the_fences() {
        let text = "```rust\nlet a = 1;\n\nb\n```\nafter";
        assert_eq!(
            code_block_body(text.into(), 1).as_deref(),
            Some("let a = 1;\n\nb")
        );
        assert_eq!(code_block_body(text.into(), 5), None);
    }

    #[test]
    fn edit_span_finds_the_edited_part_in_utf16() {
        let span = edit_span("hello world".into(), "hello big world".into());
        assert_eq!(
            (
                span.prefix_utf16,
                span.old_end_utf16,
                span.new_end_utf16,
                span.touches_fence
            ),
            (6, 6, 10, false)
        );
        assert_eq!(edit_span_map(span.clone(), 8), 12);
        assert_eq!(edit_span_map(span, 3), 3);
        let span = edit_span("😀a".into(), "😀ab".into());
        assert_eq!((span.prefix_utf16, span.new_end_utf16), (3, 4));
        assert!(edit_span("x\n``".into(), "x\n```".into()).touches_fence);
    }

    #[test]
    fn link_at_is_the_link_under_the_column() {
        let line = "see [[Plan]] now".to_string();
        let link = link_at(line.clone(), 6).unwrap();
        assert_eq!((link.kind, link.target.as_str()), (LinkKind::Wiki, "Plan"));
        assert!(link_at(line, 0).is_none());
        assert_eq!(
            link_at("a #idea b".into(), 3).map(|l| l.kind),
            Some(LinkKind::Tag)
        );
        assert!(link_at("a #idea b".into(), 8).is_none());
    }
}
