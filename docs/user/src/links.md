# Links, embeds and files

## Links between notes

- `[[` suggests your notes. A link to a note that does not exist creates it.
- `[[Groceries]]` finds the note by file name, in any subfolder, ignoring case.
- `[[Note|alias]]` shows another text. `[[Note#Heading]]` points at a heading.
- `@` suggests days and links to the daily note of that day: `@today`, `@tomorrow`, `@yesterday`, a weekday (`@monday`: the next one, never today), or a date (`@2026-10-09`). French names work too (`@demain`, `@lundi`). An address such as `name@domain` suggests nothing.
- `Ctrl + click` opens a link. `Ctrl + Shift + click` opens it in the pane beside.
- Each name in the `aliases` of a note's front matter is another name for it: suggested after `[[`, and followed by links.

When a note is renamed, the links to it follow. See [Renaming](vault.md#names-and-renaming).

## Tags

A `#tag` in the text, or a `tags` key in the front matter, tags a note.

- `#` in the palette lists the notes carrying a tag.
- `Ctrl + click` opens a tag of the text.

## Pictures

`![](picture.png)` or `![[picture.png]]` shows the picture under its line: PNG, JPEG, GIF, WebP, SVG, BMP, TIFF or AVIF. Inkuno looks for it next to the note, then at the top of the vault, then by its file name anywhere in the vault.

- Off the line you are editing, the source is hidden and the picture stands alone, centred. A picture of half the text column or more fills the column; a narrower one keeps its size. Its alternative text, or its file name if it has none, is written dimmed under it.
- Type on its line, or click the picture, to see the source again.
- `Ctrl + V` with a picture in the clipboard saves it next to the note and inserts its `![](…)` line.
- Typing `![[` suggests the pictures of the vault.
- **Drop a file** on the note (on iOS, drop or paste a picture): it is copied into the vault's `Attachments/` folder, under the same folders as the note, and named after the note, then the file: a picture dropped on `Notes/Career.md` becomes `Attachments/Notes/Career - screen 1.png`, inserted as `![Career - screen 1.png](../Attachments/Notes/Career%20-%20screen%201.png)` on its own line. A name that says nothing (`image.png`, a camera's `IMG_0042`, a pasted picture) gives way to the date and time, `Career - 2026-12-12 09.41.05.png`. Another file becomes a link. A name already taken is never overwritten: a different file gets ` 2`, ` 3`… before its extension, and the same file is reused. A note outside a vault keeps its files in the `assets/` folder beside it. A dropped picture asks for its name first, the name it would get filled in and selected: type another one and press `Enter` (or **Add**) to keep it under that name, its extension kept, or press `Escape` (or **Skip**) to leave the picture out. Several pictures are named one after the other. A pasted picture is kept under its own name without asking. One `Ctrl + Z` takes back the other files of a drop, and one more each picture.
- **Links out of the vault**: a relative link can climb out of the vault, as `[CV](../../Cloud%20Documents/CV.pdf)` does from a vault kept beside a `Cloud Documents` folder. On the desktop it opens the file the usual way (a PDF in its application, a note in a tab). On iOS a picture or PDF opens in Quick Look; the first time a link points outside the notes folder, Inkuno asks you to choose that folder once, since iOS lets an app read only the folders you pick.
- **Web pictures**: `![](https://…)` and `<img src="https://…">` are fetched once, then kept on disk. The fetch needs the system `curl` and gives up after 10 seconds or a picture over 20 MB. The `width` and `height` of an `<img>` are honoured. A picture is never wider than the text column.
- A picture that is still loading, is not found, cannot be fetched or is not an image shows a box with its alternative text and what is wrong.
- **Enlarge**: point at a picture (PNG, JPEG, GIF, WebP…), a formula, an SVG or a Mermaid diagram, and a magnifier button appears at its corner, or beside it when it is too small to hold it. It opens a viewer: `Ctrl + wheel` zooms around the pointer, and dragging moves the picture.
- A click on the picture places the cursor on its line, which shows the source. A missing or unreadable picture has no button.

Pictures are part of the vault. See [Files on disk](vault.md#pictures-and-other-files).
