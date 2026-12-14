import XCTest
@testable import Inkuno
import InkunoMarkdown

/// The pure helpers of the Home and Tasks screens: day arithmetic, due labels, excerpts and saved filters.
final class TaskSupportTests: XCTestCase {
    func testAddingDaysCrossesMonthAndYearEnds() {
        XCTAssertEqual(DayISO.adding(1, to: "2026-11-30"), "2026-12-01")
        XCTAssertEqual(DayISO.adding(-1, to: "2026-03-01"), "2026-02-28")
        XCTAssertEqual(DayISO.adding(1, to: "2026-12-31"), "2027-01-01")
        XCTAssertEqual(DayISO.adding(0, to: "2026-02-28"), "2026-02-28")
    }

    func testAnInvalidDayIsNotParsed() {
        XCTAssertNil(DayISO.parse("2026-13-01"))
        XCTAssertNil(DayISO.parse("2026-1-01"))
        XCTAssertNil(DayISO.parse("tomorrow"))
        XCTAssertNil(DayISO.adding(1, to: "soon"))
    }

    func testDayOfUsesTheGivenCalendarDay() {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        var parts = DateComponents()
        parts.year = 2026
        parts.month = 11
        parts.day = 23
        parts.hour = 9
        let date = calendar.date(from: parts)!
        XCTAssertEqual(DayISO.of(date, calendar: calendar), "2026-11-23")
    }

    func testDueLabelNamesTheNearDaysAndOtherwiseTheDate() {
        let today = "2026-11-24"
        XCTAssertEqual(DueLabel.text(for: "2026-11-24", today: today), "Today")
        XCTAssertEqual(DueLabel.text(for: "2026-11-25", today: today), "Tomorrow")
        XCTAssertEqual(DueLabel.text(for: "2026-11-23", today: today), "Yesterday")
        XCTAssertEqual(DueLabel.text(for: "2026-11-30", today: today), "30 Nov")
        XCTAssertEqual(DueLabel.text(for: "2026-12-03", today: "2026-11-30"), "3 Dec")
        XCTAssertEqual(DueLabel.text(for: "someday", today: today), "someday")
    }

    func testOverdueIsADayBeforeToday() {
        XCTAssertTrue(DueLabel.isOverdue("2026-11-23", today: "2026-11-24"))
        XCTAssertFalse(DueLabel.isOverdue("2026-11-24", today: "2026-11-24"))
        XCTAssertFalse(DueLabel.isOverdue("2026-11-25", today: "2026-11-24"))
        XCTAssertFalse(DueLabel.isOverdue("not a day", today: "2026-11-24"))
    }

    func testExcerptSkipsHeadingsCodeAndBlankLines() {
        let text = "# Title\n\n```\nlet x = 1\n```\n- [ ] Write **this** `now`\nMore"
        XCTAssertEqual(NoteExcerpt.of(text), "Write this now")
        XCTAssertEqual(NoteExcerpt.of("#tag first\nsecond"), "#tag first")
        XCTAssertEqual(NoteExcerpt.of("# Only a heading"), "")
    }

    func testExcerptIsCut() {
        let long = String(repeating: "a", count: 300)
        XCTAssertEqual(NoteExcerpt.of(long).count, NoteExcerpt.limit)
    }

    func testSavedFiltersAddTrimmedAndOnce() {
        var saved = SavedTaskFilters.adding("  p1 ", to: [])
        XCTAssertEqual(saved, ["p1"])
        saved = SavedTaskFilters.adding("p1", to: saved)
        XCTAssertEqual(saved, ["p1"])
        saved = SavedTaskFilters.adding("   ", to: saved)
        XCTAssertEqual(saved, ["p1"])
        saved = SavedTaskFilters.adding("@travel", to: saved)
        XCTAssertEqual(saved, ["p1", "@travel"])
    }

    func testSavedFiltersRoundTripThroughDefaults() {
        let suite = "TaskSupportTests.filters"
        let defaults = UserDefaults(suiteName: suite)!
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }

        XCTAssertEqual(SavedTaskFilters.load(defaults), [])
        SavedTaskFilters.save(["p1", "no date"], defaults)
        XCTAssertEqual(SavedTaskFilters.load(defaults), ["p1", "no date"])
    }
}
