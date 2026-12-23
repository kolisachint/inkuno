import XCTest
@testable import Inkuno

/// The navigation of prototype v6.2: the open notes, the path of a folder, where a note sits, the tabs and their
/// stacks (`Navigator`), the note bar's scroll rule and the Tasks hint.
final class OpenNotesTests: XCTestCase {
    private func note(_ name: String) -> URL {
        URL(fileURLWithPath: "/vault/\(name).md")
    }

    func testTheNoteOpenedLastComesFirstAndEachOnce() {
        var list = OpenNotes()
        list.opened(note("a"))
        list.opened(note("b"))
        list.opened(note("a"))
        XCTAssertEqual(list.urls, [note("a"), note("b")])
    }

    func testTwoSpellingsOfOneFileAreOneNote() {
        var list = OpenNotes()
        list.opened(note("a"))
        list.opened(URL(fileURLWithPath: "/vault/x/../a.md"))
        XCTAssertEqual(list.count, 1)
    }

    func testTheListKeepsTwelveAndDropsTheOldest() {
        var list = OpenNotes()
        for index in 0..<15 {
            list.opened(note("n\(index)"))
        }
        XCTAssertEqual(list.count, OpenNotes.limit)
        XCTAssertEqual(list.urls.first, note("n14"))
        XCTAssertEqual(list.urls.last, note("n3"))
    }

    func testCloseTakesTheNoteOff() {
        var list = OpenNotes()
        list.opened(note("a"))
        list.opened(note("b"))
        list.close(note("a"))
        XCTAssertEqual(list.urls, [note("b")])
        XCTAssertFalse(list.contains(note("a")))
    }

    func testARenamedNoteKeepsItsPlace() {
        var list = OpenNotes()
        list.opened(note("a"))
        list.opened(note("b"))
        list.opened(note("c"))
        list.renamed(from: note("b"), to: note("B"))
        XCTAssertEqual(list.urls, [note("c"), note("B"), note("a")])
        // A name the list never held changes nothing.
        list.renamed(from: note("zz"), to: note("yy"))
        XCTAssertEqual(list.urls, [note("c"), note("B"), note("a")])
    }

    func testAFolderRenameRebasesEveryNoteInItAndKeepsItsPlace() {
        var list = OpenNotes()
        list.opened(note("a"))
        list.opened(note("A/two"))
        list.opened(note("A/B/three"))
        // The list is newest first: three, two, a.
        list.renamed(from: URL(fileURLWithPath: "/vault/A", isDirectory: true), to: URL(fileURLWithPath: "/vault/Z", isDirectory: true))
        XCTAssertEqual(list.urls, [note("Z/B/three"), note("Z/two"), note("a")])
    }

    func testAFolderRenameLeavesASiblingWhoseNameStartsTheSame() {
        var list = OpenNotes()
        list.opened(note("A/one"))
        list.opened(note("Afoo/one"))
        list.opened(note("A"))
        list.renamed(from: URL(fileURLWithPath: "/vault/A", isDirectory: true), to: URL(fileURLWithPath: "/vault/Z", isDirectory: true))
        XCTAssertEqual(list.urls, [note("A"), note("Afoo/one"), note("Z/one")])
    }

    func testCloseUnderTakesEveryNoteInTheFolderOff() {
        var list = OpenNotes()
        list.opened(note("A/one"))
        list.opened(note("Afoo/one"))
        list.opened(note("b"))
        list.closeUnder(URL(fileURLWithPath: "/vault/A", isDirectory: true))
        XCTAssertEqual(list.urls, [note("b"), note("Afoo/one")])
    }

    func testRebaseIsByComponentNotByStringPrefix() {
        let from = URL(fileURLWithPath: "/vault/A", isDirectory: true)
        let to = URL(fileURLWithPath: "/vault/Z", isDirectory: true)
        XCTAssertEqual(PathRebase.rebased(note("A/one"), from: from, to: to), note("Z/one"))
        XCTAssertEqual(PathRebase.rebased(from, from: from, to: to)?.path, "/vault/Z")
        XCTAssertNil(PathRebase.rebased(note("Afoo/one"), from: from, to: to))
        XCTAssertNil(PathRebase.rebased(note("A"), from: from, to: to))
        XCTAssertNil(PathRebase.rebased(note("a"), from: from, to: to))
        XCTAssertTrue(PathRebase.isAtOrUnder(note("A/B/two"), from))
        XCTAssertFalse(PathRebase.isAtOrUnder(note("Afoo/one"), from))
    }

    func testNeighboursGoOlderToTheRightAndNewerToTheLeft() {
        var list = OpenNotes()
        list.opened(note("a"))
        list.opened(note("b"))
        list.opened(note("c"))
        XCTAssertEqual(list.neighbour(of: note("b"), older: true), note("a"))
        XCTAssertEqual(list.neighbour(of: note("b"), older: false), note("c"))
        XCTAssertNil(list.neighbour(of: note("a"), older: true))
        XCTAssertNil(list.neighbour(of: note("c"), older: false))
        XCTAssertNil(list.neighbour(of: note("zz"), older: true))
    }
}

final class FolderPathTests: XCTestCase {
    private let root = URL(fileURLWithPath: "/vault", isDirectory: true)

    func testTheChainRunsFromTheTopDownToTheFolder() {
        let folder = root.appendingPathComponent("Projects/Inkuno", isDirectory: true)
        XCTAssertEqual(FolderPath.chain(to: folder, root: root).map(\.path), ["/vault/Projects", "/vault/Projects/Inkuno"])
    }

    func testTheRootAndAFolderOutsideHaveNoChain() {
        XCTAssertEqual(FolderPath.chain(to: root, root: root), [])
        XCTAssertEqual(FolderPath.chain(to: URL(fileURLWithPath: "/elsewhere/A", isDirectory: true), root: root), [])
        // A sibling whose name starts like the vault's is outside it too.
        XCTAssertEqual(FolderPath.chain(to: URL(fileURLWithPath: "/vault2/A", isDirectory: true), root: root), [])
    }

    func testTheMenuIndentsEachLevel() {
        XCTAssertEqual(FolderPathItems.indented("Ideas", depth: 2), "\u{2003}\u{2003}Ideas")
    }
}

final class NoteLocationTests: XCTestCase {
    private let root = URL(fileURLWithPath: "/vault", isDirectory: true)
    private var scratch: URL { ScratchStore.folder(forVault: root) }

    private func location(_ path: String) -> NoteLocation {
        NoteLocation.of(root.appendingPathComponent(path), root: root, scratchFolder: scratch)
    }

    func testTheBarNamesWhereTheNoteSits() {
        XCTAssertEqual(location("2026-12-18.md"), .daily)
        XCTAssertEqual(location("2026-12-18.md").label, "Daily")
        XCTAssertEqual(location("Inbox.md"), .folder(nil))
        XCTAssertEqual(location("Inbox.md").label, "Notes")
        XCTAssertEqual(location("Ideas/Garden.md").label, "Ideas")
        XCTAssertEqual(location(".inkuno/scratch/2026-12-18 0930.md"), .scratch)
        XCTAssertEqual(location(".inkuno/scratch/2026-12-18 0930.md").label, "Scratch")
        XCTAssertEqual(location("Journal/2026/20261218.md"), .daily)
        XCTAssertEqual(location("Journal/2026/Plan.md").label, "2026")
        // Eight digits outside Journal are that folder's note, not a daily note.
        XCTAssertEqual(location("Scans/20261218.md").label, "Scans")
    }
}

@MainActor
final class NavigatorTests: XCTestCase {
    private var root: URL!

    override func setUp() async throws {
        try await super.setUp()
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-nav-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root.appendingPathComponent("A/B"), withIntermediateDirectories: true)
        for name in ["one.md", "two.md", "three.md", "A/inA.md"] {
            try Data("# \(name)\n".utf8).write(to: root.appendingPathComponent(name))
        }
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: root)
        try await super.tearDown()
    }

    private func file(_ name: String) -> URL {
        root.appendingPathComponent(name)
    }

    func testEachTabKeepsItsStack() {
        let nav = Navigator()
        nav.select(.notes)
        nav.push(.tree(file("A")))
        nav.select(.tasks)
        XCTAssertEqual(nav.path, [])
        nav.select(.notes)
        XCTAssertEqual(nav.path, [.tree(file("A"))])
    }

    func testATabComesBackOnAPageThatStillExists() {
        let nav = Navigator()
        nav.select(.notes)
        nav.push(.tree(file("A")))
        nav.push(.note(file("gone.md")))
        nav.push(.settings)
        nav.select(.home)
        nav.select(.notes)
        XCTAssertEqual(nav.path, [.tree(file("A"))])
    }

    /// A new note takes the name another one had before its rename: the name is the new note's.
    func testANoteAtAFormerNameIsHeldByItsOwnName() {
        let nav = Navigator()
        nav.push(.note(file("Untitled.md")))
        nav.noteOpened(file("Untitled.md"))
        nav.noteRenamed(from: file("Untitled.md"), to: file("Meeting.md"))
        nav.noteRenamed(from: file("Meeting.md"), to: file("Meeting notes.md"))
        XCTAssertTrue(nav.holds(file("Meeting notes.md")))
        nav.push(.note(file("Untitled 2.md")))
        nav.noteOpened(file("Untitled 2.md"))
        nav.noteRenamed(from: file("Untitled 2.md"), to: file("Meeting.md"))
        XCTAssertTrue(nav.holds(file("Meeting.md")))
        XCTAssertEqual(nav.currentNote, file("Meeting.md"))
        nav.path.removeLast()
        XCTAssertFalse(nav.holds(file("Meeting.md")))
        XCTAssertTrue(nav.holds(file("Meeting notes.md")))
    }

    func testTheTabOnScreenGoesBackToItsFirstPageThenToItsTop() {
        let nav = Navigator()
        nav.push(.note(file("one.md")))
        nav.select(.home)
        XCTAssertEqual(nav.path, [])
        XCTAssertNil(nav.topRequest)
        nav.select(.home)
        XCTAssertEqual(nav.topRequest?.tab, .home)
        let first = nav.topRequest
        nav.select(.home)
        XCTAssertNotEqual(nav.topRequest, first, "each tap asks again")
    }

    func testSearchIsARequestNotATab() {
        let nav = Navigator()
        nav.requestSearch()
        XCTAssertEqual(nav.searchRequest, 1)
        XCTAssertEqual(nav.tab, .home)
    }

    func testANoteTakesThePlaceOfTheNoteOnTopAndIsPushedOverAFolder() {
        let nav = Navigator()
        nav.push(.tree(file("A")))
        nav.goToNote(file("one.md"))
        XCTAssertEqual(nav.path, [.tree(file("A")), .note(file("one.md"))])
        nav.goToNote(file("two.md"))
        XCTAssertEqual(nav.path, [.tree(file("A")), .note(file("two.md"))])
        XCTAssertEqual(nav.currentNote, file("two.md"))
    }

    func testAFolderOfThePathMenuOpensInNotesWithItsParentsUnderBack() {
        let nav = Navigator()
        nav.push(.note(file("A/inA.md")))
        nav.showFolder(file("A/B"), root: root)
        XCTAssertEqual(nav.tab, .notes)
        XCTAssertEqual(nav.path.compactMap { $0.fileURL?.path }, [file("A").path, file("A/B").path])
        nav.showFolder(nil, root: root)
        XCTAssertEqual(nav.path, [])
        // Home kept its stack.
        nav.select(.home)
        XCTAssertEqual(nav.path, [.note(file("A/inA.md"))])
    }

    func testGoHomeShowsHomeAtItsFirstPage() {
        let nav = Navigator()
        nav.push(.note(file("one.md")))
        nav.select(.tasks)
        nav.goHome()
        XCTAssertEqual(nav.tab, .home)
        XCTAssertEqual(nav.path, [])
    }

    func testACardGoesToItsNoteInPlaceOfTheNoteOnTop() {
        let nav = Navigator()
        nav.select(.notes)
        nav.goToNote(file("one.md"))
        XCTAssertEqual(nav.path, [.note(file("one.md"))])
        nav.goToNote(file("two.md"))
        XCTAssertEqual(nav.path, [.note(file("two.md"))])
    }

    func testASwipeMovesAlongTheOpenNotesWithoutReorderingThem() {
        let nav = Navigator()
        for name in ["one.md", "two.md", "three.md"] {
            nav.noteOpened(file(name))
        }
        nav.push(.note(file("two.md")))
        XCTAssertTrue(nav.swipeNote(from: file("two.md"), older: true))
        XCTAssertEqual(nav.path, [.note(file("one.md"))])
        // The view of the note swiped to reports its opening: the order stays.
        nav.noteOpened(file("one.md"))
        XCTAssertEqual(nav.openNotes.urls.map(\.lastPathComponent), ["three.md", "two.md", "one.md"])
        XCTAssertFalse(nav.swipeNote(from: file("one.md"), older: true), "nothing older than the oldest")
        // An ordinary opening moves the note to the front.
        nav.noteOpened(file("two.md"))
        XCTAssertEqual(nav.openNotes.urls.first?.lastPathComponent, "two.md")
    }

    func testARenamedNoteIsFollowed() {
        let nav = Navigator()
        nav.noteOpened(file("one.md"))
        nav.push(.note(file("one.md")))
        nav.noteRenamed(from: file("one.md"), to: file("uno.md"))
        XCTAssertEqual(nav.currentNote, file("uno.md"))
        XCTAssertEqual(nav.openNotes.urls.map(\.lastPathComponent), ["uno.md"])
        // A second rename keeps the route's URL as the key.
        nav.noteRenamed(from: file("uno.md"), to: file("eins.md"))
        XCTAssertEqual(nav.currentNote, file("eins.md"))
    }

    func testARenamedNoteStaysOnTheStackAcrossATabSwitch() throws {
        let nav = Navigator()
        nav.select(.notes)
        nav.push(.note(file("one.md")))
        try FileManager.default.moveItem(at: file("one.md"), to: file("uno.md"))
        nav.noteRenamed(from: file("one.md"), to: file("uno.md"))
        nav.select(.home)
        nav.select(.notes)
        XCTAssertEqual(nav.path, [.note(file("uno.md"))])
    }

    func testADoubleRenameStaysOnTheStackAcrossTabSwitches() throws {
        let nav = Navigator()
        nav.select(.notes)
        nav.push(.note(file("one.md")))
        try FileManager.default.moveItem(at: file("one.md"), to: file("uno.md"))
        nav.noteRenamed(from: file("one.md"), to: file("uno.md"))
        nav.select(.home)
        nav.select(.notes)
        XCTAssertEqual(nav.path, [.note(file("uno.md"))])
        // The second rename comes from the note on top, whose route now holds the first new name.
        try FileManager.default.moveItem(at: file("uno.md"), to: file("eins.md"))
        nav.noteRenamed(from: file("uno.md"), to: file("eins.md"))
        nav.select(.tasks)
        nav.select(.notes)
        XCTAssertEqual(nav.path, [.note(file("eins.md"))])
        XCTAssertEqual(nav.currentNote, file("eins.md"))
    }

    func testAFolderRenameIsFollowedByItsOpenNotesAndRoutes() throws {
        try FileManager.default.createDirectory(at: file("Afoo"), withIntermediateDirectories: true)
        try Data("# foo\n".utf8).write(to: file("Afoo/foo.md"))
        let nav = Navigator()
        nav.select(.notes)
        nav.push(.tree(file("A")))
        nav.push(.note(file("A/inA.md")))
        nav.noteOpened(file("A/inA.md"))
        nav.noteOpened(file("Afoo/foo.md"))
        try FileManager.default.moveItem(at: file("A"), to: file("Z"))
        nav.noteRenamed(from: file("A"), to: file("Z"))
        XCTAssertEqual(nav.currentNote, file("Z/inA.md"))
        XCTAssertEqual(nav.openNotes.urls.map(\.path), [file("Afoo/foo.md").path, file("Z/inA.md").path])
        nav.select(.home)
        nav.select(.notes)
        XCTAssertEqual(nav.path, [.tree(file("Z")), .note(file("Z/inA.md"))])
    }

    func testAFolderMoveRebasesByComponentNotByStringPrefix() throws {
        try FileManager.default.createDirectory(at: file("Afoo"), withIntermediateDirectories: true)
        try Data("# foo\n".utf8).write(to: file("Afoo/foo.md"))
        let nav = Navigator()
        nav.noteOpened(file("A/inA.md"))
        nav.noteOpened(file("Afoo/foo.md"))
        nav.noteRenamed(from: file("A"), to: file("Z"))
        // `/Afoo/` only starts with the same letters as `/A/`: it is not inside the moved folder.
        XCTAssertEqual(nav.openNotes.urls.map(\.path), [file("Afoo/foo.md").path, file("Z/inA.md").path])
    }

    func testTrashingAFolderDropsItsOpenNotes() throws {
        try FileManager.default.createDirectory(at: file("Afoo"), withIntermediateDirectories: true)
        try Data("# foo\n".utf8).write(to: file("Afoo/foo.md"))
        let nav = Navigator()
        nav.noteOpened(file("A/inA.md"))
        nav.noteOpened(file("Afoo/foo.md"))
        nav.noteOpened(file("one.md"))
        nav.itemTrashed(file("A"))
        XCTAssertEqual(nav.openNotes.urls.map(\.lastPathComponent), ["one.md", "foo.md"])
        // A note trashed itself leaves the list too, exactly as before.
        nav.itemTrashed(file("one.md"))
        XCTAssertEqual(nav.openNotes.urls.map(\.lastPathComponent), ["foo.md"])
    }

    // MARK: Remembered across a relaunch (NavigatorPersistence)

    private func navDirectory() throws -> URL {
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-nav-cache-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        return directory
    }

    /// Rewrites the `version` of the cache file at `url` to `version`, keeping its payload: the way a file
    /// written by another build of the app looks.
    private func tamperVersion(of url: URL, to version: Int) throws {
        var object = try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as! [String: Any]
        object["version"] = version
        try JSONSerialization.data(withJSONObject: object).write(to: url)
    }

    func testRememberedNavigationRoundTripsThroughDisk() throws {
        let directory = try navDirectory()
        defer { try? FileManager.default.removeItem(at: directory) }
        let nav = Navigator()
        nav.noteOpened(file("one.md"))
        nav.noteOpened(file("two.md"))
        nav.select(.notes)
        nav.push(.tree(file("A")))
        nav.push(.linked(file("one.md"), line: 3))
        nav.select(.home)
        nav.push(.note(file("two.md")))
        nav.select(.notes)
        NavigatorPersistence.save(nav, vaultRoot: root, directory: directory)

        let restored = Navigator()
        XCTAssertTrue(NavigatorPersistence.restore(into: restored, vaultRoot: root, directory: directory))
        XCTAssertEqual(restored.tab, .notes)
        XCTAssertEqual(
            restored.path, [.tree(file("A")), .note(file("one.md"))],
            "a note a link opened comes back as the plain note, not scrolled to the line the link named"
        )
        XCTAssertEqual(restored.openNotes.urls, [file("two.md"), file("one.md")])
        // The other tab's stack came back too.
        restored.select(.home)
        XCTAssertEqual(restored.path, [.note(file("two.md"))])
    }

    func testRestoreTruncatesAStackAtItsFirstMissingFileAndDropsMissingOpenNotes() throws {
        let directory = try navDirectory()
        defer { try? FileManager.default.removeItem(at: directory) }
        let nav = Navigator()
        nav.noteOpened(file("one.md"))
        nav.noteOpened(file("two.md"))
        nav.select(.notes)
        nav.push(.tree(file("A")))
        nav.push(.note(file("one.md")))
        nav.push(.note(file("two.md")))
        NavigatorPersistence.save(nav, vaultRoot: root, directory: directory)
        try FileManager.default.removeItem(at: file("one.md"))

        let restored = Navigator()
        XCTAssertTrue(NavigatorPersistence.restore(into: restored, vaultRoot: root, directory: directory))
        XCTAssertEqual(restored.path, [.tree(file("A"))], "the stack ends at the note that is gone")
        XCTAssertEqual(restored.openNotes.urls, [file("two.md")])
    }

    func testTransientRoutesEndTheRememberedStack() throws {
        let directory = try navDirectory()
        defer { try? FileManager.default.removeItem(at: directory) }
        let nav = Navigator()
        nav.select(.notes)
        nav.push(.tree(file("A")))
        nav.push(.settings)
        nav.push(.note(file("one.md")))
        NavigatorPersistence.save(nav, vaultRoot: root, directory: directory)

        let restored = Navigator()
        XCTAssertTrue(NavigatorPersistence.restore(into: restored, vaultRoot: root, directory: directory))
        XCTAssertEqual(restored.path, [.tree(file("A"))], "Settings and what was pushed past it are not remembered")
    }

    func testSavedNavigationOfAnotherVersionIsIgnored() throws {
        let directory = try navDirectory()
        defer { try? FileManager.default.removeItem(at: directory) }
        let nav = Navigator()
        nav.select(.notes)
        nav.push(.note(file("one.md")))
        NavigatorPersistence.save(nav, vaultRoot: root, directory: directory)
        try tamperVersion(of: NavigatorPersistence.fileURL(vaultRoot: root, directory: directory), to: 999)

        let restored = Navigator()
        XCTAssertFalse(NavigatorPersistence.restore(into: restored, vaultRoot: root, directory: directory))
        XCTAssertEqual(restored.tab, .home)
        XCTAssertEqual(restored.openNotes.count, 0)
    }

    func testAnotherVaultStartsOver() {
        let nav = Navigator()
        nav.noteOpened(file("one.md"))
        nav.select(.notes)
        nav.push(.tree(file("A")))
        nav.reset()
        XCTAssertEqual(nav.tab, .home)
        XCTAssertEqual(nav.openNotes.count, 0)
        nav.select(.notes)
        XCTAssertEqual(nav.path, [])
    }
}

final class NoteBarScrollTests: XCTestCase {
    func testTheBarHidesOnAScrollDownAndComesBackOnAScrollUp() {
        let scroll = NoteBarScroll()
        XCTAssertNil(scroll.update(y: 10))
        XCTAssertEqual(scroll.update(y: 100), true)
        XCTAssertNil(scroll.update(y: 140))
        XCTAssertNil(scroll.update(y: 132), "a small turn keeps it away")
        XCTAssertEqual(scroll.update(y: 120), false)
    }

    func testTheBarStaysNearTheTop() {
        let scroll = NoteBarScroll()
        XCTAssertNil(scroll.update(y: 60), "not past the top 80")
        XCTAssertEqual(scroll.update(y: 200), true)
        XCTAssertEqual(scroll.update(y: 20), false)
    }

    func testResetShowsTheBarFromWhereTheNoteIs() {
        let scroll = NoteBarScroll()
        _ = scroll.update(y: 10)
        XCTAssertEqual(scroll.update(y: 300), true)
        scroll.reset()
        XCTAssertFalse(scroll.hidden)
        XCTAssertNil(scroll.update(y: 305), "measured from 300, not from the top")
        XCTAssertEqual(scroll.update(y: 320), true)
    }
}

final class TasksHintTests: XCTestCase {
    func testTheHintCountsTheFoundOfEveryOpenTask() {
        XCTAssertEqual(TasksView.hintLine(count: 3, total: 12), "3 of 12 open tasks")
        XCTAssertEqual(TasksView.hintLine(count: 1, total: 1), "1 of 1 open task")
        XCTAssertEqual(TasksView.hintLine(count: 3, total: nil), "3 open tasks")
        XCTAssertEqual(TasksView.hintLine(count: 1, total: nil), "1 open task")
    }
}
