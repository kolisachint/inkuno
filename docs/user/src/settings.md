# Settings and appearance

Every choice is in the **Settings** tab, `Ctrl + ,` (also the foot of the sidebar), with the pages Appearance, Editor, Files, Windows, Shortcuts and About. Each choice is also a command of the palette: type its name, and see the result at once.

## Theme

Type `theme` in the palette.

- 16 themes: Dark and Light, Inkuno Dark and Inkuno Light, Dracula, One Dark, Gruvbox (dark and light), Nord, Catppuccin (Mocha and Latte), Tokyo Night, Rosé Pine, Solarized (dark and light), Sepia.
- Each theme is applied as you move through the list, so you see it before choosing. `Enter` keeps it, `Esc` goes back to the one you had.
- `Default` follows the light or dark setting of your system, with Light or Dark.
- In every theme, links, secondary text and the titles of colored panels are adjusted to a contrast of at least 4.5:1 (WCAG AA).

**The look.** Every theme has the same layout, and it is flat. Themes change only colours, fonts and sizes. The sidebar sits on the window itself, with no panel, border or shadow. The note is a flat sheet, flush with the top, right and bottom edges of the window, without rounded corners or borders; its left edge has one faint shadow to set it apart from the sidebar. Tables and code blocks have a fine line; the lines of a table, a code block and an image are drawn at least 3:1 against what is under them.

**The look, other themes.** The window is a warm ground, a little darker than the page. The note, the panel and the right dock lie on it as rounded sheets, eight pixels apart.

- The focused pane's active tab is solid, and the other pane's tabs are dimmed.
- The open row of a list, a tag in the text, a commented passage and the current tab take the accent colour as text.
- Tables and code blocks have a rounded band.
- Menus, the palette, help and notices float above, with a shadow.

Page titles follow your text font too, Inter by default.

## Fonts

Inkuno carries Inter (text and titles), JetBrains Mono (code) and STIX Two Math (the LaTeX formulas), all under the SIL Open Font License (`crates/inkuno-ui/assets/fonts/`, and the STIX notice `LICENSE-STIX-Two-Math.txt`). So it looks the same everywhere, with nothing to install.

Without a choice, Inkuno uses these faces:

- for the text: **Inter**;
- for the code: **JetBrains Mono**;
- for the formulas: **STIX Two Math**.

- Type `font` in the palette to choose another font, for the app or for the code, among those installed on your system. Type in the list to filter it. Your choice wins over these defaults; the list's `Default` goes back to them. Hiragino Sans (on a Mac) and PlemolJP Console NF are in these lists when they are installed, and are used only when you choose them.
- Type `math font` (or use the **Math font** row of Settings → Editor) to set the formulas in another font. The list offers STIX Two Math first, then the installed fonts that have a math table (a `MATH` table, such as Latin Modern Math or XITS Math). A formula that cannot be drawn in the chosen font is drawn in STIX Two Math.
- Ideograms and emoji, which the bundled fonts do not draw, come from a font of your system.
- A variable font cannot be emboldened. See [Troubleshooting](troubleshooting.md#bold-text-is-not-bold).

## Text size

`Ctrl + +` and `Ctrl + -` change the size, `Ctrl + 0` restores the default.

Headings, code and the width of the text column scale with it. The interface around the note (sidebar, panel, menus, palette, help) follows too, from 85 % to 150 %, so it stays usable at either end.

## Line spacing

- **Settings > Appearance > Line spacing**, or `line spacing…` in the palette: **Compact** (0.9), **Normal** (the default), **Relaxed** (1.15) or **Loose** (1.3), times the line height of the text.
- It applies to the text, the headings, the code blocks and the rows of tables.

## Line numbers, code line numbers and restored tabs

- **Settings > Editor > Line numbers**: the number of each line of the note's file, in a faint column left of the text, the same numbers the Review view and `git` use. Text the file does not hold (a pending change's added text and its marks) has no number. A wrapped line has one number, on its first row. On by default.
- **Settings > Editor > Code line numbers**: the numbers beside the lines of a code block. On by default. While **Line numbers** is on, the code blocks show no numbers of their own.
- **Settings > Files > Open last notes on start**: when off, Inkuno starts with one empty pane instead of the tabs of last time. On by default.
- **Settings > Windows > On launch**: which windows come back when Inkuno starts: all of them, the last folder only, or a blank note (which is the same as turning the tabs off). **Open folder** says whether a folder you choose opens in this window or in a new one. See [Windows](windows.md).
- **Settings > Files > Config files**: **Show folder** opens the configuration folder, with `themes.json` and `keybindings.json`. Both are reloaded as soon as they are saved.

## Page width

`page width` in the palette sets how wide the text column is: narrow, normal, wide, or the full window.

Tables, code blocks and figures always stay inside the text column, never wider. A small table keeps its own size. A wide one fits the column: its cells wrap and long words break; only when even its narrowest columns do not fit does it scroll sideways inside the column, with a thin bar under its last line. Each table and code block has a word-wrap switch (`↩`) at its top right: off, its lines keep their length and the block scrolls sideways inside the column.

## Formatting bar and animations

- `formatting bar` in the palette shows or hides the [formatting bar](writing.md#the-formatting-bar) under the note.
- `animations` in the palette turns the short fades off. When on, the panel, the formatting bar and a folder of the tree fade in over about 0.13 s as they open. Nothing moves on typing, scrolling or the caret, and no fade delays a result. Hovers and closing are instant.

## Revision author

- `revision author…` in the palette sets the name on the versions you save. Enter keeps it, Escape keeps the old one. Empty keeps the default.
- The default is the `INKUNO_AUTHOR` environment variable, else your system user name, else `unknown`.

## Assistant command

- `Assistant command…` in the palette sets the command that starts the [Assistant](assistant.md). The default is `hoocode`. An empty entry returns to the default.
- Inkuno stores no keys. Login stays in hoocode; the model is set in hoocode, or with `--model` in the command.
- The command is split at spaces. See [Assistant](assistant.md#the-setting) for the rules and an example.

## Language

The interface is in English.

## The settings file

These choices are kept in a file named `settings`, in the [configuration folder](vault.md#configuration-files). It holds one `key=value` per line:

| Key | Values | Set by |
|---|---|---|
| `theme` | the name of a theme | `theme` |
| `font`, `mono` | the font of the app, of the code | `font` |
| `math` | the font of the LaTeX formulas, empty for STIX Two Math | `math font` |
| `size` | the text size | `Ctrl + +`, `Ctrl + -`, `Ctrl + 0` |
| `page` | `narrow`, `normal`, `wide`, `full` | `page width` |
| `wide` | `column`, `center` (no longer used: wide blocks always stay in the column; an older file that has it still loads) | — |
| `bar` | `on`, `off` | `formatting bar` |
| `motion` | `on`, `off` | `animations` |
| `author` | any line of text | `revision author…` (empty: the default) |
| `assistant` | the command that starts the [Assistant](assistant.md), `hoocode` by default | `Assistant command…` (empty: the default) |
| `scratch` | the folder of the [scratch notes](writing.md#scratch-notes) while no vault is open, an absolute path | Settings → Files → **Choose…**, **Reset** (empty: `inkuno/scratch` in the configuration folder). Read when Inkuno starts. With a vault open, its `.inkuno/scratch` is used instead |

## Files

The Files page of the Settings tab shows the vault folder, the scratch folder, the trash and the saved versions.

- **Scratch folder**: with a vault open, it is the vault's `.inkuno/scratch`. With no vault open, **Choose…** picks another folder for the scratch notes, **Reset** goes back to the default. The new folder is used the next time Inkuno starts; the notes already written stay in the old one. It gets the vault's layout (`.inkuno/trash`, `.inkuno/revisions`).
- **Open Trash** lists what is in the trash, to put an item back (the `trash` list of the palette).
- **Empty the trash…** and **Purge versions…** delete for good, after a question that says how many items or versions go. The default answer is **Cancel**. See [the trash](navigation.md#the-trash) and [versions](writing.md#versions).

## Changing a shortcut

The Shortcuts page of the Settings tab (`F1`, or `Ctrl+,` then Shortcuts) lists every shortcut, and lets you give any of them other keys.

- **Change**: click the keys of a row, or move to it with `Down` and press `Enter`. The row waits, and the next combination you press becomes its shortcut, at once. `Esc` cancels. `Backspace` leaves the action with no shortcut.
- **Conflicts**: a combination already used where the action applies is not taken. The row says by which action. `Enter` (**Replace**) gives it to the new one, and the other is left without a shortcut. The same keys in two views that never meet (a table and a diagram) are not a conflict.
- **Refused keys**: a key alone that types text, and the keys the text and the views need (`Enter`, `Tab`, the arrows…), are refused, with the reason. A combination your system usually keeps for itself is accepted with a warning.
- **Reset**: a changed row is highlighted and has a **default** button. **Reset all**, at the top of the panel, puts every shortcut back.
- The right-click menus and the palette show the keys in effect next to each action, so a change made here shows there too.
- Rows without a button are not key bindings (a click, a palette command, something you type). The search finds them, but they cannot be changed.

**The `keys` file.** Only what you changed is kept, one `action=keys` line each, in the `keys` file of the configuration folder, next to `settings`. `secondary` stands for `Cmd` on macOS and `Ctrl` elsewhere. A line that cannot be used (unknown action, unreadable keys, keys already taken) is ignored and reported at launch; the default stays.

## Changing shortcuts from a file

The Shortcuts page is the easy way. A JSON file does the same, for every action, and can be edited with any text editor.

- **Where**: `keybindings.json` in the [configuration folder](vault.md#configuration-files): `~/.config/inkuno/` on Linux, `~/Library/Application Support/inkuno/` on macOS.
- **Which file wins**: when `keybindings.json` is there and not empty, it is the one read. It is reloaded while the app runs, so an edit applies as soon as the file is saved. The older `keys` file is only read while it is absent. The Shortcuts page saves its changes to `keys`, so once `keybindings.json` exists, edit that file to change shortcuts.
- **Shape**:

```json
{
  "version": 1,
  "bindings": { "app::ToggleFocus": ["f8"], "nav::ShowTree": [] },
  "reset": ["app::ToggleTitleBar"]
}
```

- **Action names**: `group::Name`, as the code names them: `app::` for the window (`app::OpenPalette`, `app::ToggleFocus`), `editor::` for the note (`editor::Bold`), `nav::` for the panel (`nav::ShowTree`). Only an action that has a line on the Shortcuts page can be changed. The code keeps the list (`help_sections` in `crates/inkuno/src/shell/keymap.rs`).
- **Chords**: one chord per action, in the form `secondary-shift-p`, `alt-left`, `ctrl-tab` or `f9`. `secondary` is `Cmd` on macOS and `Ctrl` elsewhere. `""` or `[]` leaves the action with no shortcut. `reset` restores the default keys of the actions it names.
- **Faults**: an entry that cannot be used is ignored on its own, and the default stays. `inkuno --check-config` reports an unreadable chord, or a chord given to two actions, and exits with `1`. An unknown action name is not caught there: the app reports it when it starts.

## Editing the config files live

`keybindings.json`, `themes.json` and `settings` (in the [configuration folder](vault.md#configuration-files)) are reloaded while Inkuno runs: save the file, and the shortcuts, the themes and the appearance update in the window, with no restart. A file that does not parse keeps the state in force and a message names it; fix the file and save again. `inkuno --check-config` lists what is wrong with each file.
