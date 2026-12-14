import Foundation
import InkunoCore
import InkunoMarkdown

/// The due chip's words, as the prototype writes them: "Today", "Tomorrow", "Yesterday", else "23 Nov". The
/// Mac's rule, from the core (`dueChipLabel`, `dueChipOverdue`).
enum DueLabel {
    /// The label of the day `iso` against `today`. A value that is not a day is returned as written.
    static func text(for iso: String, today: String) -> String {
        dueChipLabel(due: iso, today: today)
    }

    /// True when `iso` is a day before `today`.
    static func isOverdue(_ iso: String, today: String) -> Bool {
        dueChipOverdue(due: iso, today: today)
    }
}

/// The first line of a note that reads as text, for the Home cards: headings, code and blank lines skipped,
/// list and quote marks and bold markers removed (core `noteExcerpt`).
enum NoteExcerpt {
    static let limit = 140

    static func of(_ text: String) -> String {
        noteExcerpt(text: text)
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

    /// The list with `query` added at the end. Trimmed; an empty query or one already saved changes nothing
    /// (core `savedFiltersAdding`).
    static func adding(_ query: String, to queries: [String]) -> [String] {
        savedFiltersAdding(saved: queries, query: query)
    }
}
