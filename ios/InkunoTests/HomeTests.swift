import XCTest
@testable import Inkuno
import InkunoMarkdown

/// The Home helpers (`HomeView`'s statics) and the recall dates, as the prototype shows them (`docs/design/prototypes/v2.3-ios.html`).
final class HomeTests: XCTestCase {
    /// A recall card shows the note's date as day and month, as the prototype does ("21 October").
    func testRecallShowsTheDayAndMonth() {
        var parts = DateComponents()
        parts.year = 2026
        parts.month = 11
        parts.day = 25
        parts.hour = 12
        let now = Calendar.current.date(from: parts)!

        XCTAssertEqual(HomeView.recallDate(days: 35, now: now), "21 October")
        XCTAssertEqual(HomeView.recallDate(days: 0, now: now), "25 November")
    }

    func testFolderNameIsTheParentFolderOfTheNote() {
        XCTAssertEqual(HomeView.folderName(ofPath: "Projects/Inkuno/plan.md"), "Projects/Inkuno")
        XCTAssertEqual(HomeView.folderName(ofPath: "Inbox.md"), "Notes")
    }

    func testDailySummaryCountsTheTasks() {
        XCTAssertEqual(HomeView.dailySummary(done: 0, total: 0), "No tasks yet")
        XCTAssertEqual(HomeView.dailySummary(done: 2, total: 5), "2 of 5 tasks done")
    }

    /// Recent lists the notes changed last and the HTML pages opened last together, newest first, five at most.
    func testRecentMixesNotesAndPagesByDate() {
        let base = Date(timeIntervalSince1970: 1_000_000)
        func row(_ name: String, _ minutes: Double, page: Bool = false) -> HomeView.RecentNote {
            HomeView.RecentNote(
                url: URL(fileURLWithPath: "/vault/\(name)"), name: name, folder: "Notes",
                modified: base.addingTimeInterval(minutes * 60), excerpt: "", isPage: page
            )
        }
        let notes = [row("a.md", 50), row("b.md", 30), row("c.md", 10), row("d.md", 5), row("e.md", 1)]
        let pages = [row("map.html", 40, page: true), row("old.html", 0, page: true)]
        let merged = HomeView.mergedRecent(notes: notes, pages: pages)
        XCTAssertEqual(merged.map(\.name), ["a.md", "map.html", "b.md", "c.md", "d.md"])
        XCTAssertTrue(merged[1].isPage)
    }

    /// A page Recent remembers is shown only while its file is still there.
    func testRecentPagesSkipAPageThatIsGone() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root.appendingPathComponent("Pages"), withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        try Data("<p>hi</p>".utf8).write(to: root.appendingPathComponent("Pages/map.html"))
        let visits = [
            RecentPages.Visit(path: "Pages/map.html", opened: .now),
            RecentPages.Visit(path: "gone.html", opened: .now),
        ]
        let rows = HomeView.pageRows(visits, root: root)
        XCTAssertEqual(rows.map(\.name), ["map"])
        XCTAssertEqual(rows.first?.folder, "Pages")
        XCTAssertEqual(rows.first?.excerpt, "HTML page")
    }

    /// Opening a page again moves it to the head of the list, which keeps at most twenty pages.
    func testRecentPagesMoveAReopenedPageToTheHead() {
        let start = Date(timeIntervalSince1970: 0)
        var visits: [RecentPages.Visit] = []
        for n in 0..<25 {
            visits = RecentPages.adding("p\(n).html", at: start.addingTimeInterval(Double(n)), to: visits)
        }
        XCTAssertEqual(visits.count, RecentPages.limit)
        XCTAssertEqual(visits.first?.path, "p24.html")
        visits = RecentPages.adding("p10.html", at: start.addingTimeInterval(100), to: visits)
        XCTAssertEqual(visits.first?.path, "p10.html")
        XCTAssertEqual(visits.filter { $0.path == "p10.html" }.count, 1)
    }

    /// The list is kept per vault in the defaults, newest first.
    func testRecentPagesAreKeptPerVault() throws {
        let defaults = try XCTUnwrap(UserDefaults(suiteName: "inkuno.tests.recentPages"))
        defaults.removePersistentDomain(forName: "inkuno.tests.recentPages")
        let one = RecentPages(vault: URL(fileURLWithPath: "/tmp/one"), defaults: defaults)
        let two = RecentPages(vault: URL(fileURLWithPath: "/tmp/two"), defaults: defaults)
        one.record("a.html", now: Date(timeIntervalSince1970: 1))
        one.record("b.html", now: Date(timeIntervalSince1970: 2))
        XCTAssertEqual(one.visits().map(\.path), ["b.html", "a.html"])
        XCTAssertTrue(two.visits().isEmpty)
    }
}
