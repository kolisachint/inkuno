import SwiftUI
import UIKit
import InkunoCore
import InkunoMarkdown

/// One folder of the vault: the Notes tab's first page (the root) or a folder pushed from it: folders, then notes,
/// and at the root the Scratch section (new scratch note, then the scratch notes, newest first), then More (Trash)
/// and the count of notes. The root and a folder under it have their name as a big serif title in the list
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
        // The folder's kept rows are shown at once; it is read again only when the vault changed or they are older than a minute.
        .onAppear { showCached() }
        .task(id: folder) { await refreshIfNeeded() }
        // A note left blank or edited may have changed the rows: they are checked when the stack pops back here.
        .onChange(of: path.count) { old, new in
            if new < old { Task { await refreshIfNeeded() } }
        }
        .onDisappear { excerptTask?.cancel() }
        // The pull-down reads the folder again and opens the palette, as on Home.
        .refreshable {
            await reload(force: true)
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
            Task { await reload(force: true) }
        }
        // The root's tab stack stays alive, so its lists are checked when Notes is shown again.
        .onChange(of: nav.tab) { _, tab in
            guard isRoot, tab == .notes else { return }
            Task { await refreshIfNeeded() }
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
                .accessibilityIdentifier("notes.title")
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
                    // Half the header gap below: the next section's header label brings its own top room (about 8 pt).
                    .listRowInsets(EdgeInsets(top: InkMetrics.pageTopSpacing, leading: 4, bottom: InkMetrics.headerContentSpacing / 2, trailing: 4))
            }
            // No default gap after the title: its row's bottom inset is the only space before the next header.
            .listSectionSpacing(0)
            if !folders.isEmpty {
                Section {
                    ForEach(folders) { entry in
                        NavigationLink(value: Route.tree(entry.url)) {
                            folderRow(entry)
                        }
                        .treeRow()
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
                            .treeRow()
                        } else if entry.kind == .image {
                            // An image named like a conflict copy still opens as an image: binary
                            // data is never merged as text.
                            NavigationLink(value: Route.image(entry.url)) {
                                imageRow(entry)
                            }
                            .treeRow()
                        } else if entry.isConflictCopy {
                            NavigationLink(value: Route.conflict(entry.url)) {
                                conflictRow(entry)
                            }
                            .treeRow()
                        } else {
                            NavigationLink(value: Route.note(entry.url)) {
                                NoteRow(entry: entry, snippet: excerpts[entry.url].flatMap { $0.isEmpty ? nil : $0 })
                            }
                            .treeRow()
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
                            .frame(minHeight: InkMetrics.treeRowMinHeight)
                    }
                    .treeRow()
                    .id(Self.newScratchID)
                    ForEach(scratches) { scratch in
                        NavigationLink(value: Route.note(scratch.url)) {
                            scratchRow(scratch)
                        }
                        .treeRow()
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
        // The grouped list's own top margin and default header height would push the title down; the title row's
        // inset is the only space above it. The floor on a row's height is 34 pt, the system's least tap target.
        .contentMargins(.top, 0, for: .scrollContent)
        .environment(\.defaultMinListHeaderHeight, 0)
        .environment(\.defaultMinListRowHeight, 34)
    }

    /// At the root: Trash with its count, then the count of notes. Settings is the gear at Home's top right.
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
                .frame(minHeight: InkMetrics.treeRowMinHeight)
            }
            .accessibilityIdentifier("notes.trash")
            .treeRow()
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
        Task { await reload() }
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
            Task { await reload() }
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
        .frame(minHeight: InkMetrics.treeRowMinHeight)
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
        .frame(minHeight: InkMetrics.treeRowMinHeight)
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
        .frame(minHeight: InkMetrics.treeRowMinHeight)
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
        .frame(minHeight: InkMetrics.treeRowMinHeight)
    }

    /// Reads the folder and the visible-entry count of each subfolder once, not on every render, off the main
    /// thread: a coordinated listing can wait on the file provider. HTML page titles come from the first 16 KB of
    /// each page, as the Mac tab names them, read in the same background pass, with the scratch notes and the trash
    /// count at the root. A newer reload for another folder cancels this one: its result never lands on that folder.
    private func reload(force: Bool = false) async {
        let folder = self.folder
        let isRoot = self.isRoot
        let scratchFolder = self.scratchFolder
        let trashRoot = isRoot ? vault.vaultURL : nil
        let defaults = vault.defaults
        let started = ViewCache.shared.readStamp(in: vault)
        do {
            let read = try await Task.detached(priority: .userInitiated) {
                try Self.readTree(
                    folder: folder, isRoot: isRoot, scratchFolder: scratchFolder, trashRoot: trashRoot, defaults: defaults
                )
            }.value
            guard !Task.isCancelled, folder == self.folder else { return }
            // At the root, the count of every note: the walk Home and Tasks share (`ViewCache.walk`).
            var noteCount: Int?
            if isRoot {
                noteCount = (try? await ViewCache.shared.walk(in: vault, force: force))?.notes.count
            }
            guard !Task.isCancelled, folder == self.folder else { return }
            // The vault changed during the read: what it read may be older than what another read shows; read again.
            guard started.matches(vault) else { return await reload() }
            let snapshot = TreeSnapshot(
                entries: read.entries, childCounts: read.childCounts, pageTitles: read.pageTitles,
                scratches: read.scratches, trashCount: read.trashCount, noteCount: noteCount, excerpts: excerpts
            )
            ViewCache.shared.setTree(snapshot, for: folder, started: started, in: vault)
            applyTree(snapshot)
            error = nil
            // After `entries`, so the previews are read for the rows on screen (also after a pull or a file action).
            reloadExcerpts()
        } catch {
            guard !Task.isCancelled, folder == self.folder else { return }
            entries = []
            childCounts = [:]
            pageTitles = [:]
            self.error = error.localizedDescription
        }
    }

    /// What a folder of the tree shows, read off the main thread (`reload`): its rows, the row count of each
    /// subfolder, the title of each HTML page on it, and at the root its scratch notes.
    private struct TreeRead: Sendable {
        let entries: [VaultEntry]
        let childCounts: [URL: Int]
        let pageTitles: [URL: String]
        let scratches: [ScratchItem]
        let trashCount: Int
    }

    /// `TreeRead` of `folder`, on the calling thread: `reload` calls it from a detached task.
    nonisolated private static func readTree(
        folder: URL, isRoot: Bool, scratchFolder: URL, trashRoot: URL?, defaults: UserDefaults
    ) throws -> TreeRead {
        let listed = try VaultStore.entriesInBackground(folder)
        let childCounts = Dictionary(uniqueKeysWithValues: try listed.filter { $0.kind == .folder }.map { entry in
            (entry.url, try VaultStore.entriesInBackground(entry.url).count)
        })
        let pageTitles = Dictionary(
            uniqueKeysWithValues: listed.filter { $0.kind == .page }.map { entry in
                (entry.url, pageTitle(of: entry.url))
            }
        )
        let scratches = isRoot ? scratchItems(in: scratchFolder) : []
        // The trash count, as `VaultStore.trashItemCount` reads it: the layout is settled first, then the items counted.
        var trashCount = 0
        if let trashRoot {
            try? FolderLayout.migrate(trashRoot, defaults: defaults)
            trashCount = FolderLayout.trashItems(in: trashRoot).count
        }
        return TreeRead(
            entries: listed, childCounts: childCounts, pageTitles: pageTitles, scratches: scratches, trashCount: trashCount
        )
    }

    /// An HTML page's display title from its first 16 KB, as `HTMLTitle.displayTitle` reads it on the main actor:
    /// the `<title>` (core `html_page_title`), else the file name.
    nonisolated private static func pageTitle(of url: URL) -> String {
        let head = (try? pageHead(at: url)) ?? ""
        return InkunoCore.htmlPageTitle(html: head, fileName: url.lastPathComponent)
    }

    /// The first 16 KB of `url`, as text.
    nonisolated private static func pageHead(at url: URL) throws -> String {
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        let data = try handle.read(upToCount: HTMLTitle.headBytes) ?? Data()
        return String(decoding: data, as: UTF8.self)
    }

    /// Shows the kept rows of this folder, if there are any. Only assignments that differ are made.
    private func showCached() {
        guard let cached = ViewCache.shared.tree(folder, in: vault) else { return }
        applyTree(cached.value)
    }

    /// Reads the folder again unless its kept rows are fresh (`ViewCache.isFresh`).
    private func refreshIfNeeded() async {
        guard !ViewCache.shared.isFresh(ViewCache.shared.tree(folder, in: vault), in: vault) else { return }
        await reload()
    }

    /// Assigns the rows of `tree` to the screen, each one only where it differs from what is shown.
    private func applyTree(_ tree: TreeSnapshot) {
        if entries != tree.entries { entries = tree.entries }
        if childCounts != tree.childCounts { childCounts = tree.childCounts }
        if pageTitles != tree.pageTitles { pageTitles = tree.pageTitles }
        if scratches != tree.scratches { scratches = tree.scratches }
        if trashCount != tree.trashCount { trashCount = tree.trashCount }
        if noteCount != tree.noteCount { noteCount = tree.noteCount }
        if excerpts != tree.excerpts { excerpts = tree.excerpts }
    }

    /// Starts the previews of the folder on screen, cancelling a run still going, so an older run never lands after a newer.
    private func reloadExcerpts() {
        excerptTask?.cancel()
        let listed = entries
        excerptTask = Task { await loadExcerpts(listed) }
    }

    /// Reads the start of each note's text in `listed` off the main thread, several at once, for the preview line of
    /// its row: the first 4 KB, or the whole note when those hold no text line. A note not changed since it was read
    /// is not read again. A note still in iCloud is left out.
    private func loadExcerpts(_ listed: [VaultEntry]) async {
        let vault = self.vault
        var found: [URL: String] = [:]
        var cache: [ExcerptKey: String] = [:]
        // The notes the cache does not answer: those to read.
        var pending: [(entry: VaultEntry, key: ExcerptKey?)] = []
        for entry in listed where entry.kind == .note && !entry.notDownloaded {
            let key = entry.modified.map { ExcerptKey(url: entry.url, modified: $0) }
            if let key, let cached = excerptCache[key] {
                found[entry.url] = cached
                cache[key] = cached
                continue
            }
            pending.append((entry, key))
        }
        // A few reads at a time (each a coordinated read that can wait on iCloud), the next one starting as one ends.
        let results = await withTaskGroup(of: (URL, ExcerptKey?, String?).self) { group in
            var next = 0
            while next < min(Self.excerptConcurrency, pending.count) {
                let item = pending[next]
                next += 1
                group.addTask { await Self.readExcerpt(of: item.entry, key: item.key, vault: vault) }
            }
            var done: [(URL, ExcerptKey?, String?)] = []
            while let result = await group.next() {
                done.append(result)
                if next < pending.count {
                    let item = pending[next]
                    next += 1
                    group.addTask { await Self.readExcerpt(of: item.entry, key: item.key, vault: vault) }
                }
            }
            return done
        }
        guard !Task.isCancelled else { return }
        for (url, key, excerpt) in results {
            guard let excerpt else { continue }
            found[url] = excerpt
            if let key { cache[key] = excerpt }
        }
        excerpts = found
        excerptCache = cache
        ViewCache.shared.setTreeExcerpts(found, for: self.folder, in: vault)
    }

    /// The preview line of `entry`'s note, off the main thread, with its cache key (nil when its modification date
    /// is unknown): nil when the note cannot be read. The first 4 KB are tried first, the whole note when those hold
    /// no text line.
    nonisolated private static func readExcerpt(
        of entry: VaultEntry, key: ExcerptKey?, vault: VaultStore
    ) async -> (URL, ExcerptKey?, String?) {
        guard let head = try? await vault.readNotePrefixInBackground(at: entry.url, limit: Self.excerptBytes) else {
            return (entry.url, key, nil)
        }
        var excerpt = NoteExcerpt.of(head.text)
        if excerpt.isEmpty, !head.complete, let text = try? await vault.readNoteInBackground(at: entry.url) {
            excerpt = NoteExcerpt.of(text)
        }
        return (entry.url, key, excerpt)
    }

    /// The bytes of a note read for its preview line.
    nonisolated private static let excerptBytes = 4096

    /// How many preview lines are read at once.
    nonisolated private static let excerptConcurrency = 6

    /// The scratch folder of the open vault (`ScratchStore.folder(forVault:)`).
    private var scratchFolder: URL {
        ScratchStore.folder(forVault: vault.vaultURL)
    }

    /// The scratch notes of `scratchFolder`, titled by their first line, with the time each last changed; read off
    /// the main thread with the rest of `readTree`.
    nonisolated private static func scratchItems(in scratchFolder: URL) -> [ScratchItem] {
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
            Task { await reload() }
            path.append(.note(url))
        }
    }

    private func newScratch() {
        do {
            let url = try ScratchStore.create(in: scratchFolder)
            // A scratch note is not in the vault's walk, but it is in the Scratch section of the root: the count moves.
            vault.markChanged()
            path.append(.note(url))
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func trashScratch(_ url: URL) {
        do {
            try ScratchStore.trash(url, in: scratchFolder)
            Task { await reload() }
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
        .frame(minHeight: InkMetrics.treeRowMinHeight)
    }
}

/// A row of the Notes tree: the list's own room above and below a row is the system's (about 11 pt each side);
/// these insets tighten it to `InkMetrics.treeRowInsetV`, keeping the system's side insets so a row's text stays put.
extension View {
    func treeRow() -> some View {
        listRowInsets(EdgeInsets(
            top: InkMetrics.treeRowInsetV, leading: 16, bottom: InkMetrics.treeRowInsetV, trailing: 16
        ))
    }
}

/// A note's file and modification date, the key of its preview line in `TreeView.excerptCache`.
private struct ExcerptKey: Hashable, Sendable {
    let url: URL
    let modified: Date
}

/// A scratch note in the Scratch section: its file, its title (first line) and its last change.
struct ScratchItem: Identifiable, Sendable, Equatable {
    let url: URL
    let title: String
    let modified: Date?

    var id: URL { url }
}
