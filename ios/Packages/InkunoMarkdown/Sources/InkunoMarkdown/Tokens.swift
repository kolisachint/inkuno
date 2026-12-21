import InkunoCore
import SwiftUI
import UIKit

// Design tokens from docs/design/prototypes/v3-ios.html (summarised in /tmp/inkuno-ios/spec.md).
// Every colour is a dynamic UIColor-backed Color, so it follows the trait collection, which
// `.preferredColorScheme` sets from the Theme setting.
//
// The colour values are not here. They are the core's `Palette` (crates/inkuno-logic/src/palette.rs),
// the desktop's Dark and Light looks, one record per appearance. This file only wires them to
// the trait collection.

/// Builds an sRGB UIColor from 0xRRGGBB and an alpha.
private func rgb(_ hex: UInt32, _ alpha: Double = 1) -> UIColor {
    UIColor(
        red: CGFloat((hex >> 16) & 0xFF) / 255,
        green: CGFloat((hex >> 8) & 0xFF) / 255,
        blue: CGFloat(hex & 0xFF) / 255,
        alpha: CGFloat(alpha)
    )
}

/// A Color that resolves to `light` or `dark` from the current interface style.
private func dyn(_ light: UIColor, _ dark: UIColor) -> Color {
    Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark ? dark : light
    })
}

private let lightPalette = quietPalette(dark: false)
private let darkPalette = quietPalette(dark: true)

/// A Color whose colour is `hex` of the core's palette, in each appearance, at the alpha `alpha`
/// (1 when there is none).
private func token(_ hex: KeyPath<Palette, UInt32>, alpha: KeyPath<Palette, Double>? = nil) -> Color {
    dyn(
        rgb(lightPalette[keyPath: hex], alpha.map { lightPalette[keyPath: $0] } ?? 1),
        rgb(darkPalette[keyPath: hex], alpha.map { darkPalette[keyPath: $0] } ?? 1)
    )
}

public enum InkColor {
    // Surfaces
    public static let page = token(\.page)
    public static let ground = token(\.ground)
    public static let sheet = token(\.sheet)

    // Ink
    public static let ink = token(\.ink)
    public static let sideInk = token(\.ink, alpha: \.sideInkAlpha)
    public static let soft = token(\.soft)
    public static let faint = token(\.faint)
    public static let icon = token(\.icon)

    // Interaction washes: hover, selected (the pill) and pressed are the ink at their alpha
    public static let line = token(\.line)
    /// The faint hairline of a card, a list, a chip or a divider between rows on Home and Tasks: the v2.3 prototype's
    /// `--line`, the ink at 9 % in both appearances (`rgba(28,31,29,.09)`, `rgba(232,240,234,.09)`). `line` stays the
    /// stronger grey of the quote bar and the editor's rules.
    public static let hairline = dyn(rgb(lightPalette.ink, 0.09), rgb(darkPalette.ink, 0.09))
    /// The border of an open task box in a list: the prototype's `--box`, the ink at 30 % in light and 35 % in dark.
    public static let taskBox = dyn(rgb(lightPalette.ink, 0.30), rgb(darkPalette.ink, 0.35))
    public static let hover = token(\.ink, alpha: \.hoverAlpha)
    public static let selected = token(\.ink, alpha: \.pillAlpha)
    public static let pressed = token(\.ink, alpha: \.pressedAlpha)

    // Accent and links
    public static let accent = token(\.accent)
    /// Text and icons on a filled accent: white in light, deep green on the dark theme's mint.
    public static let onAccent = token(\.onAccent)
    public static let selection = token(\.selection, alpha: \.selectionAlpha)
    public static let link = token(\.link)
    public static let tint = token(\.tint)
    public static let highlight = token(\.highlight, alpha: \.highlightAlpha)

    // Code, tables, quotes
    public static let codeBackground = token(\.codeBackground)
    public static let codeLine = token(\.codeLine)
    public static let gutter = token(\.gutter)
    public static let gutterNumber = token(\.gutterNumber)
    public static let tableHeader = token(\.tableHeader)
    public static let tableLine = token(\.tableLine, alpha: \.tableLineAlpha)
    public static let chip = token(\.chip)
    public static let chipLine = token(\.chipLine)
    public static let popover = token(\.popover)
    public static let quote = token(\.quote)

    // Controls
    public static let segment = token(\.segment)
    public static let segmentOn = token(\.segmentOn)
    public static let field = token(\.field)

    // Syntax highlighting
    public static let syntaxComment = token(\.syntaxComment)
    public static let syntaxKeyword = token(\.syntaxKeyword)
    public static let syntaxString = token(\.syntaxString)
    public static let syntaxNumber = token(\.syntaxNumber)
    public static let syntaxType = token(\.syntaxType)
    public static let syntaxFunction = token(\.syntaxFunction)

    // Callout alerts
    public static let alertNote = token(\.alertNote)
    public static let alertTip = token(\.alertTip)
    public static let alertImportant = token(\.alertImportant)
    public static let alertWarning = token(\.alertWarning)
    public static let alertCaution = token(\.alertCaution)

    // Toast
    public static let toast = token(\.toast)
    public static let toastInk = token(\.toastInk)

    // Diff and pending changes
    public static let addWash = token(\.addWash)
    public static let addInk = token(\.addInk)
    public static let deleteWash = token(\.deleteWash)
    public static let deleteInk = token(\.deleteInk)

    // Comments
    public static let commentWash = token(\.commentWash, alpha: \.commentWashAlpha)
    public static let commentDot = token(\.commentDot)

    // Highlight, scrim, destructive
    public static let scrim = token(\.scrim, alpha: \.scrimAlpha)
    public static let red = token(\.red)
}

/// The two faces the app draws with: prose and code.
public enum InkFontRole: Hashable {
    case text, code

    /// The AppearanceKey the Settings picker for this role stores its choice under.
    public var storageKey: String {
        switch self {
        case .text: return AppearanceKey.textFont
        case .code: return AppearanceKey.codeFont
        }
    }

    /// The bundled family this role draws with by default.
    public var bundledFamily: String {
        switch self {
        case .text: return "Inter"
        case .code: return "JetBrains Mono"
        }
    }
}

/// Chooses the family each role draws with, per role, from the families the device has.
/// Text: the user's choice (Settings), then the bundled Inter, then the system face.
/// Code: the user's choice, then the bundled JetBrains Mono, then the system monospaced face.
/// A nil family means the system face. The choice is stored under `InkFontRole.storageKey`: empty is the
/// default, `FontSettings.systemValue` is the system face, anything else is a family name.
public final class InkFontResolver {
    /// The process-wide resolver, checking the families UIKit knows (system and bundled, the latter
    /// registered through `UIAppFonts`), and reading the choices from the standard defaults.
    public static let shared = InkFontResolver(isAvailable: { UIFont.familyNames.contains($0) })

    /// The families tried for `role`, in order. The user's `preferred` choice comes first when set; the
    /// system choice has no families, so it resolves to the system face.
    public static func candidates(for role: InkFontRole, preferred: String = "") -> [String] {
        if preferred == FontSettings.systemValue { return [] }
        let bundled = role.bundledFamily
        if preferred.isEmpty || preferred == bundled { return [bundled] }
        return [preferred, bundled]
    }

    /// The first candidate `isAvailable` accepts, or nil when none is.
    public static func choose(_ candidates: [String], isAvailable: (String) -> Bool) -> String? {
        candidates.first(where: isAvailable)
    }

    /// The PostScript name of the bundled or system face for `family`, `weight` and `italic`, or nil for a
    /// family this maps no faces for. Hiragino Sans ships W3 and W6 regularly: semibold and heavier take W6.
    /// Inter is bundled for every weight in roman and italic (Regular, Medium, SemiBold and Bold); JetBrains
    /// Mono for Regular and Bold in both styles. A weight with no bundled face of its own takes the nearest.
    public static func postScriptName(family: String, weight: UIFont.Weight, italic: Bool) -> String? {
        let isBold = weight.rawValue >= UIFont.Weight.semibold.rawValue
        switch family {
        case "Hiragino Sans":
            return isBold ? "HiraginoSans-W6" : "HiraginoSans-W3"
        case "Inter":
            let style = weightSuffix(weight, bold: "Bold", semibold: "SemiBold", medium: "Medium", regular: "Regular")
            if italic {
                return style == "Regular" ? "Inter-Italic" : "Inter-\(style)Italic"
            }
            return "Inter-" + style
        case "JetBrains Mono":
            if italic {
                return isBold ? "JetBrainsMono-BoldItalic" : "JetBrainsMono-Italic"
            }
            return isBold ? "JetBrainsMono-Bold" : "JetBrainsMono-Regular"
        default:
            return nil
        }
    }

    private static func weightSuffix(_ weight: UIFont.Weight, bold: String, semibold: String,
                                     medium: String, regular: String) -> String {
        if weight.rawValue >= UIFont.Weight.bold.rawValue { return bold }
        if weight.rawValue >= UIFont.Weight.semibold.rawValue { return semibold }
        if weight.rawValue >= UIFont.Weight.medium.rawValue { return medium }
        return regular
    }

    private let isAvailable: (String) -> Bool
    /// The stored Settings choice for a role ("" when unset).
    private let preference: (InkFontRole) -> String
    /// The choice per role, with the stored choice it was made from. A changed choice is looked up again;
    /// `invalidate` drops them all. The inner optional is the system face (a nil family), cached like a family.
    private var chosen: [InkFontRole: (preferred: String, family: String?)] = [:]

    public init(isAvailable: @escaping (String) -> Bool,
         preference: @escaping (InkFontRole) -> String = { UserDefaults.standard.string(forKey: $0.storageKey) ?? "" }) {
        self.isAvailable = isAvailable
        self.preference = preference
    }

    /// The family `role` draws with, or nil for the system face. The availability check runs once per role
    /// and choice.
    public func family(for role: InkFontRole) -> String? {
        let preferred = preference(role)
        if let cached = chosen[role], cached.preferred == preferred { return cached.family }
        let pick = Self.choose(Self.candidates(for: role, preferred: preferred), isAvailable: isAvailable)
        chosen[role] = (preferred, pick)
        return pick
    }

    /// Forgets the cached choices, so the next lookup reads the Settings again. Called when a face changes.
    public func invalidate() {
        chosen.removeAll()
    }
}

/// UIFonts for the two roles. Sizes are passed as given: callers scale them for Dynamic Type
/// (`InkType.scaledSize` for the editor, `InkType.scaled` for SwiftUI).
public enum InkFont {
    /// The PostScript name of the bundled Source Serif 4 SemiBold (`crates/inkuno-ui/assets/fonts`, listed in
    /// `ios/project.yml` and `UIAppFonts`). The serif face is only ever drawn semibold, for the H1 and H2 titles.
    public static let serifFace = "SourceSerif4-Semibold"

    /// The serif face at `size` points: the bundled Source Serif 4 SemiBold, else the system serif design, else the
    /// system semibold. Sizes are passed as given, as for `ui`.
    public static func serif(size: CGFloat) -> UIFont {
        if let font = UIFont(name: serifFace, size: size) {
            return font
        }
        let base = UIFont.systemFont(ofSize: size, weight: .semibold)
        guard let descriptor = base.fontDescriptor.withDesign(.serif) else { return base }
        return UIFont(descriptor: descriptor, size: size)
    }

    public static func ui(_ role: InkFontRole, size: CGFloat, weight: UIFont.Weight = .regular, italic: Bool = false) -> UIFont {
        guard let family = InkFontResolver.shared.family(for: role) else {
            let base = role == .code
                ? UIFont.monospacedSystemFont(ofSize: size, weight: weight)
                : UIFont.systemFont(ofSize: size, weight: weight)
            return italic ? italicized(base) : base
        }
        if let name = InkFontResolver.postScriptName(family: family, weight: weight, italic: italic),
           let font = UIFont(name: name, size: size) {
            return font
        }
        let traits: [UIFontDescriptor.TraitKey: Any] = [.weight: weight.rawValue]
        let descriptor = UIFontDescriptor(fontAttributes: [.family: family, .traits: traits])
        let font = UIFont(descriptor: descriptor, size: size)
        return italic ? italicized(font) : font
    }

    public static func italicized(_ font: UIFont) -> UIFont {
        let traits = font.fontDescriptor.symbolicTraits.union(.traitItalic)
        guard let descriptor = font.fontDescriptor.withSymbolicTraits(traits) else { return font }
        return UIFont(descriptor: descriptor, size: font.pointSize)
    }
}

public enum InkType {
    // Fonts: the resolved family (see `InkFontResolver`) at each size, relative to a system text style, so
    // Dynamic Type scales them. The system face is the fallback. Computed, not stored: a face chosen in
    // Settings is read again the next time a view builds its font.
    public static var largeTitle: Font { scaled(34, weight: .bold, style: .largeTitle) }
    public static var sectionHeader: Font { scaled(13, weight: .semibold, style: .footnote) }
    public static var body: Font { scaled(16, style: .callout) }
    public static var rowTitle: Font { scaled(17, style: .body) }
    public static var caption: Font { scaled(13, style: .footnote) }
    public static var mono: Font { scaled(16, role: .code, style: .callout) }

    /// A font of `size` points for SwiftUI that scales with Dynamic Type. The resolved family's face is
    /// `Font.custom` relative to `style`; with the system face it is the system text style of that size.
    public static func scaled(_ size: CGFloat, weight: Font.Weight = .regular, role: InkFontRole = .text,
                       style: Font.TextStyle? = nil) -> Font {
        let textStyle = style ?? nearestTextStyle(size)
        if InkFontResolver.shared.family(for: role) != nil {
            let face = InkFont.ui(role, size: size, weight: uiWeight(weight)).fontName
            if !face.hasPrefix(".") {
                return Font.custom(face, size: size, relativeTo: textStyle)
            }
        }
        let design: Font.Design? = role == .code ? .monospaced : nil
        return Font.system(textStyle, design: design, weight: weight)
    }

    /// A base point size scaled for the content size category in `traits`, on the body curve as UIKit text
    /// scales. The note editor scales its text size with it before styling.
    public static func scaledSize(_ points: CGFloat, compatibleWith traits: UITraitCollection? = nil) -> CGFloat {
        UIFontMetrics(forTextStyle: .body).scaledValue(for: points, compatibleWith: traits)
    }

    /// The system text style whose default size is nearest `size`, for a font given no style.
    private static func nearestTextStyle(_ size: CGFloat) -> Font.TextStyle {
        if size < 12 { return .caption2 }
        if size < 13 { return .caption }
        if size < 14 { return .footnote }
        if size < 15.5 { return .subheadline }
        if size < 16.5 { return .callout }
        if size < 18 { return .body }
        if size < 21 { return .title3 }
        if size < 23 { return .title2 }
        if size < 29 { return .title }
        return .largeTitle
    }

    private static func uiWeight(_ weight: Font.Weight) -> UIFont.Weight {
        if weight == .ultraLight { return .ultraLight }
        if weight == .thin { return .thin }
        if weight == .light { return .light }
        if weight == .medium { return .medium }
        if weight == .semibold { return .semibold }
        if weight == .bold { return .bold }
        if weight == .heavy { return .heavy }
        if weight == .black { return .black }
        return .regular
    }

    /// Section headers are 13pt, uppercase, with .04em tracking.
    public static let sectionTracking: CGFloat = 0.52

    // The note editor's type scale: the owner-approved v2.3 scale, shared with the desktop (`crates/inkuno/src/views/editor/layout.rs`).
    // Sizes and line heights are for a reference body of `bodyPoints` (16); a note at text size `t` scales them by
    // `t / bodyPoints`. The iPhone's default note text is 17 pt (`NoteTextSize.defaultValue`), so its tokens are 17/16 of these.

    /// The body size the tokens are drawn for, in points: the reference body of the type scale.
    public static let bodyPoints: CGFloat = 16
    /// The body line height at `bodyPoints`: 1.68 on 16, rounded to 27.
    public static let bodyLine: CGFloat = 27
    /// Heading sizes at `bodyPoints`, H1 to H6. H1 and H2 are Source Serif 4 SemiBold; H3 to H6 are Inter SemiBold.
    public static let headingPoints: [CGFloat] = [32, 23, 18, 16, 15, 15]
    /// Heading line heights as a multiple of their size, H1 to H6. H1 is 1.2 and H2 1.3 (the scale); H3 to H6 keep the
    /// leading the editor had, as the scale does not set one.
    public static let headingLeading: [CGFloat] = [1.2, 1.3, 1.3, 1.35, 1.35, 1.35]
    /// Heading letter-spacing in em, H1 to H6: H1 -0.02em, H2 -0.01em, the rest none. The styler applies it as a kern of
    /// `size * em` on the heading's line.
    public static let headingTracking: [CGFloat] = [-0.02, -0.01, 0, 0, 0, 0]
    /// The room above a heading at `bodyPoints`, H1 to H6: the desktop's title pads (`layout.rs`, the `pad` of each
    /// `Kind::Heading`, v2's `.b.k-h`, `.n1`, `.n3`).
    public static let headingRoom: [CGFloat] = [6, 22, 16, 16, 16, 16]
    /// Code blocks: size and line at `bodyPoints` (14 on 22).
    public static let codePoints: CGFloat = 14
    /// Inline code (in body text, a heading or a table cell): JetBrains Mono at this share of its line's size, so it sits
    /// at Inter's size beside it (the prototype's `code.ic`, 0.86 em). The desktop's JetBrains Mono Inline is the same scale.
    public static let inlineCodeScale: CGFloat = 0.86
    public static let codeLine: CGFloat = 22
    /// Table cells: size and line at `bodyPoints` (15 on 22), in the text face.
    public static let tablePoints: CGFloat = 15
    public static let tableLine: CGFloat = 22
    /// Front matter: size and line at `bodyPoints` (14 on 22).
    public static let metaPoints: CGFloat = 14
    public static let metaLine: CGFloat = 22
    /// The gap above each body block at `bodyPoints` (the desktop's `BLOCK_GAP`, `editor/mod.rs`).
    public static let blockGap: CGFloat = 9
    /// The gap above the line after a table at `bodyPoints` (desktop `TABLE_GAP`, `editor/table.rs`, not scaled there).
    public static let tableGap: CGFloat = 18

    /// Markdown heading size for `level` (1 to 6) for a note whose body is `base` points: the type scale's token
    /// (32, 23, 18, 16, 15, 15 at `bodyPoints`) scaled by `base / bodyPoints`.
    public static func headingSize(_ level: Int, base: CGFloat = InkType.bodyPoints) -> CGFloat {
        headingPoints[min(max(level, 1), 6) - 1] * base / bodyPoints
    }

    /// Whether a heading of `level` is set in the serif face (H1 and H2). H3 to H6 are Inter.
    public static func isSerifHeading(_ level: Int) -> Bool {
        min(max(level, 1), 6) <= 2
    }

    /// Markdown heading in SwiftUI at `base` points (the reference body size by default). H1 and H2 are the bundled
    /// serif, SemiBold; H3 to H6 are Inter SemiBold. The letter-spacing is not applied here (the editor applies it).
    public static func heading(_ level: Int, base: CGFloat = InkType.bodyPoints) -> Font {
        let size = headingSize(level, base: base)
        if isSerifHeading(level) {
            return serif(size, style: nearestTextStyle(size))
        }
        return scaled(size, weight: .semibold)
    }

    /// The serif face at `size` for SwiftUI, scaled with Dynamic Type relative to `style` when the bundled face is
    /// there; else the system serif of that text style.
    public static func serif(_ size: CGFloat, style: Font.TextStyle? = nil) -> Font {
        let textStyle = style ?? nearestTextStyle(size)
        if UIFont(name: InkFont.serifFace, size: size) != nil {
            return Font.custom(InkFont.serifFace, size: size, relativeTo: textStyle)
        }
        return Font.system(textStyle, design: .serif, weight: .semibold)
    }
}

public enum InkMetrics {
    /// The room from the safe-area top to a page's header row (the big title of a tab root, an open note's first
    /// line): one shared top spacing for Home, Notes, Tasks and the note editor.
    public static let pageTopSpacing: CGFloat = 16
    /// The room from a page's title block down to its first content: the same 16 pt on every tab root.
    public static let headerContentSpacing: CGFloat = 16

    public static let rowMinHeight: CGFloat = 44
    /// A row of the Notes tab's tree (and the palette's note rows): tighter than `rowMinHeight` so more of the vault
    /// fits at a glance.
    public static let treeRowMinHeight: CGFloat = 36
    /// The top and bottom list row insets of a tree row (the list's own room around a row is much larger).
    public static let treeRowInsetV: CGFloat = 4
    public static let rowPaddingH: CGFloat = 14
    public static let rowPaddingV: CGFloat = 8

    public static let cardMarginH: CGFloat = 16
    /// The side margin of Home's and Tasks' cards and lists in the v2.3 prototype (`margin: 0 20px`).
    public static let listMarginH: CGFloat = 20
    /// The room under a list or a card of Home and Tasks before the next section (`margin-bottom: 28px`).
    public static let listGap: CGFloat = 28
    public static let cardMarginBottom: CGFloat = 12
    public static let cardPaddingH: CGFloat = 16
    public static let cardPaddingV: CGFloat = 14

    public static let gridGap: CGFloat = 12
    public static let tileMinHeight: CGFloat = 92
    public static let recallWidth: CGFloat = 168
    public static let markerIconSize: CGFloat = 17

    /// Document gutter for the page width setting: narrow 30, normal 22, wide 14.
    public static let gutterNarrow: CGFloat = 30
    public static let gutterNormal: CGFloat = 22
    public static let gutterWide: CGFloat = 14
}

public enum InkRadius {
    public static let card: CGFloat = 16
    public static let rowGroup: CGFloat = 12
    public static let segment: CGFloat = 9
    public static let button: CGFloat = 7
    public static let cta: CGFloat = 14
    public static let ctaSmall: CGFloat = 10
    public static let toast: CGFloat = 12
    public static let code: CGFloat = 10
    public static let alert: CGFloat = 10
    public static let table: CGFloat = 8
    public static let field: CGFloat = 10
    public static let taskBox: CGFloat = 6
    /// Home's daily note card (the prototype's `.today`).
    public static let today: CGFloat = 18
    /// A list of rows on Home and Tasks: the due tasks, the recent notes (`.tlist`, `.nlist`).
    public static let list: CGFloat = 16
    /// The filter field of Tasks (`.fbox`).
    public static let filter: CGFloat = 13
    /// A task's box in a list: a 20 pt rounded square (`.lead.box`).
    public static let listTaskBox: CGFloat = 7
    // pill = 999: use Capsule()
}

public enum InkMotion {
    /// Push transition, cubic-bezier(.2,.8,.2,1) over .32s.
    public static let push = Animation.timingCurve(0.2, 0.8, 0.2, 1, duration: 0.32)
    public static let sheet = Animation.easeOut(duration: 0.275)
    public static let popover = Animation.easeOut(duration: 0.18)
    public static let toast = Animation.easeOut(duration: 0.2)

    /// Returns nil when Reduce Motion is on, so callers skip the animation.
    public static func resolved(_ animation: Animation, reduceMotion: Bool) -> Animation? {
        reduceMotion ? nil : animation
    }
}
