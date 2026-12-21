import SwiftUI
import UIKit
import InkunoMarkdown

// MARK: - File actions shared by the tree, Home and the note
//
// The prototype's `folderItems`, `noteItems`, name sheet and move sheet (inkuno-v5.html, iPhone). Nothing is
// destroyed or overwritten: Move to Trash goes to the vault's Trash with Undo, a move offers Undo, taken names
// are refused.

/// A sheet a file action opens: the name sheet (rename, new folder) or the move sheet.
enum FileAction: Identifiable {
    /// Rename the note or folder at the URL.
    case rename(URL)
    /// Move the note or folder at the URL to another folder.
    case move(URL)
    /// Create a folder in the folder at the URL.
    case newFolder(in: URL)

    var id: String {
        switch self {
        case .rename(let url): return "rename:" + url.path
        case .move(let url): return "move:" + url.path
        case .newFolder(let folder): return "newFolder:" + folder.path
        }
    }
}

/// What a file action did, for the screen that asked: it follows a rename or a move of what it shows.
enum FileActionResult {
    /// The item moved to a new name in its folder.
    case renamed(from: URL, to: URL)
    /// The item moved to another folder (or back, by Undo).
    case moved(from: URL, to: URL)
    /// A new folder was made.
    case createdFolder(URL)
}

/// What a long-press menu on a note or folder asks for (`FileItemMenu`).
enum FileMenuItem {
    case newNote
    case newFolder
    case rename
    case move
    case duplicate
    case copyLink
    case trash
}

/// The long-press menu of a note or folder row (the prototype's `folderItems` and `noteItems`): New note here and
/// New folder here for a folder, Rename, Move…, Duplicate and Copy link for a note, then Move to Trash.
struct FileItemMenu: View {
    let isFolder: Bool
    let perform: (FileMenuItem) -> Void

    var body: some View {
        if isFolder {
            Button {
                perform(.newNote)
            } label: {
                Label("New note here", systemImage: "square.and.pencil")
            }
            Button {
                perform(.newFolder)
            } label: {
                Label("New folder here", systemImage: "folder.badge.plus")
            }
            Divider()
        }
        Button {
            perform(.rename)
        } label: {
            Label("Rename", systemImage: "pencil")
        }
        Button {
            perform(.move)
        } label: {
            Label("Move…", systemImage: "folder")
        }
        if !isFolder {
            Button {
                perform(.duplicate)
            } label: {
                Label("Duplicate", systemImage: "plus.square.on.square")
            }
            Button {
                perform(.copyLink)
            } label: {
                Label("Copy link", systemImage: "link")
            }
        }
        Divider()
        Button(role: .destructive) {
            perform(.trash)
        } label: {
            Label("Move to Trash", systemImage: "trash")
        }
    }
}

/// The file operations behind the menus: each one posts `inkunoVaultChanged`, so open lists reload.
@MainActor
enum FileOps {
    /// A folder's name, or a note's name without its extension.
    static func title(of url: URL) -> String {
        VaultStore.isFolder(url) ? url.lastPathComponent : url.deletingPathExtension().lastPathComponent
    }

    /// A folder as the tree labels it: "Notes" for the vault root, else its name.
    static func folderName(_ folder: URL, vault: VaultStore) -> String {
        vault.relativePath(of: folder) == nil ? "Notes" : folder.lastPathComponent
    }

    /// A new note in `folder` (`Untitled.md`, or the next free name). The caller opens it.
    static func newNote(in folder: URL, vault: VaultStore) throws -> URL {
        let url = try vault.createNote(at: vault.newNoteURL(in: folder))
        NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
        return url
    }

    /// Moves the note or folder to the vault's Trash. The notice offers Undo, which restores it to the folder it
    /// came from, for four seconds.
    static func trash(_ url: URL, vault: VaultStore, notice: Binding<InkNotice?>) throws {
        let name = Self.title(of: url)
        let trashed = try vault.trashItem(at: url)
        // The open notes follow: a trashed folder takes every open note in it off the list (`Navigator.itemTrashed`).
        NotificationCenter.default.post(name: .inkunoItemTrashed, object: url)
        notice.wrappedValue = InkNotice("Moved “\(name)” to Trash", duration: 4, actionTitle: "Undo") {
            do {
                try vault.restoreFromTrash(at: trashed)
            } catch {
                FileOps.show(error, in: notice)
            }
        }
    }

    /// Duplicates a note next to itself (`Plan 2.md`).
    static func duplicate(_ url: URL, vault: VaultStore) throws {
        try vault.duplicateItem(at: url)
        NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
    }

    /// Copies the note's Markdown link to the pasteboard.
    static func copyLink(_ url: URL, vault: VaultStore, notice: Binding<InkNotice?>) {
        guard let link = vault.copyLink(for: url) else { return }
        UIPasteboard.general.string = link
        notice.wrappedValue = InkNotice("Copied \(link)")
    }

    /// Shows an error in the notice. Set on the next turn: the toast clears its notice once its action has run.
    static func show(_ error: Error, in notice: Binding<InkNotice?>) {
        let message = error.localizedDescription
        DispatchQueue.main.async {
            notice.wrappedValue = InkNotice(message, duration: 4)
        }
    }
}

extension View {
    /// Presents the name sheet or the move sheet `action` asks for and does the rename, the new folder or the move.
    /// A move shows "Moved “X” to Folder" with Undo. `onDone` runs once the sheet has gone (and after an Undo), so the
    /// screen can follow what it shows to its new place.
    func fileActions(
        _ action: Binding<FileAction?>,
        notice: Binding<InkNotice?>,
        onDone: @escaping (FileActionResult) -> Void = { _ in }
    ) -> some View {
        modifier(FileActionsModifier(action: action, notice: notice, onDone: onDone))
    }
}

/// The sheets behind `fileActions(_:notice:onDone:)`.
private struct FileActionsModifier: ViewModifier {
    @Environment(VaultStore.self) private var vault
    @Binding var action: FileAction?
    @Binding var notice: InkNotice?
    let onDone: (FileActionResult) -> Void

    /// What the sheet did, handed to `onDone` once it has gone: a route changed under a sheet can be dropped.
    @State private var finished: FileActionResult?

    func body(content: Content) -> some View {
        content.sheet(item: $action, onDismiss: finish) { action in
            sheetContent(for: action)
        }
    }

    @ViewBuilder
    private func sheetContent(for action: FileAction) -> some View {
        switch action {
        case .rename(let url):
            let isFolder = VaultStore.isFolder(url)
            NameSheet(
                title: isFolder ? "Rename folder" : "Rename note",
                subtitle: isFolder
                    ? "In \(FileOps.folderName(url.deletingLastPathComponent(), vault: vault))"
                    : "The file name changes. Links in other notes follow.",
                actionTitle: "Rename",
                showsExtension: !isFolder,
                initial: FileOps.title(of: url)
            ) { name in
                try rename(url, to: name)
            }
        case .newFolder(let parent):
            NameSheet(
                title: "New folder",
                subtitle: "In \(FileOps.folderName(parent, vault: vault))",
                actionTitle: "Create",
                showsExtension: false,
                initial: vault.newFolderName(in: parent)
            ) { name in
                finished = .createdFolder(try vault.createFolder(named: name, in: parent))
            }
        case .move(let url):
            MoveSheet(item: url) { destination in
                move(url, to: destination)
            }
        }
    }

    private func finish() {
        guard let result = finished else { return }
        finished = nil
        onDone(result)
    }

    /// Renames the item; a note's links follow (`renameRelinking`). An unchanged name changes nothing.
    /// The rename is posted so open notes and routes under a renamed folder follow (`Navigator.noteRenamed`).
    private func rename(_ url: URL, to name: String) throws {
        let renamed = try vault.renameRelinking(at: url, to: name)
        guard renamed != url else { return }
        finished = .renamed(from: url, to: renamed)
        NotificationCenter.default.post(name: .inkunoNoteRenamed, object: url, userInfo: ["to": renamed])
        notice = InkNotice("Renamed to “\(FileOps.title(of: renamed))”", duration: 2.2)
    }

    /// Moves the item; the notice offers Undo, which moves it back to the folder it came from.
    private func move(_ url: URL, to destination: URL) {
        let title = FileOps.title(of: url)
        let origin = url.deletingLastPathComponent()
        do {
            let moved = try vault.moveItem(at: url, toFolder: destination)
            NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
            finished = .moved(from: url, to: moved)
            NotificationCenter.default.post(name: .inkunoNoteRenamed, object: url, userInfo: ["to": moved])
            // The Undo can run after this screen has gone: it holds the store, the callback and the binding itself.
            let store = vault
            let done = onDone
            let shown = $notice
            notice = InkNotice(
                "Moved “\(title)” to \(FileOps.folderName(destination, vault: store))", duration: 4, actionTitle: "Undo"
            ) {
                do {
                    let back = try store.moveItem(at: moved, toFolder: origin)
                    NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
                    NotificationCenter.default.post(name: .inkunoNoteRenamed, object: moved, userInfo: ["to": back])
                    done(.moved(from: moved, to: back))
                } catch {
                    FileOps.show(error, in: shown)
                }
            }
        } catch {
            notice = InkNotice(error.localizedDescription, duration: 4)
        }
    }
}

/// The name sheet (the prototype's `nameSheetHTML`): Rename note, Rename folder or New folder, a line under the
/// title, the name field (focused, `.md` after it for a note) and Cancel with Rename or Create. Return submits. A
/// refused name (taken, or with `/`, `\` or `:`) shows its reason and the sheet stays.
struct NameSheet: View {
    let title: String
    let subtitle: String
    let actionTitle: String
    /// A note's name: `.md` shows after the field.
    let showsExtension: Bool
    var onSubmit: (String) throws -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var name: String
    @State private var error: String?
    @FocusState private var focused: Bool

    init(
        title: String, subtitle: String, actionTitle: String, showsExtension: Bool, initial: String,
        onSubmit: @escaping (String) throws -> Void
    ) {
        self.title = title
        self.subtitle = subtitle
        self.actionTitle = actionTitle
        self.showsExtension = showsExtension
        self.onSubmit = onSubmit
        _name = State(initialValue: initial)
    }

    private var canSubmit: Bool {
        !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 12) {
                Text(subtitle)
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.soft)
                HStack(spacing: 6) {
                    TextField("Name", text: $name)
                        .font(InkType.body)
                        .focused($focused)
                        .autocorrectionDisabled()
                        .submitLabel(.done)
                        .onSubmit(submit)
                        .accessibilityLabel("Name")
                    if showsExtension {
                        Text(".md")
                            .font(InkType.body)
                            .foregroundStyle(InkColor.faint)
                    }
                }
                .padding(12)
                .background(InkColor.ground, in: RoundedRectangle(cornerRadius: InkRadius.field, style: .continuous))
                if let error {
                    Text(error)
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.red)
                }
                Spacer(minLength: 0)
            }
            .padding(InkMetrics.cardMarginH)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(InkColor.sheet)
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(actionTitle, action: submit)
                        .disabled(!canSubmit)
                }
            }
            .onChange(of: name) { _, _ in error = nil }
            .onAppear { focused = true }
        }
        .presentationDetents([.medium])
        .presentationDragIndicator(.visible)
    }

    private func submit() {
        guard canSubmit else { return }
        do {
            try onSubmit(name)
            dismiss()
        } catch {
            self.error = error.localizedDescription
        }
    }
}

/// The move sheet (the prototype's `moveSheetHTML`): every folder of the vault in tree order, indented by depth. The
/// item's own folder is marked Current location and cannot be picked; a folder cannot move into itself, so it and
/// its subfolders are left out.
struct MoveSheet: View {
    @Environment(VaultStore.self) private var vault
    @Environment(\.dismiss) private var dismiss
    let item: URL
    var onPick: (URL) -> Void

    @State private var folders: [Destination] = []

    /// A folder the item can go to: its URL, its depth under the vault (the root is 0) and whether it holds the item.
    struct Destination: Identifiable {
        let url: URL
        let depth: Int
        let isCurrent: Bool
        var id: URL { url }
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(folders) { folder in
                        Button {
                            onPick(folder.url)
                            dismiss()
                        } label: {
                            row(folder)
                        }
                        .disabled(folder.isCurrent)
                    }
                } footer: {
                    Text("The file moves inside your notes folder. Undo is in the message that follows.")
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.soft)
                }
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .background(InkColor.ground)
            .navigationTitle("Move “\(FileOps.title(of: item))”")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
            }
            .task {
                folders = destinations()
            }
        }
        .presentationDetents([.medium, .large])
    }

    private func row(_ folder: Destination) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "folder")
                .frame(width: InkMetrics.markerIconSize)
                .foregroundStyle(InkColor.icon)
            VStack(alignment: .leading, spacing: 2) {
                Text(FileOps.folderName(folder.url, vault: vault))
                    .font(InkType.rowTitle)
                    .foregroundStyle(InkColor.ink)
                    .lineLimit(1)
                if folder.isCurrent {
                    Text("Current location")
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.faint)
                }
            }
            Spacer(minLength: 8)
            if folder.isCurrent {
                Image(systemName: "checkmark")
                    .foregroundStyle(InkColor.accent)
                    .accessibilityLabel("Current location")
            }
        }
        .padding(.leading, CGFloat(folder.depth) * 20)
        .frame(minHeight: InkMetrics.rowMinHeight)
    }

    /// The vault's folders in tree order (each folder under its parent, names compared as Finder does), without the
    /// item and its subfolders when it is a folder.
    private func destinations() -> [Destination] {
        let all = (try? vault.allFolders()) ?? []
        let itemPath = VaultStore.canonicalPath(item)
        let parentPath = VaultStore.canonicalPath(item.deletingLastPathComponent())
        let isFolder = VaultStore.isFolder(item)
        let listed: [(url: URL, parts: [String])] = all.compactMap { url -> (url: URL, parts: [String])? in
            let path = VaultStore.canonicalPath(url)
            if isFolder, path == itemPath || path.hasPrefix(itemPath + "/") { return nil }
            let parts = (vault.relativePath(of: url) ?? "").split(separator: "/").map(String.init)
            return (url, parts)
        }
        let ordered = listed.sorted { lhs, rhs in
            for (left, right) in zip(lhs.parts, rhs.parts) where left != right {
                return left.localizedStandardCompare(right) == .orderedAscending
            }
            return lhs.parts.count < rhs.parts.count
        }
        return ordered.map { entry in
            Destination(
                url: entry.url,
                depth: entry.parts.count,
                isCurrent: VaultStore.canonicalPath(entry.url) == parentPath
            )
        }
    }
}
