import Foundation
import XCTest
@testable import Inkuno

@MainActor
final class VaultTrashTests: XCTestCase {
    private var root: URL!
    private var store: VaultStore!

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-trash-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-trash-\(UUID().uuidString)")!)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: root)
        store = nil
        try await super.tearDown()
    }

    private func touch(_ relativePath: String, _ contents: String = "") throws -> URL {
        let url = root.appendingPathComponent(relativePath)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(contents.utf8).write(to: url)
        return url
    }

    // MARK: Trash naming — platform/vault.rs `trash`: `Name`, then `2 Name`, `3 Name`…

    func testTrashMovesTheNoteAndKeepsItsHistory() throws {
        let note = try touch("Idea.md", "# Idea\n")
        _ = try store.saveVersion(of: note)

        let trashed = try store.trashItem(at: note)

        XCTAssertEqual(trashed.lastPathComponent, "Idea.md")
        XCTAssertFalse(FileManager.default.fileExists(atPath: note.path))
        XCTAssertTrue(FileManager.default.fileExists(atPath: trashed.path))
        XCTAssertFalse(FileManager.default.fileExists(atPath: root.appendingPathComponent(".inkuno/revisions/Idea.md").path))
        XCTAssertTrue(FileManager.default.fileExists(atPath: root.appendingPathComponent(".inkuno/trash/.revisions/Idea.md/0001.md").path))
    }

    func testTrashPicksAFreeName() throws {
        let first = try touch("Idea.md", "one\n")
        let trashedFirst = try store.trashItem(at: first)
        XCTAssertEqual(trashedFirst.lastPathComponent, "Idea.md")

        let second = try touch("Idea.md", "two\n")
        let trashedSecond = try store.trashItem(at: second)
        XCTAssertEqual(trashedSecond.lastPathComponent, "2 Idea.md")
    }

    func testMoveToTrashNeverDestroys() throws {
        let note = try touch("Keep.md", "precious\n")
        let trashed = try store.trashItem(at: note)

        XCTAssertEqual(try String(contentsOf: trashed, encoding: .utf8), "precious\n")
    }

    // MARK: Restore — platform/vault.rs `restore`: back at the root, numbered when taken

    func testRestoreBringsTheNoteBack() throws {
        let note = try touch("Idea.md", "# Idea\n")
        _ = try store.saveVersion(of: note)
        let trashed = try store.trashItem(at: note)

        let restored = try store.restoreFromTrash(at: trashed)

        XCTAssertEqual(restored, note)
        XCTAssertEqual(try String(contentsOf: restored, encoding: .utf8), "# Idea\n")
        // Its history comes back with it.
        XCTAssertTrue(FileManager.default.fileExists(atPath: root.appendingPathComponent(".inkuno/revisions/Idea.md").path))
    }

    func testRestoreNumbersWhenTheNameIsTaken() throws {
        let note = try touch("Idea.md", "old\n")
        let trashed = try store.trashItem(at: note)
        _ = try touch("Idea.md", "new note\n")

        let restored = try store.restoreFromTrash(at: trashed)

        XCTAssertEqual(restored.lastPathComponent, "Idea 2.md")
        XCTAssertEqual(try String(contentsOf: restored, encoding: .utf8), "old\n")
        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent("Idea.md"), encoding: .utf8), "new note\n")
    }

    func testTrashListsMostRecentlyModifiedFirst() throws {
        let first = try touch("First.md", "1\n")
        let second = try touch("Second.md", "2\n")
        try store.trashItem(at: first)
        // A later modification sorts first.
        try FileManager.default.setAttributes([.modificationDate: Date().addingTimeInterval(60)], ofItemAtPath: second.path)
        try store.trashItem(at: second)

        let listed = try store.trashedNotes()

        XCTAssertEqual(listed.map(\.title), ["Second", "First"])
    }

    // MARK: Origin folder — the trash keeps the folder an item came from (`trash-origin`)

    func testTrashRecordsTheFolderAndRestoreReturnsIt() throws {
        let note = try touch("ideas/Plan.md", "# Plan\n")
        let trashed = try store.trashItem(at: note)
        let number = try XCTUnwrap(VaultStore.fileNumber(of: trashed))

        // The record is the folder, then the item's file number.
        let record = root.appendingPathComponent(".inkuno/trash-origin/Plan.md.txt")
        XCTAssertEqual(try String(contentsOf: record, encoding: .utf8), "ideas\n\(number)\n")
        XCTAssertEqual(store.trashOrigin(of: trashed), "ideas")

        let restored = try store.restoreFromTrash(at: trashed)

        XCTAssertEqual(restored, note)
        XCTAssertEqual(try String(contentsOf: restored, encoding: .utf8), "# Plan\n")
        XCTAssertFalse(FileManager.default.fileExists(atPath: record.path), "the origin record is removed on restore")
    }

    func testRootNoteShowsTheRootLabelAndRestoresToTheRoot() throws {
        let note = try touch("Root.md", "root\n")
        let trashed = try store.trashItem(at: note)

        XCTAssertEqual(store.trashOrigin(of: trashed), "Notes")
        XCTAssertEqual(try store.restoreFromTrash(at: trashed), note)
    }

    func testRestoreCreatesAMissingOriginFolder() throws {
        let note = try touch("ideas/Plan.md", "# Plan\n")
        let trashed = try store.trashItem(at: note)
        try FileManager.default.removeItem(at: root.appendingPathComponent("ideas"))

        let restored = try store.restoreFromTrash(at: trashed)

        XCTAssertEqual(restored, note)
        XCTAssertEqual(try String(contentsOf: restored, encoding: .utf8), "# Plan\n")
    }

    func testRestoreGoesToTheRootWhenTheOriginIsAFile() throws {
        let note = try touch("ideas/Plan.md", "# Plan\n")
        let trashed = try store.trashItem(at: note)
        try FileManager.default.removeItem(at: root.appendingPathComponent("ideas"))
        _ = try touch("ideas", "a file now\n")

        let restored = try store.restoreFromTrash(at: trashed)

        XCTAssertEqual(restored, root.appendingPathComponent("Plan.md"))
    }

    func testRestoreGoesToTheRootWithoutARecord() throws {
        let note = try touch("ideas/Plan.md", "# Plan\n")
        let trashed = try store.trashItem(at: note)
        try FileManager.default.removeItem(at: root.appendingPathComponent(".inkuno/trash-origin/Plan.md.txt"))

        XCTAssertEqual(store.trashOrigin(of: trashed), "Notes")
        XCTAssertEqual(try store.restoreFromTrash(at: trashed), root.appendingPathComponent("Plan.md"))
    }

    func testAStaleRecordIsReplacedWhenTheNameIsTrashedAgain() throws {
        // A record left under the name the note is about to get belongs to a gone item: it is replaced, not kept aside.
        _ = try touch(".inkuno/trash-origin/Plan.md.txt", "stale\n")
        let note = try touch("notes/Plan.md", "two\n")

        let trashed = try store.trashItem(at: note)
        let number = try XCTUnwrap(VaultStore.fileNumber(of: trashed))

        XCTAssertEqual(trashed.lastPathComponent, "Plan.md")
        XCTAssertEqual(store.trashOrigin(of: trashed), "notes")
        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent(".inkuno/trash-origin/Plan.md.txt"), encoding: .utf8), "notes\n\(number)\n")
        XCTAssertFalse(FileManager.default.fileExists(atPath: root.appendingPathComponent(".inkuno/trash-origin/2 Plan.md.txt").path))
    }

    func testARecordWithAnotherFileNumberRestoresToTheRoot() throws {
        let note = try touch("ideas/Plan.md", "# Plan\n")
        let trashed = try store.trashItem(at: note)
        let number = try XCTUnwrap(VaultStore.fileNumber(of: trashed))
        // The record of some other item that once had this trashed name.
        try Data("ideas\n\(number + 1)\n".utf8).write(to: root.appendingPathComponent(".inkuno/trash-origin/Plan.md.txt"))

        XCTAssertEqual(store.trashOrigin(of: trashed), "Notes")
        XCTAssertEqual(try store.restoreFromTrash(at: trashed), root.appendingPathComponent("Plan.md"))
    }

    func testARecordWithoutAFileNumberRestoresToTheRoot() throws {
        let note = try touch("ideas/Plan.md", "# Plan\n")
        let trashed = try store.trashItem(at: note)
        try Data("ideas".utf8).write(to: root.appendingPathComponent(".inkuno/trash-origin/Plan.md.txt"))

        XCTAssertEqual(store.trashOrigin(of: trashed), "Notes")
        XCTAssertEqual(try store.restoreFromTrash(at: trashed), root.appendingPathComponent("Plan.md"))
    }

    func testOriginFolderIsTheParentOfTheRelativePath() {
        XCTAssertEqual(VaultStore.originFolder(relativePath: "plan.md"), "")
        XCTAssertEqual(VaultStore.originFolder(relativePath: "ideas/plan.md"), "ideas")
        XCTAssertEqual(VaultStore.originFolder(relativePath: "ideas/deep/plan.md"), "ideas/deep")
    }

    func testRestoreFolderReadsTheRecordWhenItsFileNumberMatches() {
        XCTAssertEqual(VaultStore.restoreFolder(recordText: "ideas/deep\n42\n", fileNumber: 42), "ideas/deep")
        XCTAssertEqual(VaultStore.restoreFolder(recordText: "ideas/deep/\n42\n", fileNumber: 42), "ideas/deep")
        XCTAssertEqual(VaultStore.restoreFolder(recordText: "ideas/deep\n42", fileNumber: 42), "ideas/deep")
        XCTAssertEqual(VaultStore.restoreFolder(recordText: "\n42\n", fileNumber: 42), "")
    }

    func testRestoreFolderFallsBackToTheRoot() {
        // A mismatched number: the record belongs to another item.
        XCTAssertEqual(VaultStore.restoreFolder(recordText: "ideas/deep\n43\n", fileNumber: 42), "")
        // No second line: the record predates the file number.
        XCTAssertEqual(VaultStore.restoreFolder(recordText: "ideas/deep", fileNumber: 42), "")
        XCTAssertEqual(VaultStore.restoreFolder(recordText: "ideas/deep\n42\n", fileNumber: nil), "")
        XCTAssertEqual(VaultStore.restoreFolder(recordText: "", fileNumber: 42), "")
        XCTAssertEqual(VaultStore.restoreFolder(recordText: nil, fileNumber: 42), "")
        XCTAssertEqual(VaultStore.restoreFolder(recordText: "../outside\n42\n", fileNumber: 42), "")
        XCTAssertEqual(VaultStore.restoreFolder(recordText: "/absolute\n42\n", fileNumber: 42), "")
        XCTAssertEqual(VaultStore.restoreFolder(recordText: ".trash\n42\n", fileNumber: 42), "")
    }
    // MARK: Layout of an older version — moved into place, nothing overwritten

    func testAnOlderVaultMovesItsTrashAndItsRevisionBinIntoTheLayout() throws {
        _ = try touch(".trash/Old.md", "old")
        _ = try touch(".inkuno/trash/Old.md/0001.md", "history")   // the older revision bin
        _ = try touch(".inkuno/revisions/Plan.md/0001.md", "plan")

        let listed = try store.trashedNotes()

        XCTAssertEqual(listed.map(\.title), ["Old"])
        let fm = FileManager.default
        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent(".inkuno/trash/Old.md"), encoding: .utf8), "old")
        XCTAssertTrue(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/trash/.revisions/Old.md/0001.md").path))
        XCTAssertFalse(fm.fileExists(atPath: root.appendingPathComponent(".trash").path))
        XCTAssertTrue(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/revisions/Plan.md/0001.md").path))
        // Again: nothing to move, nothing lost.
        XCTAssertEqual(try store.trashedNotes().count, 1)
    }

    func testAMigratedNoteNeverReplacesOneAlreadyInTheTrash() throws {
        _ = try touch(".inkuno/trash/.revisions/keep", "")
        _ = try touch(".inkuno/trash/Old.md", "new")
        _ = try touch(".trash/Old.md", "old")

        store.migrateLayout()

        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent(".inkuno/trash/Old.md"), encoding: .utf8), "new")
        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent(".inkuno/trash/2 Old.md"), encoding: .utf8), "old")
    }

    // MARK: Layout marker — the new layout migrates once, then never again

    func testMigrateWritesTheLayoutMarker() throws {
        store.migrateLayout()

        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent(".inkuno/layout"), encoding: .utf8), "2\n")
    }

    func testAMarkedFolderNeverMigrates() throws {
        store.migrateLayout()
        _ = try touch(".trash/Stranded.md", "stranded")

        store.migrateLayout()

        XCTAssertTrue(FileManager.default.fileExists(atPath: root.appendingPathComponent(".trash/Stranded.md").path))
    }

    func testMigrateLeavesTrashedNotesOutOfTheRevisionBin() throws {
        _ = try touch(".inkuno/trash/Old.md", "old")

        store.migrateLayout()

        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent(".inkuno/trash/Old.md"), encoding: .utf8), "old")
        XCTAssertFalse(FileManager.default.fileExists(atPath: root.appendingPathComponent(".inkuno/trash/.revisions/Old.md").path))
        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent(".inkuno/layout"), encoding: .utf8), "2\n")
    }

    func testMigrateMovesARealLegacyBinButKeepsTheTrashNotesOut() throws {
        _ = try touch(".inkuno/trash/Old.md/0001.md", "history")
        _ = try touch(".trash/Gone.md", "gone")

        store.migrateLayout()

        let fm = FileManager.default
        XCTAssertTrue(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/trash/.revisions/Old.md/0001.md").path))
        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent(".inkuno/trash/Gone.md"), encoding: .utf8), "gone")
        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent(".inkuno/layout"), encoding: .utf8), "2\n")
    }

    func testAMixedBinIsLeftAlone() throws {
        _ = try touch(".inkuno/trash/Old.md/0001.md", "history")
        _ = try touch(".inkuno/trash/Stray.md", "stray")

        store.migrateLayout()

        let fm = FileManager.default
        XCTAssertTrue(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/trash/Stray.md").path))
        XCTAssertTrue(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/trash/Old.md/0001.md").path))
        XCTAssertFalse(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/trash/.revisions").path))
    }

    // MARK: Empty Trash, Purge Revisions, Clear history — the only deletions

    func testEmptyTrashDeletesOnlyTheConfirmedItems() throws {
        let first = try touch("First.md", "1")
        let trashedFirst = try store.trashItem(at: first)
        let confirmed = [trashedFirst]
        let second = try touch("Second.md", "2")
        _ = try store.trashItem(at: second)

        let count = try store.emptyTrash(confirmed: confirmed)

        XCTAssertEqual(count, 1)
        XCTAssertEqual(try store.trashedNotes().map(\.title), ["Second"])
    }

    func testEmptyTrashDeletesTheItemsWithTheirHistoryAndKeepsTheRest() throws {
        let keep = try touch("Keep.md", "kept")
        _ = try store.saveVersion(of: keep)
        let first = try touch("A.md", "a")
        _ = try store.saveVersion(of: first)
        let second = try touch("Folder/b.md", "b")
        try store.trashItem(at: first)
        try store.trashItem(at: root.appendingPathComponent("Folder", isDirectory: true))
        XCTAssertEqual(second.lastPathComponent, "b.md")
        XCTAssertEqual(store.trashItemCount(), 2)

        let count = try store.emptyTrash()

        XCTAssertEqual(count, 2)
        XCTAssertEqual(store.trashItemCount(), 0)
        let fm = FileManager.default
        XCTAssertFalse(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/trash/.revisions/A.md").path))
        XCTAssertTrue(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/trash/.revisions").path), "the bin's folder marks the layout")
        XCTAssertEqual(try String(contentsOf: keep, encoding: .utf8), "kept")
        XCTAssertTrue(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/revisions/Keep.md/0001.md").path))
        XCTAssertEqual(try store.emptyTrash(), 0)
    }

    func testPurgeRevisionsDeletesEveryVersionAndKeepsTheNotesAndTheTrash() throws {
        let plan = try touch("Plan.md", "one")
        _ = try store.saveVersion(of: plan)
        try Data("two".utf8).write(to: plan)
        _ = try store.saveVersion(of: plan)
        let gone = try touch("Gone.md", "g")
        _ = try store.saveVersion(of: gone)
        let trashed = try store.trashItem(at: gone)
        XCTAssertEqual(store.versionCount(), 3)

        let count = try store.purgeRevisions()

        XCTAssertEqual(count, 3)
        XCTAssertEqual(store.versionCount(), 0)
        XCTAssertEqual(try String(contentsOf: plan, encoding: .utf8), "two")
        XCTAssertTrue(FileManager.default.fileExists(atPath: trashed.path))
        XCTAssertEqual(try store.trashedNotes().count, 1, "the trash is still listed after a purge")
    }

    func testPurgeRevisionsRemovesOnlyFoldersHoldingRevisionFiles() throws {
        let note = try touch("Note.md", "hello")
        _ = try store.saveVersion(of: note)
        let gone = try touch("Gone.md", "gone")
        _ = try store.saveVersion(of: gone)
        _ = try store.trashItem(at: gone)
        _ = try touch(".inkuno/revisions/stray.txt", "stray")
        _ = try touch(".inkuno/trash/.revisions/keep.txt", "keep")

        let purged = try store.purgeRevisions()

        let fm = FileManager.default
        XCTAssertEqual(purged, 2)
        XCTAssertEqual(store.versionCount(), 0)
        XCTAssertTrue(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/revisions/stray.txt").path))
        XCTAssertTrue(fm.fileExists(atPath: root.appendingPathComponent(".inkuno/trash/.revisions/keep.txt").path))
        XCTAssertEqual(try store.readNote(at: note), "hello")
        XCTAssertEqual(try store.trashedNotes().map(\.title), ["Gone"])
    }

    func testClearHistoryDeletesOneNotesVersionsOnly() throws {
        let plan = try touch("Plan.md", "one")
        let other = try touch("Other.md", "other")
        _ = try store.saveVersion(of: plan)
        _ = try store.saveVersion(of: other)
        XCTAssertEqual(store.versionCount(of: plan), 1)

        XCTAssertEqual(try store.clearHistory(of: plan), 1)

        XCTAssertEqual(store.versionCount(of: plan), 0)
        XCTAssertEqual(store.versionCount(of: other), 1)
        XCTAssertEqual(try String(contentsOf: plan, encoding: .utf8), "one")
    }
}
