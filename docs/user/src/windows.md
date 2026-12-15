# Windows

Inkuno can have several windows. Each one has its own folder, its own tabs and panes, and its own place on the screen.

## Opening a window

| Key | Action |
|---|---|
| `Ctrl + Shift + N` | **New Window**: an empty window, with no folder yet, beside the others |
| `Ctrl + Shift + W` | **Close Window**: its tabs are saved first; the other windows stay open |

- In the palette (`F10`), type `new window`, `open folder in new window` or `close window`.
- On macOS the **File** menu has **New Window**, **Open Folder…**, **Open Folder in New Window…** and **Close Window**.
- **Open Folder in New Window** asks for a folder and opens it in a window of its own.

## One window a folder

A folder is open in one window at a time. Open a folder that a window already shows, and that window comes to the front instead of a second one opening.

**Open Folder** (`Ctrl + O`) puts the folder in the window you are in, unless you changed **Settings > Windows > Open folder** to **In new window**. A window with no folder always takes the folder in place.

## Closing

- Closing a window saves its tabs, drops a scratch note left blank, and leaves the other windows as they are.
- Closing the last window quits Inkuno. `Ctrl + Q` saves every window first, and quits only if all of them could be saved.

## The next start

Inkuno remembers each window's folder, tabs, panes, shown tab and place on the screen. It saves them as they change and when you quit. **Settings > Windows > On launch** chooses what comes back:

- **Restore all windows**: every window of last time (the default).
- **Last folder only**: one window, on the folder you used last, with its tabs.
- **Blank note**: one window on that folder, on Home, with no tab of last time.

A folder that was moved or deleted shows the welcome page. A file that is gone is left out of its window's tabs.

A version of Inkuno with one window kept its tabs in the file `panes`; it is read once, as one window, when there is no saved session yet.

`inkuno show` reaches the window whose folder holds the file; see [Agents](agents.md).
