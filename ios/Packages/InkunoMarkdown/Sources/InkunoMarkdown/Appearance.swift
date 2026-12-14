import InkunoCore
import SwiftUI

/// Settings values, stored with @AppStorage under the keys in `AppearanceKey`.
public enum AppearanceKey {
    public static let theme = "inkuno.theme"
    public static let noteTextSize = "inkuno.noteTextSize"
    public static let pageWidth = "inkuno.pageWidth"
    public static let showMarkdownOnLiveLine = "inkuno.showMarkdownOnLiveLine"
    /// The name on revisions and comment bylines. Empty by default, never a device name;
    /// `AuthorName.resolved` falls back to "unknown" when it is empty.
    public static let authorName = "inkuno.author"
    /// The face of the prose, the code and the LaTeX math. Empty is the default (`FontSettings`).
    public static let textFont = "inkuno.textFont"
    public static let codeFont = "inkuno.codeFont"
    public static let mathFont = "inkuno.mathFont"
}

/// The font choices. Each is stored as a string: empty is the default face, `systemValue` the system face,
/// and anything else a family name.
public enum FontSettings {
    /// The stored value of the system face (SF for text, SF Mono for code).
    public static let systemValue = "system"

    /// Posted when a face changes, after the resolver has been invalidated. Open notes observe it and re-style.
    public static let didChange = Notification.Name("inkuno.fontsDidChange")

    /// The bundled math face: the default choice, and the core's fallback for an empty or unusable family.
    public static let defaultMathFamily = "STIX Two Math"

    /// The math family the core draws with: the stored one, or STIX Two Math when unset. Never reads the
    /// installed families (`mathFontNames()` scans every font face on the device, so it stays off the launch path).
    public static func mathFamily(in defaults: UserDefaults = .standard) -> String {
        let stored = defaults.string(forKey: AppearanceKey.mathFont) ?? ""
        return stored.isEmpty ? defaultMathFamily : stored
    }

    /// Hands the core its math family: at launch, and after a change in Settings. Nothing stored passes "",
    /// which the core reads as STIX Two Math.
    public static func applyMath(in defaults: UserDefaults = .standard) {
        let stored = defaults.string(forKey: AppearanceKey.mathFont) ?? ""
        if stored.isEmpty {
            setMathFont(family: "")
        } else {
            setMathFont(family: stored)
        }
    }

    /// What a face picker shows for `stored`: the stored choice when it is one of `options`, else `fallback`
    /// (an unset choice, or one that is not installed on this device).
    public static func pickerSelection(stored: String, options: [String], fallback: String) -> String {
        options.contains(stored) ? stored : fallback
    }
}

/// The name on revisions and comment bylines, stored with the other appearance prefs.
public enum AuthorName {
    /// The name on revisions and comments: the setting, cleaned by the core (`author_or_unknown`:
    /// control characters become spaces, whitespace runs collapse, the ends are trimmed); "unknown"
    /// when it is empty.
    public static func resolved(in defaults: UserDefaults = .standard) -> String {
        authorOrUnknown(name: defaults.string(forKey: AppearanceKey.authorName) ?? "")
    }
}

public enum ThemePreference: String, CaseIterable, Identifiable {
    case light, dark, system

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .light: return "Light"
        case .dark: return "Dark"
        case .system: return "System"
        }
    }

    /// nil follows the system setting.
    public var colorScheme: ColorScheme? {
        switch self {
        case .light: return .light
        case .dark: return .dark
        case .system: return nil
        }
    }
}

public enum NoteTextSize: Int, CaseIterable, Identifiable {
    case small = 14, medium = 15, standard = 16, comfortable = 17, large = 18

    /// The size of a note when nothing is stored: 17 pt, the iOS body size (the v2.3 iPhone prototype). A stored value
    /// is read as before, whatever its case.
    public static let defaultValue: NoteTextSize = .comfortable

    public var id: Int { rawValue }
    public var points: CGFloat { CGFloat(rawValue) }
    public var title: String { "\(rawValue)" }
}

public enum PageWidth: String, CaseIterable, Identifiable {
    case narrow, normal, wide

    public var id: String { rawValue }

    public var title: String { rawValue.capitalized }

    /// Horizontal document gutter in points.
    public var gutter: CGFloat {
        switch self {
        case .narrow: return InkMetrics.gutterNarrow
        case .normal: return InkMetrics.gutterNormal
        case .wide: return InkMetrics.gutterWide
        }
    }
}
