import Foundation
import XCTest
import InkunoCore
@testable import Inkuno
import InkunoMarkdown

@MainActor
final class VaultStoreTests: XCTestCase {
    private var root: URL!
    private var defaults: UserDefaults!
    private var store: VaultStore!

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defaults = UserDefaults(suiteName: "inkuno-tests-\(UUID().uuidString)")
        store = VaultStore(vaultURL: root, defaults: defaults)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: root)
        try await super.tearDown()
    }

    private func touch(_ relativePath: String, _ contents: String = "") throws -> URL {
        let url = root.appendingPathComponent(relativePath)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(contents.utf8).write(to: url)
        return url
    }

    private func setModified(_ url: URL, daysAgo: Double, from now: Date) throws {
        try FileManager.default.setAttributes(
            [.modificationDate: now.addingTimeInterval(-daysAgo * 86_400)], ofItemAtPath: url.path
        )
    }

    // MARK: Files that links name

    func testALinkOutOfTheVaultNeedsItsFolderAllowed() throws {
        let inside = try touch("Notes/Paper.pdf")
        let docs = "Docs-\(UUID().uuidString)"
        let path = try XCTUnwrap(InkunoCore.resolveLinkFile(notePath: "Notes/Career.md", target: "../../\(docs)/CV.pdf"))
        XCTAssertEqual(path, "../\(docs)/CV.pdf")
        let outside = try XCTUnwrap(store.linkedFileURL(path: path))
        XCTAssertEqual(outside.lastPathComponent, "CV.pdf")
        XCTAssertEqual(outside.deletingLastPathComponent().deletingLastPathComponent().standardizedFileURL.path,
                       root.deletingLastPathComponent().standardizedFileURL.path)
        XCTAssertTrue(store.canReach(inside))
        XCTAssertFalse(store.canReach(outside))
        let folder = outside.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        try store.addLinkedFolder(folder)
        XCTAssertTrue(store.canReach(outside))
        XCTAssertEqual(store.linkedFolders.count, 1)
    }

    func testADroppedPictureGoesToAttachmentsUnderTheNotesFolder() throws {
        let note = try touch("Notes/Career.md", "# Career")
        let png = Data([0x89, 0x50, 0x4E, 0x47, 1])
        let first = try store.saveAttachment(png, name: "screen 1.png", ext: "png", forNote: note)
        XCTAssertEqual(first.name, "Career - screen 1.png")
        XCTAssertEqual(first.link, "../Attachments/Notes/Career%20-%20screen%201.png")
        XCTAssertEqual(try Data(contentsOf: root.appendingPathComponent("Attachments/Notes/Career - screen 1.png")), png)
        // The same bytes are reused; other bytes under the name get the next free one.
        XCTAssertEqual(try store.saveAttachment(png, name: "screen 1.png", ext: "png", forNote: note).name, first.name)
        let other = try store.saveAttachment(Data([9]), name: "screen 1.png", ext: "png", forNote: note)
        XCTAssertEqual(other.name, "Career - screen 1 2.png")
        // A pasted picture has no name: the date and time name it.
        let pasted = try store.saveAttachment(png, name: nil, ext: "png", forNote: note,
                                              now: Date(timeIntervalSince1970: 0))
        XCTAssertTrue(pasted.name.hasPrefix("Career - 19"), pasted.name)
    }

    func testADroppedPictureTakesTheNameTheUserGives() throws {
        let note = try touch("Notes/Career.md", "# Career")
        XCTAssertEqual(store.attachmentOffer(name: "screen 1.png", ext: "png", forNote: note), "Career - screen 1")
        let named = try store.saveAttachment(Data([7]), name: "screen 1.png", ext: "png", forNote: note,
                                             rename: "Org chart")
        XCTAssertEqual(named.name, "Org chart.png")
        XCTAssertEqual(named.link, "../Attachments/Notes/Org%20chart.png")
        // A blank name keeps the one offered.
        let kept = try store.saveAttachment(Data([8]), name: "screen 2.png", ext: "png", forNote: note, rename: "  ")
        XCTAssertEqual(kept.name, "Career - screen 2.png")
    }

    // MARK: Listing

    func testListsFoldersBeforeNotesAndSkipsHiddenAndOtherFiles() throws {
        _ = try touch("Projects/plan.md")
        _ = try touch("Ideas.md", "x")
        _ = try touch("picture.png")
        _ = try touch("clip.mp4")
        _ = try touch(".inkuno/trash/gone.md")
        _ = try touch(".hidden.md")

        let entries = try store.entries(in: root)

        XCTAssertEqual(entries.map(\.title), ["Projects", "Ideas", "picture"])
        XCTAssertEqual(entries.map(\.kind), [.folder, .note, .image])
    }

    func testICloudPlaceholderIsListedAsANoteWithItsRealName() throws {
        _ = try touch(".Later.md.icloud")
        _ = try touch(".Something.txt.icloud")

        let entries = try store.entries(in: root)

        XCTAssertEqual(entries.count, 1)
        XCTAssertEqual(entries.first?.kind, .note)
        XCTAssertEqual(entries.first?.notDownloaded, true)
        XCTAssertEqual(entries.first?.url.lastPathComponent, "Later.md")
        XCTAssertEqual(entries.first?.title, "Later")
    }

    func testPlaceholdersKeepTheirRealKindAndAllNotesReturnsOnlyMd() throws {
        _ = try touch(".Pic.png.icloud")
        _ = try touch(".Sheet.html.icloud")
        _ = try touch(".Later.md.icloud")

        let entries = try store.entries(in: root)
        let kinds = Dictionary(uniqueKeysWithValues: entries.map { ($0.url.lastPathComponent, $0.kind) })

        XCTAssertEqual(kinds, ["Pic.png": .image, "Sheet.html": .page, "Later.md": .note])
        XCTAssertTrue(entries.allSatisfy(\.notDownloaded))
        XCTAssertEqual(try store.allNotes().map(\.title), ["Later"])
        XCTAssertEqual(try store.allPages().map(\.title), ["Sheet"])
        XCTAssertEqual(try store.allImages().map(\.title), ["Pic"])
    }

    func testAllNotesWalksSubfolders() throws {
        _ = try touch("a.md")
        _ = try touch("sub/b.md")
        _ = try touch("sub/deeper/c.md")

        let titles = try store.allNotes().map(\.title).sorted()

        XCTAssertEqual(titles, ["a", "b", "c"])
    }

    // MARK: Reading and writing

    func testWriteThenReadRoundTripsAndOverwritesAtomically() throws {
        let url = root.appendingPathComponent("Note.md")
        try store.writeNote("first", to: url)
        XCTAssertEqual(try store.readNote(at: url), "first")

        try store.writeNote("second, with ünïcode ✓", to: url)
        XCTAssertEqual(try store.readNote(at: url), "second, with ünïcode ✓")
        XCTAssertEqual(try store.entries(in: root).map(\.title), ["Note"], "no temporary files left behind")
    }

    func testCreateRefusesAnExistingName() throws {
        let url = root.appendingPathComponent("Taken.md")
        try store.createNote(at: url, text: "keep me")

        XCTAssertThrowsError(try store.createNote(at: url, text: "overwrite")) { error in
            guard case VaultError.nameTaken = error else {
                return XCTFail("expected nameTaken, got \(error)")
            }
        }
        XCTAssertEqual(try store.readNote(at: url), "keep me")
    }

    func testReadingAPlaceholderWithoutItsFileThrowsNotDownloaded() throws {
        _ = try touch(".Cloud.md.icloud")
        let url = root.appendingPathComponent("Cloud.md")

        XCTAssertThrowsError(try store.readNote(at: url)) { error in
            guard case VaultError.notDownloaded = error else {
                return XCTFail("expected notDownloaded, got \(error)")
            }
        }
    }

    func testNewNoteURLSkipsTakenNames() throws {
        _ = try touch("Untitled.md")
        _ = try touch("Untitled 2.md")

        XCTAssertEqual(store.newNoteURL(in: root).lastPathComponent, "Untitled 3.md")
    }

    // MARK: Daily and scratch notes

    private static let utc: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        return calendar
    }()
    private var day: Date { Self.utc.date(from: DateComponents(year: 2026, month: 11, day: 24, hour: 9))! }
    private func exists(_ path: String) -> Bool {
        FileManager.default.fileExists(atPath: root.appendingPathComponent(path).path)
    }

    /// Opening Today writes nothing: the file and its folders are made by the first save of something typed.
    func testOpenTodayMakesNoFileUntilSomethingIsTyped() throws {
        let note = try store.openToday(now: day, calendar: Self.utc)

        XCTAssertEqual(store.relativePath(of: note), "Journal/2026/20261124.md")
        XCTAssertEqual(store.draft(at: note), "# 20261124\n\n")
        XCTAssertFalse(exists("Journal"), "not even its folder")

        _ = try store.saveNote("# 20261124\n\nhello", to: note, base: "# 20261124\n\n")
        XCTAssertNil(store.draft(at: note), "it has its file now")
        let again = try store.openToday(now: day, calendar: Self.utc)
        XCTAssertEqual(again, note)
        XCTAssertEqual(try store.readNote(at: again), "# 20261124\n\nhello", "opening again changes nothing")
    }

    func testOpenTodayOpensTheNoteStillUnderTheOlderName() throws {
        let older = try touch("2026-11-24.md", "# 2026-11-24\nhello\n")
        XCTAssertEqual(try store.openToday(now: day, calendar: Self.utc).lastPathComponent, "2026-11-24.md")

        // The one in Journal comes first when both are there.
        let own = try touch("Journal/2026/20261124.md", "# 20261124\nhi\n")
        XCTAssertEqual(try store.openToday(now: day, calendar: Self.utc).path, own.path)
        XCTAssertTrue(FileManager.default.fileExists(atPath: older.path), "the older one is left alone")
    }

    func testOpenTodayUsesTheLocalCalendarDate() throws {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Pacific/Auckland")!
        let date = calendar.date(from: DateComponents(year: 2027, month: 1, day: 5, hour: 1))!

        XCTAssertEqual(try store.openToday(now: date, calendar: calendar).lastPathComponent, "20270105.md")
    }

    /// Typed in, then taken back to the heading: the file goes, and the folders made for it.
    func testADailyNoteTakenBackToItsHeadingLeavesNothing() throws {
        let note = try store.openToday(now: day, calendar: Self.utc)
        let draft = try XCTUnwrap(store.draft(at: note))
        _ = try store.saveNote(draft + "x", to: note, base: draft)
        _ = try store.saveNote(draft, to: note, base: draft + "x")
        XCTAssertTrue(exists("Journal/2026/20261124.md"))

        let dropped = store.dropLeftover(at: note, covered: true) { _ in XCTFail("nothing typed goes to the Trash") }

        XCTAssertEqual(dropped, .delete)
        XCTAssertFalse(exists("Journal"), "no empty folder stays")
        XCTAssertEqual(store.draft(at: note), draft, "a view of it under another page shows it as it started")
        store.dropLeftover(at: note) { _ in }
        XCTAssertNil(store.draft(at: note))
    }

    /// Only the folders made for the note go, and only when nothing else is in them.
    func testDroppingADailyNoteKeepsTheFoldersThatHoldSomethingElse() throws {
        _ = try touch("Journal/2025/20251124.md", "# 20251124\nhi\n")
        let note = try store.openToday(now: day, calendar: Self.utc)
        let draft = try XCTUnwrap(store.draft(at: note))
        _ = try store.saveNote(draft + "x", to: note, base: draft)
        _ = try store.saveNote(draft, to: note, base: draft + "x")

        store.dropLeftover(at: note) { _ in }

        XCTAssertFalse(exists("Journal/2026"))
        XCTAssertTrue(exists("Journal/2025/20251124.md"))
    }

    /// Another device dropped the day's note and its folder while it is open here: what is typed next makes both again.
    /// Any other note whose folder went is not written.
    func testADailyNoteWhoseFolderWentIsSavedAgain() throws {
        let note = try store.openToday(now: day, calendar: Self.utc)
        let draft = try XCTUnwrap(store.draft(at: note))
        _ = try store.saveNote(draft + "x", to: note, base: draft)
        try FileManager.default.removeItem(at: root.appendingPathComponent("Journal"))
        _ = try store.saveNote(draft + "xy", to: note, base: draft + "x")
        XCTAssertEqual(try store.readNote(at: note), draft + "xy")

        let other = try touch("Gone/Plan.md", "a")
        try FileManager.default.removeItem(at: other.deletingLastPathComponent())
        XCTAssertThrowsError(try store.saveNote("ab", to: other, base: "a"))
        XCTAssertFalse(exists("Gone"))
    }

    /// Found before the index is read, whatever the case of the folder, and as an iCloud placeholder.
    func testTheDaysNoteIsFoundWhereverItIsInJournal() throws {
        _ = try touch("journal/20261124.md", "# hi\n")
        XCTAssertEqual(store.relativePath(of: try store.openToday(now: day, calendar: Self.utc)), "journal/20261124.md")

        _ = try touch("journal/2026/.20261124.md.icloud")
        XCTAssertEqual(
            store.relativePath(of: try store.openToday(now: day, calendar: Self.utc)), "journal/2026/20261124.md"
        )

        // Deeper, the index knows it.
        try FileManager.default.removeItem(at: root.appendingPathComponent("journal"))
        _ = try touch("Journal/Work/Old/20261124.md", "# hi\n")
        try store.rebuildIndex()
        XCTAssertEqual(
            store.relativePath(of: try store.openToday(now: day, calendar: Self.utc)), "Journal/Work/Old/20261124.md"
        )
    }

    // MARK: Recall

    func testRecallOffersTheDailyNoteOfAMonthAgo() throws {
        let now = Date()
        let month = Calendar.current.date(byAdding: .month, value: -1, to: now)!
        let daily = try touch(dailyNotePath(day: CoreDates.ymd(month)), "# Day\nfirst line\n")
        _ = try touch("yesterday.md", "# Today\n")
        try setModified(daily, daysAgo: 30, from: now)

        let recalled = try store.recalledNotes(now: now)

        let path = store.relativePath(of: daily)
        XCTAssertTrue(recalled.contains { $0.path == path }, "core recall: the daily note of a month ago")
        XCTAssertEqual(recalled.first { $0.path == path }?.line, "first line")
    }

    // MARK: Index

    func testBacklinksFollowTheWritesThisStoreMakes() throws {
        let plan = try touch("Plan.md", "# Plan\n")
        let linker = try touch("Notes/Ideas.md", "see [[plan]]\n")

        XCTAssertEqual(try store.backlinks(to: plan).map(\.url), [linker])

        try store.writeNote("no link now\n", to: linker)

        XCTAssertEqual(try store.backlinks(to: plan).count, 0, "the write updates the index")
    }

    #if DEBUG
    func testDebugLaunchArgumentOpensTheVaultWithoutABookmark() {
        let suite = "inkuno-debug-vault-\(UUID().uuidString)"
        let launch = UserDefaults(suiteName: suite)!
        launch.set(root.path, forKey: VaultStore.debugVaultPathKey)

        let opened = VaultStore(defaults: launch)

        XCTAssertEqual(opened.vaultURL?.path, root.path)
        XCTAssertTrue(opened.hasVault)
        launch.removePersistentDomain(forName: suite)
    }
    #endif

    // MARK: Folder state

    func testFreshStoreHasNoVaultUntilOneIsChosen() {
        let empty = VaultStore(defaults: UserDefaults(suiteName: "inkuno-empty-\(UUID().uuidString)")!)

        XCTAssertFalse(empty.hasVault)
        XCTAssertEqual(empty.displayName, "Not chosen")
    }

    func testUnresolvableBookmarkIsForgotten() {
        let suite = "inkuno-bad-bookmark-\(UUID().uuidString)"
        let bookmarkDefaults = UserDefaults(suiteName: suite)!
        bookmarkDefaults.set(Data("not a bookmark".utf8), forKey: VaultStore.bookmarkKey)

        let restored = VaultStore(defaults: bookmarkDefaults)

        XCTAssertFalse(restored.hasVault)
        XCTAssertNotNil(restored.lastError)
        XCTAssertNil(bookmarkDefaults.data(forKey: VaultStore.bookmarkKey))
        bookmarkDefaults.removePersistentDomain(forName: suite)
    }
}

/// The cached index bodies (`IndexBodyCache`) and the first build that reuses them: a body answers only
/// while its file still has the modification time it was read with.
final class IndexBodyCacheTests: XCTestCase {
    private var root: URL!
    private var directory: URL!

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-index-cache-\(UUID().uuidString)", isDirectory: true)
        directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-index-cache-disk-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: root)
        try? FileManager.default.removeItem(at: directory)
        try await super.tearDown()
    }

    func testBodiesRoundTripThroughDisk() {
        let inputs = [
            "a.md": NoteInput(path: "a.md", body: "# A\n", mtimeUnix: 1_700_000_000),
            "B/b.md": NoteInput(path: "B/b.md", body: "# B\n", mtimeUnix: 1_700_000_100),
        ]
        IndexBodyStore.save(inputs, vaultRoot: root, directory: directory)
        XCTAssertEqual(IndexBodyStore.load(vaultRoot: root, directory: directory), inputs)
    }

    func testABodyCacheOfAnotherVersionLoadsEmpty() throws {
        let inputs = ["a.md": NoteInput(path: "a.md", body: "# A\n", mtimeUnix: 1)]
        IndexBodyStore.save(inputs, vaultRoot: root, directory: directory)
        let file = IndexBodyStore.fileURL(vaultRoot: root, directory: directory)
        var object = try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as! [String: Any]
        object["version"] = 999
        try JSONSerialization.data(withJSONObject: object).write(to: file)
        XCTAssertEqual(IndexBodyStore.load(vaultRoot: root, directory: directory), [:])
    }

    func testBodiesPastTheCapAreNotWritten() {
        let inputs = ["big.md": NoteInput(path: "big.md", body: String(repeating: "x", count: IndexBodyCache.maxBodyBytes + 1), mtimeUnix: 1)]
        IndexBodyStore.save(inputs, vaultRoot: root, directory: directory)
        XCTAssertEqual(IndexBodyStore.load(vaultRoot: root, directory: directory), [:])
    }

    /// A refresh that read no new note, dropped none and took no write during the load changed nothing the
    /// body cache holds: the whole file (every note's body) is left as it is.
    func testARefreshThatReadNothingNewLeavesTheBodyCacheAlone() {
        let read = [NoteInput(path: "a.md", body: "# A\n", mtimeUnix: 1)]
        XCTAssertFalse(VaultStore.indexCacheChanged(fresh: false, inputs: [], gone: 0, wroteDuringLoad: false))
        XCTAssertTrue(VaultStore.indexCacheChanged(fresh: true, inputs: [], gone: 0, wroteDuringLoad: false), "a first build writes")
        XCTAssertTrue(VaultStore.indexCacheChanged(fresh: false, inputs: read, gone: 0, wroteDuringLoad: false), "a note read again")
        XCTAssertTrue(VaultStore.indexCacheChanged(fresh: false, inputs: [], gone: 1, wroteDuringLoad: false), "a note gone")
        XCTAssertTrue(VaultStore.indexCacheChanged(fresh: false, inputs: [], gone: 0, wroteDuringLoad: true), "a write during the load")
    }

    func testFirstBuildReusesACachedBodyOnlyWhileTheFileDidNotMove() throws {
        let url = root.appendingPathComponent("a.md")
        try Data("# On disk\n".utf8).write(to: url)
        let modified = Date(timeIntervalSince1970: 1_700_000_000)
        let entry = VaultEntry(url: url, kind: .note, modified: modified)

        let reused = try VaultStore.readIndex(
            root: root, notes: [entry], known: [:],
            cachedBodies: ["a.md": NoteInput(path: "a.md", body: "# Cached\n", mtimeUnix: 1_700_000_000)]
        )
        XCTAssertEqual(reused.inputs.map(\.body), ["# Cached\n"], "the file has the cached body's time, so it is not read")

        let moved = try VaultStore.readIndex(
            root: root, notes: [entry], known: [:],
            cachedBodies: ["a.md": NoteInput(path: "a.md", body: "# Cached\n", mtimeUnix: 1_700_000_100)]
        )
        XCTAssertEqual(moved.inputs.map(\.body), ["# On disk\n"], "the file moved since the body was read, so it is read again")
    }

    /// A file with no modification date proves nothing about a cached body: both dates would read as the
    /// dawn of time, and the old body would be taken for the file's own.
    func testABodyIsNotReusedForAFileWithNoModificationDate() throws {
        let url = root.appendingPathComponent("a.md")
        try Data("# On disk\n".utf8).write(to: url)
        let entry = VaultEntry(url: url, kind: .note, modified: nil)
        let read = try VaultStore.readIndex(
            root: root, notes: [entry], known: [:],
            cachedBodies: ["a.md": NoteInput(path: "a.md", body: "# Cached\n", mtimeUnix: Int64(Date.distantPast.timeIntervalSince1970))]
        )
        XCTAssertEqual(read.inputs.map(\.body), ["# On disk\n"], "the file is read, never the cached body")
    }
}

/// The per-vault cache files: a vault left behind or forgotten takes its files with it, and a cache folder
/// never holds more than the current vault and one previous one.
final class VaultCacheFilesTests: XCTestCase {
    private var directory: URL!
    private var vaults: [URL] = []

    override func setUp() async throws {
        try await super.setUp()
        directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-cache-files-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        vaults = (0..<4).map { i in
            FileManager.default.temporaryDirectory
                .appendingPathComponent("inkuno-cache-vault-\(i)-\(UUID().uuidString)", isDirectory: true)
        }
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: directory)
        try await super.tearDown()
    }

    /// A cache file of `kind` for `vault`, written and then dated `daysAgo` days back.
    @discardableResult
    private func write(_ kind: String, for vault: URL, daysAgo: Double) throws -> URL {
        let url = VaultCacheFiles.fileURL(kind, vaultRoot: vault, directory: directory)
        try VaultCacheFiles.save(["kind": kind], to: url)
        try FileManager.default.setAttributes(
            [.modificationDate: Date(timeIntervalSinceNow: -daysAgo * 86_400)], ofItemAtPath: url.path
        )
        return url
    }

    private func exists(_ kind: String, for vault: URL) -> Bool {
        FileManager.default.fileExists(
            atPath: VaultCacheFiles.fileURL(kind, vaultRoot: vault, directory: directory).path
        )
    }

    func testRemoveDeletesOnlyTheGivenVaultsFiles() throws {
        try write("home", for: vaults[0], daysAgo: 0)
        try write("walk", for: vaults[0], daysAgo: 0)
        try write("home", for: vaults[1], daysAgo: 0)

        VaultCacheFiles.remove(vaultRoot: vaults[0], directory: directory)

        XCTAssertFalse(exists("home", for: vaults[0]))
        XCTAssertFalse(exists("walk", for: vaults[0]))
        XCTAssertTrue(exists("home", for: vaults[1]), "another vault's files stay")
    }

    func testPruneKeepsTheCurrentVaultAndOnePrevious() throws {
        // The current vault's files are the oldest; the previous one is the newest of the rest.
        try write("home", for: vaults[0], daysAgo: 9)
        try write("home", for: vaults[1], daysAgo: 8)
        try write("home", for: vaults[2], daysAgo: 7)
        try write("home", for: vaults[3], daysAgo: 1)

        VaultCacheFiles.prune(directory: directory, keeping: vaults[0])

        XCTAssertTrue(exists("home", for: vaults[0]), "the current vault is always kept")
        XCTAssertTrue(exists("home", for: vaults[3]), "and one previous vault, the newest of the rest")
        XCTAssertFalse(exists("home", for: vaults[1]), "older vaults' files go")
        XCTAssertFalse(exists("home", for: vaults[2]))
    }

    func testPruneWithNoCurrentVaultKeepsOnePrevious() throws {
        try write("home", for: vaults[1], daysAgo: 8)
        try write("home", for: vaults[2], daysAgo: 7)

        VaultCacheFiles.prune(directory: directory, keeping: nil)

        XCTAssertFalse(exists("home", for: vaults[1]))
        XCTAssertTrue(exists("home", for: vaults[2]), "the newest of the previous vaults stays")
    }

    /// A scratch note lives in the app container, whose path changes with every app update: it is stored by
    /// its path in the scratch folder, never by the container path.
    func testAScratchNoteIsStoredRelativeToTheScratchFolder() throws {
        let scratchFolder = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-cache-scratch-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: scratchFolder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: scratchFolder) }
        let note = scratchFolder.appendingPathComponent("2026-12-20 101010.md")

        let cached = CachedPath(url: note, root: vaults[0], scratchFolder: scratchFolder)
        XCTAssertEqual(cached.base, .scratch)
        XCTAssertEqual(cached.path, "2026-12-20 101010.md")
        let encoded = String(decoding: try JSONEncoder().encode(cached), as: UTF8.self)
        XCTAssertFalse(encoded.contains(scratchFolder.path), "the container path is not kept")
        XCTAssertEqual(cached.url(root: vaults[0], scratchFolder: scratchFolder), note)

        // The same path under a moved container (the next app update) still names the note.
        let moved = CachedPath(path: "2026-12-20 101010.md", base: .scratch)
        XCTAssertEqual(moved.url(root: vaults[0], scratchFolder: scratchFolder), note)

        // A file inside the vault stays vault-relative.
        let inVault = CachedPath(url: vaults[0].appendingPathComponent("A/a.md"), root: vaults[0], scratchFolder: scratchFolder)
        XCTAssertEqual(inVault.base, .vault)
        XCTAssertEqual(inVault.path, "A/a.md")
    }
}
