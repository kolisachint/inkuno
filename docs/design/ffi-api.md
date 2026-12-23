**Status: complete.** All `src/*.rs` files were read at this commit (3bfdddd) and the iOS call sites were grepped. Counts match the crate: 196 free functions, 1 `Object` (`VaultIndex`, 9 methods), 65 records and 22 enums, 5 of them errors.

**Summary:** `inkuno-ffi` is a pure, synchronous UniFFI 0.31.2 surface of 196 free functions, 1 `Object` (`VaultIndex`), 65 records and 22 enums (5 errors). Every offset is `u64`, and the `*_utf16` fields are UTF-16 code units. The iOS editor styles a note from one whole-note `document_layout` call plus per-line `line_style_runs` / `code_style_runs` calls.

---

## 0. Crate facts

- `Cargo.toml`: `uniffi = "=0.31.2"`, proc-macro mode (no UDL). `lib.rs` re-exports the types and calls `uniffi::setup_scaffolding!()`.
- Only object: `VaultIndex` (`index.rs`, `#[uniffi::export] impl`, constructor `new`, `Mutex<Vec<Note>>` inside).
- No `callback_interface`, no `async fn`, no foreign traits (grep of `crates/inkuno-ffi/src`: none).
- Globals: `figures.rs` `FIGURE_SANS: Mutex<String>` and `inkuno_figures::set_math_font` (process-wide).
- Errors are `uniffi::Error` enums: `ProposeError`, `CommentError`, `RevisionError`, `RevisionCompareError`, `FigureError`.

**Position units.** Offsets across the FFI are UTF-16 (`*_utf16`), matching UITextView selection. Exceptions:
- `PendingEntry.at` is a UTF-8 byte offset (`changes.rs` doc comment).
- `TaskChip.start_utf16` / `len_utf16` are `u32`; all other offsets are `u64`.
- Line numbers are 0-based `u64` (`u32` in `TaskItem.line`, `RecalledNote` has none).
- `on_enter*` column is line-relative UTF-16.
- `LineLayout.start_utf16` is document-wide; `len_utf16` excludes the line break. The Swift side adds 1 for non-last lines (`CoreMarkdownProvider.swift`, `documentLayout`).
- Helpers: `utf8_to_utf16(text, offset)` and `utf16_to_utf8(text, offset)` (`text.rs`). Both clamp past the end, and a position inside a surrogate pair rounds down.

---

## 1. Editor styling pipeline (iOS)

**Call order, full load or settings change:**
1. `MarkdownEditorController.restyleAll()` (`ios/Inkuno/Editor/MarkdownEditorController.swift:302`) calls `provider.documentLayout(text)`. This goes to `InkunoCore.documentLayout(text:)`, which is Rust `document_layout(text) -> DocumentLayout` (`lines.rs`). It returns one `LineLayout` per line, with kind, hidden-marker range, `in_code_block`, `code_block`/`table_block` spans, callout, and `inner` kind for quoted content.
2. Caret: `styledCaret` is UITextView `selectedRange.location` (UTF-16). `layouts.lineIndex(containing:)` maps it to a line index (`MarkdownLayoutProvider.swift:165`).
3. `MarkdownStyler.style(storage, layouts:, lines:, caretLine:, revealedLines:)` loops over lines. A line is "live" (markers shown) when `revealedLines.contains(i) || (i == caretLine && showMarkers) || fenceLive` (`MarkdownStyler.swift:80`). Only the live line shows its Markdown; other lines hide `hidden_marker_*` ranges.
4. Per line, `styleLine` (`MarkdownStyler.swift:164`):
   - Code line (`content == .code`): `provider.codeStyleRuns(line: code-part, lang: line.codeLang)` → `code_style_runs(line, lang)`. The code part starts after `quote_prefix_utf16`.
   - Other line inside a code block: no runs.
   - Otherwise: `provider.styleRuns(line:)` (`CoreMarkdownProvider.swift:79`) → `line_style_runs(line)` (`lines.rs`), then Swift adds `line_date_runs` (`blocks.rs`) and `task_chips_on(line, todayIso)` (`tasks.rs`).
   - Core bits come from `style_bits()`, read once (`CoreMarkdownProvider.swift:12-38`). Core `DIM` maps to the editor's marker bit and core `QUIET` to quiet. Code runs use a separate bit map that drops DIM/QUIET.
5. Tables off the caret: `table_grid(rows)` (`MarkdownStyler.swift:680`).
6. Figures and pictures: `note_figures(text)` (`FigureBlock.swift:37`), `note_pictures(text, notePath)` (`EmbeddedImage.swift:38`), and `line_images(line)` per line. Mermaid/LaTeX rendering (`render_mermaid`, `render_math`) runs off the main thread in `FigureCache`.

**Per edit** (`restyleAfterEdit`, `MarkdownEditorController.swift:315`):
- `TextChange(from: old, to: new)` calls `edit_span(old, new)` (`commands.rs`). This gives `prefix_utf16`, `old_end_utf16`, `new_end_utf16`, `touches_fence`.
- Caret mapping uses `edit_span_map(span, position)`.
- `document_layout(new)` runs again (whole note).
- Restyled lines: previous and current caret lines, plus lines from `prefix` to `newEnd`. If `touches_fence`, every line is restyled.
- Then step 3-4 on those lines.

**Selection-only move** (`selectionChanged`, `MarkdownEditorController.swift:354`): no Rust call. It reuses cached `layouts` and restyles the lines before and after the caret, plus fence blocks.

**Enter on a list** (`continueList`, `MarkdownEditorController.swift:874`): `on_enter_in(line, col_utf16 = caret - line.startUTF16, in_fence = line.inCodeBlock, quoted = line.kind == .quote)` via `CoreMarkdownProvider.onEnter`. Returns `Insert(text)` (text starts with "\n") or `Clear`.

**Tab / Shift-Tab**: `indent_lines(text, start, end, outdent)` via `CoreMarkdownProvider.indent` (`CoreMarkdownProvider.swift:124`).

**Answer to "styled ranges for a note's text and a cursor line":** there is no single "styled ranges for note" call. Use `document_layout(text)` once per text change, then `line_style_runs(lineText)` (or `code_style_runs` for code lines) for each line that needs restyling. The cursor line is the line whose `start_utf16..start_utf16+len_utf16` holds the caret. Hide each line's `hidden_marker_start_utf16 / len` when it is not that line.

**Performance note:** `document_layout` returns one record per line, each with several Strings, and the iOS editor calls it on every edit. A 2,000-line note means 2,000 records per keystroke across the bridge.

---

## 2. Functions by feature

Signatures are exact Rust. Purpose is 5 words.

### Editor: offsets and edits (`text.rs`, `editing.rs`)
- `utf8_to_utf16(text: String, offset: u64) -> u64` — byte offset to UTF-16
- `utf16_to_utf8(text: String, offset: u64) -> u64` — UTF-16 offset to bytes
- `on_enter(line: String, col_utf16: u64, in_fence: bool) -> EnterOutcome` — Enter key list continuation
- `on_enter_in(line: String, col_utf16: u64, in_fence: bool, quoted: bool) -> EnterOutcome` — Enter, quote-aware variant
- `indent_lines(text: String, start_utf16: u64, end_utf16: u64, outdent: bool) -> TextEdit` — Tab or Shift-Tab edit

### Styling: layout and runs (`lines.rs`)
- `style_bits() -> StyleBits` — style bit constants
- `classify_line(line: String, in_code: bool) -> LineInfo` — kind and marker of one line
- `document_layout(text: String) -> DocumentLayout` — per-line layout of whole note
- `line_style_runs(line: String) -> Vec<StyleRun>` — inline style runs of a line
- `code_style_runs(line: String, lang: String) -> Vec<StyleRun>` — syntax colour runs of code
- `line_images(line: String) -> Vec<ImageInfo>` — images in a line
- `line_links(line: String) -> Vec<LinkInfo>` — links and tags in a line
- `line_callout(line: String) -> Option<CalloutInfo>` — callout opened by a line
- `headings(text: String) -> Vec<HeadingInfo>` — headings in order (outline)
- `note_index(text: String) -> NoteIndex` — tags and wikilinks of note

### Commands and block edits (`commands.rs`)
- `toggle_style(text: String, start_utf16: u64, end_utf16: u64, style: InlineStyle) -> TextEdit` — bold, italic and other styles
- `turn_line(text: String, start_utf16: u64, end_utf16: u64, turn: BlockTurn) -> TextEdit` — turn line into block kind
- `toggle_heading(text: String, start_utf16: u64, end_utf16: u64, level: u8) -> TextEdit` — heading on or off
- `task_box(line: String) -> Option<TaskBox>` — checkbox position and state
- `toggle_task(text: String, line_start_utf16: u64) -> Option<TextEdit>` — flip task box
- `complete_task(text: String, line_start_utf16: u64, today_iso: String) -> Option<TextEdit>` — tick, rolling repeats forward
- `selected_lines_text(text: String, start_utf16: u64, end_utf16: u64) -> String` — text of selected whole lines
- `duplicate_lines(text: String, start_utf16: u64, end_utf16: u64) -> TextEdit` — copy lines below
- `delete_lines(text: String, start_utf16: u64, end_utf16: u64) -> TextEdit` — remove selected lines
- `slash_blocks() -> Vec<SlashBlock>` — Insert block sheet entries
- `insert_block(text: String, caret_utf16: u64, block_id: String) -> TextEdit` — insert sheet block at caret
- `code_block_body(text: String, line: u64) -> Option<String>` — text inside a code block
- `edit_span(old: String, new: String) -> EditSpan` — changed span between two texts
- `edit_span_map(span: EditSpan, position: u64) -> u64` — map old offset to new
- `link_at(line: String, col_utf16: u64) -> Option<LinkInfo>` — link under a tap

### Figures, pictures, dates in text (`blocks.rs`, `tables.rs`)
- `note_figures(text: String) -> Vec<FigureInfo>` — Mermaid, math blocks and inline math
- `note_pictures(text: String, note_path: String) -> Vec<PictureInfo>` — pictures with resolved vault paths
- `image_display_size(natural_w: f64, natural_h: f64, text_width: f64) -> PictureSize` — picture draw size
- `picture_vault_path(src: String, note_path: String) -> Option<String>` — picture source to vault path
- `line_date_runs(line: String, today: Ymd) -> Vec<DateRun>` — `@day` words in a line
- `day_named(word: String, today: Ymd) -> Option<DateSuggestion>` — whole `@word` to its day
- `table_grid(rows: Vec<String>) -> TableGrid` — table column padding and hidden syntax

### Vault index and search (`index.rs`, `search.rs`)
- `VaultIndex::new(notes: Vec<NoteInput>) -> Arc<Self>` — build index from notes (constructor)
- `VaultIndex::update(&self, note: NoteInput)` — add or replace one note
- `VaultIndex::remove(&self, path: String)` — drop note by path
- `VaultIndex::count(&self) -> u64` — number of notes
- `VaultIndex::resolve(&self, name: String) -> Option<NoteRef>` — `[[link]]` to its note
- `VaultIndex::backlinks(&self, path: String) -> Vec<NoteRef>` — notes linking to a note
- `VaultIndex::file_backlinks(&self, file_name: String) -> Vec<NoteRef>` — notes linking to a file
- `VaultIndex::recall(&self, today: Ymd, now_unix: i64) -> Vec<RecalledNote>` — up to three notes to reread
- `VaultIndex::search(&self, query: String, limit: u32) -> Vec<SearchHit>` — palette search: names, text, tags
- `fold_text(text: String) -> String` — lowercase, accents removed
- `fuzzy_score(query: String, name: String) -> Option<i32>` — name match score
- `snippet_line(body: String, lower: String, word: String) -> Option<SnippetLine>` — matching line with UTF-16 span

### Palette and `>` commands (`palette.rs`, `palette_cmds.rs`)
- `palette_commands(has_note: bool, has_pending: bool, has_format_host: bool, has_panel_host: bool) -> Vec<PaletteCommandInfo>` — `>` commands the state allows
- `palette_query_mode(query: String) -> PaletteQuery` — notes, commands or date mode
- `command_matches(query: String, label: String) -> bool` — query matches command label
- `rank_names(query: String, names: Vec<String>) -> Vec<u32>` — rank names, returns indices
- `recent_order(mtimes_unix: Vec<Option<i64>>, limit: u32) -> Vec<u32>` — newest files first
- `offers_create(query: String, names: Vec<String>) -> bool` — offer to create typed note
- `note_file_stem(typed: String) -> Option<String>` — typed text to file stem
- `clean_author(name: String) -> String` — tidy author name
- `author_or_unknown(name: String) -> String` — author name or "unknown"
- `age_label(mtime_unix: i64, now_unix: i64, utc_offset_seconds: i64) -> String` — file age in words
- `day_month(today: Ymd, days_back: i64) -> String` — day and month, N days back
- `revision_title(header: RevisionHeader) -> String` — version's row title
- `rename_keeping_ext(typed: String, ext: String) -> String` — rename keeping extension
- `count_label(n: u64, one: String, many: String) -> String` — count with noun
- `quiet_palette(dark: bool) -> Palette` — Quiet colours per appearance

### Tasks (`tasks.rs`, `cards.rs`)
- `tasks_in_note(text: String) -> Vec<TaskItem>` — tasks of one note
- `task_chips(line: String) -> Vec<TaskChip>` — due, priority, tag, repeat chips
- `task_chips_on(line: String, today_iso: String) -> Vec<TaskChip>` — chips with due-today/late kinds
- `toggle_task_line(text: String, line: u32) -> Option<String>` — flip task box, returns note
- `toggle_task_line_expecting(text: String, line: u32, expected_text: String) -> Option<String>` — flip only if text matches
- `complete_task_line(text: String, line: u32, today_iso: String) -> Option<String>` — tick, rolling repeats
- `complete_task_line_expecting(text: String, line: u32, expected_text: String, today_iso: String) -> Option<String>` — tick only if text matches
- `filter_tasks(query: String, notes: Vec<NoteTasksInput>, today_iso: String) -> FilterResult` — tasks matching a filter query
- `filter_presets() -> Vec<FilterPreset>` — built-in filter presets
- `filter_help() -> Vec<FilterPreset>` — filter language help lines
- `due_chip_label(due: String, today: String) -> String` — due chip words (Today, 23 Nov)
- `due_chip_overdue(due: String, today: String) -> bool` — due date is past
- `note_excerpt(text: String) -> String` — first text line for a card
- `saved_filters_adding(saved: Vec<String>, query: String) -> Vec<String>` — add saved filter

### Wiki links, rename, backlinks (`wiki.rs`, `titles.rs`)
- `link_target(inner: String) -> Option<LinkTarget>` — `[[…]]` note and anchor
- `link_position(text: String, anchor: LinkAnchor) -> Option<u64>` — UTF-16 start of anchor
- `link_section(text: String, anchor: LinkAnchor) -> Option<String>` — section text for embeds
- `block_ids(text: String) -> Vec<String>` — `^id` block ids
- `rewrite_links(text: String, linker: String, old: String, new: String, wiki: bool, moved_from: Option<String>, moved_to: Option<String>) -> Option<String>` — rewrite links after rename
- `relink_note(base: String, pending: Vec<PendingEntry>, linker: String, old: String, new: String, wiki: bool, moved_from: Option<String>, moved_to: Option<String>) -> NoteRelink` — relink one note, pending-aware
- `sibling_path(rel_path: String, name: String) -> String` — same-folder path
- `relink_plan(current_rel: String, old_file_name: String, new_file_name: String, all_note_paths: Vec<String>, candidates: Vec<RelinkCandidate>) -> RelinkPlan` — vault-wide rename rewrites
- `markdown_link(title: String, from_folder_rel: String, target_rel: String) -> String` — `[title](path)` to a note
- `backlink_markdown(from_folder_rel: String, target_rel: String) -> String` — link or embed to a file
- `title_of(content: String) -> String` — file name from note text
- `h1_of(content: String) -> Option<String>` — `# ` title as file name
- `follows_title_at_load(stem: String, content: String, created: bool) -> bool` — note follows its title at load
- `follows_title(followed: bool, loaded_h1: Option<String>, content: String) -> bool` — follows title from this save

### Pages and links out (`pages.rs`)
- `html_title(head: String) -> Option<String>` — `<title>` of HTML page
- `html_page_title(html: String, file_name: String) -> String` — page tree name
- `page_route(url: String, root: String, is_user_link: bool) -> PageRoute` — webview navigation decision
- `resolve_note_link(note_path: String, target: String) -> Option<String>` — link path to vault note
- `resolve_link_file(note_path: String, target: String) -> Option<String>` — link path to any vault file
- `link_line(text: String, anchor: LinkAnchor) -> Option<u64>` — 0-based line of anchor

### Pending changes (`changes.rs`)
- `pending_areas(text: String) -> Vec<PendingArea>` — marked change areas with UTF-16 spans
- `has_pending_changes(text: String) -> bool` — text holds a pending change
- `pending_area_at(text: String, at_utf16: u64) -> Option<u64>` — area index under offset
- `pending_edit_refused(text: String, start_utf16: u64, end_utf16: u64, inserted: String) -> bool` — edit would touch a change
- `accept_change(text: String, index: u64) -> String` — accept one area
- `reject_change(text: String, index: u64) -> String` — reject one area
- `accept_all_changes(text: String) -> String` — accept every area
- `reject_all_changes(text: String) -> String` — reject every area
- `split_pending(display: String, known: Vec<PendingEntry>) -> PendingSplit` — split shown text into base and changes
- `compose_pending(base: String, entries: Vec<PendingEntry>) -> String` — write changes into base text
- `placed_pending(base: String, entries: Vec<PendingEntry>) -> Vec<bool>` — which changes still place
- `plain_pending_fragment(fragment: String) -> String` — copy text without marks
- `propose_change(base: String, current: String, proposed: String) -> Result<String, ProposeError>` — agent proposal as changes
- `sidecar_parse(json: String) -> Vec<PendingEntry>` — read changes list file
- `sidecar_render(entries: Vec<PendingEntry>) -> String` — write changes list file
- `accept_pending_entry(base: String, entries: Vec<PendingEntry>, id: u32) -> Option<PendingResolution>` — accept one change by id
- `reject_pending_entry(entries: Vec<PendingEntry>, id: u32) -> Vec<PendingEntry>` — reject one change by id
- `resolve_all_pending(base: String, entries: Vec<PendingEntry>, accept: bool) -> PendingResolution` — accept or reject all

### Sync conflicts and merge (`sync.rs`, `conflicts.rs`, `merging.rs`)
- `conflict_target(file_name: String) -> Option<String>` — conflict copy to its note
- `settle_conflict_copy(note: String, copy: String, lists: bool, author: String, unix_millis: u64) -> SettledCopy` — what to do with copy
- `reconcile_save(base: String, ours: String, disk: Option<String>) -> SaveReconciled` — save against file on disk
- `merge_texts(base: String, ours: String, theirs: String) -> Option<String>` — clean three-way merge
- `conflict_result(ours: String, theirs: String, choice: MergeChoice) -> String` — text for chosen side
- `conflict_lines(text: String, other: String) -> Vec<ConflictLine>` — lines marked when changed
- `merge_onto(base: String, ours: String, theirs: String) -> Option<Vec<MergeEdit>>` — apply outside change to typed text

### Comments (`comments.rs`)
- `all_comments(text: String) -> Vec<CommentInfo>` — comments of note in order
- `comment_on(text: String, passage: String, comment: String) -> Result<String, CommentError>` — legacy comment after passage
- `comment_add_by(text: String, passage: String, comment: String, author: String, unix_time: i64) -> Result<String, CommentError>` — stamped comment after passage
- `comment_on_line_tail(line: String, comment: String, author: String, unix_time: i64) -> Result<String, CommentError>` — comment at line end
- `comment_age_label(time: String, now_unix: i64) -> String` — comment age (now, 12 min)
- `comment_reply(text: String, comment_start_utf16: u64, reply: String, author: String, unix_time: i64) -> Result<String, CommentError>` — reply to comment
- `comment_resolve(text: String, comment_start_utf16: u64) -> Result<String, CommentError>` — remove comment markup
- `comment_line(text: String) -> String` — comment on its own line
- `comment_line_text(line: String) -> Option<String>` — text of own-line comment

### Revisions and history (`history.rs`)
- `revision_render(revision: Revision) -> String` — revision to file text
- `revision_parse(file: String) -> Result<Revision, RevisionError>` — file text to revision
- `revision_parse_header(file: String) -> Result<RevisionHeader, RevisionError>` — header only
- `revision_file_name(number: u32) -> String` — `0001.md` name
- `revision_number_of(name: String) -> Option<u32>` — number from file name
- `revision_next_number(saved: Vec<u32>) -> u32` — next free number
- `revision_row_name(head: RevisionHeader, auto_word: String) -> String` — `#12 · author · auto`
- `revision_local_date(date: String, utc_offset_seconds: i64) -> String` — local date to minute
- `revision_date(unix: i64) -> String` — Unix time to RFC 3339 UTC
- `revision_unix_of(date: String) -> Option<i64>` — RFC 3339 to Unix time
- `revision_diff(format: RevisionFormat, name: String, old_label: String, new_label: String, old: String, new: String) -> String` — unified or CriticMarkup diff
- `revision_compare(version: String, now: String) -> Result<String, RevisionCompareError>` — version vs note as changes
- `revision_header_limit() -> u64` — header read limit in bytes
- `revision_header_closed(bytes: Vec<u8>) -> bool` — header closed in bytes read
- `revision_prepare_save(saved_numbers: Vec<u32>, latest_text: Option<String>, author: String, unix_time: i64, kind: RevisionKind, memo: Option<String>, text: String) -> Option<PreparedRevision>` — revision to write, if changed
- `revision_restore_memos(number: u32) -> RestoreMemos` — notes for restore revisions

### Files, trash, migration (`files.rs`)
- `revision_folder(note_path: String) -> Option<String>` — revisions folder of note
- `scratch_revision_folder(name: String) -> Option<String>` — revisions folder of scratch note
- `sidecar_path(note_path: String) -> Option<String>` — pending list path of note
- `trashed_sidecar_path(trashed_name: String) -> Option<String>` — trashed pending list path
- `trash_origin_path(trashed_name: String) -> Option<String>` — origin record path
- `trash_origin_folder(text: String) -> Option<String>` — folder from origin record
- `trash_origin_of_rel_path(rel_path: String) -> String` — parent folder of path
- `trash_origin_render(folder: String, file_number: u64) -> String` — origin record text
- `trash_origin_parse(record_text: String, file_number: u64) -> Option<String>` — folder if record matches item
- `trash_origin_shown(folder: String) -> String` — folder label (`Notes` for root)
- `vault_trash_folder() -> String` — `.inkuno/trash`
- `vault_revision_bin() -> String` — `.inkuno/trash/.revisions`
- `scratch_trash_folder() -> String` — scratch trash folder
- `scratch_revision_bin() -> String` — scratch revision bin
- `legacy_trash_folder() -> String` — old `.trash`
- `legacy_scratch_revision_folder() -> String` — old `.revisions`
- `layout_marker_name() -> String` — `.inkuno/layout`
- `layout_marker_text() -> String` — marker file content
- `is_legacy_revision_bin(entries: Vec<TrashEntry>) -> bool` — trash is an old revision bin
- `revisions_folder() -> String` — `.inkuno/revisions`
- `trash_moving_folder() -> String` — `.inkuno/trash-moving`
- `is_trash_item(name: String) -> bool` — entry is a trashed item
- `migration_plan(snapshot: LayoutSnapshot) -> Vec<MigrationStep>` — layout migration steps
- `empty_trash_targets(trash_names: Vec<String>, confirmed: Option<Vec<String>>) -> Vec<String>` — names Empty Trash deletes
- `purge_revisions_plan(entries: Vec<RevisionTreeEntry>) -> PurgePlan` — paths Purge Revisions deletes
- `rename_target_name(input: String, is_dir: bool) -> Option<String>` — cleaned rename target
- `trash_name(name: String, taken: Vec<String>) -> String` — free name in trash

### Attachments (`attach.rs`)
- `attachment_path(note_path: String, file_name: Option<String>, ext: String, year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> String` — folder for dropped picture
- `attachment_link(note_path: String, target: String) -> String` — percent-encoded relative link
- `attachment_label(path: String) -> String` — picture name without extension
- `attachment_renamed(path: String, typed: String) -> String` — attachment path with typed name

### Vault listing and names (`vault.rs`)
- `classify_and_sort_entries(items: Vec<RawDirItem>) -> Vec<ClassifiedEntry>` — folder rows, sorted, filtered
- `entry_title(file_name: String, is_folder: bool) -> String` — row title
- `image_file_extensions() -> Vec<String>` — image extensions list
- `is_image_file_name(name: String) -> bool` — file is an image
- `icloud_placeholder_name(name: String) -> String` — `.Name.md.icloud` for a file
- `icloud_placeholder_target(name: String) -> Option<String>` — file a placeholder stands for
- `free_file_name(name: String, is_dir: bool, taken: Vec<String>) -> String` — first free name
- `untitled_note_name(taken: Vec<String>) -> String` — next `Untitled N.md`
- `conflict_copy_name(name: String, date: String) -> String` — conflict copy file name
- `scratch_note_names(names: Vec<String>) -> Vec<String>` — scratch notes, newest first

### Dates, daily note, scratch (`notes.rs`)
- `date_suggestions(query: String, today: Ymd) -> Vec<DateSuggestion>` — days after `@`
- `daily_note_path(day: Ymd) -> String` — `Journal/2026/20261124.md`
- `daily_note_draft(day: Ymd) -> String` — what a new daily note starts with
- `find_daily_note(paths: Vec<String>, day: Ymd) -> Option<String>` — the written note of a day, older names included
- `daily_note_day(path: String) -> Option<Ymd>` — the day of a daily note
- `daily_note_keeps_name(path: String) -> bool` — a daily note is not renamed after its heading
- `day_linked(target: String) -> Option<Ymd>` — the day a link with no note names
- `note_leftover(text: String, draft: String) -> NoteLeftover` — whether a new note left now stays, is deleted or goes to the Trash
- `scratch_name(today: Ymd, now: Hms) -> String` — scratch note stem
- `scratch_title(text: String) -> String` — scratch note title
- `scratch_label(stem: String) -> Option<String>` — stem as moment label
- `scratch_newest_first(stems: Vec<String>) -> Vec<String>` — sort scratch stems
- `scratch_is_blank(text: String) -> bool` — whitespace-only scratch text
- `short_age(days: u64) -> String` — `3 d`, `2 wk`
- `ago(days: i64) -> String` — `3 months ago`
- `long_date(date: Ymd) -> String` — `Tuesday, November 24`
- `core_version() -> String` — crate version

### Figures engine (`figures.rs`)
- `register_figure_fonts(fonts: Vec<Vec<u8>>, sans: String, mono: String)` — load bundled fonts once
- `set_math_font(family: String)` — choose formula font (global)
- `math_font_names() -> Vec<String>` — formula font choices
- `render_mermaid(source: String, dark: bool, width_px: f64) -> Result<FigureImage, FigureError>` — Mermaid to PNG
- `render_math(source: String, display: bool, ink: FigureInk, size_pt: f64) -> Result<FigureImage, FigureError>` — LaTeX to PNG

---

## 3. Records and enums

**Enums**
- `EnterOutcome`: `Insert { text: String }`, `Clear`
- `LineKind`: `Para`, `Heading { level: u8 }`, `Bullet`, `Ordered`, `Task { checked: bool }`, `Quote`, `Fence`, `Code`, `Rule`, `Table`, `Meta`, `Setext`
- `LinkKind`: `Wiki`, `Url`, `Note`, `Heading`, `Tag`, `Footnote`
- `InlineStyle`: `Bold`, `Italic`, `Underline`, `Strike`, `Highlight`, `Code`
- `BlockTurn`: `Text`, `Heading { level: u8 }`, `Bullet`, `Ordered`, `Task`, `Quote`, `Code`
- `FigureInfoKind`: `Mermaid`, `MathDisplay`, `MathInline`
- `SearchKind`: `ByName`, `ByText`, `ByTag`
- `PageRoute`: `Allow`, `VaultNote { path }`, `Image { path }`, `Ask`, `Cancel`
- `LinkAnchor`: `Whole`, `Heading { title }`, `Block { id }`
- `NoteRelink`: `Unchanged`, `Refused`, `Rewritten { base: String }`
- `RevisionKind`: `Checkpoint`, `Auto`
- `RevisionFormat`: `Unified`, `Critic`
- `MergeChoice`: `Both`, `Ours`, `Theirs`
- `SettledCopy`: `Same`, `Merged { text }`, `Review { entries: Vec<PendingEntry> }`, `Keep`
- `SaveReconciled`: `Ours`, `Merged { text }`, `Clash { theirs }`
- `MigrationStep`: `CreateDir { path }`, `Move { from, to }`, `MoveEntries { from, to, skip: Option<String> }`, `RemoveEmptyDir { path }`, `WriteMarker`
- `EntryKind`: `Folder`, `Note`, `Page`, `Image`
- `CommentError` (error): `Refused { message }`
- `ProposeError` (error): `NothingChanged`, `AlreadyPending`, `HoldsMarks`, `HumanChanged { line: u64 }`
- `RevisionError` (error): `NoHeader`, `Unclosed`, `Field { name }`
- `RevisionCompareError` (error): `Unchanged`, `Pending`
- `FigureError` (error): `Unreadable`

**Records**
- `TextEdit`: `start_utf16`, `end_utf16`, `selection_start_utf16`, `selection_end_utf16`: u64; `replacement`: String
- `StyleRun`: `start_utf16`, `len_utf16`: u64; `bits`: u32
- `StyleBits`: 17 × u32 (`bold, italic, code, strike, dim, link, tag, mark, highlight, underline, quiet, keyword, string, number, comment, type_name, function`)
- `LineInfo`: `kind: LineKind`, `marker_len_utf16: u64`
- `LineLayout`: `start_utf16`, `len_utf16`, `marker_len_utf16`, `callout_marker_start_utf16`, `callout_marker_len_utf16`, `hidden_marker_start_utf16`, `hidden_marker_len_utf16`: u64; `kind`, `inner: LineKind`; `heading_level: u8`; `in_code_block: bool`; `code_lang: String`; `code_block`, `table_block: Option<LineSpan>`; `callout: Option<String>`; `quote_prefix_utf16: u32`
- `LineSpan`: `first`, `last`: u64
- `DocumentLayout`: `lines: Vec<LineLayout>`
- `LinkInfo`: `start_utf16`, `len_utf16`: u64; `kind: LinkKind`; `target: String`; `anchor: Option<String>`
- `ImageInfo`: `start_utf16`, `len_utf16`: u64; `alt`, `src`: String
- `CalloutInfo`: `start_utf16`, `len_utf16`: u64; `kind: String`
- `HeadingInfo`: `level: u8`; `title: String`; `line`, `start_utf16`: u64
- `NoteIndex`: `tags`, `links`: Vec<String>
- `TaskBox`: `glyph_utf16`, `box_utf16`: u64; `checked: bool`
- `SlashBlock`: `id`, `title`, `markdown`: String; `caret_utf16: u64`
- `EditSpan`: `prefix_utf16`, `old_end_utf16`, `new_end_utf16`: u64; `touches_fence: bool`
- `FigureInfo`: `kind: FigureInfoKind`; `source: String`; `first_line`, `last_line`, `start_utf16`, `len_utf16`: u64
- `PictureInfo`: `line`, `start_utf16`, `len_utf16`: u64; `alt`, `src`, `caption`: String; `remote: bool`; `vault_path: Option<String>`
- `PictureSize`: `w`, `h`: f64
- `DateRun`: `start_utf16`, `len_utf16`: u64; `word`, `iso`: String
- `DateSuggestion`: `label`, `iso`: String; `date: Ymd`
- `Ymd`: `year: i32`, `month: u32`, `day: u32`
- `Hms`: `hour`, `minute`, `second`: u32
- `TableGrid`: `rows: Vec<GridRow>`; `header: Option<u64>`; `rule_columns: u64`
- `GridRow`: `is_delimiter: bool`; `hidden_utf16: Vec<GridSpan>`; `pipes: Vec<GridPipe>`
- `GridSpan`: `start_utf16`, `len_utf16`: u64
- `GridPipe`: `at_utf16`, `pad_columns`: u64; `outer: bool`
- `NoteInput`: `path`, `body`: String; `mtime_unix: i64`
- `NoteRef`: `path`, `name`: String; `mtime_unix: i64`
- `RecalledNote`: `path`, `name`, `line`: String; `days: i64`
- `SearchHit`: `path`, `name`: String; `kind: SearchKind`; `snippet: Option<SnippetLine>`
- `SnippetLine`: `text`: String; `match_start_utf16`, `match_len_utf16`: u64
- `PaletteCommandInfo`: `id`, `group`, `title`: String
- `PaletteQuery`: `mode`, `text`: String (`mode` is `notes`, `commands` or `date`)
- `Palette`: 57 fields. Colours are u32 `0xRRGGBB`; `*_alpha` fields are f64. Names are `page, ground, sheet, ink, soft, faint, icon, side_ink_alpha, line, hover_alpha, pressed_alpha, pill_alpha, accent, on_accent, selection, selection_alpha, link, tint, highlight, highlight_alpha, code_background, code_line, gutter, gutter_number, table_header, table_line, table_line_alpha, chip, chip_line, popover, quote, segment, segment_on, field, syntax_{comment,keyword,string,number,type,function}, alert_{note,tip,important,warning,caution}, toast, toast_ink, add_wash, delete_wash, add_ink, delete_ink, comment_wash, comment_wash_alpha, comment_dot, scrim, scrim_alpha, red`.
- `TaskItem`: `line: u32`; `done: bool`; `text`, `title`: String; `due: Option<String>`; `priority: u8`; `tags: Vec<String>`; `repeats: Option<String>`
- `TaskChip`: `start_utf16: u32`, `len_utf16: u32`; `kind: String` (`due`, `due-today`, `due-late`, `p1`–`p3`, `tag`, `repeat`)
- `NoteTasksInput`: `path`, `text`: String
- `FoundTask`: `path`: String; `task: TaskItem`
- `TaskGroup`: `label`: String; `tasks: Vec<FoundTask>`
- `FilterResult`: `error: Option<String>`; `groups: Vec<TaskGroup>`
- `FilterPreset`: `name`, `query`: String
- `LinkTarget`: `note`: String; `anchor: LinkAnchor`
- `RelinkCandidate`: `path`, `base`: String; `pending: Vec<PendingEntry>`
- `RelinkRewrite`: `path`, `text`: String
- `RelinkPlan`: `rewrites: Vec<RelinkRewrite>`; `refused: bool`
- `PendingEntry`: `id: u32`; `author`, `old`, `new`, `before`, `after`: String; `at`, `orphan_since`: `at: u64`, `orphan_since: Option<u64>`; `created: Option<String>`, `run: Option<u64>` (both default None)
- `PendingArea`: 6 × u64 (`start_utf16, end_utf16, removed_start_utf16, removed_end_utf16, added_start_utf16, added_end_utf16`)
- `PendingSplit`: `base: String`; `entries: Vec<PendingEntry>`
- `PendingResolution`: `text: String`; `entries: Vec<PendingEntry>`
- `CommentInfo`: `noted`, `said`, `scope`: String; `start_utf16`, `inside_utf16`, `end_utf16`: u64; `line: u64` (default 0); `author`, `time`: Option<String> (default None); `replies: Vec<ReplyInfo>` (default [])
- `ReplyInfo`: `author`, `time`: Option<String>; `text`: String
- `Revision`: `number: u32`; `parent: Option<u32>`; `author`, `date`: String; `kind: RevisionKind`; `note: Option<String>`; `text: String`
- `RevisionHeader`: as `Revision` without `text`
- `PreparedRevision`: `number: u32`; `file_name`, `rendered`: String
- `RestoreMemos`: `before`, `after`: String
- `TrashEntry`: `name: String`; `dir: bool`; `children: Vec<String>`
- `LayoutSnapshot`: `marked`, `moving`, `bin`, `scratch`, `legacy_revisions`, `legacy_revisions_trash`, `legacy_trash`: bool; `trash: Option<Vec<TrashEntry>>`
- `RevisionTreeEntry`: `rel_path: String`; `dir: bool`
- `PurgePlan`: `delete_rel_paths: Vec<String>`; `version_count: u64`
- `RawDirItem`: `name: String`; `is_dir`, `not_downloaded`: bool; `mtime_unix: Option<i64>`
- `ClassifiedEntry`: `real_name`, `title`: String; `kind: EntryKind`; `not_downloaded: bool`; `mtime_unix: Option<i64>`
- `ConflictLine`: `text: String`; `changed: bool`
- `MergeEdit`: `start_utf16`, `end_utf16`: u64; `replacement: String`
- `FigureImage`: `png: Vec<u8>`; `width`, `height`, `baseline_px`: u32
- `FigureInk`: `red`, `green`, `blue`: u8
