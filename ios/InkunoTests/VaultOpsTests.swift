import Foundation
import InkunoCore
import XCTest
@testable import Inkuno
import InkunoMarkdown

/// Rename, move, duplicate, copy-link and new folder, plus the nameTaken and badName refusals.
@MainActor
final class VaultOpsTests: XCTestCase {
    private var root: URL!
    private var store: VaultStore!

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-ops-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-ops-\(UUID().uuidString)")!)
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

    func testRenameRefusesTakenNames() throws {
        let note = try touch("Draft.md", "a\n")
        _ = try touch("Taken.md", "b\n")

        XCTAssertThrowsError(try store.renameItem(at: note, to: "Taken.md")) { error in
            guard case VaultError.nameTaken = error else { return XCTFail("expected nameTaken, got \(error)") }
        }
        XCTAssertTrue(FileManager.default.fileExists(atPath: note.path), "refused: the note stays")
    }

    func testRenameKeepsTheExtensionAndMovesHistory() throws {
        let note = try touch("Draft.md", "a\n")
        _ = try store.saveVersion(of: note)

        let renamed = try store.renameItem(at: note, to: "Final")

        XCTAssertEqual(renamed.lastPathComponent, "Final.md")
        XCTAssertFalse(FileManager.default.fileExists(atPath: note.path))
        XCTAssertTrue(FileManager.default.fileExists(atPath: root.appendingPathComponent(".inkuno/revisions/Final.md/0001.md").path))
    }

    func testMoveRefusesTakenNames() throws {
        let note = try touch("a/Note.md", "a\n")
        let folder = try touch("b/placeholder.md", "").deletingLastPathComponent()
        _ = try touch("b/Note.md", "b\n")

        XCTAssertThrowsError(try store.moveItem(at: note, toFolder: folder)) { error in
            guard case VaultError.nameTaken = error else { return XCTFail("expected nameTaken, got \(error)") }
        }
        XCTAssertTrue(FileManager.default.fileExists(atPath: note.path))
    }

    func testMovePutsTheNoteInTheFolder() throws {
        let note = try touch("a/Note.md", "a\n")
        let folder = root.appendingPathComponent("b", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

        let moved = try store.moveItem(at: note, toFolder: folder)

        XCTAssertEqual(moved, folder.appendingPathComponent("Note.md"))
        XCTAssertFalse(FileManager.default.fileExists(atPath: note.path))
    }

    func testDuplicateNumbersFreeNames() throws {
        let note = try touch("Plan.md", "a\n")

        let first = try store.duplicateItem(at: note)
        let second = try store.duplicateItem(at: note)

        XCTAssertEqual(first.lastPathComponent, "Plan 2.md")
        XCTAssertEqual(second.lastPathComponent, "Plan 3.md")
        XCTAssertEqual(try String(contentsOf: first, encoding: .utf8), "a\n")
    }

    func testCopyLinkWritesARelativeLink() throws {
        let note = try touch("ideas/Plan.md", "# Plan\n")

        XCTAssertEqual(store.copyLink(for: note), "[Plan](ideas/Plan.md)")
    }

    /// A vault named through a symlink and the same vault named by its real path must agree: the relative
    /// path and the pending list (its sidecar) are found from either form. `/tmp` is such a link on macOS.
    func testVaultThroughASymlinkFindsItsNoteAndSidecar() throws {
        let real = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-link-tests-\(UUID().uuidString)", isDirectory: true)
        let vaultReal = real.appendingPathComponent("vault", isDirectory: true)
        let link = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-link-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: vaultReal, withIntermediateDirectories: true)
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: vaultReal)
        defer {
            try? FileManager.default.removeItem(at: real)
            try? FileManager.default.removeItem(at: link)
        }
        let note = vaultReal.appendingPathComponent("Plan.md")
        try Data("a\nold\nb\n".utf8).write(to: note)
        let entry = PendingEntry(id: 1, author: "assistant", at: 2, old: "old\n", new: "new\n",
                                 before: "a\n", after: "b\n", orphanSince: nil)
        let sidecar = vaultReal.appendingPathComponent(".inkuno/pending/Plan.md.json")
        try FileManager.default.createDirectory(at: sidecar.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(sidecarRender(entries: [entry]).utf8).write(to: sidecar)

        for (rootURL, noteURL) in [
            (link, link.appendingPathComponent("Plan.md")),
            (vaultReal, vaultReal.appendingPathComponent("Plan.md")),
        ] {
            let store = VaultStore(vaultURL: rootURL, defaults: UserDefaults(suiteName: "inkuno-link-\(UUID().uuidString)")!)
            XCTAssertEqual(store.relativePath(of: noteURL), "Plan.md", "root \(rootURL.path)")
            XCTAssertEqual(store.relativePath(of: note), "Plan.md", "real note path, root \(rootURL.path)")
            XCTAssertEqual(store.pendingCount(for: noteURL), 1, "root \(rootURL.path)")
        }
    }

    /// A title rename rewrites the links to the note across the vault, as the desktop does: the `[[links]]` to its
    /// old name and the relative addresses of its file. The open note itself is left to its editor.
    func testRelinkRewritesTheLinksToARenamedNote() throws {
        let renamed = try touch("Final.md", "# Final\nsee [[Draft]]\n")
        let linking = try touch("Journal.md", "See [[Draft]], [[draft|it]] and [the draft](Draft.md).\n")
        let other = try touch("Other.md", "[[Elsewhere]]\n")
        let planned = try XCTUnwrap(store.relinkPlan(from: root.appendingPathComponent("Draft.md"), current: renamed, to: renamed))
        XCTAssertFalse(planned.plan.refused)
        XCTAssertEqual(planned.plan.rewrites.map(\.path), ["Journal.md"])
        store.applyRelink(planned)
        XCTAssertEqual(try store.readNote(at: linking), "See [[Final]], [[Final|it]] and [the draft](Final.md).\n")
        XCTAssertEqual(try store.readNote(at: other), "[[Elsewhere]]\n")
        XCTAssertEqual(try store.readNote(at: renamed), "# Final\nsee [[Draft]]\n", "the open note is its editor's")
    }

    /// A link that sits in a pending change of a linking note refuses the rename, as the desktop refuses it.
    func testRelinkRefusesALinkInAPendingChange() throws {
        let note = try touch("Draft.md", "# Draft\n")
        _ = try touch("Journal.md", "a\nb\n")
        let entry = PendingEntry(id: 1, author: "assistant", at: 2, old: "", new: "see [[Draft]]\n",
                                 before: "a\n", after: "b\n", orphanSince: nil)
        let sidecar = root.appendingPathComponent(".inkuno/pending/Journal.md.json")
        try FileManager.default.createDirectory(at: sidecar.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(sidecarRender(entries: [entry]).utf8).write(to: sidecar)
        let planned = try XCTUnwrap(store.relinkPlan(from: note, current: note, to: root.appendingPathComponent("Final.md")))
        XCTAssertTrue(planned.plan.refused)
        XCTAssertTrue(planned.plan.rewrites.isEmpty)
    }

    // MARK: New folder — refuses taken and bad names, numbers the default name

    func testCreateFolderMakesTheFolder() throws {
        let made = try store.createFolder(named: "Ideas", in: root)

        XCTAssertEqual(made.lastPathComponent, "Ideas")
        var isDirectory: ObjCBool = false
        XCTAssertTrue(FileManager.default.fileExists(atPath: root.appendingPathComponent("Ideas").path, isDirectory: &isDirectory))
        XCTAssertTrue(isDirectory.boolValue)
    }

    func testCreateFolderInASubfolder() throws {
        let parent = try store.createFolder(named: "Projects", in: root)

        let made = try store.createFolder(named: "Inkuno", in: parent)

        XCTAssertEqual(store.relativePath(of: made), "Projects/Inkuno")
    }

    func testCreateFolderRefusesTakenNames() throws {
        _ = try touch("Ideas/Plan.md", "keep\n")

        for name in ["Ideas", "ideas"] {
            XCTAssertThrowsError(try store.createFolder(named: name, in: root), name) { error in
                guard case VaultError.nameTaken = error else { return XCTFail("expected nameTaken, got \(error)") }
            }
        }
        XCTAssertEqual(try String(contentsOf: root.appendingPathComponent("Ideas/Plan.md"), encoding: .utf8), "keep\n")
    }

    func testCreateFolderRefusesAFileOfThatName() throws {
        _ = try touch("Notes", "a file\n")

        XCTAssertThrowsError(try store.createFolder(named: "Notes", in: root)) { error in
            guard case VaultError.nameTaken = error else { return XCTFail("expected nameTaken, got \(error)") }
        }
    }

    func testCreateFolderRefusesBadNames() throws {
        for name in ["a/b", "a\\b", "a:b", "", "   ", "..."] {
            XCTAssertThrowsError(try store.createFolder(named: name, in: root), name) { error in
                guard case VaultError.badName = error else { return XCTFail("expected badName, got \(error)") }
            }
        }
        XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: root.path), [], "nothing was made")
    }

    func testNewFolderNameNumbersTakenNames() throws {
        XCTAssertEqual(store.newFolderName(in: root), "New folder")
        try store.createFolder(named: store.newFolderName(in: root), in: root)

        XCTAssertEqual(store.newFolderName(in: root), "New folder 2")
        try store.createFolder(named: store.newFolderName(in: root), in: root)

        XCTAssertEqual(store.newFolderName(in: root), "New folder 3")
    }

    // MARK: Rename from the name sheet — `.md` kept, links follow, bad names and pending links refused

    func testRenameRelinkingKeepsMdAndRewritesLinks() throws {
        let note = try touch("Draft.md", "# Draft\n")
        let linking = try touch("Journal.md", "See [[Draft]].\n")

        let renamed = try store.renameRelinking(at: note, to: "Final")

        XCTAssertEqual(renamed.lastPathComponent, "Final.md")
        XCTAssertFalse(FileManager.default.fileExists(atPath: note.path))
        XCTAssertEqual(try store.readNote(at: linking), "See [[Final]].\n")
    }

    func testRenameRelinkingWithTheSameNameChangesNothing() throws {
        let note = try touch("Draft.md", "a\n")

        XCTAssertEqual(try store.renameRelinking(at: note, to: "Draft"), note)
        XCTAssertTrue(FileManager.default.fileExists(atPath: note.path))
    }

    func testRenameChangesOnlyTheCase() throws {
        let note = try touch("draft.md", "a\n")

        let renamed = try store.renameRelinking(at: note, to: "Draft")

        XCTAssertEqual(renamed.lastPathComponent, "Draft.md")
        let names = try FileManager.default.contentsOfDirectory(atPath: root.path)
        XCTAssertTrue(names.contains("Draft.md"))
        XCTAssertFalse(names.contains("draft.md"))
        XCTAssertEqual(try String(contentsOf: renamed, encoding: .utf8), "a\n")
    }

    func testRenameRelinkingRefusesBadNames() throws {
        let note = try touch("Draft.md", "a\n")

        XCTAssertThrowsError(try store.renameRelinking(at: note, to: "a/b")) { error in
            guard case VaultError.badName = error else { return XCTFail("expected badName, got \(error)") }
        }
        XCTAssertTrue(FileManager.default.fileExists(atPath: note.path))
    }

    func testRenameRelinkingRenamesAFolder() throws {
        let folder = try store.createFolder(named: "Old", in: root)
        _ = try touch("Old/Plan.md", "a\n")

        let renamed = try store.renameRelinking(at: folder, to: "New")

        XCTAssertEqual(renamed.lastPathComponent, "New")
        XCTAssertTrue(FileManager.default.fileExists(atPath: root.appendingPathComponent("New/Plan.md").path))
    }

    func testRenameRelinkingRefusesALinkInAPendingChange() throws {
        let note = try touch("Draft.md", "# Draft\n")
        _ = try touch("Journal.md", "a\nb\n")
        let entry = PendingEntry(id: 1, author: "assistant", at: 2, old: "", new: "see [[Draft]]\n",
                                 before: "a\n", after: "b\n", orphanSince: nil)
        let sidecar = root.appendingPathComponent(".inkuno/pending/Journal.md.json")
        try FileManager.default.createDirectory(at: sidecar.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(sidecarRender(entries: [entry]).utf8).write(to: sidecar)

        XCTAssertThrowsError(try store.renameRelinking(at: note, to: "Final")) { error in
            guard case VaultError.linkPending = error else { return XCTFail("expected linkPending, got \(error)") }
        }
        XCTAssertTrue(FileManager.default.fileExists(atPath: note.path), "refused: the note keeps its name")
    }
}
