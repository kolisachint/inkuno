import Foundation

/// Days in the core's form, `2026-11-23`, and the arithmetic the task lists need.
public enum DayISO {
    /// The local day of `date` as `yyyy-MM-dd`.
    public static func of(_ date: Date, calendar: Calendar = .current) -> String {
        let day = CoreDates.ymd(date, calendar: calendar)
        return format(year: Int(day.year), month: Int(day.month), day: Int(day.day))
    }

    /// `iso` moved by `days` (negative for the past). Nil when `iso` is not a day.
    public static func adding(_ days: Int, to iso: String) -> String? {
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
    public static func parse(_ iso: String) -> (year: Int, month: Int, day: Int)? {
        guard iso.count == 10 else { return nil }
        let fields = iso.split(separator: "-", omittingEmptySubsequences: false).compactMap { Int($0) }
        guard fields.count == 3 else { return nil }
        let (year, month, day) = (fields[0], fields[1], fields[2])
        guard (1...12).contains(month), (1...31).contains(day) else { return nil }
        return (year, month, day)
    }

    public static func format(year: Int, month: Int, day: Int) -> String {
        String(format: "%04ld-%02ld-%02ld", year, month, day)
    }
}
