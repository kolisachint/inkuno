import Foundation
import InkunoCore
import XCTest
@testable import Inkuno
import InkunoMarkdown

/// A note saved on the iPhone after the Mac changed it through Dropbox or iCloud: the Mac's change is merged,
/// never overwritten; the same lines changed on both sides keep both versions.
@MainActor
final class SyncMergeTests: XCTestCase {
    private var root: URL!
    private var store: VaultStore!

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-sync-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-sync-\(UUID().uuidString)")!)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: root)
        store = nil
        try await super.tearDown()
    }

    private func write(_ name: String, _ text: String) throws -> URL {
        let url = root.appendingPathComponent(name)
        try Data(text.utf8).write(to: url)
        return url
    }

    private func read(_ url: URL) throws -> String {
        String(decoding: try Data(contentsOf: url), as: UTF8.self)
    }

    // MARK: reconcile

    func testUnchangedFileTakesTheEditorText() {
        XCTAssertEqual(VaultStore.reconcile(ours: "a\nb typed\n", base: "a\nb\n", disk: "a\nb\n"), .ours)
    }

    func testMissingFileTakesTheEditorText() {
        XCTAssertEqual(VaultStore.reconcile(ours: "a\n", base: "", disk: nil), .ours)
    }

    func testFileAlreadyHoldingTheEditorTextIsNoChange() {
        XCTAssertEqual(VaultStore.reconcile(ours: "a\nx\n", base: "a\n", disk: "a\nx\n"), .ours)
    }

    func testOtherDeviceChangeOnOtherLinesIsMerged() {
        let base = "# Plan\n\none\ntwo\n"
        let ours = "# Plan\n\none typed on iPhone\ntwo\n"
        let disk = "# Plan\n\none\ntwo\nthree from the Mac\n"
        XCTAssertEqual(
            VaultStore.reconcile(ours: ours, base: base, disk: disk),
            .merged("# Plan\n\none typed on iPhone\ntwo\nthree from the Mac\n")
        )
    }

    func testOtherDeviceChangeWithNoTypingIsTaken() {
        XCTAssertEqual(VaultStore.reconcile(ours: "a\n", base: "a\n", disk: "a\nmac\n"), .merged("a\nmac\n"))
    }

    func testSameLinesChangedOnBothSidesClash() {
        XCTAssertEqual(
            VaultStore.reconcile(ours: "a\niphone\n", base: "a\nb\n", disk: "a\nmac\n"),
            .clash(theirs: "a\nmac\n")
        )
    }

    // MARK: saveNote on disk

    func testSaveWritesTheTextWhenNothingChangedElsewhere() throws {
        let note = try write("Plan.md", "one\n")
        XCTAssertEqual(try store.saveNote("one\ntwo\n", to: note, base: "one\n"), .written)
        XCTAssertEqual(try read(note), "one\ntwo\n")
    }

    func testSaveMergesTheMacChangeInsteadOfOverwritingIt() throws {
        let note = try write("Plan.md", "one\ntwo\n")
        // The Mac's version arrives through Dropbox while the note is open on the iPhone.
        try Data("one\ntwo\nfrom the Mac\n".utf8).write(to: note)
        let outcome = try store.saveNote("one typed\ntwo\n", to: note, base: "one\ntwo\n")
        XCTAssertEqual(outcome, .merged("one typed\ntwo\nfrom the Mac\n"))
        XCTAssertEqual(try read(note), "one typed\ntwo\nfrom the Mac\n")
    }

    func testSaveKeepsBothVersionsWhenTheSameLinesChanged() throws {
        let note = try write("Plan.md", "one\ntwo\n")
        try Data("one\nmac\n".utf8).write(to: note)
        let day = Date(timeIntervalSince1970: 1_765_540_800) // 2025-12-12 12:00 UTC
        let outcome = try store.saveNote("one\niphone\n", to: note, base: "one\ntwo\n", now: day)
        guard case .keptBoth(let copy) = outcome else { return XCTFail("expected keptBoth, got \(outcome)") }
        XCTAssertEqual(try read(note), "one\niphone\n", "the iPhone's text stays in the note")
        XCTAssertEqual(try read(copy), "one\nmac\n", "the Mac's version is kept next to it")
        XCTAssertEqual(VaultEntry.conflictTarget(ofConflictCopy: copy), note, "the copy maps back to its note")
    }

    func testASecondClashTheSameDayIsNumbered() throws {
        let note = try write("Plan.md", "one\n")
        let day = Date(timeIntervalSince1970: 1_765_540_800)
        try Data("mac 1\n".utf8).write(to: note)
        guard case .keptBoth(let first) = try store.saveNote("ipad 1\n", to: note, base: "one\n", now: day)
        else { return XCTFail("expected keptBoth") }
        try Data("mac 2\n".utf8).write(to: note)
        guard case .keptBoth(let second) = try store.saveNote("ipad 2\n", to: note, base: "ipad 1\n", now: day)
        else { return XCTFail("expected keptBoth") }
        XCTAssertNotEqual(first, second, "nothing is overwritten")
        XCTAssertEqual(try read(first), "mac 1\n")
        XCTAssertEqual(try read(second), "mac 2\n")
    }

    // MARK: settling conflict copies

    func testADropboxCopyMapsBackToItsNote() {
        let copy = root.appendingPathComponent("HooMate (sachin koli's conflicted copy).md")
        XCTAssertEqual(VaultEntry.conflictTarget(ofConflictCopy: copy), root.appendingPathComponent("HooMate.md"))
    }

    func testACopyWithNothingNewGoesToTheTrash() throws {
        let note = try write("Plan.md", "Prototype: x\nhoomate\n")
        let copy = try write("Plan (iPhone's conflicted copy).md", "Prototyhoomate\n")
        let settled = try store.settleConflictCopy(at: copy)
        XCTAssertEqual(settled?.outcome, .same)
        XCTAssertFalse(FileManager.default.fileExists(atPath: copy.path))
        XCTAssertEqual(try read(note), "Prototype: x\nhoomate\n")
    }

    func testSeparateEditsMergeIntoTheNote() throws {
        let note = try write("Plan.md", "top\nmine\nmiddle\nend\n")
        let copy = try write("Plan (Mac's conflicted copy).md", "top\nmiddle\ntheirs\nend\n")
        XCTAssertEqual(try store.settleConflictCopy(at: copy)?.outcome, .merged)
        XCTAssertEqual(try read(note), "top\nmine\nmiddle\ntheirs\nend\n")
        XCTAssertFalse(FileManager.default.fileExists(atPath: copy.path))
    }

    func testTheSameLinesChangedTwiceWaitAsChangesToReview() throws {
        let note = try write("Plan.md", "a\nmine\nz\n")
        let copy = try write("Plan (conflict 2026-12-14).md", "a\ntheirs\nz\n")
        XCTAssertEqual(try store.settleConflictCopy(at: copy)?.outcome, .review(1))
        XCTAssertEqual(try read(note), "a\nmine\nz\n", "the note keeps its text until a change is accepted")
        XCTAssertEqual(store.pendingCount(for: note), 1)
        XCTAssertFalse(FileManager.default.fileExists(atPath: copy.path))
    }

    func testAClashOnSaveEndsAsChangesToReview() throws {
        let note = try write("Plan.md", "one\ntwo\n")
        try Data("one\nmac\n".utf8).write(to: note)
        guard case .keptBoth(let copy) = try store.saveNote("one\niphone\n", to: note, base: "one\ntwo\n")
        else { return XCTFail("expected keptBoth") }
        XCTAssertEqual(try store.settleConflictCopy(at: copy)?.outcome, .review(1))
        XCTAssertEqual(VaultStore.settledNotice([.init(note: note, outcome: .review(1))]),
                       "“Plan” changed on two devices: 1 change to review")
    }

    func testAPlainNoteIsNoCopy() throws {
        let plain = try write("Week (plan).md", "a\n")
        XCTAssertNil(try store.settleConflictCopy(at: plain))
    }

    // MARK: caret after a merge

    func testCaretBeforeTheChangeStays() {
        XCTAssertEqual(MarkdownEditorController.caretAfterMerge(old: "abc\ndef\n", new: "abc\ndef\nmac\n", caret: 2), 2)
    }

    func testCaretAfterTheChangeMovesWithIt() {
        XCTAssertEqual(MarkdownEditorController.caretAfterMerge(old: "abc\ndef\n", new: "mac\nabc\ndef\n", caret: 6), 10)
    }

    func testCaretNeverPassesTheEnd() {
        XCTAssertEqual(MarkdownEditorController.caretAfterMerge(old: "abcdef", new: "ab", caret: 6), 2)
    }
}
