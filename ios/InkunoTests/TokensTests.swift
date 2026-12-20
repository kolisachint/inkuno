import SwiftUI
import UIKit
import XCTest
@testable import Inkuno
import InkunoCore
import InkunoMarkdown

final class TokensTests: XCTestCase {
    private let light = UITraitCollection(userInterfaceStyle: .light)
    private let dark = UITraitCollection(userInterfaceStyle: .dark)
    /// The core's colours for each appearance (crates/inkuno-logic/src/palette.rs).
    private let lightPalette = quietPalette(dark: false)
    private let darkPalette = quietPalette(dark: true)

    /// Resolves a token to sRGB components for a trait collection.
    private func components(_ color: Color, _ traits: UITraitCollection) -> (r: Double, g: Double, b: Double, a: Double) {
        let resolved = UIColor(color).resolvedColor(with: traits)
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        resolved.getRed(&r, green: &g, blue: &b, alpha: &a)
        return (Double(r) * 255, Double(g) * 255, Double(b) * 255, Double(a))
    }

    private func assertHex(_ color: Color, _ traits: UITraitCollection, _ hex: UInt32, alpha: Double = 1,
                           file: StaticString = #filePath, line: UInt = #line) {
        let c = components(color, traits)
        XCTAssertEqual(c.r.rounded(), Double((hex >> 16) & 0xFF), file: file, line: line)
        XCTAssertEqual(c.g.rounded(), Double((hex >> 8) & 0xFF), file: file, line: line)
        XCTAssertEqual(c.b.rounded(), Double(hex & 0xFF), file: file, line: line)
        XCTAssertEqual(c.a, alpha, accuracy: 0.005, file: file, line: line)
    }

    func testSurfacesResolvePerAppearance() {
        assertHex(InkColor.page, light, lightPalette.page)
        assertHex(InkColor.page, dark, darkPalette.page)
        assertHex(InkColor.ground, light, lightPalette.ground)
        assertHex(InkColor.ground, dark, darkPalette.ground)
        assertHex(InkColor.sheet, light, lightPalette.sheet)
        assertHex(InkColor.sheet, dark, darkPalette.sheet)
    }

    func testInkAndAccentResolvePerAppearance() {
        assertHex(InkColor.ink, light, lightPalette.ink)
        assertHex(InkColor.ink, dark, darkPalette.ink)
        assertHex(InkColor.accent, light, lightPalette.accent)
        assertHex(InkColor.accent, dark, darkPalette.accent)
        assertHex(InkColor.onAccent, light, lightPalette.onAccent)
        assertHex(InkColor.onAccent, dark, darkPalette.onAccent)
        assertHex(InkColor.link, dark, darkPalette.link)
    }

    func testTranslucentWashesKeepTheirAlpha() {
        assertHex(InkColor.hover, light, lightPalette.ink, alpha: lightPalette.hoverAlpha)
        assertHex(InkColor.hover, dark, darkPalette.ink, alpha: darkPalette.hoverAlpha)
        assertHex(InkColor.selected, dark, darkPalette.ink, alpha: darkPalette.pillAlpha)
        assertHex(InkColor.pressed, light, lightPalette.ink, alpha: lightPalette.pressedAlpha)
        assertHex(InkColor.selection, light, lightPalette.selection, alpha: lightPalette.selectionAlpha)
        assertHex(InkColor.selection, dark, darkPalette.selection, alpha: darkPalette.selectionAlpha)
        assertHex(InkColor.scrim, dark, darkPalette.scrim, alpha: darkPalette.scrimAlpha)
        assertHex(InkColor.addWash, light, lightPalette.addWash)
        assertHex(InkColor.deleteInk, dark, darkPalette.deleteInk)
    }

    func testDesktopValuesAreTheSourceOfTruth() {
        // Values the iPhone used to hold itself; the core now gives the desktop's.
        assertHex(InkColor.codeLine, dark, darkPalette.codeLine)
        assertHex(InkColor.gutterNumber, dark, darkPalette.gutterNumber)
        assertHex(InkColor.quote, dark, darkPalette.quote)
        assertHex(InkColor.faint, dark, darkPalette.faint)
        assertHex(InkColor.codeBackground, dark, darkPalette.codeBackground)
        assertHex(InkColor.chipLine, dark, darkPalette.chipLine)
        assertHex(InkColor.tableLine, dark, darkPalette.tableLine, alpha: darkPalette.tableLineAlpha)
        assertHex(InkColor.syntaxComment, light, lightPalette.syntaxComment)
    }

    func testEveryTokenFollowsTheCoreForBothAppearances() {
        assertHex(InkColor.commentWash, light, lightPalette.commentWash, alpha: lightPalette.commentWashAlpha)
        assertHex(InkColor.commentWash, dark, darkPalette.commentWash, alpha: darkPalette.commentWashAlpha)
        assertHex(InkColor.commentDot, dark, darkPalette.commentDot)
        assertHex(InkColor.red, light, lightPalette.red)
        assertHex(InkColor.alertCaution, dark, darkPalette.alertCaution)
        assertHex(InkColor.syntaxFunction, light, lightPalette.syntaxFunction)
        assertHex(InkColor.toast, dark, darkPalette.toast)
        assertHex(InkColor.toastInk, light, lightPalette.toastInk)
        assertHex(InkColor.field, light, lightPalette.field)
        assertHex(InkColor.segmentOn, dark, darkPalette.segmentOn)
        assertHex(InkColor.sideInk, dark, darkPalette.ink, alpha: darkPalette.sideInkAlpha)
    }

    func testThemePreferenceMapsToColorScheme() {
        XCTAssertEqual(ThemePreference.light.colorScheme, .light)
        XCTAssertEqual(ThemePreference.dark.colorScheme, .dark)
        XCTAssertNil(ThemePreference.system.colorScheme)
    }

    func testTypeScaleIsTheV23Tokens() {
        // The v2.3 type scale: sizes at a 16 point reference body, scaled by the note's text size over 16.
        XCTAssertEqual(InkType.bodyPoints, 16)
        XCTAssertEqual(InkType.bodyLine, 27)
        XCTAssertEqual(InkType.headingSize(1, base: 16), 32, accuracy: 0.001)
        XCTAssertEqual(InkType.headingSize(2, base: 16), 23, accuracy: 0.001)
        XCTAssertEqual(InkType.headingSize(3, base: 16), 18, accuracy: 0.001)
        XCTAssertEqual(InkType.headingSize(4, base: 16), 16, accuracy: 0.001)
        XCTAssertEqual(InkType.headingSize(1, base: 17), 32 * 17 / 16, accuracy: 0.001)
        XCTAssertEqual(InkType.headingTracking, [-0.02, -0.01, 0, 0, 0, 0])
        XCTAssertTrue(InkType.isSerifHeading(1) && InkType.isSerifHeading(2))
        XCTAssertFalse(InkType.isSerifHeading(3))
        XCTAssertEqual([InkType.codePoints, InkType.codeLine, InkType.tablePoints, InkType.tableLine], [14, 22, 15, 22])
        XCTAssertEqual(InkType.metaPoints, 14)
        XCTAssertEqual(NoteTextSize.defaultValue, .comfortable, "the iOS default note text, 17 points")
        XCTAssertEqual(NoteTextSize.allCases.map { $0.points }, [14, 15, 16, 17, 18])
        XCTAssertEqual(PageWidth.allCases.map { $0.gutter }, [30, 22, 14])
    }

    func testMetricsAndRadiiFromSpec() {
        XCTAssertEqual(InkMetrics.pageTopSpacing, 16)
        XCTAssertEqual(InkMetrics.headerContentSpacing, 16)
        XCTAssertEqual(InkMetrics.rowMinHeight, 44)
        XCTAssertEqual(InkMetrics.gridGap, 12)
        XCTAssertEqual(InkRadius.card, 16)
        XCTAssertEqual(InkRadius.rowGroup, 12)
        XCTAssertEqual(InkRadius.cta, 14)
    }

    func testMotionIsSkippedUnderReduceMotion() {
        XCTAssertNil(InkMotion.resolved(InkMotion.push, reduceMotion: true))
        XCTAssertNotNil(InkMotion.resolved(InkMotion.push, reduceMotion: false))
    }
}
