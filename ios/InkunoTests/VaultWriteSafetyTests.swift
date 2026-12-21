import Foundation
import InkunoCore
import XCTest
@testable import Inkuno
import InkunoMarkdown

/// Writes that must not clobber edits made outside them: a clash save keeps both versions, a relink
/// apply replans from fresh text, and a task flip routes through the conflict-aware save.
@MainActor
final class VaultWriteSafetyTests: XCTestCase {
    private var root: URL!
    private var store: VaultStore!

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-write-safety-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-write-safety-\(UUID().uuidString)")!)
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

    // MARK: Relink apply replans from fresh text

    /// An edit landing between the plan and its apply (an autosave, another device) survives: the
    /// rewrite is replanned from the text the note holds now, not written from the plan's stale text.
    func testRelinkApplyRereadsFreshText() throws {
        let renamed = try touch("Final.md", "# Final\n")
        let linking = try touch("Journal.md", "See [[Draft]] and [the draft](Draft.md).\n")
        let planned = try XCTUnwrap(store.relinkPlan(from: root.appendingPathComponent("Draft.md"), current: renamed, to: renamed))
        XCTAssertEqual(planned.plan.rewrites.map(\.path), ["Journal.md"])

        // The edit made after the plan was read.
        try Data("See [[Draft]] and [the draft](Draft.md).\nkeep me\n".utf8).write(to: linking)

        store.applyRelink(planned)
        XCTAssertEqual(
            try store.readNote(at: linking),
            "See [[Final]] and [the draft](Final.md).\nkeep me\n"
        )
    }

    // MARK: Clash save order

    /// Both sides changed the same line: ours lands in the note, theirs in the conflict copy beside it.
    func testClashKeepsBothVersions() throws {
        let note = try touch("Plan.md", "a\ntheirs\nc\n")
        let outcome = try store.saveNote("a\nmine\nc\n", to: note, base: "a\nb\nc\n")
        guard case .keptBoth(let copy) = outcome else { return XCTFail("expected keptBoth, got \(outcome)") }
        XCTAssertEqual(try store.readNote(at: note), "a\nmine\nc\n")
        XCTAssertEqual(try store.readNote(at: copy), "a\ntheirs\nc\n")
    }

    /// The conflict copy cannot be written (the folder is read-only): the save throws and the file on
    /// disk is left untouched, instead of ours overwriting theirs with theirs nowhere kept.
    func testClashCopyFailureLeavesFileUntouched() throws {
        let note = try touch("Plan.md", "a\ntheirs\nc\n")
        try FileManager.default.setAttributes([.posixPermissions: 0o555], ofItemAtPath: root.path)
        defer { try? FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: root.path) }

        XCTAssertThrowsError(try store.saveNote("a\nmine\nc\n", to: note, base: "a\nb\nc\n"))
        XCTAssertEqual(try store.readNote(at: note), "a\ntheirs\nc\n")
        let names = (try? FileManager.default.contentsOfDirectory(atPath: root.path)) ?? []
        XCTAssertFalse(names.contains { $0.contains("(conflict") }, "no half-written conflict copy: \(names)")
    }

    // MARK: Task flip / undo

    /// An edit to another line landing after the flip's own read (the `afterRead` seam writes it there,
    /// deterministically, in the race window between the read and the save) survives the flip: the save is
    /// conflict-aware, so the flip merges instead of writing its stale-based text over the edit — a plain
    /// `writeNote` of the flipped text would lose the external line.
    func testFlipPreservesExternalEditToAnotherLine() async throws {
        let note = try touch("Tasks.md", "- [ ] Buy milk\nplain\n")
        let task = try XCTUnwrap(tasksInNote(text: try store.readNote(at: note)).first)

        let tick = try await TaskBook().flip(
            path: "Tasks.md", line: 0, expecting: task.text, today: "2026-12-21", in: store,
            afterRead: {
                try? Data("- [ ] Buy milk\nexternal\n".utf8).write(to: note)
            }
        )
        XCTAssertTrue(tick.done)
        XCTAssertEqual(try store.readNote(at: note), "- [x] Buy milk\nexternal\n")
    }

    /// The task line itself changed outside the list: the flip refuses and writes nothing.
    func testFlipRefusesWhenTheTaskChangedExternally() async throws {
        let note = try touch("Tasks.md", "- [ ] Buy milk\n")
        let task = try XCTUnwrap(tasksInNote(text: try store.readNote(at: note)).first)
        try Data("- [ ] Buy oat milk\n".utf8).write(to: note)

        do {
            _ = try await TaskBook.shared.flip(
                path: "Tasks.md", line: 0, expecting: task.text, today: "2026-12-21", in: store
            )
            XCTFail("expected the flip to refuse")
        } catch TaskBookError.moved {
            // Refused, as it should be.
        }
        XCTAssertEqual(try store.readNote(at: note), "- [ ] Buy oat milk\n")
    }

    /// Undoing a roll puts the line back, and an edit to another line landing after undo's own read (the
    /// `afterRead` seam again) survives: a plain `writeNote` of the restored text would lose it.
    func testUndoRollRestoresTheLineAndKeepsExternalEdits() async throws {
        let note = try touch("Tasks.md", "- [x] Water plants\nplain\n")
        let tick = TaskBook.Tick(done: false, lineBefore: "- [ ] Water plants", lineAfter: "- [x] Water plants")
        try await TaskBook().undoRoll(
            path: "Tasks.md", line: 0, tick: tick, in: store,
            afterRead: {
                try? Data("- [x] Water plants\nexternal\n".utf8).write(to: note)
            }
        )
        XCTAssertEqual(try store.readNote(at: note), "- [ ] Water plants\nexternal\n")
    }

    // MARK: Boot and placeholder notes

    /// A vault restored at launch (the test seam stands in for `restoreBookmark`) whose folder cannot be
    /// walked at the first index load: the vault is forgotten, its saved bookmark removed even though this
    /// store holds no security scope, and the error latched, so the app returns to onboarding rather than
    /// an empty vault.
    func testInitialLoadFailureClearsTheVault() async throws {
        let file = try touch("NotAFolder.md", "x\n")
        let defaults = UserDefaults(suiteName: "inkuno-write-safety-\(UUID().uuidString)")!
        defaults.set(Data([1]), forKey: VaultStore.bookmarkKey)
        let broken = VaultStore(vaultURL: file, defaults: defaults, restoredAtLaunch: true)
        do {
            _ = try await broken.loadIndex()
            XCTFail("expected the initial load to throw")
        } catch {
            // The load failed; what matters is the vault state it leaves behind.
        }
        XCTAssertNil(broken.vaultURL)
        XCTAssertFalse(broken.hasVault)
        XCTAssertNil(defaults.data(forKey: VaultStore.bookmarkKey), "the bookmark is forgotten")
        XCTAssertEqual(broken.lastError, "The notes folder could not be opened. Choose it again.")
    }

    /// The same failed first load for a vault that was not restored at launch (chosen or set up this
    /// session, its index dropped by a folder move, say): the vault and its bookmark stay, so a transient
    /// failure does not send the user back to onboarding.
    func testFailedLoadAfterNonRestoreSetupKeepsTheVault() async throws {
        let file = try touch("NotAFolder.md", "x\n")
        let defaults = UserDefaults(suiteName: "inkuno-write-safety-\(UUID().uuidString)")!
        defaults.set(Data([1]), forKey: VaultStore.bookmarkKey)
        let broken = VaultStore(vaultURL: file, defaults: defaults)
        do {
            _ = try await broken.loadIndex()
            XCTFail("expected the initial load to throw")
        } catch {
            // The load failed; what matters is the vault state it leaves behind.
        }
        XCTAssertEqual(broken.vaultURL, file)
        XCTAssertTrue(broken.hasVault)
        XCTAssertNotNil(defaults.data(forKey: VaultStore.bookmarkKey), "the bookmark is kept")
        XCTAssertNil(broken.lastError)
    }

    /// A note still in iCloud is left out of the index inputs and of the recorded dates — it is not
    /// indexed as an empty body, and once downloaded it reads as new — while a downloaded note is read.
    func testReadIndexLeavesNotDownloadedNotesUnindexed() throws {
        let downloaded = try touch("Downloaded.md", "body\n")
        let placeholder = root.appendingPathComponent("Placeholder.md")
        let modified = Date(timeIntervalSince1970: 1_700_000_000)
        let read = try VaultStore.readIndex(root: root, notes: [
            VaultEntry(url: downloaded, kind: .note, modified: modified),
            VaultEntry(url: placeholder, kind: .note, notDownloaded: true, modified: modified),
        ], known: [:])
        XCTAssertEqual(read.inputs.map(\.path), ["Downloaded.md"])
        XCTAssertEqual(read.inputs.first?.body, "body\n")
        XCTAssertEqual(Set(read.dates.keys), ["Downloaded.md"])
    }
}
