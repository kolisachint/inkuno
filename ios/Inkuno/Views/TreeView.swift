import SwiftUI
import UIKit
import InkunoMarkdown

/// One folder of the vault, pushed from Home or from another folder: folders, then notes,
/// and at the root the Scratch section (new scratch note, then the scratch notes, newest first).
/// An empty folder shows "This folder is empty. Tap ··· to add a note or a folder."
/// The ··· menu adds a note or a folder here, and renames, moves or trashes the folder on screen (not the root).
/// Long-press a row for its context menu (`FileItemMenu`): New note here and New folder here (folders), Rename, Move,
/// Duplicate (notes), Copy link (notes), Move to Trash. Renaming refuses a taken name, so nothing is overwritten.
struct TreeView: View {
    @Environment(VaultStore.self) private var vault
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
        List {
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
                    InkSectionTitle("Folders")
                }
            }
            if !notes.isEmpty {
                Section {
                    ForEach(notes) { entry in
                        if entry.kind == .page {
                            NavigationLink {
                                HTMLPageView(url: entry.url, path: $path, notice: $notice)
                            } label: {
                                pageRow(entry)
                            }
                        } else if entry.kind == .image {
                            // An image named like a conflict copy still opens as an image: binary
                            // data is never merged as text.
                            NavigationLink(value: Route.image(entry.url)) {
                                imageRow(entry)
                            }
                        } else if entry.isConflictCopy {
                            NavigationLink {
                                ConflictSheet(conflictURL: entry.url, path: $path, notice: $notice)
                            } label: {
                                conflictRow(entry)
                            }
                        } else {
                            NavigationLink(value: Route.note(entry.url)) {
                                NoteRow(entry: entry)
                            }
                            .contextMenu {
                                FileItemMenu(isFolder: false) { perform($0, on: entry.url) }
                            }
                        }
                    }
                } header: {
                    InkSectionTitle("Notes")
                }
            }
            if isRoot {
                Section {
                    Button {
                        newScratch()
                    } label: {
                        Label("New scratch", systemImage: "pencil.and.scribble")
                            .font(InkType.rowTitle)
                            .foregroundStyle(InkColor.ink)
                    }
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
                    InkSectionTitle("Scratch")
                }
            }
            if !isRoot, entries.isEmpty, error == nil {
                Section {
                    Text("This folder is empty. Tap ··· to add a note or a folder.")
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
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .background(InkColor.ground)
        .navigationTitle(isRoot ? "Notes" : folder.lastPathComponent)
        .navigationBarTitleDisplayMode(isRoot ? .large : .inline)
        .task(id: folder) { reload() }
        // The pull-down reloads the folder and opens the palette, as on Home.
        .refreshable {
            reload()
            openPalette()
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    newNote()
                } label: {
                    Image(systemName: "plus")
                }
                .accessibilityLabel("New note")
            }
            ToolbarItem(placement: .topBarTrailing) {
                Menu {
                    folderMenu
                } label: {
                    Image(systemName: "ellipsis.circle")
                }
                .accessibilityLabel("More")
            }
        }
        .fileActions($fileAction, notice: $notice, onDone: fileActionDone)
        .onReceive(NotificationCenter.default.publisher(for: .inkunoVaultChanged)) { _ in
            reload()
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
            error = nil
        } catch {
            entries = []
            childCounts = [:]
            pageTitles = [:]
            self.error = error.localizedDescription
        }
    }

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

/// A scratch note in the Scratch section: its file, its title (first line) and its last change.
private struct ScratchItem: Identifiable {
    let url: URL
    let title: String
    let modified: Date?

    var id: URL { url }
}
