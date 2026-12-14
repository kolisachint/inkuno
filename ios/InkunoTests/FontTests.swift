import UIKit
import XCTest
@testable import Inkuno
import InkunoMarkdown

/// The font chain (`InkFontResolver`) with an injected availability check, and the editor's Dynamic Type scaling.
final class FontTests: XCTestCase {

    // MARK: Fallback order

    func testTextIsInterThenSystemUnlessChosen() {
        let all: (String) -> Bool = { _ in true }
        XCTAssertEqual(InkFontResolver.candidates(for: .text), ["Inter"])
        XCTAssertEqual(InkFontResolver.choose(InkFontResolver.candidates(for: .text), isAvailable: all), "Inter")

        let neither: (String) -> Bool = { _ in false }
        XCTAssertNil(InkFontResolver.choose(InkFontResolver.candidates(for: .text), isAvailable: neither))
    }

    func testChosenTextFaceComesFirstThenInter() {
        XCTAssertEqual(InkFontResolver.candidates(for: .text, preferred: "Hiragino Sans"), ["Hiragino Sans", "Inter"])
        XCTAssertEqual(InkFontResolver.candidates(for: .text, preferred: "Inter"), ["Inter"])
        XCTAssertEqual(InkFontResolver.candidates(for: .text, preferred: "system"), [], "the system choice has no families")

        let all: (String) -> Bool = { _ in true }
        XCTAssertEqual(InkFontResolver.choose(InkFontResolver.candidates(for: .text, preferred: "Hiragino Sans"), isAvailable: all), "Hiragino Sans")
        let noHiragino: (String) -> Bool = { $0 == "Inter" }
        XCTAssertEqual(InkFontResolver.choose(InkFontResolver.candidates(for: .text, preferred: "Hiragino Sans"), isAvailable: noHiragino), "Inter")
    }

    func testCodeIsJetBrainsThenSystemUnlessChosen() {
        let all: (String) -> Bool = { _ in true }
        XCTAssertEqual(InkFontResolver.candidates(for: .code), ["JetBrains Mono"])
        XCTAssertEqual(InkFontResolver.choose(InkFontResolver.candidates(for: .code), isAvailable: all), "JetBrains Mono")

        let neither: (String) -> Bool = { _ in false }
        XCTAssertNil(InkFontResolver.choose(InkFontResolver.candidates(for: .code), isAvailable: neither))
    }

    func testChosenCodeFaceComesFirstThenJetBrains() {
        XCTAssertEqual(InkFontResolver.candidates(for: .code, preferred: "PlemolJP Console NF"), ["PlemolJP Console NF", "JetBrains Mono"])
        XCTAssertEqual(InkFontResolver.candidates(for: .code, preferred: "system"), [], "the system mono choice has no families")

        let all: (String) -> Bool = { _ in true }
        XCTAssertEqual(InkFontResolver.choose(InkFontResolver.candidates(for: .code, preferred: "PlemolJP Console NF"), isAvailable: all), "PlemolJP Console NF")
        // A chosen face that is not installed falls back to the bundled one.
        let noPlemol: (String) -> Bool = { $0 == "JetBrains Mono" }
        XCTAssertEqual(InkFontResolver.choose(InkFontResolver.candidates(for: .code, preferred: "PlemolJP Console NF"), isAvailable: noPlemol), "JetBrains Mono")
    }

    func testResolverReadsTheStoredChoicePerRole() {
        let resolver = InkFontResolver(
            isAvailable: { _ in true },
            preference: { $0 == .text ? "Hiragino Sans" : "system" })
        XCTAssertEqual(resolver.family(for: .text), "Hiragino Sans")
        XCTAssertNil(resolver.family(for: .code))
    }

    func testResolverFollowsAChangedChoice() {
        var stored = "Inter"
        let resolver = InkFontResolver(isAvailable: { _ in true }, preference: { _ in stored })
        XCTAssertEqual(resolver.family(for: .text), "Inter")
        stored = "Hiragino Sans"
        XCTAssertEqual(resolver.family(for: .text), "Hiragino Sans", "a changed choice is looked up again")
        stored = "system"
        resolver.invalidate()
        XCTAssertNil(resolver.family(for: .text))
    }

    func testResolverChecksAvailabilityOncePerRole() {
        var checks = 0
        let resolver = InkFontResolver(
            isAvailable: { name in
                checks += 1
                return name == "Inter"
            },
            preference: { _ in "" })
        XCTAssertEqual(resolver.family(for: .text), "Inter")
        let afterFirst = checks
        XCTAssertEqual(resolver.family(for: .text), "Inter")
        XCTAssertEqual(checks, afterFirst, "a second lookup reads the cached choice")
    }

    func testResolverCachesTheSystemChoiceToo() {
        var checks = 0
        let resolver = InkFontResolver(
            isAvailable: { _ in
                checks += 1
                return false
            },
            preference: { _ in "" })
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

    func testInterMediumAndSemiboldItalicsHaveTheirOwnFaces() {
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Inter", weight: .medium, italic: true), "Inter-MediumItalic")
        XCTAssertEqual(InkFontResolver.postScriptName(family: "Inter", weight: .semibold, italic: true), "Inter-SemiBoldItalic")
    }

    func testBundledFacesResolveToFonts() {
        for name in ["Inter-Regular", "Inter-Medium", "Inter-SemiBold", "Inter-Bold", "Inter-Italic",
                     "Inter-MediumItalic", "Inter-SemiBoldItalic", "Inter-BoldItalic",
                     "JetBrainsMono-Regular", "JetBrainsMono-Bold", "JetBrainsMono-Italic", "JetBrainsMono-BoldItalic"] {
            XCTAssertNotNil(UIFont(name: name, size: 12), "\(name) is bundled")
        }
    }

    func testUnknownFamilyHasNoPostScriptName() {
        XCTAssertNil(InkFontResolver.postScriptName(family: "Not A Font", weight: .regular, italic: false))
    }

    // MARK: Math and pickers

    /// A fresh defaults suite per test, so the standard defaults are never touched.
    private func emptyDefaults() -> UserDefaults {
        let suite = "FontTests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defaults.removePersistentDomain(forName: suite)
        return defaults
    }

    func testMathFamilyIsSTIXWhenNothingIsStored() {
        // No installed-family list is consulted: this must not need `mathFontNames()`.
        XCTAssertEqual(FontSettings.mathFamily(in: emptyDefaults()), "STIX Two Math")
        XCTAssertEqual(FontSettings.mathFamily(in: emptyDefaults()), FontSettings.defaultMathFamily)
    }

    func testMathFamilyReturnsTheStoredChoice() {
        let defaults = emptyDefaults()
        defaults.set("Example Math", forKey: AppearanceKey.mathFont)
        XCTAssertEqual(FontSettings.mathFamily(in: defaults), "Example Math")
    }

    func testPickerShowsTheStoredChoiceWhenItIsAnOption() {
        XCTAssertEqual(
            FontSettings.pickerSelection(stored: "PlemolJP Console NF", options: ["JetBrains Mono", "PlemolJP Console NF"], fallback: "JetBrains Mono"),
            "PlemolJP Console NF")
    }

    func testPickerFallsBackWhenTheStoredFaceIsNotInstalled() {
        // PlemolJP stored but uninstalled: the picker shows the default, not a tag it cannot select.
        XCTAssertEqual(
            FontSettings.pickerSelection(stored: "PlemolJP Console NF", options: ["JetBrains Mono", "system"], fallback: "JetBrains Mono"),
            "JetBrains Mono")
        XCTAssertEqual(
            FontSettings.pickerSelection(stored: "", options: ["JetBrains Mono", "system"], fallback: "JetBrains Mono"),
            "JetBrains Mono", "an unset choice shows the default")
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
