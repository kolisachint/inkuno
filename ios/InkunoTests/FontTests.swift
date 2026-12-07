import UIKit
import XCTest
@testable import Inkuno

/// The font chain (`InkFontResolver`) with an injected availability check, and the editor's Dynamic Type scaling.
final class FontTests: XCTestCase {

    // MARK: Fallback order

    func testTextPrefersHiraginoThenInterThenSystem() {
        let all: (String) -> Bool = { _ in true }
        XCTAssertEqual(InkFontResolver.choose(InkFontResolver.candidates(for: .text), isAvailable: all), "Hiragino Sans")

        let noHiragino: (String) -> Bool = { $0 == "Inter" }
        XCTAssertEqual(InkFontResolver.choose(InkFontResolver.candidates(for: .text), isAvailable: noHiragino), "Inter")

        let neither: (String) -> Bool = { _ in false }
        XCTAssertNil(InkFontResolver.choose(InkFontResolver.candidates(for: .text), isAvailable: neither))
    }

    func testCodeUsesPlemolOnlyWhenPresentThenJetBrainsThenSystem() {
        let all: (String) -> Bool = { _ in true }
        XCTAssertEqual(InkFontResolver.choose(InkFontResolver.candidates(for: .code), isAvailable: all), "PlemolJP Console NF")

        let noPlemol: (String) -> Bool = { $0 == "JetBrains Mono" }
        XCTAssertEqual(InkFontResolver.choose(InkFontResolver.candidates(for: .code), isAvailable: noPlemol), "JetBrains Mono")

        let neither: (String) -> Bool = { _ in false }
        XCTAssertNil(InkFontResolver.choose(InkFontResolver.candidates(for: .code), isAvailable: neither))
    }

    func testResolverChecksAvailabilityOncePerRole() {
        var checks = 0
        let resolver = InkFontResolver(isAvailable: { name in
            checks += 1
            return name == "Inter"
        })
        XCTAssertEqual(resolver.family(for: .text), "Inter")
        let afterFirst = checks
        XCTAssertEqual(resolver.family(for: .text), "Inter")
        XCTAssertEqual(checks, afterFirst, "a second lookup reads the cached choice")
    }

    func testResolverCachesTheSystemChoiceToo() {
        var checks = 0
        let resolver = InkFontResolver(isAvailable: { _ in
            checks += 1
            return false
        })
        XCTAssertNil(resolver.family(for: .code))
        let afterFirst = checks
        XCTAssertNil(resolver.family(for: .code))
        XCTAssertEqual(checks, afterFirst)
    }

    // MARK: Weights

    func testHiraginoMapsRegularToW3AndSemiboldAndBoldToW6() {
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Hiragino Sans", weight: .regular, italic: false), "HiraginoSans-W3")
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Hiragino Sans", weight: .semibold, italic: false), "HiraginoSans-W6")
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Hiragino Sans", weight: .bold, italic: false), "HiraginoSans-W6")
    }

    func testInterMapsEachBundledWeightAndItalic() {
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Inter", weight: .regular, italic: false), "Inter-Regular")
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Inter", weight: .medium, italic: false), "Inter-Medium")
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Inter", weight: .semibold, italic: false), "Inter-SemiBold")
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Inter", weight: .bold, italic: false), "Inter-Bold")
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Inter", weight: .regular, italic: true), "Inter-Italic")
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Inter", weight: .bold, italic: true), "Inter-BoldItalic")
    }

    func testUnknownFamilyHasNoPostScriptName() {
        XCTAssertNil(InkFontResolver.postScriptName(family: "Not A Font", weight: .regular, italic: false))
    }

    // MARK: Dynamic Type

    func testLargerContentSizeCategoryGrowsTheEditorBodyFont() {
        let base = InkFont.ui(.text, size: 16)
        let metrics = UIFontMetrics(forTextStyle: .body)
        let standard = metrics.scaledFont(
            for: base, compatibleWith: UITraitCollection(preferredContentSizeCategory: .large))
        let large = metrics.scaledFont(
            for: base, compatibleWith: UITraitCollection(preferredContentSizeCategory: .accessibilityLarge))
        XCTAssertGreaterThan(large.pointSize, standard.pointSize)
    }

    func testEditorTextSizeScalesWithTheContentSizeCategory() {
        let standard = InkType.scaledSize(16, compatibleWith: UITraitCollection(preferredContentSizeCategory: .large))
        let large = InkType.scaledSize(16, compatibleWith: UITraitCollection(preferredContentSizeCategory: .accessibilityLarge))
        XCTAssertEqual(standard, 16, accuracy: 0.01)
        XCTAssertGreaterThan(large, standard)
    }
}
