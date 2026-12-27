import Foundation
import XCTest
@testable import Inkuno
import InkunoMarkdown

@MainActor
final class TaskBookTests: XCTestCase {
    private var root: URL!
    private var store: VaultStore!

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let defaults = UserDefaults(suiteName: "inkuno-tests-\(UUID().uuidString)")!
        store = VaultStore(vaultURL: root, defaults: defaults)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: root)
        try await super.tearDown()
    }

    private func write(_ relativePath: String, _ text: String) throws {
        let url = root.appendingPathComponent(relativePath)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
    }

    private func read(_ relativePath: String) throws -> String {
        try String(contentsOf: root.appendingPathComponent(relativePath), encoding: .utf8)
    }

    func testSnapshotsAndFilterFindTasksAcrossNotes() async throws {
        try write("Projects/a.md", "- [ ] late due:2026-12-01\n")
        try write("Inbox.md", "- [ ] no date\n")
        let snapshots = await TaskBook().snapshots(in: store)
        XCTAssertEqual(snapshots.map(\.path), ["Inbox.md", "Projects/a.md"])

        let result = TaskBook.filter("overdue, no date", over: snapshots, today: "2026-12-10")
        XCTAssertNil(result.error)
        XCTAssertEqual(result.groups.count, 2)
        XCTAssertEqual(result.groups[0].tasks.map(\.path), ["Projects/a.md"])
    }

    func testFlipWritesTheBoxBackAndForth() async throws {
        try write("Inbox.md", "- [ ] Buy milk\n")
        let book = TaskBook()

        let done = try await book.flip(path: "Inbox.md", line: 0, expecting: "Buy milk", in: store).done
        XCTAssertTrue(done)
        XCTAssertEqual(try read("Inbox.md"), "- [x] Buy milk\n")

        let reopened = try await book.flip(path: "Inbox.md", line: 0, expecting: nil, in: store).done
        XCTAssertFalse(reopened)
        XCTAssertEqual(try read("Inbox.md"), "- [ ] Buy milk\n")
    }

    func testFlipMovesARepeatingTaskToItsNextDay() async throws {
        try write("Inbox.md", "- [ ] Walk — repeats every Friday, due:2026-12-11 p1\n")
        let book = TaskBook()
        let tick = try await book.flip(path: "Inbox.md", line: 0, expecting: nil, today: "2026-12-11", in: store)
        XCTAssertFalse(tick.done)
        XCTAssertTrue(tick.rolled)
        XCTAssertEqual(try read("Inbox.md"), "- [ ] Walk — repeats every Friday, due:2026-12-18 p1\n")
        // Undo puts the date back.
        try await book.undoRoll(path: "Inbox.md", line: 0, tick: tick, in: store)
        XCTAssertEqual(try read("Inbox.md"), "- [ ] Walk — repeats every Friday, due:2026-12-11 p1\n")
    }

    func testFlipRefusesALineThatChanged() async throws {
        try write("Inbox.md", "- [ ] Buy milk\n")
        do {
            _ = try await TaskBook().flip(path: "Inbox.md", line: 0, expecting: "Something else", in: store)
            XCTFail("a changed line must not be flipped")
        } catch {
            XCTAssertEqual(try read("Inbox.md"), "- [ ] Buy milk\n")
        }
    }

    // MARK: Add to today's note

    /// Noon on 27 December 2026, in the local calendar.
    private var now: Date {
        Calendar.current.date(from: DateComponents(year: 2026, month: 12, day: 27, hour: 12))!
    }
    private let daily = "Journal/2026/20261227.md"

    func testAddTodayStartsTheDailyNote() async throws {
        let added = try await TaskBook().addToday("Buy milk", now: now, in: store)
        XCTAssertTrue(added)
        XCTAssertEqual(try read(daily), "# 20261227\n\n- [ ] Buy milk due:2026-12-27\n")
    }

    func testAddTodayFillsADailyNoteOpenedButNotTypedIn() async throws {
        let url = try store.openToday(now: now)
        XCTAssertNotNil(store.draft(at: url))
        _ = try await TaskBook().addToday("Buy milk", now: now, in: store)
        XCTAssertNil(store.startedNote(at: url))
        XCTAssertEqual(store.dropLeftover(at: url) { _ in XCTFail("the task must stay") }, .keep)
        XCTAssertEqual(try read(daily), "# 20261227\n\n- [ ] Buy milk due:2026-12-27\n")
    }

    func testAddTodayKeepsTheTextOfTheNote() async throws {
        try write(daily, "# 20261227\n\nplain\n")
        let book = TaskBook()
        _ = try await book.addToday("Buy milk", now: now, in: store)
        _ = try await book.addToday("Walk", now: now, in: store)
        XCTAssertEqual(
            try read(daily),
            "# 20261227\n\nplain\n\n- [ ] Buy milk due:2026-12-27\n- [ ] Walk due:2026-12-27\n"
        )
    }

    func testAddTodayKeepsAnExternalEdit() async throws {
        try write(daily, "one\ntwo\nthree\nfour\n")
        _ = try await TaskBook().addToday("Buy milk", now: now, in: store, afterRead: {
            try? self.write(self.daily, "ONE\ntwo\nthree\nfour\n")
        })
        XCTAssertEqual(try read(daily), "ONE\ntwo\nthree\nfour\n\n- [ ] Buy milk due:2026-12-27\n")
    }

    /// Another device makes today's note while this one starts it: its text is in the note or in a conflict copy.
    func testAddTodayLosesNothingOfANoteMadeMeanwhile() async throws {
        _ = try await TaskBook().addToday("Buy milk", now: now, in: store, afterRead: {
            try? self.write(self.daily, "# 20261227\n\nfrom the Mac\n")
        })
        XCTAssertTrue(try read(daily).contains("- [ ] Buy milk due:2026-12-27"))
        let names = try FileManager.default.contentsOfDirectory(atPath: root.appendingPathComponent("Journal/2026").path)
        let all = try names.map { try read("Journal/2026/" + $0) }.joined()
        XCTAssertTrue(all.contains("from the Mac"))
    }

    func testAddTodayWritesNothingForABlankEntry() async throws {
        let added = try await TaskBook().addToday("   ", now: now, in: store)
        XCTAssertFalse(added)
        XCTAssertFalse(FileManager.default.fileExists(atPath: root.appendingPathComponent("Journal").path))
    }

    func testAddedTaskIsInTheDefaultFilter() async throws {
        let book = TaskBook()
        _ = try await book.addToday("Buy milk", now: now, in: store)
        let snapshots = await book.snapshots(in: store)
        let result = TaskBook.filter(TasksView.defaultQuery, over: snapshots, today: "2026-12-27")
        XCTAssertNil(result.error)
        XCTAssertEqual(result.groups.flatMap(\.tasks).map(\.path), [daily])
    }
}
