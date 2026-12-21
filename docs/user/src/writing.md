# Writing notes

What you type is what is saved. Inkuno only changes how it looks. Off the line you are editing, Markdown markers are hidden: a list marker is drawn as a bullet, a number or a checkbox, and the line you edit shows its Markdown. The file on disk is always plain Markdown: [CommonMark](https://spec.commonmark.org/0.31.2/) with [GitHub's extensions](https://github.github.com/gfm/) (tables, task lists, strikethrough, autolinks), so a note reads the same on github.com.

## Markdown

| Type | You get |
|---|---|
| `# `, `## `, `### `… up to `###### ` | headings, six levels |
| `- `, `* `, `+ ` | a bullet list |
| `1. ` or `1) ` | a numbered list, renumbered as you add, remove or indent items |
| `[] ` or `- [ ] ` | a task: click the box or press `Ctrl + Enter` to check it. `- [x] ` is a ticked one, and `*` or `+` work in place of `-`. |
| `[ ]` or `[x]` | a box on its own, in a sentence or in a table cell: click it, or press `Ctrl + Enter` next to it |
| `> ` | a quote; `> >` nests one inside it, with one bar per level |
| `> [!NOTE]` | a colored panel: that line and the quote lines after it |
| `` ``` `` or `~~~`, then `Enter` | a code block, closed for you with the same mark |
| `\| a \| b \|` | a table |
| `---`, `***` or `___` | a divider |
| `[[Note name]]` | a link to another note, see [Links](links.md) |
| `#tag` | a tag, usable as a filter in the palette |
| `https://…`, `http://`, `mailto:`, `file://` | a link, opened in your browser or the application of your system |
| `![](picture.png)` or `![[picture.png]]` | the picture, under its line, see [Pictures](links.md#pictures) |
| `` ```mermaid `` | a [Mermaid](https://mermaid.js.org) diagram |
| `$x^2$`, `$$…$$`, or lines between two `$$` lines | a LaTeX formula |
| `->`, `<-`, `<->`, `=>`, `<=>`, `!=`, `<=`, `>=` | →, ←, ↔, ⇒, ⇔, ≠, ≤, ≥ |

Some details:

- **Panels**: `NOTE`, `TIP`, `IMPORTANT`, `WARNING` and `CAUTION` each have their color, as on GitHub.
- **Code blocks**: a line of three or more backticks or tildes (`` ``` `` or `~~~`) opens one, and `Enter` at the end of that line closes it with the same mark and length. Name the language (`` ```rust `` or `~~~rust`) to get it colored. The copy icon on the first line copies the content of the block. Click the language name at its top right to pick another one from a list; typing filters it.
- **Indented code**: four spaces, or a tab, at the start of a line make a code line, when no list item above it is being continued. The lines after it stay code while they are indented.
- **Mermaid**: the diagram is drawn under its block once the cursor has left it. While you edit inside it, the last drawing stays under the source until the new one is ready. The magnifier next to the copy button shows it full size, to zoom and move around. Clicking the diagram puts the caret on the source line at that height.
- **Formulas**: an inline formula (`$x^2$`) is drawn in its sentence, and its source shows on the line you are editing, with a **Preview** of the formula under that line. A display formula (`$$…$$`) is drawn under its lines. Clicking a drawn formula puts the caret on its source line at that height.
- **Arrows**: the symbols are shown everywhere except on the line you are editing and inside code.
- **Footnotes**: `[^a]` refers to `[^a]: the note`. A reference that names a definition shows its label as a link; one without a definition stays as typed. Pictures given as a web address are kept as you typed them.

## Inline styles

| Type | Key | You get |
|---|---|---|
| `**bold**` | `Ctrl + Alt + B` | bold |
| `*italic*` | `Ctrl + I` | italic |
| `<u>underlined</u>` | `Ctrl + U` | underline (Markdown has none, so Inkuno uses the HTML tag) |
| `~~struck~~` | `Ctrl + Shift + X` | strikethrough |
| `==highlighted==` | `Ctrl + Shift + H` | highlight |
| `<mark class="green">colored</mark>` | | a colored highlight: `yellow`, `green`, `blue`, `pink` or `purple` |
| `` `code` `` | `Ctrl + Shift + K` | inline code |

- With a selection, the key wraps it in the signs. The same key takes the style off again.
- Without a selection, the signs are inserted and the cursor waits between them.
- Over several lines, each line gets its own signs. Bullets, blanks and code blocks stay as they are.
- `==` does not highlight inside a word, so the `abc==` of an address stays as it is.
- `<mark>` is plain HTML, so other apps still show the text highlighted.
- In a table, a selection over several cells, or a row, column or table taken by its grip, styles the text of each cell (`| **Léa** | **31** |`), never a `|`. Empty cells are skipped. One `Ctrl + Z` undoes the whole gesture.

## The formatting bar

A small bar at the bottom of the note, centered, applies styles with a click: bold, italic, underline, strikethrough, highlight (with a choice of five colors), code, link, then bulleted, numbered and task lists, and a table.

- A button lights up when the selection already has the style. A second click removes it.
- Inside a table, the table button gives way to row and column buttons: add, delete.
- With two panes, only the one you write in shows the bar.
- When the word count needs room, the bar slides left. When the note is too narrow for both, it folds into one button (a letter with an underline) that opens it above the text. In a very narrow window its buttons wrap onto several lines. `Esc` or a click in the text closes it.

**Formatting bar** in the palette shows or hides it. See [Settings](settings.md).

## Lists

- `- `, `1. ` and `[] ` start a list. `Enter` continues it. On an empty item, `Enter` leaves the list.
- Numbering stays in order as you add, remove or indent items.
- `Tab` and `Shift + Tab` indent and outdent the selected lines, or the current list item.
- `Ctrl + Enter` checks or unchecks a task or a `[ ]` box, and turns a bullet into a task. In a table cell, it adds a box.

`Ctrl + Shift + B` turns the selected lines (or the line of the cursor) into a list, then into the next kind each time: bullets, numbered, tasks, plain text.

- The right-click menu and the palette (`bulleted`, `numbered`, `task`, `plain text`) go straight to the kind you want. The same kind again gives back plain text.
- Indentation is kept. A numbered list restarts at 1 on each level. A ticked box stays ticked from one task list to another.
- Headings, tables, quotes and code are left alone.
- One `Ctrl + Z` undoes it. Each kind can get its own key on the Shortcuts page of the Settings tab.

## Slash commands

Type `/` at the start of a line or of a word: a list offers what can be inserted there.

- Keep typing to filter it by name (`/h2`, `/todo`, `/table`) or by label (`/panel` lists the five panels).
- `Up` and `Down` choose, `Enter` or `Tab` inserts, `Esc` dismisses.

What lands in the note is plain Markdown.

| Command | Inserts |
|---|---|
| `/h1`, `/h2`, `/h3` | a heading |
| `/list`, `/num`, `/todo` | a bullet list, a numbered list, a task |
| `/note`, `/tip`, `/important`, `/warning`, `/caution` | a colored panel |
| `/quote`, `/rule` | a quote, a divider |
| `/code`, `/mermaid`, `/math` | a code block, a Mermaid diagram, a formula, with the cursor inside |
| `/table` | a table, after you chose its size on a grid |
| `/link`, `/image` | `[[` or `![[`, and their suggestions |
| `/backlink` (Backlink to a file) | `[[`: search the vault's notes, HTML pages and pictures, then pick one. A note or a page becomes `[name](path)`, a picture `![name](path)`, the path relative to the note. |
| `/date` | today's date (`2026-10-09`), in place |
| `/meta` (also `/tags`, `/alias`) | a YAML front matter at the top of the note, wherever you are, with the cursor between the brackets of `tags: []`. If the note has one, the cursor goes there. |

## Blocks

Pointing at a line shows a grip on its left (`⋮⋮`). A block is a heading, a line of text, a list item with what is indented under it, a quote or a panel, a code block, or a table.

- **Drag the grip** to move the block. A line shows where it lands.
- **Click the grip** to select the block and open its menu: turn it into text, a heading, a list, a quote or a code block; duplicate it; move it up or down; copy, cut, comment or delete it.
- **The `+`** left of the grip adds a line under the block and opens the `/` list.
- `Alt + Up` and `Alt + Down` move the block of the cursor. In a table, they move its row.

Blank lines between blocks travel with them. The first line, the title of the note, stays first.

## Links in the text

- `[text](address)` is a link to an address with a protocol (`https://`, `mailto:`…). A file of the vault is linked with `[[name]]` instead.
- `Ctrl + K` makes the selection a link, `[text](address)`. On a link, it selects the address to change it. It does not work over several cells of a table.
- `Ctrl + V` over a selection: a pasted address makes it a link.
- `Ctrl + click` opens a `[[link]]`, a `#tag`, a URL or a `[text](address)` link.
- `Ctrl + click` on a footnote reference jumps to its definition; on the definition's label, it cycles through its references.

Links between notes are covered in [Links, embeds and files](links.md).

## Several cursors

- `Ctrl + D` selects the word under the cursor. Pressed again, it adds a cursor on its next occurrence.
- `Alt + click` adds a cursor where you click (not in a table).

What you type, delete or move then applies to every cursor, and one undo undoes it for all. `Esc` goes back to one cursor.

## Outline

`Ctrl + Shift + O` (or **Outline of the note** in the palette) shows the Outline view of the [right panel](navigation.md#the-right-panel). It lists the headings of the note, indented by level. Press the same chord again to hide the panel.

- The heading the cursor is in is highlighted.
- Click a heading to move the cursor there.
- The arrow beside a heading folds the part of the note under it.
- The outline is one view of the right panel, with the Comments, Versions and Assistant views. Only one shows at a time: a view's key takes the panel from the one on display.

Headings inside code blocks are not listed.

## Editing keys

| Key | Action |
|---|---|
| `Ctrl + Z`, `Ctrl + Shift + Z` (or `Ctrl + Y`) | undo, redo |
| `Ctrl + ←` `→`, `Ctrl + Backspace` | move, delete by word |
| `Ctrl + Home`, `Ctrl + End` | start, end of the note |
| `Ctrl + A` `C` `X` `V` | select all, copy, cut, paste |
| Double click, triple click | select a word, a line. Keep dragging to extend by words, by lines. |
| `Ctrl + +` (or `Ctrl + =`), `Ctrl + -`, `Ctrl + 0` | bigger, smaller, default text size |

## Versions

- **Save a version**: `Ctrl + Alt + S`, or `save a version` in the palette. It keeps the note as it is now as a numbered version (1, 2, 3…), with its author and an optional line on what changed: type it and press Enter, or Enter alone to skip it, Escape to cancel.
- **Nothing changed**: when the text is the same as the last version, the status line says `Nothing changed since revision N`, and nothing is saved.
- **Author**: `revision author…` in the palette sets the name on your versions. See [Settings](settings.md#revision-author).
- **Where they are**: in the hidden `.inkuno` folder of the vault, next to the note's path (`.inkuno/revisions/ideas/plan.md/0002.md`). The tree, the search and the recent notes do not show them. A note that is renamed or moved takes its versions with it; a deleted one keeps them in `.inkuno/trash/.revisions`.
- **Scratch notes** keep their versions in the scratch folder, the same way (`.inkuno/revisions` there too).
- **Clear history**: the button of the Versions view, or `clear the history of the note` in the palette, deletes every saved version of the note. The note keeps its text. Inkuno asks first, saying how many versions go; the default answer is **Cancel**.
- **Purge all versions**: `purge all saved versions` in the palette, or **Purge versions…** in [Settings](settings.md) → Files, deletes the versions of every note of the vault, and those of the notes in the trash. The notes stay. It asks first, saying how many versions go; this cannot be undone.
- **The Versions view**: `Versions of the note` in the palette (`history` finds it too) shows the Versions view of the right panel, which lists the versions of the note in the active tab, newest first: `#12`, the author, a `· auto` mark for a version an agent's write left, the note's line, and the date in your local time, to the minute. Up and Down move, Enter compares, Escape goes back to the note.
- **Compare**: Enter or a click on a version, or `Compare with the note now` in its menu, opens the version in a tab of its own, titled `Note · #12 ↔ now`. The lines the version had and the note has lost are red and struck through; the new lines are green. The compare shows the note as it is now, unsaved edits included, and does not follow later edits.
- **A compare is read-only**: you can select, copy, search and scroll it, but not type, paste, cut or accept or reject a change in it. It is never saved: closing it asks nothing, and it does not come back at the next start.
- **Not offered**: a compare of two equal texts says `Nothing changed since version N`; one whose version or note holds pending changes asks you to accept or reject them first. `Copy this version's text` in the menu puts a version's text on the clipboard.
- **Restore this version**: the menu's last entry proposes the version's text as the note's new text, as pending changes, the way an agent's proposal lands: the changes are green and red until you accept or reject them, one undo takes the restore back, and the note's versions get two automatic ones (the text before, then the restored text). It needs the note open in its tab and no pending changes in it.
- **Reading them**: the versions are plain Markdown files. The [command line](agents.md#commands) lists, shows and compares them (`inkuno rev list`, `inkuno rev show`, `inkuno rev diff`).

## Scratch notes

- **New scratch note**: `Ctrl + N`, or `new scratch note` in the palette. It opens in a tab of its own, the cursor in it, for a thought you do not want to file yet. No vault is needed.
- **Where it lives**: a scratch note is a plain `.md` file in the scratch folder. While a vault is open, that folder is the vault's own hidden `.inkuno/scratch`, so the notes travel with the vault. With no vault open, it is the app's own folder (`inkuno/scratch` in the config folder: `~/.config` on Linux, `~/Library/Application Support` on macOS), or the folder chosen in [Settings](settings.md) → Files, which is used the next time Inkuno starts. The folder has the vault's layout: `.inkuno/trash` and `.inkuno/revisions`. The vault's search, links, tree and recent notes never see it.
- **Switching vaults**: the Scratch section follows the vault that is open. Opening another vault shows its scratch notes; the notes of the vault you left stay in its `.inkuno/scratch`. Nothing is moved for you: a scratch note written before this change, in the app's own folder, is listed only while no vault is open. Nothing moves it: copy it into a vault's folder by hand to file it.
- **The list**: the Scratch section at the foot of the sidebar, and `scratch notes` in the palette, list the notes with text, newest first, each by its first line with the date and time it was made. Click or Enter opens one in a tab. Its menu (right click) gives **Keep in vault…** and **Delete**; the `Delete` key deletes the selected notes at once. A deleted scratch note goes to `.inkuno/trash` inside the scratch folder, under its name (numbered when taken), so nothing is lost on disk until the trash is emptied.
- **Recognising it**: a scratch note's tab shows `· Scratch` after its title, and the window title says so. `Keep this scratch note in the vault` in the palette is offered only while one is shown.
- **Restart**: the scratch notes open in tabs come back with the rest of the tabs when you start the app again, with or without a vault.
- **Saved as you type**: the file is written a moment after each change, and it is named after the moment it was made, such as `2026-11-14-103200.md`.
- **Closing it**: a scratch note that is blank goes with its tab, its file deleted. One with text asks what becomes of it: **Keep as scratch** (the default, `Enter`) closes the tab and leaves the file in the scratch folder; **Keep in vault…** moves the note into the vault under its first line, in the folder selected in the tree (or the vault root), and the tab stays open as a note; **Discard** moves the file to the scratch folder's `.inkuno/trash`. `Escape` cancels the close. Quitting the app or closing the window never asks: the note is already on disk.
- **A note in the vault**: `Ctrl + Alt + N` (`new note in folder` in the palette) makes a note straight in the vault, in the folder selected in the tree, as before.
