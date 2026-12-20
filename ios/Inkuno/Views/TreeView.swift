import SwiftUI
import UIKit
import InkunoCore
import InkunoMarkdown

/// One folder of the vault: the Notes tab's first page (the root) or a folder pushed from it: folders, then notes,
/// and at the root the Scratch section (new scratch note, then the scratch notes, newest first), then More (Trash and
/// Settings) and the count of notes. The root and a folder under it have their name as a big serif title in the list
/// (prototype v6.3), a folder's with a ▾ that opens its path (prototype v6.2 row 9); the section labels are in sentence
/// case. Each note's row has the start of its text under its title. An empty folder shows "This folder is empty. Tap the options button to add a note or a folder."
/// The compose button adds a note here; the options menu (sliders) adds a note or a folder here, and renames, moves or
/// trashes the folder on screen (not the root).
/// Long-press a row for its context menu (`FileItemMenu`): New note here and New folder here (folders), Rename, Move,
/// Duplicate (notes), Copy link (notes), Move to Trash. Renaming refuses a taken name, so nothing is overwritten.
struct TreeView: View {
    @Environment(VaultStore.self) private var vault
    @Environment(Navigator.self) private var nav
    let folder: URL
    @Binding var path: [Route]
    /// Opens the palette (search and commands), as the pull-down does on Home (see `RootView`).
    /// Opens the command palette, remembering the note on top (if any) for its This-note commands.
    var openPalette: () -> Void
    /// The notice the stack shows over its screens (see `RootView`).
    @Binding var notice: InkNotice?

    @State private var entries: [VaultEntry] = []
    @State private var childCounts: [URL: Int] = [:]
    @State private var error: String?
    /// The display title of each HTML page on screen (`<title>`, else the file name).
    @State private var pageTitles: [URL: String] = [:]
    /// The name sheet or move sheet on screen (`fileActions`).
    @State private var fileAction: FileAction?
    @State private var scratches: [ScratchItem] = []
    /// At the root: the items in the Trash, for the More section.
    @State private var trashCount = 0
    /// At the root: every note of the vault, for the line at the bottom. Nil until counted.
    @State private var noteCount: Int?
    /// The start of each note's text in the folder on screen, for the preview line of its row (`loadExcerpts`).
    @State private var excerpts: [URL: String] = [:]
    /// The excerpt of each note as last read, by its file and modification date: a note not changed since is not read again.
    @State private var excerptCache: [ExcerptKey: String] = [:]
    /// The run of `loadExcerpts` on screen; a newer run cancels it.
    @State private var excerptTask: Task<Void, Never>?

    private var isRoot: Bool {
        folder == vault.vaultURL
    }

    private var folders: [VaultEntry] {
        entries.filter { $0.kind == .folder }
    }

    private var notes: [VaultEntry] {
        entries.filter { $0.isNote }
    }

    var body: some View {
        ScrollViewReader { proxy in
            list
                // A tap on Notes in the tab bar while the root shows: back to the top.
                .onChange(of: nav.topRequest) { _, request in
                    guard isRoot, request?.tab == .notes else { return }
                    withAnimation { proxy.scrollTo(topRow, anchor: .top) }
                }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .background(InkColor.ground)
        .navigationTitle(isRoot ? "Notes" : folder.lastPathComponent)
        .navigationBarTitleDisplayMode(.inline)
        // The root hides the system bar (its buttons then sit in `rootTitle`); a folder under it keeps the bar.
        .toolbar(isRoot ? .hidden : .automatic, for: .navigationBar)
        .task(id: folder) { reload() }
        .task(id: folder) { await countNotes() }
        .onDisappear { excerptTask?.cancel() }
        // The pull-down reloads the folder and opens the palette, as on Home.
        .refreshable {
            reload()
            openPalette()
        }
        .toolbar {
            // The big title is in the list (`rootTitle`, `folderTitle`); the bar keeps its name only for Back.
            ToolbarItem(placement: .principal) {
                Color.clear.frame(width: 1, height: 1)
            }
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    newNote()
                } label: {
                    Image(systemName: "square.and.pencil")
                }
                .accessibilityLabel("New note here")
                .accessibilityIdentifier("folder.newNote")
            }
            ToolbarItem(placement: .topBarTrailing) {
                Menu {
                    folderMenu
                } label: {
                    Image(systemName: "slider.horizontal.3")
                }
                .accessibilityLabel("Folder options")
                .accessibilityIdentifier("folder.options")
            }
        }
        .fileActions($fileAction, notice: $notice, onDone: fileActionDone)
        .onReceive(NotificationCenter.default.publisher(for: .inkunoVaultChanged)) { _ in
            reload()
            Task { await countNotes() }
        }
        .inkTabBar()
    }

    /// The first row of the list, for a tap on Notes in the tab bar: the title row, which is always the first (`titleRow`).
    private var topRow: AnyHashable {
        AnyHashable(Self.titleRowID)
    }

    private static let titleRowID = "tree.title"
    private static let newScratchID = "tree.newScratch"

    /// The big title at the top of the list: the root's "Notes", or the folder's name (`folderTitle`).
    @ViewBuilder
    private var titleRow: some View {
        if isRoot {
            rootTitle
        } else {
            folderTitle
        }
    }

    /// The big title of the root: the serif "Notes" of the prototype's header (v6.3), in the list's first row,
    /// with the compose button and the options menu at its right (the root hides the system bar, so the toolbar's
    /// copies are for a folder under the root only).
    private var rootTitle: some View {
        HStack(spacing: 8) {
            Text("Notes")
                .font(InkType.serif(34, style: .largeTitle))
                .tracking(-0.68)
                .foregroundStyle(InkColor.ink)
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            Button {
                newNote()
            } label: {
                Image(systemName: "square.and.pencil")
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("New note here")
            .accessibilityIdentifier("folder.newNote")
            Menu {
                folderMenu
            } label: {
                Image(systemName: "slider.horizontal.3")
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("Folder options")
            .accessibilityIdentifier("folder.options")
        }
    }

    /// The big title of a folder under the root: its name with a ▾, which opens its path (prototype v6.2 `locMenu`).
    private var folderTitle: some View {
        Menu {
            FolderPathItems(folder: folder)
        } label: {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(folder.lastPathComponent)
                    .font(InkType.serif(34, style: .largeTitle))
                    .tracking(-0.68)
                    .foregroundStyle(InkColor.ink)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)
                Image(systemName: "chevron.down")
                    .font(InkType.scaled(17, weight: .semibold))
                    .foregroundStyle(InkColor.soft)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityLabel("\(folder.lastPathComponent): show the path")
        .accessibilityIdentifier("folder-title")
        .accessibilityAddTraits(.isHeader)
    }

    private var list: some View {
        List {
            Section {
                titleRow
                    .id(Self.titleRowID)
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets(top: InkMetrics.pageTopSpacing, leading: 4, bottom: InkMetrics.headerContentSpacing, trailing: 4))
            }
            if !folders.isEmpty {
                Section {
                    ForEach(folders) { entry in
                        NavigationLink(value: Route.tree(entry.url)) {
                            folderRow(entry)
                        }
                        .contextMenu {
                            FileItemMenu(isFolder: true) { perform($0, on: entry.url) }
                        }
                    }
                } header: {
                    InkSectionTitle("Folders", uppercase: false)
                }
            }
            if !notes.isEmpty {
                Section {
                    ForEach(notes) { entry in
                        if entry.kind == .page {
                            NavigationLink(value: Route.page(entry.url)) {
                                pageRow(entry)
                            }
                        } else if entry.kind == .image {
                            // An image named like a conflict copy still opens as an image: binary
                            // data is never merged as text.
                            NavigationLink(value: Route.image(entry.url)) {
                                imageRow(entry)
                            }
                        } else if entry.isConflictCopy {
                            NavigationLink(value: Route.conflict(entry.url)) {
                                conflictRow(entry)
                            }
                        } else {
                            NavigationLink(value: Route.note(entry.url)) {
                                NoteRow(entry: entry, snippet: excerpts[entry.url].flatMap { $0.isEmpty ? nil : $0 })
                            }
                            .contextMenu {
                                FileItemMenu(isFolder: false) { perform($0, on: entry.url) }
                            }
                        }
                    }
                } header: {
                    InkSectionTitle("Notes", uppercase: false)
                }
            }
            if isRoot {
                Section {
                    Button {
                        newScratch()
                    } label: {
                        Label("New scratch", systemImage: "pencil.and.scribble")
                            .font(InkType.rowTitle)
                            .foregroundStyle(InkColor.accent)
                    }
                    .id(Self.newScratchID)
                    ForEach(scratches) { scratch in
                        NavigationLink(value: Route.note(scratch.url)) {
                            scratchRow(scratch)
                        }
                        .contextMenu {
                            Button(role: .destructive) {
                                trashScratch(scratch.url)
                            } label: {
                                Label("Move to Trash", systemImage: "trash")
                            }
                        }
                    }
                } header: {
                    InkSectionTitle("Scratch", uppercase: false)
                }
                moreSection
            }
            if !isRoot, entries.isEmpty, error == nil {
                Section {
                    Text("This folder is empty. Tap the options button to add a note or a folder.")
                        .font(InkType.body)
                        .foregroundStyle(InkColor.soft)
                        .multilineTextAlignment(.center)
                        .frame(maxWidth: .infinity)
                }
            }
            if let error {
                Section {
                    Text(error)
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.red)
                }
            }
        }
    }

    /// At the root: Trash with its count, and Settings (prototype v6.2 Notes "More"), then the count of notes.
    private var moreSection: some View {
        Section {
            NavigationLink(value: Route.trash) {
                HStack(spacing: 12) {
                    Image(systemName: "trash")
                        .frame(width: InkMetrics.markerIconSize)
                        .foregroundStyle(InkColor.icon)
                    Text("Trash")
                        .font(InkType.rowTitle)
                        .foregroundStyle(InkColor.ink)
                    Spacer(minLength: 8)
                    if trashCount > 0 {
                        Text("\(trashCount)")
                            .font(InkType.caption)
                            .foregroundStyle(InkColor.faint)
                    }
                }
                .frame(minHeight: InkMetrics.rowMinHeight)
            }
            .accessibilityIdentifier("notes.trash")
            NavigationLink(value: Route.settings) {
                HStack(spacing: 12) {
                    Image(systemName: "gearshape")
                        .frame(width: InkMetrics.markerIconSize)
                        .foregroundStyle(InkColor.icon)
                    Text("Settings")
                        .font(InkType.rowTitle)
                        .foregroundStyle(InkColor.ink)
                }
                .frame(minHeight: InkMetrics.rowMinHeight)
            }
            .accessibilityIdentifier("notes.settings")
        } header: {
            InkSectionTitle("More", uppercase: false)
        } footer: {
            if let noteCount {
                Text("\(countLabel(n: UInt64(clamping: noteCount), one: "note", many: "notes")) in \(vault.displayName)")
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.faint)
                    .frame(maxWidth: .infinity)
                    .padding(.top, 8)
                    .accessibilityIdentifier("notes.count")
            }
        }
    }

    // MARK: Menus

    /// The ··· menu of the folder on screen (the prototype's `folderItems`): New note here, New folder here, and for
    /// a folder under the root, Rename, Move… and Move to Trash.
    @ViewBuilder
    private var folderMenu: some View {
        Button {
            newNote()
        } label: {
            Label("New note here", systemImage: "square.and.pencil")
        }
        Button {
            fileAction = .newFolder(in: folder)
        } label: {
            Label("New folder here", systemImage: "folder.badge.plus")
        }
        if !isRoot {
            Divider()
            Button {
                fileAction = .rename(folder)
            } label: {
                Label("Rename", systemImage: "pencil")
            }
            Button {
                fileAction = .move(folder)
            } label: {
                Label("Move…", systemImage: "folder")
            }
            Divider()
            Button(role: .destructive) {
                trash(folder)
            } label: {
                Label("Move to Trash", systemImage: "trash")
            }
        }
    }

    // MARK: Actions

    /// Runs what a row's long-press menu asked for on the note or folder at `url`.
    private func perform(_ item: FileMenuItem, on url: URL) {
        switch item {
        case .newNote:
            newNote(in: url)
        case .newFolder:
            fileAction = .newFolder(in: url)
        case .rename:
            fileAction = .rename(url)
        case .move:
            fileAction = .move(url)
        case .duplicate:
            run { try FileOps.duplicate(url, vault: vault) }
        case .copyLink:
            FileOps.copyLink(url, vault: vault, notice: $notice)
        case .trash:
            trash(url)
        }
    }

    /// Follows a rename or a move of what the stack shows: the folder on screen renamed takes its new route, moved
    /// away it pops back one level; a note on top renamed takes its new route.
    private func fileActionDone(_ result: FileActionResult) {
        switch result {
        case .renamed(let from, let to):
            if from == folder, path.last == .tree(folder) {
                path[path.count - 1] = .tree(to)
            } else if path.last == .note(from) {
                path[path.count - 1] = .note(to)
            }
        case .moved(let from, _):
            if from == folder, path.last == .tree(folder) {
                path.removeLast()
            }
        case .createdFolder:
            break
        }
        reload()
    }

    /// Moves the note or folder to the Trash, with Undo. The folder on screen trashed pops back one level.
    private func trash(_ url: URL) {
        run {
            try FileOps.trash(url, vault: vault, notice: $notice)
            if url == folder, path.last == .tree(folder) {
                path.removeLast()
            } else if path.last == .note(url), path.count > 1 {
                _ = path.popLast()
            }
            reload()
        }
    }

    /// Runs `work`, showing its error under the list.
    private func run(_ work: () throws -> Void) {
        do {
            try work()
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func folderRow(_ entry: VaultEntry) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "folder")
                .frame(width: InkMetrics.markerIconSize)
                .foregroundStyle(InkColor.icon)
            Text(entry.title)
                .font(InkType.rowTitle)
                .foregroundStyle(InkColor.ink)
            Spacer(minLength: 8)
            Text("\(childCounts[entry.url] ?? 0)")
                .font(InkType.caption)
                .foregroundStyle(InkColor.faint)
        }
        .frame(minHeight: InkMetrics.rowMinHeight)
    }

    /// An HTML page row: a page icon, the `<title>` (else the file name), an HTML tag and the age.
    private func pageRow(_ entry: VaultEntry) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "doc.richtext")
                .frame(width: InkMetrics.markerIconSize)
                .foregroundStyle(InkColor.icon)
            Text(pageTitles[entry.url] ?? entry.title)
                .font(InkType.rowTitle)
                .foregroundStyle(InkColor.ink)
                .lineLimit(1)
            Text("HTML")
                .font(InkType.caption)
                .foregroundStyle(InkColor.faint)
            Spacer(minLength: 8)
            Text(InkFormat.age(entry.modified))
                .font(InkType.caption)
                .foregroundStyle(InkColor.faint)
        }
        .frame(minHeight: InkMetrics.rowMinHeight)
    }

    /// An image row: an image icon, the file name and the age.
    private func imageRow(_ entry: VaultEntry) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "photo")
                .frame(width: InkMetrics.markerIconSize)
                .foregroundStyle(InkColor.icon)
            Text(entry.title)
                .font(InkType.rowTitle)
                .foregroundStyle(InkColor.ink)
                .lineLimit(1)
            Spacer(minLength: 8)
            Text(InkFormat.age(entry.modified))
                .font(InkType.caption)
                .foregroundStyle(InkColor.faint)
        }
        .frame(minHeight: InkMetrics.rowMinHeight)
    }

    /// A conflict-copy row: like a note, with a warning dot for the clash.
    private func conflictRow(_ entry: VaultEntry) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "doc.text")
                .frame(width: InkMetrics.markerIconSize)
                .foregroundStyle(InkColor.icon)
            Text(entry.title)
                .font(InkType.rowTitle)
                .foregroundStyle(InkColor.ink)
                .lineLimit(1)
            Circle()
                .fill(InkColor.alertWarning)
                .frame(width: 8, height: 8)
                .accessibilityLabel("Sync conflict")
            Spacer(minLength: 8)
            Text(InkFormat.age(entry.modified))
                .font(InkType.caption)
                .foregroundStyle(InkColor.faint)
        }
        .frame(minHeight: InkMetrics.rowMinHeight)
    }

    /// Reads the folder and the visible-entry count of each subfolder once, not on every render.
    /// HTML page titles come from the first 16 KB of each page, as the Mac tab names them.
    private func reload() {
        do {
            let listed = try vault.entries(in: folder)
            childCounts = Dictionary(uniqueKeysWithValues: try listed.filter { $0.kind == .folder }.map { entry in
                (entry.url, try vault.entries(in: entry.url).count)
            })
            entries = listed
            pageTitles = Dictionary(
                uniqueKeysWithValues: listed.filter { $0.kind == .page }.map { entry in
                    (entry.url, HTMLTitle.displayTitle(for: entry.url, vault: vault))
                }
            )
            scratches = isRoot ? scratchItems() : []
            trashCount = isRoot ? vault.trashItemCount() : 0
            error = nil
            // After `entries`, so the previews are read for the rows on screen (also after a pull or a file action).
            reloadExcerpts()
        } catch {
            entries = []
            childCounts = [:]
            pageTitles = [:]
            self.error = error.localizedDescription
        }
    }

    /// At the root: counts every note of the vault, off the main thread, for the line under More.
    private func countNotes() async {
        guard isRoot else { return }
        noteCount = (try? await vault.walkInBackground())?.notes.count
    }

    /// Starts the previews of the folder on screen, cancelling a run still going, so an older run never lands after a newer.
    private func reloadExcerpts() {
        excerptTask?.cancel()
        let listed = entries
        excerptTask = Task { await loadExcerpts(listed) }
    }

    /// Reads the start of each note's text in `listed` off the main thread, one at a time, for the preview line of its
    /// row: the first 4 KB, or the whole note when those hold no text line. A note not changed since it was read is not
    /// read again. A note still in iCloud is left out.
    private func loadExcerpts(_ listed: [VaultEntry]) async {
        var found: [URL: String] = [:]
        var cache: [ExcerptKey: String] = [:]
        for entry in listed where entry.kind == .note && !entry.notDownloaded {
            guard !Task.isCancelled else { return }
            let key = entry.modified.map { ExcerptKey(url: entry.url, modified: $0) }
            if let key, let cached = excerptCache[key] {
                found[entry.url] = cached
                cache[key] = cached
                continue
            }
            guard let head = try? await vault.readNotePrefixInBackground(at: entry.url, limit: Self.excerptBytes) else {
                continue
            }
            var excerpt = NoteExcerpt.of(head.text)
            if excerpt.isEmpty, !head.complete, let text = try? await vault.readNoteInBackground(at: entry.url) {
                excerpt = NoteExcerpt.of(text)
            }
            guard !Task.isCancelled else { return }
            found[entry.url] = excerpt
            if let key { cache[key] = excerpt }
        }
        guard !Task.isCancelled else { return }
        excerpts = found
        excerptCache = cache
    }

    /// The bytes of a note read for its preview line.
    private static let excerptBytes = 4096

    /// The scratch folder of the open vault (`ScratchStore.folder(forVault:)`).
    private var scratchFolder: URL {
        ScratchStore.folder(forVault: vault.vaultURL)
    }

    private func scratchItems() -> [ScratchItem] {
        ScratchStore.list(in: scratchFolder).map { url in
            ScratchItem(
                url: url,
                title: ScratchStore.title(of: url),
                modified: try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate
            )
        }
    }

    /// A new note in `target` (the folder on screen by default; `Untitled.md`, or the next free name), opened at once.
    /// The folder is listed again first, so the note is there when the screen is popped.
    private func newNote(in target: URL? = nil) {
        run {
            let url = try FileOps.newNote(in: target ?? folder, vault: vault)
            reload()
            path.append(.note(url))
        }
    }

    private func newScratch() {
        do {
            path.append(.note(try ScratchStore.create(in: scratchFolder)))
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func trashScratch(_ url: URL) {
        do {
            try ScratchStore.trash(url, in: scratchFolder)
            reload()
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func scratchRow(_ scratch: ScratchItem) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "pencil.and.scribble")
                .frame(width: InkMetrics.markerIconSize)
                .foregroundStyle(InkColor.icon)
            Text(scratch.title)
                .font(InkType.rowTitle)
                .foregroundStyle(InkColor.ink)
                .lineLimit(1)
            Spacer(minLength: 8)
            Text(InkFormat.age(scratch.modified))
                .font(InkType.caption)
                .foregroundStyle(InkColor.faint)
        }
        .frame(minHeight: InkMetrics.rowMinHeight)
    }
}

/// A note's file and modification date, the key of its preview line in `TreeView.excerptCache`.
private struct ExcerptKey: Hashable {
    let url: URL
    let modified: Date
}

/// A scratch note in the Scratch section: its file, its title (first line) and its last change.
private struct ScratchItem: Identifiable {
    let url: URL
    let title: String
    let modified: Date?

    var id: URL { url }
}
