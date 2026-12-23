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
        NotificationCenter.default.post(name: .inkunoNoteRenamed, object: note, userInfo: ["to": named])
        XCTAssertNil(store.draft(at: note))
        XCTAssertEqual(store.draft(at: named), "")
        XCTAssertEqual(store.newNoteURL(in: root).lastPathComponent, "Untitled 2.md",
                       "the page of the first one still goes by Untitled")
        _ = try store.saveNote("# Plan\nx", to: named, base: "")
        XCTAssertNil(store.draft(at: named))
        XCTAssertEqual(try store.readNote(at: named), "# Plan\nx")
        XCTAssertThrowsError(try store.startNote(at: named), "a taken name is refused")
    }

    /// A new note written with `text`, as the editor saves it.
    private func written(_ name: String, _ text: String, draft: String = "") throws -> URL {
        let url = try store.startNote(at: root.appendingPathComponent(name), text: draft)
        _ = try store.saveNote(text, to: url, base: draft)
        return url
    }

    private func isThere(_ name: String) -> Bool {
        FileManager.default.fileExists(atPath: root.appendingPathComponent(name).path)
    }

    /// Leaves the note at `url`, a trashed one going through the vault's own Trash.
    private func leave(_ url: URL, covered: Bool = false, in store: VaultStore? = nil) -> NoteLeftover {
        let store = store ?? self.store!
        return store.dropLeftover(at: url, covered: covered) { _ = try store.trashItem(at: $0) }
    }

    func testOnlyANoteWithNothingWrittenInItIsDropped() throws {
        XCTAssertEqual(leave(try written("Blank.md", " \n")), .delete)
        XCTAssertFalse(isThere("Blank.md"))
        XCTAssertEqual(leave(try written("Note.md", "hi")), .keep)
        XCTAssertTrue(isThere("Note.md"))
        XCTAssertEqual(leave(try written("Plan.md", "# Plan\n")), .trash)
        XCTAssertFalse(isThere("Plan.md"))
        XCTAssertEqual(store.trashItemCount(), 1, "a heading the user typed goes to the Trash, not away")

        // A note that was there before is never dropped, whatever is left of it.
        let old = try store.createNote(at: root.appendingPathComponent("Old.md"), text: "text")
        _ = try store.saveNote("", to: old, base: "text")
        XCTAssertEqual(leave(old), .keep)
        XCTAssertTrue(isThere("Old.md"))

        // Nor is a new one once it was left with something in it.
        let note = root.appendingPathComponent("Note.md")
        _ = try store.saveNote("", to: note, base: "hi")
        XCTAssertEqual(leave(note), .keep)
        XCTAssertTrue(isThere("Note.md"))
    }

    /// Under another page the note is not left: its heading stays, and it is new still when that page goes.
    func testANoteUnderAnotherPageIsNotLeft() throws {
        let note = try written("Plan.md", "# Plan")
        XCTAssertEqual(leave(note, covered: true), .keep)
        XCTAssertTrue(isThere("Plan.md"))
        XCTAssertEqual(leave(note), .trash)
    }

    func testWhatAnotherDeviceWroteInANewNoteStays() throws {
        // Nobody read it here yet.
        let note = try written("Plan.md", "# Plan")
        try Data("# Plan for Goa".utf8).write(to: note)
        XCTAssertEqual(leave(note), .keep)
        XCTAssertTrue(isThere("Plan.md"))

        // Read here, then written by both.
        let list = try written("List.md", "# List")
        try Data("# List\n- milk".utf8).write(to: list)
        store.noteRead("# List\n- milk", at: list)
        _ = try store.saveNote("# List", to: list, base: "# List\n- milk")
        XCTAssertEqual(leave(list), .keep)
        XCTAssertTrue(isThere("List.md"))
    }

    /// A file made by another device just as this one started the note is not this one's, even with the same text.
    func testAFileMadeByAnotherDeviceForAStartedNoteStays() throws {
        let note = try store.startNote(at: root.appendingPathComponent("20261224.md"), text: "# 20261224\n\n")
        try Data("# 20261224\n\n".utf8).write(to: note)
        _ = try store.saveNote("# 20261224\n\nx", to: note, base: "# 20261224\n\n")
        _ = try store.saveNote("# 20261224\n\n", to: note, base: "# 20261224\n\nx")
        XCTAssertEqual(leave(note), .keep)
        XCTAssertTrue(isThere("20261224.md"))
    }

    /// A sync conflict settled on a new note leaves another device's text in it, or waiting on it.
    func testANewNoteWithASettledConflictStays() throws {
        let note = try written("Plan.md", "# Plan A")
        let copy = root.appendingPathComponent("Plan (Mac's conflicted copy).md")
        try Data("# Plan B\n\ncall Ann".utf8).write(to: copy)
        XCTAssertNotNil(try store.settleConflictCopy(at: copy))
        XCTAssertEqual(leave(note), .keep)
        XCTAssertTrue(isThere("Plan.md"))
    }

    func testANewNoteWithChangesToReviewStays() throws {
        let note = try written("Plan.md", "# Plan")
        let entry = PendingEntry(id: 1, author: "assistant", at: 0, old: "", new: "milk\n", before: "# Plan", after: "",
                                 orphanSince: nil)
        try store.writePendingEntries([entry], for: note)
        XCTAssertEqual(leave(note), .keep)
        XCTAssertTrue(isThere("Plan.md"))
    }

    /// The Trash's Undo brings the note back for good.
    func testANoteTakenBackFromTheTrashStays() throws {
        let note = try written("Plan.md", "# Plan")
        let trashed = try store.trashItem(at: note)
        _ = try store.restoreFromTrash(at: trashed)
        store.sweepLeftovers(isOpen: { _ in false }) { _ in XCTFail("it was asked back") }
        XCTAssertTrue(isThere("Plan.md"))
    }

    /// The app was closed on new notes: the next launch takes away those no page shows, and those left later.
    func testLeftoversOfAClosedAppGoAtTheNextLaunch() throws {
        _ = try written("Blank.md", "")
        let open = try written("Plan.md", "# Plan")
        _ = try written("Groceries.md", "# Groceries\n- milk")

        let next = VaultStore(vaultURL: root)
        next.sweepLeftovers(isOpen: { $0.lastPathComponent == "Plan.md" }) { _ in XCTFail("nothing to trash yet") }

        XCTAssertFalse(isThere("Blank.md"))
        XCTAssertTrue(isThere("Plan.md"), "its page is open")
        XCTAssertTrue(isThere("Groceries.md"))
        XCTAssertEqual(leave(open, in: next), .trash)

        let last = VaultStore(vaultURL: root)
        last.sweepLeftovers(isOpen: { _ in false }) { _ in XCTFail("nothing is left over") }
        XCTAssertTrue(isThere("Groceries.md"))
    }
}
