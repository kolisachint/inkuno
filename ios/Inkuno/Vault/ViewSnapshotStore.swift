import Foundation
import InkunoCore

/// The core's task types are not `Codable`, so a snapshot is cached through these plain copies of their
/// fields and rebuilt on the way back. Nothing here is ever treated as the vault's truth: a cached snapshot
/// only seeds what a list shows while it reads again.
struct TaskItemDTO: Codable, Equatable {
    let line: UInt32
    let done: Bool
    let text: String
    let title: String
    let due: String?
    let priority: UInt8
    let tags: [String]
    let repeats: String?

    init(_ task: TaskItem) {
        line = task.line
        done = task.done
        text = task.text
        title = task.title
        due = task.due
        priority = task.priority
        tags = task.tags
        repeats = task.repeats
    }

    var value: TaskItem {
        TaskItem(line: line, done: done, text: text, title: title, due: due, priority: priority, tags: tags, repeats: repeats)
    }
}

/// A found task as a cache file holds it.
struct FoundTaskDTO: Codable, Equatable {
    let path: String
    let task: TaskItemDTO

    init(_ found: FoundTask) {
        path = found.path
        task = TaskItemDTO(found.task)
    }

    var value: FoundTask { FoundTask(path: path, task: task.value) }
}

/// A recall card as a cache file holds it.
struct RecalledNoteDTO: Codable, Equatable {
    let path: String
    let name: String
    let line: String
    let days: Int64

    init(_ note: RecalledNote) {
        path = note.path
        name = note.name
        line = note.line
        days = note.days
    }

    var value: RecalledNote { RecalledNote(path: path, name: name, line: line, days: days) }
}

/// What Home shows, as a cache file holds it: file URLs become vault-relative paths.
struct HomeSnapshotDTO: Codable {
    struct Daily: Codable {
        let file: CachedPath
        let modified: Date?
        let tasks: [TaskItemDTO]
        let excerpt: String
    }

    struct Recent: Codable {
        let file: CachedPath
        let name: String
        let folder: String
        let modified: Date?
        let excerpt: String
        let isPage: Bool
    }

    let today: String
    let daily: Daily?
    let dueTasks: [FoundTaskDTO]
    let noteRows: [Recent]
    let recall: [RecalledNoteDTO]

    init(_ home: HomeSnapshot, vaultRoot root: URL) {
        today = home.today
        daily = home.daily.map {
            Daily(file: CachedPath(url: $0.url, root: root), modified: $0.modified, tasks: $0.tasks.map(TaskItemDTO.init), excerpt: $0.excerpt)
        }
        dueTasks = home.dueTasks.map(FoundTaskDTO.init)
        noteRows = home.noteRows.map {
            Recent(
                file: CachedPath(url: $0.url, root: root), name: $0.name, folder: $0.folder,
                modified: $0.modified, excerpt: $0.excerpt, isPage: $0.isPage
            )
        }
        recall = home.recall.map(RecalledNoteDTO.init)
    }

    func home(vaultRoot root: URL) -> HomeSnapshot {
        HomeSnapshot(
            today: today,
            daily: daily.map {
                HomeView.DailyNote(url: $0.file.url(root: root), modified: $0.modified, tasks: $0.tasks.map(\.value), excerpt: $0.excerpt)
            },
            dueTasks: dueTasks.map(\.value),
            noteRows: noteRows.map {
                HomeView.RecentNote(
                    url: $0.file.url(root: root), name: $0.name, folder: $0.folder,
                    modified: $0.modified, excerpt: $0.excerpt, isPage: $0.isPage
                )
            },
            recall: recall.map(\.value)
        )
    }
}

/// One row of the tree or of the walk, as a cache file holds it.
struct VaultEntryDTO: Codable {
    let file: CachedPath
    /// `folder`, `note`, `page` or `image`.
    let kind: String
    let notDownloaded: Bool
    let modified: Date?
    let title: String

    init(_ entry: VaultEntry, vaultRoot root: URL) {
        file = CachedPath(url: entry.url, root: root)
        switch entry.kind {
        case .folder: kind = "folder"
        case .note: kind = "note"
        case .page: kind = "page"
        case .image: kind = "image"
        }
        notDownloaded = entry.notDownloaded
        modified = entry.modified
        title = entry.title
    }

    func entry(vaultRoot root: URL) -> VaultEntry {
        let kind: VaultEntry.Kind
        switch self.kind {
        case "folder": kind = .folder
        case "page": kind = .page
        case "image": kind = .image
        default: kind = .note
        }
        return VaultEntry(
            url: file.url(root: root), kind: kind, notDownloaded: notDownloaded, modified: modified, title: title
        )
    }
}

/// The walk of the vault, as a cache file holds it (entries only, no note texts). It seeds the count the
/// Notes root shows and what the palette lists before the refreshed walk lands.
struct VaultWalkDTO: Codable {
    let notes: [VaultEntryDTO]
    let images: [VaultEntryDTO]
    let pages: [VaultEntryDTO]
    let folders: [VaultEntryDTO]

    init(_ walk: VaultStore.VaultWalk, vaultRoot root: URL) {
        notes = walk.notes.map { VaultEntryDTO($0, vaultRoot: root) }
        images = walk.images.map { VaultEntryDTO($0, vaultRoot: root) }
        pages = walk.pages.map { VaultEntryDTO($0, vaultRoot: root) }
        folders = walk.folders.map { VaultEntryDTO($0, vaultRoot: root) }
    }

    func walk(vaultRoot root: URL) -> VaultStore.VaultWalk {
        VaultStore.VaultWalk(
            notes: notes.map { $0.entry(vaultRoot: root) },
            images: images.map { $0.entry(vaultRoot: root) },
            pages: pages.map { $0.entry(vaultRoot: root) },
            folders: folders.map { $0.entry(vaultRoot: root) }
        )
    }
}

/// The root folder of the tree as it was read, as a cache file holds it. Only the root is cached: it is the
/// folder a relaunch shows first, and a pushed folder is one tap (and one background read) away.
struct TreeSnapshotDTO: Codable {
    struct Keyed<Value: Codable>: Codable {
        let file: CachedPath
        let value: Value
    }

    struct Scratch: Codable {
        let file: CachedPath
        let title: String
        let modified: Date?
    }

    let entries: [VaultEntryDTO]
    let childCounts: [Keyed<Int>]
    let pageTitles: [Keyed<String>]
    let scratches: [Scratch]
    let trashCount: Int
    let noteCount: Int?
    let excerpts: [Keyed<String>]

    init(_ tree: TreeSnapshot, vaultRoot root: URL) {
        entries = tree.entries.map { VaultEntryDTO($0, vaultRoot: root) }
        childCounts = tree.childCounts.map { Keyed(file: CachedPath(url: $0.key, root: root), value: $0.value) }
        pageTitles = tree.pageTitles.map { Keyed(file: CachedPath(url: $0.key, root: root), value: $0.value) }
        scratches = tree.scratches.map {
            Scratch(
                file: CachedPath(url: $0.url, root: root, scratchFolder: ScratchStore.folder(forVault: root)),
                title: $0.title, modified: $0.modified
            )
        }
        trashCount = tree.trashCount
        noteCount = tree.noteCount
        excerpts = tree.excerpts.map { Keyed(file: CachedPath(url: $0.key, root: root), value: $0.value) }
    }

    func tree(vaultRoot root: URL) -> TreeSnapshot {
        func urls<Value>(_ keyed: [Keyed<Value>]) -> [URL: Value] {
            Dictionary(keyed.map { ($0.file.url(root: root), $0.value) }, uniquingKeysWith: { first, _ in first })
        }
        return TreeSnapshot(
            entries: entries.map { $0.entry(vaultRoot: root) },
            childCounts: urls(childCounts),
            pageTitles: urls(pageTitles),
            scratches: scratches.map {
                ScratchItem(
                    url: $0.file.url(root: root, scratchFolder: ScratchStore.folder(forVault: root)),
                    title: $0.title, modified: $0.modified
                )
            },
            trashCount: trashCount,
            noteCount: noteCount,
            excerpts: urls(excerpts)
        )
    }
}

/// The Home, Notes-root and walk snapshots of one vault, in Caches. `ViewCache` writes them after
/// each successful refresh and seeds itself from them on a cold launch, so every tab renders at once and
/// the stale-while-revalidate read replaces them in place. Writes run off the main thread, after a short
/// delay that coalesces a burst of changes, and are best effort; a missing, unreadable or wrong-version
/// file reads as no cache. None of this is ever written back to the vault: the vault's notes are the only
/// truth.
///
/// The Tasks snapshot is not kept in a file of its own: it is every note's path, date and text, which the
/// index body cache (`IndexBodyStore`) already holds, so a task tick writes nothing and the seed is rebuilt
/// from those bodies (`loadTasks`).
enum ViewSnapshotStore {
    static func fileURL(_ kind: String, vaultRoot root: URL, directory: URL) -> URL {
        VaultCacheFiles.fileURL(kind, vaultRoot: root, directory: directory)
    }

    static func saveHome(_ home: HomeSnapshot, vaultRoot root: URL, directory: URL) {
        try? VaultCacheFiles.save(HomeSnapshotDTO(home, vaultRoot: root), to: fileURL("home", vaultRoot: root, directory: directory))
    }

    static func loadHome(vaultRoot root: URL, directory: URL) -> HomeSnapshot? {
        VaultCacheFiles.load(HomeSnapshotDTO.self, from: fileURL("home", vaultRoot: root, directory: directory))?.home(vaultRoot: root)
    }

    /// The Tasks snapshot the cached index bodies of `root` make: the notes of the last index build, sorted by
    /// path, with the open tasks counted. Off the main thread only: the bodies can be every note's text. Nil
    /// when nothing is cached (the tab then reads the vault, as before the cache existed).
    nonisolated static func loadTasks(vaultRoot root: URL, directory: URL) -> TasksSnapshot? {
        let inputs = IndexBodyStore.load(vaultRoot: root, directory: directory)
        guard !inputs.isEmpty else { return nil }
        let notes = inputs.values.sorted { $0.path < $1.path }.map { input in
            NoteSnapshot(
                path: input.path,
                url: root.appendingPathComponent(input.path),
                modified: Date(timeIntervalSince1970: TimeInterval(input.mtimeUnix)),
                text: input.body
            )
        }
        let totalOpen = notes.reduce(0) { sum, note in sum + tasksInNote(text: note.text).filter { !$0.done }.count }
        return TasksSnapshot(snapshots: notes, totalOpen: totalOpen)
    }

    static func saveTree(_ tree: TreeSnapshot, vaultRoot root: URL, directory: URL) {
        try? VaultCacheFiles.save(TreeSnapshotDTO(tree, vaultRoot: root), to: fileURL("tree", vaultRoot: root, directory: directory))
    }

    static func loadTree(vaultRoot root: URL, directory: URL) -> TreeSnapshot? {
        VaultCacheFiles.load(TreeSnapshotDTO.self, from: fileURL("tree", vaultRoot: root, directory: directory))?.tree(vaultRoot: root)
    }

    static func saveWalk(_ walk: VaultStore.VaultWalk, vaultRoot root: URL, directory: URL) {
        try? VaultCacheFiles.save(VaultWalkDTO(walk, vaultRoot: root), to: fileURL("walk", vaultRoot: root, directory: directory))
    }

    static func loadWalk(vaultRoot root: URL, directory: URL) -> VaultStore.VaultWalk? {
        VaultCacheFiles.load(VaultWalkDTO.self, from: fileURL("walk", vaultRoot: root, directory: directory))?.walk(vaultRoot: root)
    }
}
