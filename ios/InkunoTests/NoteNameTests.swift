import Foundation
import XCTest
@testable import Inkuno
import InkunoMarkdown

@MainActor
final class NoteNameTests: XCTestCase {
    private var root: URL!
    private var store: VaultStore!

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-name-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-name-\(UUID().uuidString)")!)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: root)
        try await super.tearDown()
    }

    func testTheNameIsTheDesktopsTitle() {
        XCTAssertEqual(NoteName.wantedStem(text: "\n# Courses: lundi\nlait"), "Courses lundi")
        XCTAssertEqual(NoteName.wantedStem(text: ""), "Untitled")
    }

    func testANewNoteFollowsItsTitleAndAMatchingOneToo() {
        XCTAssertTrue(NoteName.followsAtLoad(stem: "Untitled", text: "", created: true))
        XCTAssertTrue(NoteName.followsAtLoad(stem: "Plan", text: "# Plan\nx", created: false))
        XCTAssertFalse(NoteName.followsAtLoad(stem: "2026-11-24", text: "# Plan\nx", created: false))
    }

    func testANewOrChangedH1MakesTheFileFollow() {
        XCTAssertFalse(NoteName.follows(false, loadedH1: "Plan", text: "# Plan\nx"))
        XCTAssertTrue(NoteName.follows(false, loadedH1: "Plan", text: "# Plan B\nx"))
        XCTAssertTrue(NoteName.follows(false, loadedH1: nil, text: "# Plan\nx"))
        XCTAssertFalse(NoteName.follows(false, loadedH1: nil, text: "## Plan\nx"))
        XCTAssertTrue(NoteName.follows(true, loadedH1: nil, text: "plain"))
    }

    func testRenameRefusesATakenNameSoNothingIsOverwritten() throws {
        let a = try store.createNote(at: root.appendingPathComponent("Untitled.md"), text: "# Plan")
        _ = try store.createNote(at: root.appendingPathComponent("Plan.md"), text: "keep")
        XCTAssertThrowsError(try store.renameItem(at: a, to: "Plan.md"))
        XCTAssertEqual(try store.readNote(at: root.appendingPathComponent("Plan.md")), "keep")
    }

    func testABlankNoteCreatedHereIsDiscardedAndAWrittenOneIsKept() throws {
        let blank = try store.createNote(at: root.appendingPathComponent("Untitled.md"))
        XCTAssertTrue(store.takeCreated(blank))
        XCTAssertFalse(store.takeCreated(blank), "the mark is taken once")
        XCTAssertTrue(store.discardBlankNote(at: blank))
        XCTAssertFalse(FileManager.default.fileExists(atPath: blank.path))

        let written = try store.createNote(at: root.appendingPathComponent("Note.md"), text: "hi")
        XCTAssertFalse(store.discardBlankNote(at: written))
        XCTAssertTrue(FileManager.default.fileExists(atPath: written.path))
    }
}
