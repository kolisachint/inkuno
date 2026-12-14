import Foundation
import InkunoCore
import InkunoMarkdown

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
