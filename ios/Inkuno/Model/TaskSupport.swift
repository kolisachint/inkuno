import Foundation
import InkunoCore

/// Days in the core's form, `2026-11-23`, and the arithmetic the task lists need.
enum DayISO {
    /// The local day of `date` as `yyyy-MM-dd`.
    static func of(_ date: Date, calendar: Calendar = .current) -> String {
        let day = CoreDates.ymd(date, calendar: calendar)
        return format(year: Int(day.year), month: Int(day.month), day: Int(day.day))
    }

    /// `iso` moved by `days` (negative for the past). Nil when `iso` is not a day.
    static func adding(_ days: Int, to iso: String) -> String? {
        guard let parts = parse(iso) else { return nil }
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC") ?? .current
        // Noon, so no daylight rule can move the day.
        let base = DateComponents(calendar: calendar, timeZone: calendar.timeZone, year: parts.year, month: parts.month, day: parts.day, hour: 12)
        guard let start = calendar.date(from: base),
              let moved = calendar.date(byAdding: .day, value: days, to: start)
        else { return nil }
        let result = calendar.dateComponents([.year, .month, .day], from: moved)
        return format(year: result.year ?? 0, month: result.month ?? 0, day: result.day ?? 0)
    }

    /// The year, month and day of `iso`, when it is a `yyyy-MM-dd` day.
    static func parse(_ iso: String) -> (year: Int, month: Int, day: Int)? {
        guard iso.count == 10 else { return nil }
        let fields = iso.split(separator: "-", omittingEmptySubsequences: false).compactMap { Int($0) }
        guard fields.count == 3 else { return nil }
        let (year, month, day) = (fields[0], fields[1], fields[2])
        guard (1...12).contains(month), (1...31).contains(day) else { return nil }
        return (year, month, day)
    }

    static func format(year: Int, month: Int, day: Int) -> String {
        String(format: "%04ld-%02ld-%02ld", year, month, day)
    }
}

/// The due chip's words, as the prototype writes them: "Today", "Tomorrow", "Yesterday", else "23 Nov".
enum DueLabel {
    private static let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

    /// The label of the day `iso` against `today`. A value that is not a day is returned as written.
    static func text(for iso: String, today: String) -> String {
        if iso == today { return "Today" }
        if iso == DayISO.adding(1, to: today) { return "Tomorrow" }
        if iso == DayISO.adding(-1, to: today) { return "Yesterday" }
        guard let parts = DayISO.parse(iso) else { return iso }
        return "\(parts.day) \(months[parts.month - 1])"
    }

    /// True when `iso` is a day before `today`.
    static func isOverdue(_ iso: String, today: String) -> Bool {
        DayISO.parse(iso) != nil && iso < today
    }
}

/// The first line of a note that reads as text, for the Home cards: headings, code and blank lines skipped,
/// list and quote marks and bold markers removed.
enum NoteExcerpt {
    static let limit = 140

    static func of(_ text: String) -> String {
        var inCode = false
        for raw in text.split(separator: "\n", omittingEmptySubsequences: false) {
            let trimmed = raw.trimmingCharacters(in: .whitespaces)
            if trimmed.hasPrefix("```") {
                inCode.toggle()
                continue
            }
            if inCode || trimmed.isEmpty || isHeading(trimmed) { continue }
            let line = plain(trimmed)
            if !line.isEmpty { return String(line.prefix(limit)) }
        }
        return ""
    }

    private static func isHeading(_ line: String) -> Bool {
        guard line.first == "#" else { return false }
        return line.drop(while: { $0 == "#" }).first == " "
    }

    private static func plain(_ line: String) -> String {
        var rest = line
        for marker in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "> "] where rest.hasPrefix(marker) {
            rest = String(rest.dropFirst(marker.count))
            break
        }
        return rest
            .replacingOccurrences(of: "**", with: "")
            .replacingOccurrences(of: "`", with: "")
            .trimmingCharacters(in: .whitespaces)
    }
}

/// The filters the user saved on the Tasks screen, as their query text, in the order saved.
enum SavedTaskFilters {
    static let key = "inkuno.savedTaskFilters"

    static func load(_ defaults: UserDefaults = .standard) -> [String] {
        defaults.stringArray(forKey: key) ?? []
    }

    static func save(_ queries: [String], _ defaults: UserDefaults = .standard) {
        defaults.set(queries, forKey: key)
    }

    /// The list with `query` added at the end. Trimmed; an empty query or one already saved changes nothing.
    static func adding(_ query: String, to queries: [String]) -> [String] {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !queries.contains(trimmed) else { return queries }
        return queries + [trimmed]
    }
}
