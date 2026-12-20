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

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-view-cache-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-view-cache-\(UUID().uuidString)")!)
        cache = ViewCache(now: { [unowned self] in self.clock })
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: root)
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
}
