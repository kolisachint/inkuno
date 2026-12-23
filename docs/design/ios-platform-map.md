**Status: complete.** The native app keeps all vault I/O in Swift (`FileManager` plus `NSFileCoordinator`) and sends the rules, names, sorting, indexing and Markdown layout to the Rust core over UniFFI. Read-only; nothing was edited or run.

Caveats: function names are cited, line numbers only where the line was read. Core signatures come from their Swift call sites. "No UIDocumentPicker" is from semantic search.

## 1. Vault access

**Files:** `Vault/VaultStore.swift` (core of it), `Vault/VaultTrash.swift`, `Vault/FolderLayout.swift`, `Vault/ScratchStore.swift`, `Vault/VaultSync.swift`, `Vault/NoteFilePresenter.swift`, `Vault/VaultEntry.swift`, `Vault/ViewCache.swift`, `Vault/RecentPages.swift`, `Vault/TaskBook.swift`.

**Folder picker.** No direct `UIDocumentPickerViewController` was found. The app uses SwiftUI `.fileImporter(isPresented:allowedContentTypes: [.folder])` in `Views/OnboardingView.swift`, `Views/SettingsView.swift` ("Change folder…"), and `Views/NoteView.swift` (linked folders outside the vault). Each success calls `VaultStore.chooseVault(url)` or `addLinkedFolder(url)`.

**Bookmarks (`VaultStore`)**
- `chooseVault(_:)`: `startAccessingSecurityScopedResource()`, then `url.bookmarkData()`, saved to `UserDefaults` key `inkuno.vaultBookmark`. It stops any previous scope and clears the index.
- `restoreBookmark()` (called from `init`): `URL(resolvingBookmarkData:options:[] ...)`, starts access, and re-saves a fresh bookmark if stale. If resolution fails it removes the key and shows onboarding.
- Linked folders: `addLinkedFolder(_:)`, `restoreLinkedFolders()`, `canReach(_:)`, `linkedFileURL(path:)`. Bookmark array in `inkuno.linkedFolderBookmarks`. Each keeps its scope open.
- Debug only: `-InkunoVaultPath` skips the picker.

**Listing**
- `VaultStore.scan(_:)` is the one place a folder is read. It calls `FileManager.contentsOfDirectory(at:includingPropertiesForKeys:[isDirectory, contentModificationDate, isUbiquitousItem, ubiquitousItemDownloadingStatus])`, inside a coordinated read.
- Per item it builds `RawDirItem { name, isDir, notDownloaded (ubiquitous && status == .notDownloaded), mtimeUnix }`.
- It calls core `classifyAndSortEntries(items:)` (`crates/inkuno-ffi/src/vault.rs:75`). The core drops hidden and other files, maps `.Name.md.icloud` to its real name with `notDownloaded`, and sorts folders first then natural order.
- Output is `VaultEntry { url, kind(folder|note|page|image), notDownloaded, modified, title }`.
- Walks: `walk(from:)` (iterative, coordinated per folder) returns `VaultWalk { notes, images, pages, folders }`. `walkInBackground()` runs it detached. Also `allNotes`, `allPages`, `allImages`, `folderEntries`, `allFolders`, `entries(in:)`, `entriesInBackground`.

**Reads and writes**
- `readNote(at:)`: throws `notDownloaded` and calls `startDownloadingUbiquitousItem` when only the placeholder `folder/.Name.md.icloud` exists.
- `readNoteInBackground(at:)` / `readNotePrefixInBackground(at:limit:)`: same placeholder rule, coordinated read on a detached task. The file is stat'd before the read.
- `NoteTextCache` (`VaultStore.swift`, capacity 32): text keyed by URL, valid only while mtime and size match. `cachedNoteText` is one stat, no coordination.
- `writeNote(_:to:)`: `coordinateWrite(url, options: .forReplacing)` with `Data.write(options: .atomic)`, then `indexNote`.
- `createNote(at:text:)`: `.withoutOverwriting`, refuses if the file or its placeholder exists. `createIfMissing`, `newNoteURL(in:)` (core `untitledNoteName`), `openToday()` (core `dailyNoteName`).
- `saveNote(_:to:base:)` is the conflict-aware save, in one coordinated `.forReplacing` write. It reads disk, then core `reconcileSave(base, ours, disk)`:
  - `.ours`: write editor text.
  - `.merged`: write core `mergeTexts` result.
  - `.clash`: write editor text, then create `conflictCopyName(name, date)` (`Name (conflict YYYY-MM-DD).md`) with `.withoutOverwriting`.
- `coordinateRead` / `coordinateWrite` are the generic wrappers. `coordinateMove` uses the two-URL `coordinate(writingItemAt:…writingItemAt:)`.

**Trash (`VaultTrash.swift`, `FolderLayout.swift`)**
- Layout comes from core paths: trash `.inkuno/trash/`, revision bin `.inkuno/trash/.revisions/`, histories `.inkuno/revisions/<note rel>/NNNN.md`, pending `.inkuno/pending/<rel>.json`, origin records `.inkuno/trash-origin/<trashed name>.txt`, marker `.inkuno/layout` containing `"2\n"`.
- `trashItem(at:)`: `FolderLayout.migrate` and `makeTrash`, then `trashName(name, taken)` into the bin, then `coordinateMove`. It moves the history and pending list into the bin under the trashed name.
- It writes the origin record: origin folder, plus the file's `.systemFileNumber` (inode). `restoreFromTrash(at:)` reads the record back and validates the file number. It recreates the origin folder if it is gone, then moves the item back under a free name.
- `trashedNotes()` lists `.md` in the bin, newest first. `trashItemURLs()` and `emptyTrash(confirmed:)` are the only deletions, plus `purgeRevisions()` and `clearHistory(of:)`.
- `renameItem`, `renameRelinking` (rewrites `[[links]]` via core `relinkPlan` and `applyRelink`), `moveItem(at:toFolder:)`, `duplicateItem`, `createFolder`, `copyLink` (core `markdownLink`).
- Versions: `saveVersion`, `restoreVersion`, `revisionHeaders` (reads only up to the closing `---`), `readRevisionText`, all using core `revisionPrepareSave` and friends.
- Pending changes: `pendingEntries`, `writePendingEntries`, `acceptPendingEntry`, `rejectPendingEntry`, `resolveAllPending` (core `sidecarParse`, `sidecarRender`, and the `*Pending*` functions).

**Scratch (`ScratchStore.swift`)**
- `folder(forVault:)`: `<vault>/.inkuno/scratch/` when a vault is open, else `Application Support/Scratch`. Nothing is created until write.
- `create(in:now:)` (core `scratchName`, `freeFileName`), `list(in:)` (core `scratchNoteNames`), `title(of:)` (core `scratchTitle`), `discardIfBlank`, `cleanBlank` (run on launch and vault change in `InkunoApp`), `trash(_:in:)` into `folder/.inkuno/trash`.

**Conflict copies (`VaultSync.swift`)**
- `settleConflictCopies()` walks off-main and settles each `isConflictCopy` entry. `settleConflictCopy(at:)` reads both files, then core `settleConflictCopy(note, copy, lists, author, unixMillis)` returns `.keep | .same | .merged(text) | .review([PendingEntry])`.
- `.merged`: saves the old note as a revision ("Before merging a sync conflict"), then `writeNote`. `.review`: `writePendingEntries`. Then the copy goes to trash.
- Called on scene active (`RootView` in `InkunoApp.swift`) and on pull-to-refresh (`HomeView`).

**File presenter (`NoteFilePresenter.swift`)**
- `NSFilePresenter` on the open note. `presentedItemDidChange` and `presentedItemDidGain` call `checkDisk` on main. `presentedItemDidMove` follows renames.

## 2. Index building, Home, recent, recall

**Index (`VaultStore.swift`)**
- `VaultIndex` is the Rust index, through `InkunoCore`. Per-note input is `NoteInput { path, body, mtimeUnix }`.
- `loadIndex(refresh:)` is the normal entry point:
  - First build: `walk(from:)`, then `readIndex(root:notes:known:)` reads bodies with `coordinatedNoteText` in `DispatchQueue.concurrentPerform`, then `VaultIndex(notes:)`.
  - Refresh: reads only notes whose mtime differs from `indexedDates`, then `update(note:)` per changed note and `remove(path:)` for gone ones.
  - Writes during a load are queued in `writesDuringLoad` and replayed.
- `rebuildIndex()` and `searchIndex()` are the synchronous fallbacks.
- Kept current by `indexNote(at:text:)` (`update`, called from `writeNote`, `saveNote`, `createNote`, duplicate, and so on) and `indexRemoved(at:isFolder:)` (`remove`, or drop the index for a folder move). Pages and images are never indexed.
- Calls used: `recall(today: Ymd, nowUnix:)` (Home and `recalledNotes`), `backlinks(path:)` (`backlinks(to:)`), `resolve(name:)` (wiki-link open in `NoteView.openLink`), `fileBacklinks`. Palette search is not reviewed here.

**Home (`Views/HomeView.swift`, `Vault/ViewCache.swift`, `Vault/TaskBook.swift`)**
- `HomeView.reload(force:)`:
  1. `ViewCache.walk(in:force:)`: shared walk, fresh for 60 s and valid only while `changeCount` is unchanged.
  2. `TaskBook.snapshots(in:walk:)`: text of every non-placeholder note, cached by mtime, read through `VaultStore.readNotes`.
  3. `Lists` (`HomeView.lists`, off-main):
     - Daily note: the snapshot the core's `findDailyNote` picks (`Journal/YYYY/YYYYMMDD.md`, else a note still named `yyyy-mm-dd.md`). Its tasks come from core `tasksInNote` and its excerpt from `NoteExcerpt` (core `noteExcerpt`).
     - Today and overdue: `TaskBook.filter("today | overdue", …)` → core `filterTasks(query, notes, todayIso)`, first group.
     - Recent: 5 newest notes by mtime, excluding the daily note.
  4. `recall`: `vault.loadIndex().recall(today: CoreDates.ymd(now), nowUnix:)`. At most 3 cards.
  5. `HomeSnapshot` is stored in `ViewCache.setHome`, then `show()` assigns only what differs.
- Pages in Recent: `RecentPages` (UserDefaults `inkuno.recentPages.<vault>`, max 20). `pageRows` keeps only pages still on disk, then `mergedRecent` merges with notes, limit 5.
- "From a month ago" is a fixed section title (`HomeView.recallSection`). The rows are core `recall` output: daily notes from a week, month or year back, or an old note, max 3.
- Refresh triggers: `onAppear` shows cache; `refreshIfNeeded` on the task, on stack pop, and on tab show; `.inkunoVaultChanged`; the scene-active handler in `RootView`; pull-to-refresh (`settleConflictCopies`, `loadIndex(refresh: true)`, then `reload(force:)`).
- A task tick is `TaskBook.flip`: read note, core `tasksInNote`, then core `completeTaskLine(text, line, todayIso)`, then `writeNote`. Undo is `undoRoll` or flipping again.

## 3. Editor (TextKit 2)

**Files:** `Editor/LiveTextView.swift` (`EditorTextView: UITextView`, `LiveMarkdownEditor` wrapper, `DroppedPicture`), `Editor/MarkdownEditorController.swift` (the controller, all edit actions), `Editor/AccessoryBar.swift` (`EditorAccessoryBar`), `Editor/TextChange.swift` (diff via core `editSpan`), `Editor/MarkdownNames.swift`, `Editor/SlashSheet.swift`, `Editor/CommentPopover.swift`, `Editor/FigureViewer.swift`, `Editor/NoteName.swift`. The Markdown layer is in `ios/Packages/InkunoMarkdown/Sources/InkunoMarkdown/` (`CoreMarkdownProvider.swift`, `MarkdownStyler.swift`, `MarkdownLayoutProvider.swift`, `FigureCache.swift`).

1. Each keystroke: `textViewDidChange` calls `restyleAfterEdit()`. `TextChange` calls core `editSpan(old, new)` to get the changed span and `touchesFence`.
2. It calls `provider.documentLayout(text)`, which is core `documentLayout(text:)` over the whole note. It returns `LineLayout` per line (kind, heading level, marker length, code block and table block ranges, callout, hidden marker, quote prefix). `CommentFormat.parse` gives the comment passages.
3. Lines restyled = caret line(s) before and after, plus lines in the edit span. A fence change restyles all lines.
4. `style(lines)` runs `refreshFigureLayout` (`FigureBlock.detect`; renders on cache miss through core `renderMermaid` and `renderMath`, off-main) and `refreshImageLayout` (`provider.lineImages` → core `lineImages(line:)`).
5. `MarkdownStyler.style` writes attributes into the `NSTextStorage` with undo registration off. Per line it calls `provider.styleRuns` (core `lineStyleRuns`, plus `lineDateRuns` for `@day`, plus `taskChipsOn(line, todayIso)` for due, priority and repeat chips), and `codeStyleRuns(line, lang)` for code lines (core `codeStyleRuns`).
6. Typed text goes straight into UIKit. Only `"\n"` and `"\t"` are intercepted in `insertText` → `handleTyped`.
7. `onTextChange` writes the binding. `NoteView.scheduleSave` debounces 1 s (waits while composing), then `saveNote(text, to:, base: savedText)`.
8. Selection changes: `selectionChanged()` restyles only the line the caret left and entered, plus code fences and `revealedLines`.
9. Cursor-line reveal: markers hide (0.01 pt, clear) off the caret line and show faint on it, controlled by the "Show Markdown" setting (`showMarkdownOnLiveLine`). "Show Markdown" from the block menu adds `revealedLines`. Figures and pictures show source when the caret is in their lines.
10. Undo is the UIKit `undoManager`. Every edit goes through `replace(range, with:selection:)` or `applyEdit(TextEdit)`, so each is one undo step.
11. Taps: `handleTap` opens links, tags and dates (`linkAt`, `linkPosition`, `dayNamed`), comments, and code-block copy (`codeBlockBody`). A tap on a task box runs `taskBox(line:)`, then `completeTask(text, lineStartUtf16, todayIso)` via `applyEdit(keepSelection:)`.
12. Table scroll: a horizontal pan calls `style(block)` with `tableOffsets`.
13. Pictures: paste and drop go through `DroppedPicture.load` (NSItemProvider), then `onAttach` (`saveAttachment`), then `![name](link)` inserted at the caret.

**Accessory bar (`AccessoryBar.swift`, `perform(_:)` in the controller)**

| Button | Action | Ffi call |
|---|---|---|
| `/` slash | opens `SlashSheet`; `SlashItem.blockId` | core `insertBlock(text, caretUtf16, blockId)`; backlink opens the picker |
| `#` | replaces selection with `#` | none |
| `-` bullet | `turnLine(…, turn: .bullet)` | core `turnLine` |
| task checkbox | `turnLine(…, turn: .task)` | core `turnLine` |
| indent / outdent | `indent(outdent:)` | core `indentLines(text, startUtf16, endUtf16, outdent)` |
| undo | `undoManager.undo()` + restyle | none |
| Done | `resignFirstResponder` | none |

- Return on a list: `insertText("\n")` → `continueList()` → core `onEnterIn(line, colUtf16, inFence, quoted)`. The result is `.insert("\n"+next)` (replace at caret), `.clear` (delete the marker, length `markerLenUTF16`), or `.none` (UIKit default newline).
- Tab on a hardware keyboard: `indent(outdent: false)`.
- Formatting from the palette: `toggleStyle` (bold, italic) and `toggleHeading`.
- Block menu: `duplicateLines`, `deleteLines`, `selectedLinesText` (copy), and the comment flow (`CommentFormat.commented`).

## 4. Other platform specifics

- **Haptics:** one call only, `UIImpactFeedbackGenerator(style: .light)` after copying a code block (`MarkdownEditorController.swift`, `copyCodeBlock`).
- **Fonts:** bundled through `ios/Config/Info.plist` `UIAppFonts` (lines 27–41) and `ios/project.yml` resources. Inter, JetBrains Mono, and SourceSerif4-Semibold. At launch, `FigureFonts.registerOnce()` passes Inter and JetBrains bytes to core `registerFigureFonts(fonts:sans:mono:)`, then `FontSettings.applyMath()` (both in `InkunoApp.init`). `InkFontResolver` picks faces from `UIFont.familyNames`, with the user's choice from Settings (`inkuno.textFont`, `codeFont`, `mathFont`). A `didChange` notification restyles open notes.
- **Share:** `ShareLink` in `Views/HTMLPageView.swift`, `Views/ImageFileView.swift`, and `Editor/FigureViewer.swift` (`SharePreview`).
- **Clipboard:** `UIPasteboard.general` in `FileOps.copyLink`, `NoteView.copyMarkdown`, `copyBlock`, `copyFigure`, and code-block copy.
- **Open URL:** `UIApplication.shared.open` for `.url` links in the editor and for "Open in Safari?" alerts in `HTMLPageView` and `ImageFileView`. Pages cannot reach the network.
- **Quick Look:** `.quickLookPreview` in `NoteView` for linked non-note files.
- **Keyboard:** `inputAccessoryView = EditorAccessoryBar` (44 pt). `keyboardDismissMode = .interactive`. Smart quotes, dashes and insert/delete are off. `onEditingChanged` hides the note bar and pending pill while typing. Paste accepts images and text via `pasteConfiguration`.
- **Lifecycle:** `RootView` `scenePhase`: active posts `inkunoAppBecameActive` and `inkunoVaultChanged` and settles conflicts; background runs `beginBackgroundTask("inkuno.save")` and posts `inkunoAppWentBackground`, which flushes the open note.
- **Warm-up:** `MarkdownEditorController.warmUp()` runs 600 ms after launch.
- **Dynamic Type and theme:** `InkType.scaledSize`. The editor restyles on trait change.
- **Other UserDefaults keys:** `inkuno.savedTaskFilters`, `inkuno.layoutSettled.<root>`, `inkuno.author`, `inkuno.pageWidth`.
