import InkunoCore
import SwiftUI

/// Settings values, stored with @AppStorage under the keys in `AppearanceKey`.
enum AppearanceKey {
    static let theme = "inkuno.theme"
    static let noteTextSize = "inkuno.noteTextSize"
    static let pageWidth = "inkuno.pageWidth"
    static let showMarkdownOnLiveLine = "inkuno.showMarkdownOnLiveLine"
    /// The name on revisions and comment bylines. Empty by default, never a device name;
    /// `AuthorName.resolved` falls back to "unknown" when it is empty.
    static let authorName = "inkuno.author"
    /// The face of the prose, the code and the LaTeX math. Empty is the default (`FontSettings`).
    static let textFont = "inkuno.textFont"
    static let codeFont = "inkuno.codeFont"
    static let mathFont = "inkuno.mathFont"
}

/// The font choices. Each is stored as a string: empty is the default face, `systemValue` the system face,
/// and anything else a family name.
enum FontSettings {
    /// The stored value of the system face (SF for text, SF Mono for code).
    static let systemValue = "system"

    /// Posted when a face changes, after the resolver has been invalidated. Open notes observe it and re-style.
    static let didChange = Notification.Name("inkuno.fontsDidChange")

    /// The math family the core draws with: the stored one, or the core's first entry (STIX Two Math) when unset.
    static func mathFamily(in defaults: UserDefaults = .standard) -> String {
        let stored = defaults.string(forKey: AppearanceKey.mathFont) ?? ""
        if !stored.isEmpty { return stored }
        return mathFontNames().first ?? "STIX Two Math"
    }

    /// Hands the core its math family: at launch, and after a change in Settings.
    static func applyMath(in defaults: UserDefaults = .standard) {
        setMathFont(family: mathFamily(in: defaults))
    }
}

/// The name on revisions and comment bylines, stored with the other appearance prefs.
enum AuthorName {
    /// The name on revisions and comments: the setting, cleaned by the core (`author_or_unknown`:
    /// control characters become spaces, whitespace runs collapse, the ends are trimmed); "unknown"
    /// when it is empty.
    static func resolved(in defaults: UserDefaults = .standard) -> String {
        authorOrUnknown(name: defaults.string(forKey: AppearanceKey.authorName) ?? "")
    }
}

enum ThemePreference: String, CaseIterable, Identifiable {
    case light, dark, system

    var id: String { rawValue }

    var title: String {
        switch self {
        case .light: return "Light"
        case .dark: return "Dark"
        case .system: return "System"
        }
    }

    /// nil follows the system setting.
    var colorScheme: ColorScheme? {
        switch self {
        case .light: return .light
        case .dark: return .dark
        case .system: return nil
        }
    }
}

enum NoteTextSize: Int, CaseIterable, Identifiable {
    case small = 14, medium = 15, standard = 16, large = 18

    /// The size of a note when nothing is stored: the desktop's 15 pt body (`docs/design/typography.md` §1).
    /// A stored value is read as before, whatever its case.
    static let defaultValue: NoteTextSize = .medium

    var id: Int { rawValue }
    var points: CGFloat { CGFloat(rawValue) }
    var title: String { "\(rawValue)" }
}

enum PageWidth: String, CaseIterable, Identifiable {
    case narrow, normal, wide

    var id: String { rawValue }

    var title: String { rawValue.capitalized }

    /// Horizontal document gutter in points.
    var gutter: CGFloat {
        switch self {
        case .narrow: return InkMetrics.gutterNarrow
        case .normal: return InkMetrics.gutterNormal
        case .wide: return InkMetrics.gutterWide
        }
    }
}
