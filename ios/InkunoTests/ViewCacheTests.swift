import Foundation
import XCTest
import InkunoCore
@testable import Inkuno

/// The freshness rules of `ViewCache`: a kept result answers while the vault has the change count it was read at, and
/// for `ViewCache.maxAge` after the read; another vault clears it. The clock is moved by hand.
@MainActor
final class ViewCacheTests: XCTestCase {
    private var root: URL!
    private var store: VaultStore!
    private var clock = Date(timeIntervalSince1970: 1_000_000)
    private var cache: ViewCache!
    private var cacheDirectory: URL!

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-view-cache-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        cacheDirectory = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-view-cache-disk-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: cacheDirectory, withIntermediateDirectories: true)
        store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-view-cache-\(UUID().uuidString)")!)
        cache = ViewCache(now: { [unowned self] in self.clock }, snapshotDirectory: cacheDirectory)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: root)
        try? FileManager.default.removeItem(at: cacheDirectory)
        cache = nil
        store = nil
        try await super.tearDown()
    }

    private func homeSnapshot(today: String = "2026-12-20") -> HomeSnapshot {
        HomeSnapshot(today: today, daily: nil, dueTasks: [], noteRows: [], recall: [])
    }

    /// Keeps a Home result read now in `store`.
    private func keepHome() {
        let started = cache.readStamp(in: store)
        cache.setHome(homeSnapshot(), started: started, in: store)
    }

    func testFreshWithinAgeAndSameChange() {
        keepHome()
        clock.addTimeInterval(30)
        let kept = cache.home(in: store)
        XCTAssertNotNil(kept)
        XCTAssertTrue(cache.isCurrent(kept, in: store))
        XCTAssertTrue(cache.isFresh(kept, in: store))
    }

    func testStaleByAgeIsStillCurrent() {
        keepHome()
        clock.addTimeInterval(ViewCache.maxAge + 1)
        let kept = cache.home(in: store)
        XCTAssertTrue(cache.isCurrent(kept, in: store), "the vault did not change, so the result is still current")
        XCTAssertFalse(cache.isFresh(kept, in: store), "but older than a minute it must be read again")
    }

    func testExactlyMaxAgeIsStale() {
        keepHome()
        clock.addTimeInterval(ViewCache.maxAge)
        XCTAssertFalse(cache.isFresh(cache.home(in: store), in: store))
    }

    func testStaleByChangeStaysOnScreenUntilReread() {
        keepHome()
        store.markChanged()
        let kept = cache.home(in: store)
        XCTAssertNotNil(kept, "the old result is still returned, so the view keeps showing it")
        XCTAssertFalse(cache.isCurrent(kept, in: store))
        XCTAssertFalse(cache.isFresh(kept, in: store))
    }

    func testNothingKeptIsNotFresh() {
        XCTAssertNil(cache.home(in: store))
        XCTAssertFalse(cache.isFresh(cache.home(in: store), in: store))
    }

    func testAppWriteChangesTheCount() throws {
        keepHome()
        let url = root.appendingPathComponent("plan.md")
        try store.writeNote("# Plan\n", to: url)
        XCTAssertFalse(cache.isCurrent(cache.home(in: store), in: store), "a save of the app is a change")
    }

    func testChangeNotificationChangesTheCount() {
        let before = store.changeCount
        NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
        XCTAssertEqual(store.changeCount, before + 1)
        NotificationCenter.default.post(name: .inkunoAppBecameActive, object: nil)
        XCTAssertEqual(store.changeCount, before + 2)
    }

    func testVaultSwitchClearsTheKeptResults() {
        keepHome()
        let otherRoot = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-view-cache-other-\(UUID().uuidString)", isDirectory: true)
        let other = VaultStore(vaultURL: otherRoot, defaults: UserDefaults(suiteName: "inkuno-view-cache-other-\(UUID().uuidString)")!)
        XCTAssertNil(cache.home(in: other), "another vault starts from nothing")
        XCTAssertNil(cache.home(in: store), "and the first vault's result is gone with it")
    }

    func testTasksFilterIsKeptOnlyUnderItsRead() {
        let started = cache.readStamp(in: store)
        let snapshot = TasksSnapshot(snapshots: [], totalOpen: 0)
        cache.setTasks(snapshot, started: started, in: store)
        let key = TasksSnapshot.FilterKey(query: "today | overdue", today: "2026-12-20")
        let read = cache.tasks(in: store)!.value.id
        cache.setTaskFilter(FilterResult(error: nil, groups: []), for: key, read: read, in: store)
        XCTAssertNotNil(cache.taskFilter(key, read: read, in: store))

        cache.setTasks(TasksSnapshot(snapshots: [], totalOpen: 1), started: started, in: store)
        XCTAssertNil(cache.taskFilter(key, read: read, in: store), "a new read starts without the old lists")
    }

    func testWalkIsKeptWhileFreshAndReadAgainWhenStaleOrForced() async throws {
        try Data("a".utf8).write(to: root.appendingPathComponent("a.md"))
        let first = try await cache.walk(in: store)
        XCTAssertEqual(first.notes.count, 1)

        // A file the app did not write is not seen while the kept walk is fresh.
        try Data("b".utf8).write(to: root.appendingPathComponent("b.md"))
        let kept = try await cache.walk(in: store)
        XCTAssertEqual(kept.notes.count, 1)

        let forced = try await cache.walk(in: store, force: true)
        XCTAssertEqual(forced.notes.count, 2, "a forced read walks the folders again")

        clock.addTimeInterval(ViewCache.maxAge + 1)
        try Data("c".utf8).write(to: root.appendingPathComponent("c.md"))
        let aged = try await cache.walk(in: store)
        XCTAssertEqual(aged.notes.count, 3, "an older walk is read again")
    }

    func testWalkIsReadAgainAfterAChange() async throws {
        try Data("a".utf8).write(to: root.appendingPathComponent("a.md"))
        _ = try await cache.walk(in: store)
        try Data("b".utf8).write(to: root.appendingPathComponent("b.md"))
        store.markChanged()
        let walk = try await cache.walk(in: store)
        XCTAssertEqual(walk.notes.count, 2)
    }
    // MARK: Cached on disk, seeded stale on a relaunch

    private func taskItem(_ text: String) -> TaskItem {
        TaskItem(line: 4, done: false, text: text, title: text, due: nil, priority: 4, tags: [], repeats: nil)
    }

    /// Keeps a Home, a Tasks, a root-tree and a walk result, and writes them to the cache folder.
    private func keepAndPersistAll() async throws {
        let dailyURL = root.appendingPathComponent("2026-12-20.md")
        let noteURL = root.appendingPathComponent("A/inA.md")
        let started = cache.readStamp(in: store)
        cache.setHome(
            HomeSnapshot(
                today: "2026-12-20",
                daily: HomeView.DailyNote(url: dailyURL, modified: nil, tasks: [taskItem("daily task")], excerpt: "Daily line"),
                dueTasks: [FoundTask(path: "A/inA.md", task: taskItem("due task"))],
                noteRows: [
                    HomeView.RecentNote(url: noteURL, name: "inA", folder: "A", modified: nil, excerpt: "Note line", isPage: false)
                ],
                recall: [RecalledNote(path: "old.md", name: "Old", line: "Recall line", days: 30)]
            ),
            started: started, in: store
        )
        cache.setTasks(
            TasksSnapshot(
                snapshots: [NoteSnapshot(path: "A/inA.md", url: noteURL, modified: nil, text: "# In A\n- [ ] due task\n")],
                totalOpen: 1
            ),
            started: started, in: store
        )
        // The Tasks snapshot keeps no cache file of its own: the next launch seeds it from the index bodies.
        IndexBodyStore.save(
            ["A/inA.md": NoteInput(path: "A/inA.md", body: "# In A\n- [ ] due task\n", mtimeUnix: 1_700_000_000)],
            vaultRoot: root, directory: cacheDirectory
        )
        let folderURL = root.appendingPathComponent("A", isDirectory: true)
        cache.setTree(
            TreeSnapshot(
                entries: [
                    VaultEntry(url: folderURL, kind: .folder, modified: nil),
                    VaultEntry(url: noteURL, kind: .note, modified: nil),
                ],
                childCounts: [folderURL: 1],
                pageTitles: [:],
                scratches: [],
                trashCount: 2,
                noteCount: 3,
                excerpts: [noteURL: "Note line"]
            ),
            for: root, started: started, in: store
        )
        try FileManager.default.createDirectory(at: folderURL, withIntermediateDirectories: true)
        try Data("# In A\n".utf8).write(to: noteURL)
        _ = try await cache.walk(in: store, force: true)
        cache.persistNow(in: store)
    }

    func testRelaunchSeedsHomeTasksTreeAndWalkStaleFromDisk() async throws {
        try await keepAndPersistAll()
        // A new cache is the next launch: same vault, same folder, nothing in memory.
        let relaunched = ViewCache(now: { [unowned self] in self.clock }, snapshotDirectory: cacheDirectory)
        relaunched.seedIfNeeded(in: store)

        let home = relaunched.home(in: store)
        XCTAssertNotNil(home, "Home renders from the cache at once")
        XCTAssertEqual(home?.value.today, "2026-12-20")
        XCTAssertEqual(home?.value.daily?.excerpt, "Daily line")
        XCTAssertEqual(home?.value.daily?.tasks.map(\.text), ["daily task"])
        XCTAssertEqual(home?.value.dueTasks.map(\.path), ["A/inA.md"])
        XCTAssertEqual(home?.value.noteRows.map(\.name), ["inA"])
        XCTAssertEqual(home?.value.recall.first?.line, "Recall line")
        XCTAssertTrue(relaunched.isCurrent(home, in: store), "it was read for this vault")
        XCTAssertFalse(relaunched.isFresh(home, in: store), "but seeded stale, so Home reads again in the background")

        // The Tasks snapshot is decoded off the main thread, on the tab's refresh path, and kept as the
        // seeded one: no read landed meanwhile.
        let tasks = await relaunched.seedTasks(in: store)
        XCTAssertEqual(tasks?.value.snapshots.map(\.text), ["# In A\n- [ ] due task\n"])
        XCTAssertEqual(tasks?.value.totalOpen, 1)
        XCTAssertFalse(relaunched.isFresh(tasks, in: store))

        let tree = relaunched.tree(root, in: store)
        XCTAssertEqual(tree?.value.entries.map(\.url), [root.appendingPathComponent("A"), root.appendingPathComponent("A/inA.md")])
        XCTAssertEqual(tree?.value.childCounts, [root.appendingPathComponent("A"): 1])
        XCTAssertEqual(tree?.value.trashCount, 2)
        XCTAssertEqual(tree?.value.noteCount, 3)
        XCTAssertEqual(tree?.value.excerpts, [root.appendingPathComponent("A/inA.md"): "Note line"])
        XCTAssertFalse(relaunched.isFresh(tree, in: store))

        XCTAssertEqual(relaunched.lastWalk(in: store)?.notes.map(\.url), [root.appendingPathComponent("A/inA.md")])
    }

    func testACacheFileOfAnotherVersionSeedsNothing() async throws {
        try await keepAndPersistAll()
        let homeFile = ViewSnapshotStore.fileURL("home", vaultRoot: root, directory: cacheDirectory)
        var object = try JSONSerialization.jsonObject(with: Data(contentsOf: homeFile)) as! [String: Any]
        object["version"] = 999
        try JSONSerialization.data(withJSONObject: object).write(to: homeFile)

        let relaunched = ViewCache(now: { [unowned self] in self.clock }, snapshotDirectory: cacheDirectory)
        XCTAssertNil(relaunched.home(in: store), "a format from another build is ignored, never migrated")
        let tasks = await relaunched.seedTasks(in: store)
        XCTAssertNotNil(tasks, "the other files are unaffected")
    }

    func testNothingSeededWhenNothingWasKept() async {
        let relaunched = ViewCache(now: { [unowned self] in self.clock }, snapshotDirectory: cacheDirectory)
        relaunched.seedIfNeeded(in: store)
        XCTAssertNil(relaunched.home(in: store))
        XCTAssertNil(relaunched.tasks(in: store))
        let seeded = await relaunched.seedTasks(in: store)
        XCTAssertNil(seeded)
        XCTAssertNil(relaunched.tree(root, in: store))
        XCTAssertNil(relaunched.lastWalk(in: store))
    }

    /// `App.init` seeds only what is small: the walk and the Tasks snapshot (which holds every note's text)
    /// are read on their first use, so the first frame never waits on them.
    func testSeedAtLaunchLeavesWalkAndTasksForFirstUse() async throws {
        try await keepAndPersistAll()
        let relaunched = ViewCache(now: { [unowned self] in self.clock }, snapshotDirectory: cacheDirectory)
        relaunched.seedIfNeeded(in: store)
        XCTAssertNotNil(relaunched.home(in: store), "Home seeds at once")
        XCTAssertNotNil(relaunched.tree(root, in: store), "and so does the root tree")
        XCTAssertNil(relaunched.tasks(in: store), "Tasks is decoded off the main thread on its refresh path")
        XCTAssertNotNil(relaunched.lastWalk(in: store), "the walk is seeded lazily, on first use")
        let tasks = await relaunched.seedTasks(in: store)
        XCTAssertEqual(tasks?.value.snapshots.map(\.text), ["# In A\n- [ ] due task\n"])
    }

    /// A fresh read that lands while the cached Tasks snapshot decodes is the truth: the seed is dropped.
    func testASeededTasksSnapshotNeverReplacesAFreshRead() async throws {
        try await keepAndPersistAll()
        let relaunched = ViewCache(now: { [unowned self] in self.clock }, snapshotDirectory: cacheDirectory)
        relaunched.seedIfNeeded(in: store)
        let started = relaunched.readStamp(in: store)
        let fresh = TasksSnapshot(snapshots: [], totalOpen: 7)
        relaunched.setTasks(fresh, started: started, in: store)
        let seeded = await relaunched.seedTasks(in: store)
        XCTAssertEqual(seeded?.value.totalOpen, 7, "the fresh read stands")
        XCTAssertEqual(relaunched.tasks(in: store)?.value.totalOpen, 7)
    }

    // MARK: Coalesced writes

    /// A burst of Home reads writes once, with the last value, and only after the delay (or on the flush the
    /// app runs when it goes to the background).
    func testSnapshotWritesAreDebouncedAndCoalescedToTheLatestValue() async throws {
        cache.setHome(homeSnapshot(today: "2026-12-20"), started: cache.readStamp(in: store), in: store)
        cache.setHome(homeSnapshot(today: "2026-12-21"), started: cache.readStamp(in: store), in: store)
        XCTAssertNil(
            ViewSnapshotStore.loadHome(vaultRoot: root, directory: cacheDirectory),
            "the write waits for the delay instead of running after every read"
        )
        cache.flushPendingWrites()
        var landed: HomeSnapshot?
        for _ in 0..<100 where landed == nil {
            try? await Task.sleep(for: .milliseconds(20))
            landed = ViewSnapshotStore.loadHome(vaultRoot: root, directory: cacheDirectory)
        }
        XCTAssertEqual(landed?.today, "2026-12-21", "only the latest value of the burst was written")
    }

    /// A task tick keeps its snapshot in memory and writes no cache file: the Tasks snapshot is every note's
    /// text, which the index body cache already holds, so it is not stored twice.
    func testTasksAreSeededFromTheIndexBodiesAndKeepNoCacheFileOfTheirOwn() async throws {
        try await keepAndPersistAll()
        let tasksFile = ViewSnapshotStore.fileURL("tasks", vaultRoot: root, directory: cacheDirectory)
        XCTAssertFalse(FileManager.default.fileExists(atPath: tasksFile.path), "no tasks file is written")
        let started = cache.readStamp(in: store)
        cache.setTasks(TasksSnapshot(snapshots: [], totalOpen: 3), started: started, in: store)
        cache.persistNow(in: store)
        XCTAssertFalse(FileManager.default.fileExists(atPath: tasksFile.path), "a tick writes no cache file")
        let relaunched = ViewCache(now: { [unowned self] in self.clock }, snapshotDirectory: cacheDirectory)
        relaunched.seedIfNeeded(in: store)
        let seeded = await relaunched.seedTasks(in: store)
        XCTAssertEqual(seeded?.value.snapshots.map(\.path), ["A/inA.md"], "the seed is the index bodies")
        XCTAssertEqual(seeded?.value.totalOpen, 1, "the open tasks are counted off the bodies")
    }

}
