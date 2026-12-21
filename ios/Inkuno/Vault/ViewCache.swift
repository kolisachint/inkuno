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

// The snapshots cross to the background writer (`persist`), so they are `Sendable`: every field already is.
extension HomeSnapshot: Sendable {}
extension TasksSnapshot: Sendable {}
extension TreeSnapshot: Sendable {}
extension Stamped: Sendable where Value: Sendable {}

/// The results the Home, Tasks and Notes views show, kept between two showings of their tab. A view
/// shows its kept result at once; it reads again only when the vault changed since the result was read (the change
/// count of `VaultStore`) or when the result is older than `maxAge`. The read that follows replaces the shown result
/// only where it differs (stale-while-revalidate). The vault walk is kept too, so Home, Tasks and the Notes count
/// share one walk per change. After each successful read the result is also written to Caches
/// (`ViewSnapshotStore`, one file per vault), and a cold launch seeds itself from those files, marked stale
/// (their stamp is at the dawn of time, so `isFresh` is false and every tab re-reads in the background):
/// the lists render at once and are replaced in place. The cache is never the truth for a write.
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
    /// The cached Tasks snapshot being decoded off the main thread (see `seedTasks`): it holds every
    /// note's text, so decoding it must not delay the first frame.
    private var tasksSeed: (root: URL, task: Task<TasksSnapshot?, Never>)?
    /// Whether the walk's cache file was looked at for this vault yet: the walk is seeded on its first
    /// use, not at launch, so App.init decodes only the small Home and tree files.
    private var walkSeedAttempted = false
    /// What each folder of the tree showed last, by its standardized URL.
    private var storedTrees: [URL: Stamped<TreeSnapshot>] = [:]
    /// Where the cached snapshots live; nil reads the default Caches folder. The tests pass their own.
    private let snapshotDirectory: URL?

    /// A cache whose clock is `now`, keeping its snapshots in `snapshotDirectory` (Caches by default). The app
    /// uses `shared`; the tests make their own.
    init(now: @escaping () -> Date = { Date.now }, snapshotDirectory: URL? = nil) {
        self.now = now
        self.snapshotDirectory = snapshotDirectory
    }

    /// The folder of the cached snapshots.
    private var snapshotsDirectory: URL {
        snapshotDirectory ?? VaultCacheFiles.cachesDirectory()
    }

    /// Seeds the kept results from the vault's cached snapshots, when they are not seeded yet: the app calls
    /// this before its first frame, and `sync` calls it on the first access for a vault. A seeded result is
    /// stale by construction (see the type), never fresh.
    func seedIfNeeded(in vault: VaultStore) {
        sync(vault)
    }

    /// Writes every kept result to Caches now, on the calling thread: the setters write in the background,
    /// and the tests use this to make the write land before they read it back.
    func persistNow(in vault: VaultStore) {
        sync(vault)
        guard let root = vault.vaultURL else { return }
        let directory = snapshotsDirectory
        if let storedHome {
            ViewSnapshotStore.saveHome(storedHome.value, vaultRoot: root, directory: directory)
        }
        if let storedTasks {
            ViewSnapshotStore.saveTasks(storedTasks.value, vaultRoot: root, directory: directory)
        }
        if let storedWalk {
            ViewSnapshotStore.saveWalk(storedWalk.value, vaultRoot: root, directory: directory)
        }
        if let rootStamped = storedTrees[root.standardizedFileURL] {
            ViewSnapshotStore.saveTree(rootStamped.value, vaultRoot: root, directory: directory)
        }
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
        sync(vault)
        seedWalkIfNeeded(in: vault)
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
        persistWalk(walk)
        return walk
    }

    /// The last walk of `vault`, whatever its age; nil before one. The palette shows it at once, and `walk(in:)` brings
    /// it up to date.
    func lastWalk(in vault: VaultStore) -> VaultStore.VaultWalk? {
        sync(vault)
        seedWalkIfNeeded(in: vault)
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
        persist { directory, root in ViewSnapshotStore.saveHome(snapshot, vaultRoot: root, directory: directory) }
    }

    /// What Tasks showed at its last read, whatever its age; nil before one. A cached snapshot is not read
    /// here: its file can hold every note's body, so `seedTasks` decodes it off the main thread.
    func tasks(in vault: VaultStore) -> Stamped<TasksSnapshot>? {
        sync(vault)
        return storedTasks
    }

    /// The cached Tasks snapshot of `vault`, decoded off the main thread (the file holds every note's text),
    /// or nil when there is none. The snapshot is kept only when no fresh read landed while it decoded: the
    /// tab shows it and reads the vault again, as with every seeded result.
    func seedTasks(in vault: VaultStore) async -> Stamped<TasksSnapshot>? {
        sync(vault)
        if let storedTasks { return storedTasks }
        guard let root else { return nil }
        let task: Task<TasksSnapshot?, Never>
        if let seed = tasksSeed, seed.root == root {
            task = seed.task
        } else {
            let directory = snapshotsDirectory
            task = Task.detached(priority: .userInitiated) {
                ViewSnapshotStore.loadTasks(vaultRoot: root, directory: directory)
            }
            tasksSeed = (root: root, task: task)
        }
        let loaded = await task.value
        // A fresh read landing while the file decoded is the truth: the cached snapshot is dropped.
        guard self.root == root, storedTasks == nil, let loaded else { return storedTasks }
        let seeded = Stamped(value: loaded, stamp: seededStamp(for: root, in: vault))
        storedTasks = seeded
        return seeded
    }

    /// Keeps `snapshot` as what Tasks shows, read from the state `started`. The filter results kept for the previous
    /// read go with it.
    func setTasks(_ snapshot: TasksSnapshot, started: ReadStamp, in vault: VaultStore) {
        sync(vault)
        storedTasks = Stamped(value: snapshot, stamp: started)
        persist { directory, root in ViewSnapshotStore.saveTasks(snapshot, vaultRoot: root, directory: directory) }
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
        // Only the root is cached: it is the folder a relaunch shows first.
        if folder.standardizedFileURL == vault.vaultURL?.standardizedFileURL {
            persist { directory, root in ViewSnapshotStore.saveTree(snapshot, vaultRoot: root, directory: directory) }
        }
    }

    /// Keeps the previews `excerpts` of the folder `folder`, read after its last `setTree`. The read's date stays, so the
    /// previews do not make the folder fresh.
    func setTreeExcerpts(_ excerpts: [URL: String], for folder: URL, in vault: VaultStore) {
        sync(vault)
        let key = folder.standardizedFileURL
        guard var stored = storedTrees[key] else { return }
        stored.value.excerpts = excerpts
        storedTrees[key] = stored
        if key == vault.vaultURL?.standardizedFileURL {
            let snapshot = stored.value
            persist { directory, root in ViewSnapshotStore.saveTree(snapshot, vaultRoot: root, directory: directory) }
        }
    }

    /// Writes the walk to Caches in the background (see `persist`).
    private func persistWalk(_ walk: VaultStore.VaultWalk) {
        persist { directory, root in ViewSnapshotStore.saveWalk(walk, vaultRoot: root, directory: directory) }
    }

    /// Writes one cached snapshot off the main thread: encoding a Tasks snapshot (every note's text) must
    /// not hold up the list it was just kept for. A vault switched away meanwhile writes under the vault
    /// its read came from (`root` captured here), which is the file that vault seeds from next time.
    private func persist(write: @escaping @Sendable (URL, URL) -> Void) {
        guard let root else { return }
        let directory = snapshotsDirectory
        // One serial queue, so writes land in the order their reads landed: a quick setTree followed by
        // its excerpts cannot be overwritten by the older write finishing last.
        Self.persistQueue.async {
            write(directory, root)
        }
    }

    /// The serial queue every cache write runs on (see `persist`).
    private static let persistQueue = DispatchQueue(label: "inkuno.view-cache-write", qos: .utility)

    /// Clears every result when `vault` is another folder than the results were kept for, and seeds the
    /// results from that vault's cached snapshots: a cold launch (or a vault chosen again) renders Home,
    /// Tasks and the Notes root at once, each stamped stale so its tab re-reads in the background.
    private func sync(_ vault: VaultStore) {
        guard vault.vaultURL != root else { return }
        root = vault.vaultURL
        storedWalk = nil
        walkInFlight = nil
        storedHome = nil
        storedTasks = nil
        tasksSeed = nil
        walkSeedAttempted = false
        storedTrees = [:]
        guard let root else { return }
        seed(root: root, in: vault)
    }

    /// Seeds the walk from its cache file on its first use for this vault (see `walkSeedAttempted`).
    private func seedWalkIfNeeded(in vault: VaultStore) {
        guard !walkSeedAttempted, storedWalk == nil, let root else { return }
        walkSeedAttempted = true
        if let walk = ViewSnapshotStore.loadWalk(vaultRoot: root, directory: snapshotsDirectory) {
            storedWalk = Stamped(value: walk, stamp: seededStamp(for: root, in: vault))
        }
    }

    /// The stamp of a result seeded from a cache file: the vault it was read for and its change count as it
    /// stands now, but at the dawn of time, so it is never fresh (a view shows it and reads again) and
    /// never from another vault.
    private func seededStamp(for root: URL, in vault: VaultStore) -> ReadStamp {
        ReadStamp(root: root, changeCount: vault.changeCount, date: .distantPast)
    }

    /// Seeds the kept results the cache files of `root` hold, except the walk (seeded on first use, see
    /// `seedWalkIfNeeded`) and Tasks (decoded off the main thread, see `seedTasks`). A file that is
    /// missing, unreadable or of another format version seeds nothing (see `VaultCacheFiles.load`).
    private func seed(root: URL, in vault: VaultStore) {
        let directory = snapshotsDirectory
        let stamp = seededStamp(for: root, in: vault)
        if let home = ViewSnapshotStore.loadHome(vaultRoot: root, directory: directory) {
            storedHome = Stamped(value: home, stamp: stamp)
        }
        if let tree = ViewSnapshotStore.loadTree(vaultRoot: root, directory: directory) {
            storedTrees[root.standardizedFileURL] = Stamped(value: tree, stamp: stamp)
        }
    }
}
