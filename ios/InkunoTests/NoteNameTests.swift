import Foundation
import XCTest
import InkunoCore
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

    /// A new note has no file until something is typed, so one left at once leaves nothing.
    func testANewNoteHasNoFileUntilItIsSaved() throws {
        let url = store.newNoteURL(in: root)
        let note = try store.startNote(at: url)
        XCTAssertEqual(store.draft(at: note), "")
        XCTAssertFalse(FileManager.default.fileExists(atPath: note.path))

        // Its title names it before it is written.
        let named = root.appendingPathComponent("Plan.md")
        store.moveDraft(from: note, to: named)
        XCTAssertNil(store.draft(at: note))
        _ = try store.saveNote("# Plan\nx", to: named, base: "")
        XCTAssertNil(store.draft(at: named))
        XCTAssertEqual(try store.readNote(at: named), "# Plan\nx")
        XCTAssertThrowsError(try store.startNote(at: named), "a taken name is refused")
    }

    func testOnlyANoteWithNothingWrittenInItIsDropped() throws {
        var trashed: [String] = []
        func drop(_ name: String, _ text: String) throws -> NoteLeftover {
            let url = try store.createNote(at: root.appendingPathComponent(name), text: text)
            return store.dropLeftover(at: url, draft: "") { trashed.append($0.lastPathComponent) }
        }
        XCTAssertEqual(try drop("Blank.md", " \n"), .delete)
        XCTAssertFalse(FileManager.default.fileExists(atPath: root.appendingPathComponent("Blank.md").path))
        XCTAssertEqual(try drop("Note.md", "hi"), .keep)
        XCTAssertTrue(FileManager.default.fileExists(atPath: root.appendingPathComponent("Note.md").path))
        XCTAssertEqual(try drop("Plan.md", "# Plan\n"), .trash)
        XCTAssertEqual(trashed, ["Plan.md"], "a heading the user typed goes to the Trash, not away")
    }
}
