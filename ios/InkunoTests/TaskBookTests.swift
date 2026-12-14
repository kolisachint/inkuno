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
}
