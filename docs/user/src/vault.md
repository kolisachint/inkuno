# Files on disk

A vault is an ordinary folder of plain files. Inkuno adds nothing to your notes that another Markdown app could not read.

## Notes

- One `.md` file per note. Notes in subfolders are found too. Hidden folders (`.git`…) are ignored.
- New notes are created at the top of the vault, or in the selected folder when the tree is on display.
- A note is saved shortly after you stop typing, and when you switch note or quit. Saving is atomic: a crash never leaves a half-written file.
- A note opens with the cursor at the start of its body, under its title and its front matter. What you type first goes into the text; it does not rename the note.

## Names and renaming

- A new note is named after its first line: `# Groceries` becomes `Groceries.md`. The file is renamed when you change that line.
- A new note you did not write in leaves no file behind. One with only a heading you typed goes to the Trash, and the message offers **Undo**. This is only for a note you have just made: Inkuno never removes a note that was already there.
- A note whose file name did not already match its first line (typical of an existing vault) keeps its name. It takes the name of its first line only once you add or change a `# ` title there.
- Renaming a note from the tree also rewrites its first line, when that line is its name.
- When a note is renamed, from the tree or by changing its first line, the `[[links]]` to its old name are rewritten in every note. They keep their `|alias` and `#heading`. After a change of title, this happens when you leave the note, not at each keystroke.
- If another note still carries the old name, the links are left alone: they may be meant for it.
- Nothing is ever overwritten. A name already taken is refused.

## Front matter

A YAML front matter is a block that starts on the first line with `---` and ends with `---` or `...`.

- It is shown dimmed, and never interpreted or rewritten. Renaming a note or rewriting its links leaves the block byte for byte as it was.
- The title of the note is the first line after it.
- Two keys are read:
  - `tags` (`tags: [a, b]`, `tags: a, b`, or a dashed list) count like `#tags` in the text;
  - each name in `aliases` is another name for the note, suggested after `[[` and followed by links.
- Other keys and nested YAML are ignored.

`/meta` inserts a front matter. See [Slash commands](writing.md#slash-commands).

## Pictures and other files

- **Pictures** are part of the vault. The tree lists them under the notes of their folder, with a picture icon, and the palette finds them by name. Opening one gives it a tab of its own, see [Tabs and panes](tabs-and-panes.md#pictures). It can be renamed (the notes that display it follow), moved or trashed like a note.
- **Pictures** shown and listed: `png`, `jpg`, `jpeg`, `gif`, `webp`, `svg`, `bmp`, `tif`, `tiff`, `avif`.
- **Attachments** are listed, found in the palette, linked with `[[name.pdf]]`, and open in the application of your system: `pdf`; video and audio (`mp4`, `m4v`, `mov`, `mkv`, `webm`, `avi`, `mp3`, `m4a`, `wav`, `ogg`, `opus`, `flac`); archives (`zip`, `7z`, `tar`, `gz`, `rar`); documents (`doc`, `docx`, `xls`, `xlsx`, `ppt`, `pptx`, `odt`, `ods`, `odp`, `epub`, `rtf`); text (`txt`, `json`, `xml`, `html` (but see below), `log`).
- **HTML files are attachments too, but open as a page on macOS and Linux; on Windows in the system's app.** See [Tabs and panes](tabs-and-panes.md#html-pages).
- **Tables** (`csv`, `tsv`) are listed and open as plain text.
- **Other files** stay in the folder, but Inkuno does not list them.

## Changes from other programs

What other programs change in the vault (a sync tool, a script, another editor) is picked up in about half a second, without restarting. Inkuno asks the system to report changes (inotify, FSEvents, ReadDirectoryChangesW).

- Notes and folders added, renamed or removed elsewhere show up in the tree and the palette.
- The note on display is read again when its file changes. If you were typing in that note at that moment, the other change is merged into your text as one undo step. When both changed the same lines, your version stays in the note, and the other one is written beside it as `Note (conflict <date>).md`, which Inkuno then [settles](sync.md#conflicts).
- Inkuno also looks at the vault every 30 seconds, in case an event got lost. When the system cannot watch the folder, it looks every two seconds. See [Troubleshooting](troubleshooting.md#changes-made-elsewhere-show-up-late).

## Backup

Type `back up` in the palette, and choose a folder. Inkuno writes there one archive of the whole vault, trash included, named after the vault and the date: `Notes 2026-10-09.tar.gz`. It is numbered if that name is taken.

A folder inside the vault is refused.

## Terminal

Type `terminal` in the palette to open the terminal of your system in the folder of the vault:

- Windows: Windows Terminal, or the console;
- macOS: Terminal;
- Linux: the one named in `$TERMINAL`, else the one of the desktop.

Inkuno has no terminal of its own.

## Messages

- **Status**: the outcome of an operation (a backup saved, a note restored, a failure) shows at the bottom right, with a spinner while it runs. A message goes away after four seconds (a long one stays a little longer), or as soon as you click it.
- **Failures** stay twelve seconds, until you click them or press `Esc`. They name the file and say why in words (`permission denied`, `not found`, `the disk is full`), never the raw system error.
- **Unreadable things say so**: a Mermaid diagram or a `$$` formula that cannot be drawn, and a picture that cannot be read (a corrupt file, one of 0 bytes), show « Unreadable figure », « Unreadable formula » or « Unreadable image » under their source. A picture opened alone says « Loading… » while a big one is read.
- **A missing or unreadable vault**: a vault that is no longer where the config left it is reported on the welcome page. A vault that cannot be read (no permission) says so in the panel, with the reason and the folder, instead of looking empty, and offers another vault. A folder inside it that cannot be read is marked « unreadable: » with the reason; the rest of the vault opens.
- **Empty lists say so**: an empty tree or recent list, a palette search with no result (or with one letter, too little for the text search), and a list page with no row each show one soft line instead of a blank page.

## Configuration files

Inkuno keeps its own state in a configuration folder, outside the vault:

| System | Folder |
|---|---|
| Linux | `~/.config/inkuno/` |
| macOS | `~/Library/Application Support/inkuno/` |
| Windows | `%APPDATA%\inkuno\` |

| File | Holds |
|---|---|
| `config` | the vault, and the notes you opened, most recent first |
| `layout` | the sidebar and the right panel |
| `session` | the [windows](windows.md): each one's folder, place, panes and tabs (`panes` is the older, one-window file, read when there is no `session`) |
| `settings` | the [appearance and other choices](settings.md#the-settings-file) |
| `keys` | the [shortcuts you changed](settings.md#changing-a-shortcut) |
| `crash` | the last crash, with the version of Inkuno, to attach to a bug report |

In the vault itself, Inkuno only writes `.inkuno-icons` (the [icons](navigation.md#icons) you gave), the hidden `.inkuno` folder (the trash, the saved versions, the pending changes), and, for a vault it [connects to git](sync.md#with-git), a `.gitignore` that leaves the trash out.
