import Foundation
import InkunoCore

/// When a read of the vault began: the vault's folder, its change count (`VaultStore.changeCount`) and the time. A
/// result answers only while the vault is still in that state (`matches`), and only for `ViewCache.maxAge` (`isFresh`).
struct ReadStamp {
    /// The vault's folder when the read began.
    let root: URL?
    /// The vault's change count when the read began.
    let changeCount: Int
    /// When the read began.
    let date: Date

    /// Whether `vault` is still in the state the read began in: the same folder, and no change since.
    @MainActor func matches(_ vault: VaultStore) -> Bool {
        root == vault.vaultURL && changeCount == vault.changeCount
    }
}

/// A value read from the vault, with the `ReadStamp` of the read that made it.
struct Stamped<Value> {
    /// The value as it was read.
    var value: Value
    /// The state the read began in.
    let stamp: ReadStamp
}

/// What Home shows, as it was read: the day, the daily note, the tasks due, the notes changed last and the recall
/// cards. The pages opened last are not kept: opening a page does not change the vault, so Home reads them again
/// when it is shown.
struct HomeSnapshot {
    /// The day the lists were worked out for (`DayISO`).
    let today: String
    /// The daily note of that day, when it exists.
    let daily: HomeView.DailyNote?
    /// The open tasks due today or overdue.
    let dueTasks: [FoundTask]
    /// The notes changed last, newest first, without the HTML pages.
    let noteRows: [HomeView.RecentNote]
    /// The notes to reread (core `recall`).
    let recall: [RecalledNote]
}

/// The Tasks tab as it was read: its notes, the open tasks counted, and the lists worked out so far for each query.
struct TasksSnapshot {
    /// The key of a filter result: the query, and the day it was worked out for (a query can name today).
    struct FilterKey: Hashable {
        /// The filter query as typed or picked.
        let query: String
        /// The day the query was worked out on (`DayISO`).
        let today: String
    }

    /// Identifies this read: a filter result is kept only under the read its notes came from.
    let id = UUID()
    /// Every readable note of the vault, sorted by path.
    let snapshots: [NoteSnapshot]
    /// How many open tasks the vault has.
    let totalOpen: Int
    /// The lists of each query worked out for this read.
    var filters: [FilterKey: FilterResult] = [:]
}

/// A folder of the tree as it was read: its rows, the row count of each subfolder, the title of each page, the scratch
/// notes, the trash count and the note count (the root only), and the preview line of each note.
struct TreeSnapshot {
    /// The rows of the folder, folders first.
    var entries: [VaultEntry]
    /// The row count of each subfolder.
    var childCounts: [URL: Int]
    /// The display title of each HTML page of the folder.
    var pageTitles: [URL: String]
    /// The scratch notes (the root only).
    var scratches: [ScratchItem]
    /// The items in the Trash (the root only).
    var trashCount: Int
    /// Every note of the vault (the root only); nil until counted.
    var noteCount: Int?
    /// The preview line of each note of the folder, by URL.
    var excerpts: [URL: String]
}

/// The results the Home, Tasks and Notes views show, kept between two showings of their tab, in memory only. A view
/// shows its kept result at once; it reads again only when the vault changed since the result was read (the change
/// count of `VaultStore`) or when the result is older than `maxAge`. The read that follows replaces the shown result
/// only where it differs (stale-while-revalidate). The vault walk is kept too, so Home, Tasks and the Notes count
/// share one walk per change. Nothing is written to disk: a launch reads again.
@MainActor
final class ViewCache {
    /// The app's cache: every view reads and fills this one.
    static let shared = ViewCache()

    /// How long a result answers without a read: an older one is shown at once and read again in the background.
    static let maxAge: TimeInterval = 60

    /// The clock of the freshness rule. The tests replace it.
    private let now: () -> Date
    /// The vault the results were kept for. Another vault clears them all (`sync`).
    private var root: URL?
    /// The last walk of the vault.
    private var storedWalk: Stamped<VaultStore.VaultWalk>?
    /// The walk under way, with the state it began in: a caller asking in that same state waits for it.
    private var walkInFlight: (id: UUID, stamp: ReadStamp, task: Task<VaultStore.VaultWalk, Error>)?
    /// What Home showed last.
    private var storedHome: Stamped<HomeSnapshot>?
    /// What Tasks showed last.
    private var storedTasks: Stamped<TasksSnapshot>?
    /// What each folder of the tree showed last, by its standardized URL.
    private var storedTrees: [URL: Stamped<TreeSnapshot>] = [:]

    /// A cache whose clock is `now`. The app uses `shared`; the tests make their own.
    init(now: @escaping () -> Date = { Date.now }) {
        self.now = now
    }

    /// The state of `vault` now, for a read about to begin: its folder, its change count and the time. The results are
    /// cleared first when the vault is another one.
    func readStamp(in vault: VaultStore) -> ReadStamp {
        sync(vault)
        return ReadStamp(root: vault.vaultURL, changeCount: vault.changeCount, date: now())
    }

    /// Whether `stamped` was read in the state `vault` is in now: the same folder, and no change since.
    func isCurrent<Value>(_ stamped: Stamped<Value>?, in vault: VaultStore) -> Bool {
        guard let stamped else { return false }
        return stamped.stamp.matches(vault)
    }

    /// Whether `stamped` is current and was read less than `maxAge` ago: a view shows it and does not read again.
    func isFresh<Value>(_ stamped: Stamped<Value>?, in vault: VaultStore) -> Bool {
        guard isCurrent(stamped, in: vault), let stamped else { return false }
        return now().timeIntervalSince(stamped.stamp.date) < Self.maxAge
    }

    /// The walk of `vault`. The kept walk answers while it is fresh; otherwise the vault is walked once, off the main
    /// thread, and a caller that asks in the same state waits for that walk instead of starting another. `force` reads
    /// again even when the kept walk is fresh (a pull to refresh).
    func walk(in vault: VaultStore, force: Bool = false) async throws -> VaultStore.VaultWalk {
        if !force, isFresh(storedWalk, in: vault), let storedWalk {
            return storedWalk.value
        }
        let started = readStamp(in: vault)
        if let walkInFlight, walkInFlight.stamp.matches(vault) {
            return try await walkInFlight.task.value
        }
        let id = UUID()
        let task = Task { try await vault.walkInBackground() }
        walkInFlight = (id: id, stamp: started, task: task)
        defer {
            if walkInFlight?.id == id { walkInFlight = nil }
        }
        let walk = try await task.value
        storedWalk = Stamped(value: walk, stamp: started)
        return walk
    }

    /// The last walk of `vault`, whatever its age; nil before one. The palette shows it at once, and `walk(in:)` brings
    /// it up to date.
    func lastWalk(in vault: VaultStore) -> VaultStore.VaultWalk? {
        sync(vault)
        return storedWalk?.value
    }

    /// What Home showed at its last read, whatever its age; nil before one.
    func home(in vault: VaultStore) -> Stamped<HomeSnapshot>? {
        sync(vault)
        return storedHome
    }

    /// Keeps `snapshot` as what Home shows, read from the state `started` (see `readStamp`).
    func setHome(_ snapshot: HomeSnapshot, started: ReadStamp, in vault: VaultStore) {
        sync(vault)
        storedHome = Stamped(value: snapshot, stamp: started)
    }

    /// What Tasks showed at its last read, whatever its age; nil before one.
    func tasks(in vault: VaultStore) -> Stamped<TasksSnapshot>? {
        sync(vault)
        return storedTasks
    }

    /// Keeps `snapshot` as what Tasks shows, read from the state `started`. The filter results kept for the previous
    /// read go with it.
    func setTasks(_ snapshot: TasksSnapshot, started: ReadStamp, in vault: VaultStore) {
        sync(vault)
        storedTasks = Stamped(value: snapshot, stamp: started)
    }

    /// The list kept for `key` under the read `read`, when that read is still the kept one; nil otherwise.
    func taskFilter(_ key: TasksSnapshot.FilterKey, read: UUID, in vault: VaultStore) -> FilterResult? {
        sync(vault)
        guard let storedTasks, storedTasks.value.id == read else { return nil }
        return storedTasks.value.filters[key]
    }

    /// Keeps the list `result` worked out for `key` from the read `read`, when that read is still the kept one.
    func setTaskFilter(_ result: FilterResult, for key: TasksSnapshot.FilterKey, read: UUID, in vault: VaultStore) {
        sync(vault)
        guard var stored = storedTasks, stored.value.id == read else { return }
        stored.value.filters[key] = result
        storedTasks = stored
    }

    /// What the folder `folder` showed at its last read, whatever its age; nil before one.
    func tree(_ folder: URL, in vault: VaultStore) -> Stamped<TreeSnapshot>? {
        sync(vault)
        return storedTrees[folder.standardizedFileURL]
    }

    /// Keeps `snapshot` as what the folder `folder` shows, read from the state `started`.
    func setTree(_ snapshot: TreeSnapshot, for folder: URL, started: ReadStamp, in vault: VaultStore) {
        sync(vault)
        storedTrees[folder.standardizedFileURL] = Stamped(value: snapshot, stamp: started)
    }

    /// Keeps the previews `excerpts` of the folder `folder`, read after its last `setTree`. The read's date stays, so the
    /// previews do not make the folder fresh.
    func setTreeExcerpts(_ excerpts: [URL: String], for folder: URL, in vault: VaultStore) {
        sync(vault)
        let key = folder.standardizedFileURL
        guard var stored = storedTrees[key] else { return }
        stored.value.excerpts = excerpts
        storedTrees[key] = stored
    }

    /// Clears every result when `vault` is another folder than the results were kept for.
    private func sync(_ vault: VaultStore) {
        guard vault.vaultURL != root else { return }
        root = vault.vaultURL
        storedWalk = nil
        walkInFlight = nil
        storedHome = nil
        storedTasks = nil
        storedTrees = [:]
    }
}
