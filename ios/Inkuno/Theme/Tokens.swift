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

enum InkColor {
    // Surfaces
    static let page = token(\.page)
    static let ground = token(\.ground)
    static let sheet = token(\.sheet)

    // Ink
    static let ink = token(\.ink)
    static let sideInk = token(\.ink, alpha: \.sideInkAlpha)
    static let soft = token(\.soft)
    static let faint = token(\.faint)
    static let icon = token(\.icon)

    // Interaction washes: hover, selected (the pill) and pressed are the ink at their alpha
    static let line = token(\.line)
    static let hover = token(\.ink, alpha: \.hoverAlpha)
    static let selected = token(\.ink, alpha: \.pillAlpha)
    static let pressed = token(\.ink, alpha: \.pressedAlpha)

    // Accent and links
    static let accent = token(\.accent)
    static let selection = token(\.selection, alpha: \.selectionAlpha)
    static let link = token(\.link)
    static let tint = token(\.tint)
    static let highlight = token(\.highlight, alpha: \.highlightAlpha)

    // Code, tables, quotes
    static let codeBackground = token(\.codeBackground)
    static let codeLine = token(\.codeLine)
    static let gutter = token(\.gutter)
    static let gutterNumber = token(\.gutterNumber)
    static let tableHeader = token(\.tableHeader)
    static let tableLine = token(\.tableLine, alpha: \.tableLineAlpha)
    static let chip = token(\.chip)
    static let chipLine = token(\.chipLine)
    static let popover = token(\.popover)
    static let quote = token(\.quote)

    // Controls
    static let segment = token(\.segment)
    static let segmentOn = token(\.segmentOn)
    static let field = token(\.field)

    // Syntax highlighting
    static let syntaxComment = token(\.syntaxComment)
    static let syntaxKeyword = token(\.syntaxKeyword)
    static let syntaxString = token(\.syntaxString)
    static let syntaxNumber = token(\.syntaxNumber)
    static let syntaxType = token(\.syntaxType)
    static let syntaxFunction = token(\.syntaxFunction)

    // Callout alerts
    static let alertNote = token(\.alertNote)
    static let alertTip = token(\.alertTip)
    static let alertImportant = token(\.alertImportant)
    static let alertWarning = token(\.alertWarning)
    static let alertCaution = token(\.alertCaution)

    // Toast
    static let toast = token(\.toast)
    static let toastInk = token(\.toastInk)

    // Diff and pending changes
    static let addWash = token(\.addWash)
    static let addInk = token(\.addInk)
    static let deleteWash = token(\.deleteWash)
    static let deleteInk = token(\.deleteInk)

    // Comments
    static let commentWash = token(\.commentWash, alpha: \.commentWashAlpha)
    static let commentDot = token(\.commentDot)

    // Highlight, scrim, destructive
    static let scrim = token(\.scrim, alpha: \.scrimAlpha)
    static let red = token(\.red)
}

enum InkType {
    // ponytail: Inter and JetBrains Mono are not bundled yet; system fonts stand in
    // (SF and SF Mono). Bundle the fonts when the design is signed off.
    static let largeTitle = Font.system(size: 34, weight: .bold)
    static let sectionHeader = Font.system(size: 13, weight: .semibold)
    static let body = Font.system(size: 16)
    static let rowTitle = Font.system(size: 17)
    static let caption = Font.system(size: 13)
    static let mono = Font.system(size: 16, design: .monospaced)

    /// Section headers are 13pt, uppercase, with .04em tracking.
    static let sectionTracking: CGFloat = 0.52

    /// Markdown heading size for `level` (1 to 6) against a base size.
    /// H1 1.9em/700, H2 1.45em/650, H3 1.15em/600, H4 to H6 1em/600.
    static func heading(_ level: Int, base: CGFloat = 16) -> Font {
        let size = headingSize(level, base: base)
        return .system(size: size, weight: headingWeight(level))
    }

    static func headingSize(_ level: Int, base: CGFloat = 16) -> CGFloat {
        switch level {
        case 1: return base * 1.9
        case 2: return base * 1.45
        case 3: return base * 1.15
        default: return base
        }
    }

    private static func headingWeight(_ level: Int) -> Font.Weight {
        switch level {
        case 1: return .bold
        case 2: return .semibold // 650 in the prototype; closest SwiftUI weight
        default: return .semibold
        }
    }

    /// Body line-height 1.6: CSS line-height turns into extra spacing between lines.
    /// ponytail: approximate. The editor should measure the real line box.
    static func bodyLineSpacing(for size: CGFloat) -> CGFloat {
        size * 0.6
    }
}

enum InkMetrics {
    static let rowMinHeight: CGFloat = 44
    static let rowPaddingH: CGFloat = 14
    static let rowPaddingV: CGFloat = 8

    static let cardMarginH: CGFloat = 16
    static let cardMarginBottom: CGFloat = 12
    static let cardPaddingH: CGFloat = 16
    static let cardPaddingV: CGFloat = 14

    static let gridGap: CGFloat = 12
    static let tileMinHeight: CGFloat = 92
    static let recallWidth: CGFloat = 168
    static let markerIconSize: CGFloat = 17

    /// Document gutter for the page width setting: narrow 30, normal 22, wide 14.
    static let gutterNarrow: CGFloat = 30
    static let gutterNormal: CGFloat = 22
    static let gutterWide: CGFloat = 14
}

enum InkRadius {
    static let card: CGFloat = 16
    static let rowGroup: CGFloat = 12
    static let segment: CGFloat = 9
    static let button: CGFloat = 7
    static let cta: CGFloat = 14
    static let ctaSmall: CGFloat = 10
    static let toast: CGFloat = 12
    static let code: CGFloat = 10
    static let alert: CGFloat = 10
    static let table: CGFloat = 8
    static let field: CGFloat = 10
    static let taskBox: CGFloat = 6
    // pill = 999: use Capsule()
}

enum InkMotion {
    /// Push transition, cubic-bezier(.2,.8,.2,1) over .32s.
    static let push = Animation.timingCurve(0.2, 0.8, 0.2, 1, duration: 0.32)
    static let sheet = Animation.easeOut(duration: 0.275)
    static let popover = Animation.easeOut(duration: 0.18)
    static let toast = Animation.easeOut(duration: 0.2)

    /// Returns nil when Reduce Motion is on, so callers skip the animation.
    static func resolved(_ animation: Animation, reduceMotion: Bool) -> Animation? {
        reduceMotion ? nil : animation
    }
}
