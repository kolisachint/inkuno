import XCTest
@testable import Inkuno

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
}
