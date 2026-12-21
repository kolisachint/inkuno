import InkunoCore
import UIKit
import XCTest
@testable import Inkuno
import InkunoMarkdown

// The detection rules (fences, `$$` blocks, pandoc's inline rule, code spans) are tested in Rust
// (`inkuno-logic` markdown/figures.rs, `inkuno-ffi` blocks.rs). These check the adapter's mapping.
final class FigureBlockTests: XCTestCase {
    func testQuotedMermaidAndFormulasAreFiguresOfTheirQuote() {
        // The sources are read after the markers, and the lines are the quote's own.
        let found = FigureBlock.detect(text: "> ```mermaid\n> graph LR\n> ```\n\n> $$\n> x^2\n> $$\n")
        XCTAssertEqual(found.map(\.kind), [.mermaid, .mathDisplay])
        XCTAssertEqual(found[0].source, "graph LR")
        XCTAssertEqual(found[0].lines, 0...2)
        XCTAssertEqual(found[1].source, "x^2")
        XCTAssertEqual(found[1].lines, 4...6)
    }

    func testMapsKindsLinesAndRanges() {
        let text = "# T\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\nEuler's $e^{i\\pi}+1=0$ here.\n\n$$\nx\n$$\n"
        let found = FigureBlock.detect(text: text)
        XCTAssertEqual(found.map(\.kind), [.mermaid, .mathInline, .mathDisplay])
        XCTAssertEqual(found[0].source, "flowchart LR\n  A --> B")
        XCTAssertEqual(found[0].lines, 2...5)
        XCTAssertEqual((text as NSString).substring(with: found[0].range), "```mermaid\nflowchart LR\n  A --> B\n```")
        XCTAssertEqual(found[1].lines, 7...7)
        XCTAssertEqual((text as NSString).substring(with: found[1].range), "$e^{i\\pi}+1=0$")
        XCTAssertEqual(found[2].source, "x")
        XCTAssertEqual(found[2].lines, 9...11)
    }

    func testTheLayoutsCallFindsTheSameFigures() {
        let text = "$a$ and `$b$`\n"
        let layouts = CoreMarkdownProvider().documentLayout(text)
        XCTAssertEqual(FigureBlock.detect(layouts: layouts, text: text), FigureBlock.detect(text: text))
        XCTAssertEqual(FigureBlock.detect(text: text).map(\.source), ["a"])
    }
}

final class FigureCacheTests: XCTestCase {
    private func ink(_ color: UIColor) -> FigureCache.Ink {
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        color.getRed(&r, green: &g, blue: &b, alpha: &a)
        return FigureCache.Ink(red: UInt8(r * 255), green: UInt8(g * 255), blue: UInt8(b * 255))
    }

    private func mermaidRequest(widthPx: Int = 600) -> FigureCache.Request {
        FigureCache.Request(
            kind: .mermaid, source: "flowchart LR\n  A --> B", dark: false,
            widthPx: widthPx, display: false, ink: ink(.black), sizePt: 16
        )
    }

    func testHashIsStable() {
        XCTAssertEqual(FigureCache.hash("abc"), FigureCache.hash("abc"))
        XCTAssertNotEqual(FigureCache.hash("abc"), FigureCache.hash("abd"))
    }

    func testKeyDiffersByThemeAndWidth() {
        let base = mermaidRequest()
        func varied(_ change: (inout FigureCache.Request) -> Void) -> FigureCache.Key {
            var request = base
            change(&request)
            return FigureCache.key(for: request)
        }
        XCTAssertNotEqual(FigureCache.key(for: base), varied { $0.dark = true })
        XCTAssertNotEqual(FigureCache.key(for: base), varied { $0.widthPx += 1 })
        XCTAssertEqual(FigureCache.key(for: base), varied { _ in })
    }

    func testRendersMermaidThroughTheCore() {
        let cache = FigureCache()
        let done = expectation(description: "render lands")
        _ = cache.observeChanges { done.fulfill() }
        XCTAssertEqual(cache.entry(for: mermaidRequest()), .loading)
        wait(for: [done], timeout: 30)
        guard case .ready(let image, let pixels) = cache.entry(for: mermaidRequest()) else {
            return XCTFail("expected a rendered diagram")
        }
        XCTAssertGreaterThan(pixels.width, 0)
        XCTAssertGreaterThan(pixels.height, 0)
        XCTAssertGreaterThan(image.size.width, 0)
    }

    func testRendersMathThroughTheCore() {
        let cache = FigureCache()
        let request = FigureCache.Request(
            kind: .mathInline, source: "e^{i\\pi}+1=0", dark: false,
            widthPx: 600, display: false, ink: ink(.black), sizePt: 16
        )
        let done = expectation(description: "render lands")
        _ = cache.observeChanges { done.fulfill() }
        _ = cache.entry(for: request)
        wait(for: [done], timeout: 30)
        guard case .ready(_, let pixels) = cache.entry(for: request) else {
            return XCTFail("expected a rendered formula")
        }
        XCTAssertGreaterThan(pixels.width, 0)
    }

    func testFailedRenderIsFailed() {
        let cache = FigureCache()
        let request = FigureCache.Request(
            kind: .mathInline, source: "\\unknowncommand", dark: false,
            widthPx: 600, display: false, ink: ink(.black), sizePt: 16
        )
        let done = expectation(description: "failure lands")
        _ = cache.observeChanges { done.fulfill() }
        _ = cache.entry(for: request)
        wait(for: [done], timeout: 30)
        XCTAssertEqual(cache.entry(for: request), .failed)
    }

    func testRememberedEntryAnswersForASizeStillLoading() {
        let cache = FigureCache()
        let image = UIImage(systemName: "square")!
        cache.render = { _ in .success((image, CGSize(width: 600, height: 300))) }
        var probe = mermaidRequest()
        probe.widthPx = 0
        let done = expectation(description: "probe lands")
        _ = cache.observeChanges { done.fulfill() }
        _ = cache.entry(for: probe)
        wait(for: [done], timeout: 5)
        // A new width's render is in flight, but the same source's last ready render is remembered.
        XCTAssertEqual(cache.entry(for: mermaidRequest(widthPx: 900)), .loading)
        guard case .ready(_, let pixels) = cache.rememberedEntry(for: mermaidRequest(widthPx: 900)) else {
            return XCTFail("expected the remembered probe render")
        }
        XCTAssertEqual(pixels, CGSize(width: 600, height: 300))
        // Another source has no remembered render.
        var other = mermaidRequest()
        other.source = "graph TD\n  X --> Y"
        XCTAssertNil(cache.rememberedEntry(for: other))
    }

    func testStubbedRenderNeedsNoCore() {
        let cache = FigureCache()
        let image = UIImage(systemName: "square")!
        cache.render = { _ in .success((image, CGSize(width: 10, height: 10))) }
        let done = expectation(description: "stub lands")
        _ = cache.observeChanges { done.fulfill() }
        _ = cache.entry(for: mermaidRequest())
        wait(for: [done], timeout: 5)
        guard case .ready(let got, let pixels) = cache.entry(for: mermaidRequest()) else {
            return XCTFail("expected the stubbed image")
        }
        XCTAssertEqual(pixels, CGSize(width: 10, height: 10))
        XCTAssertEqual(got.size, image.size)
    }
}

final class FigureLayoutTests: XCTestCase {
    func testNaturalSizeFits() {
        XCTAssertEqual(
            FigureLayout.displaySize(natural: CGSize(width: 200, height: 100), columnWidth: 300),
            CGSize(width: 200, height: 100)
        )
    }

    func testColumnWidthDownToThreeQuarters() {
        // 400 in a 320 column is a 0.8 scale: drawn at the column width.
        XCTAssertEqual(
            FigureLayout.displaySize(natural: CGSize(width: 400, height: 200), columnWidth: 320),
            CGSize(width: 320, height: 160)
        )
    }

    func testTooWideScrollsAtThreeQuarters() {
        // 400 in a 200 column is a 0.5 scale: drawn at 0.75 in a sideways scroll.
        XCTAssertEqual(
            FigureLayout.displaySize(natural: CGSize(width: 400, height: 200), columnWidth: 200),
            CGSize(width: 300, height: 150)
        )
    }

    func testLiveFormulasPreviewAtTheirInlineSideBySide() {
        let provider = CoreMarkdownProvider()
        let text = "$a+b$ and $c+d$\n"
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        XCTAssertEqual(figures.count, 2)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 60, height: 30)
        )
        let layout = FigureLayout.build(
            figures: figures, caretLine: 0, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
        )
        // The preview is the formula's inline size (60x30 px is a 10x5 pt natural formula), not its display size.
        XCTAssertEqual(layout.placed.count, 2)
        XCTAssertEqual(layout.placed[0].displaySize.width, 10, accuracy: 0.01)
        // The formulas start after the strip's caption, at the column's left edge; the second follows the first past the gap.
        let indent = FigureLayout.previewCaptionWidth + FigureLayout.gap
        XCTAssertEqual(layout.placed[0].previewOrigin.x, indent, accuracy: 0.01)
        XCTAssertEqual(layout.placed[1].previewOrigin.x, indent + 10 + FigureLayout.gap, accuracy: 0.01)
        XCTAssertEqual(layout.placed[0].previewOrigin.y, FigureLayout.gap, accuracy: 0.01)
        XCTAssertEqual(layout.placed[1].previewOrigin.y, FigureLayout.gap, accuracy: 0.01)
        // Only the first formula carries the caption; no formula has a header or a magnifier band of its own.
        XCTAssertTrue(layout.placed[0].previewCaption)
        XCTAssertFalse(layout.placed[1].previewCaption)
        XCTAssertEqual(layout.placed[0].displaySize.height, 5, accuracy: 0.01)
        // The strip is one row as tall as its caption: the gap, the row and the gap.
        XCTAssertEqual(layout.spacing[0] ?? 0, 2 * FigureLayout.gap + FigureLayout.captionHeight, accuracy: 0.01)
    }

    func testALiveStripInAQuoteStartsPastTheQuoteInset() {
        let provider = CoreMarkdownProvider()
        let text = "> $a+b$ and $c+d$\n"
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        XCTAssertEqual(figures.count, 2)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 60, height: 30)
        )
        let inset = MarkdownLayoutFragment.quotePadding
        let layout = FigureLayout.build(
            figures: figures, caretLine: 0, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16,
            quoteInset: { _ in inset }, lookup: { _ in stub }
        )
        // The caption and the formulas move past the quote's inset, so the caption does not sit over the bar.
        XCTAssertEqual(layout.placed[0].previewInset, inset, accuracy: 0.01)
        XCTAssertEqual(layout.placed[0].previewOrigin.x, inset + FigureLayout.previewCaptionWidth + FigureLayout.gap, accuracy: 0.01)
        XCTAssertEqual(layout.placed[1].previewOrigin.x,
                       inset + FigureLayout.previewCaptionWidth + FigureLayout.gap + 10 + FigureLayout.gap, accuracy: 0.01)
    }

    func testABlockInAQuoteFitsTheColumnPastTheQuoteInset() {
        let provider = CoreMarkdownProvider()
        let text = "> ```mermaid\n> flowchart LR\n>   A --> B\n> ```\n\nafter\n"
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        XCTAssertEqual(figures.count, 1)
        // A diagram exactly as wide as the whole column, at the probe's rate.
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!,
            pixels: CGSize(width: 300 * FigureLayout.mermaidProbePixelsPerPoint, height: 100)
        )
        let inset = MarkdownLayoutFragment.quotePadding
        let layout = FigureLayout.build(
            figures: figures, caretLine: 5, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16,
            quoteInset: { $0 < 4 ? inset : 0 }, lookup: { _ in stub }
        )
        // It is drawn past the quote's inset, so it shrinks to the narrower column instead of being cut at its right.
        XCTAssertEqual(layout.placed[0].displaySize.width, 300 - inset, accuracy: 0.01)
    }

    func testAFailedLiveFormulaReservesNoStripRoom() {
        let provider = CoreMarkdownProvider()
        let text = "see $\\unknowncommand$ here\n"
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        let layout = FigureLayout.build(
            figures: figures, caretLine: 0, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in .failed }
        )
        // The source stays as typed: no preview is placed, and the line keeps no room below it.
        XCTAssertTrue(layout.placed.isEmpty)
        XCTAssertNil(layout.spacing[0])
    }

    func testLiveFormulasWrapToANewRowInTheStrip() {
        let provider = CoreMarkdownProvider()
        let text = "$a+b$ and $c+d$\n"
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 60, height: 30)
        )
        // The column fits the caption, one 10 pt formula and its gap, but not the second: 60 + 10 + 8 + 10 > 80.
        let layout = FigureLayout.build(
            figures: figures, caretLine: 0, columnWidth: 80, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
        )
        let indent = FigureLayout.previewCaptionWidth + FigureLayout.gap
        XCTAssertEqual(layout.placed[0].previewOrigin.x, indent, accuracy: 0.01)
        // The second formula starts the next row: below the first row (its caption height) and the gap between rows.
        XCTAssertEqual(layout.placed[1].previewOrigin.x, indent, accuracy: 0.01)
        XCTAssertEqual(layout.placed[1].previewOrigin.y, FigureLayout.gap + FigureLayout.captionHeight + FigureLayout.gap,
                       accuracy: 0.01)
        // Two rows, each as tall as the caption, with the gaps between and around them.
        XCTAssertEqual(layout.spacing[0] ?? 0, 3 * FigureLayout.gap + 2 * FigureLayout.captionHeight, accuracy: 0.01)
    }

    func testBuildHidesNothingLive() {
        let provider = CoreMarkdownProvider()
        let text = "$a+b$\n"
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        XCTAssertEqual(figures.count, 1)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 60, height: 30)
        )
        let live = FigureLayout.build(
            figures: figures, caretLine: 0, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
        )
        // On the caret the source shows: no width reserved, but the figure still previews.
        XCTAssertTrue(live.inlineWidths.isEmpty)
        XCTAssertEqual(live.placed.count, 1)
        XCTAssertTrue(live.placed[0].live)
        let hidden = FigureLayout.build(
            figures: figures, caretLine: 1, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
        )
        XCTAssertEqual(hidden.inlineWidths.count, 1)
        XCTAssertFalse(hidden.placed[0].live)
    }

    func testBuildReservesBlockSpacing() {
        let provider = CoreMarkdownProvider()
        let text = "```mermaid\nA --> B\n```\n"
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        XCTAssertEqual(figures.count, 1)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 600, height: 300)
        )
        let layout = FigureLayout.build(
            figures: figures, caretLine: nil, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
        )
        // The probe is twice the natural size: 600x300 px is a 300x150 natural diagram, which fits.
        // The magnifier's band sits over the drawn diagram, so the button never covers it; the live
        // caption adds nothing off the caret.
        XCTAssertEqual(layout.placed[0].displaySize, CGSize(width: 300, height: FigureLayout.magnifierBand + 150))
        XCTAssertEqual(layout.spacing[0], FigureLayout.gap + FigureLayout.magnifierBand + 150 + FigureLayout.gap)
    }

    func testLoadingBlockKeepsItsRememberedHeight() {
        let text = "```mermaid\nA --> B\n```\n"
        let figures = FigureBlock.detect(text: text)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 600, height: 300)
        )
        let layout = FigureLayout.build(
            figures: figures, caretLine: nil, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16,
            remembered: { _ in stub }, lookup: { _ in .loading }
        )
        // 600x300 probe px is a 300x150 natural diagram: the remembered height, not the 140 pt estimate,
        // and the remembered image draws while the exact render loads.
        XCTAssertEqual(layout.placed[0].displaySize, CGSize(width: 300, height: FigureLayout.magnifierBand + 150))
        XCTAssertEqual(layout.placed[0].entry, stub)
        XCTAssertEqual(layout.spacing[0], FigureLayout.gap + FigureLayout.magnifierBand + 150 + FigureLayout.gap)
    }

    func testLoadingBlockStandsInItsLastDrawnSizeWhileEdited() {
        // The source changed under the caret, so nothing remembers it by content: the per-position
        // stand-in (last size and image) holds the preview open instead of the estimate.
        let text = "```mermaid\nA --> B edited\n```\n"
        let figures = FigureBlock.detect(text: text)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 600, height: 300)
        )
        let layout = FigureLayout.build(
            figures: figures, caretLine: 1, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16,
            fallback: { _ in (CGSize(width: 300, height: 150), stub) }, lookup: { _ in .loading }
        )
        XCTAssertEqual(layout.placed[0].displaySize.width, 300)
        XCTAssertEqual(layout.placed[0].displaySize.height, FigureLayout.magnifierBand + 150)
        XCTAssertEqual(layout.placed[0].entry, stub)
    }

    func testLoadingInlineKeepsItsLastDrawnSizeWhileEdited() {
        let text = "see $a+b$ here\n"
        let figures = FigureBlock.detect(text: text)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 504, height: 144)
        )
        let layout = FigureLayout.build(
            figures: figures, caretLine: 0, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16,
            fallback: { _ in (CGSize(width: 84, height: 24), stub) }, lookup: { _ in .loading }
        )
        XCTAssertEqual(layout.placed[0].entry, stub)
        XCTAssertEqual(layout.placed[0].displaySize.width, 84, accuracy: 0.01)
        XCTAssertEqual(layout.placed[0].displaySize.height, 24, accuracy: 0.01)
    }

    func testNaturalPointsDivideByThePixelsPerPoint() {
        XCTAssertEqual(
            FigureLayout.naturalPoints(pixels: CGSize(width: 600, height: 300), pixelsPerPoint: 2),
            CGSize(width: 300, height: 150)
        )
        // A formula's PNG is six pixels to the point: 305x322 px is about 51x54 pt.
        let formula = FigureLayout.naturalPoints(pixels: CGSize(width: 305, height: 322), pixelsPerPoint: FigureLayout.mathPixelsPerPoint)
        XCTAssertEqual(formula.width, 305.0 / 6, accuracy: 0.01)
        XCTAssertEqual(formula.height, 322.0 / 6, accuracy: 0.01)
        XCTAssertEqual(FigureLayout.naturalPoints(pixels: CGSize(width: 10, height: 10), pixelsPerPoint: 0), .zero)
    }

    func testDisplayMathReservesItsNaturalHeight() {
        // The formula's PNG is six pixels to the point, so its box is its own size, not three times it.
        let text = "$$\n\\int_0^1 x^2\n$$\n"
        let figures = FigureBlock.detect(text: text)
        XCTAssertEqual(figures.count, 1)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 305, height: 322)
        )
        let layout = FigureLayout.build(
            figures: figures, caretLine: nil, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
        )
        let natural: CGFloat = 322.0 / 6
        XCTAssertEqual(layout.placed[0].displaySize.width, 305.0 / 6, accuracy: 0.01)
        XCTAssertEqual(layout.placed[0].displaySize.height, natural + FigureLayout.magnifierBand, accuracy: 0.01)
        // The room after the block's last line is exactly the figure's drawn height, with the gaps around it.
        XCTAssertEqual(layout.spacing[0] ?? -1, FigureLayout.gap + natural + FigureLayout.magnifierBand + FigureLayout.gap, accuracy: 0.01)
    }

    func testInlineMathIsItsNaturalHeight() {
        // 504x144 px at six pixels to the point is a 24 pt formula, which fits its 1.6-line share.
        let text = "see $e$ here\n"
        let figures = FigureBlock.detect(text: text)
        XCTAssertEqual(figures.count, 1)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 504, height: 144)
        )
        let layout = FigureLayout.build(
            figures: figures, caretLine: nil, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
        )
        XCTAssertEqual(layout.placed[0].displaySize.height, 24, accuracy: 0.01)
        // The width keeps the formula's aspect: 504 : 144 is 3.5, so 24 pt high is 84 pt wide.
        XCTAssertEqual(layout.placed[0].displaySize.width, 84, accuracy: 0.01)
    }

    func testTapFractionMapsToABlockBodyLineNeverAFence() {
        let provider = CoreMarkdownProvider()
        let text = "before\n```mermaid\nA --> B\nC --> D\nE --> F\n```\nafter\n"
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        XCTAssertEqual(figures.count, 1)
        // The tap's height within the image scales over the three body lines (2, 3, 4), never the fences (1, 5).
        for (fraction, line) in [(0.0, 2), (0.33, 2), (0.34, 3), (0.9, 4), (1.0, 4), (-1, 2), (2, 4)] {
            let location = FigureLayout.caretLocation(
                figure: figures[0], layouts: layouts, fraction: CGPoint(x: 0.5, y: CGFloat(fraction)))
            XCTAssertEqual(location, layouts[line].startUTF16, "fraction \(fraction)")
        }
        // Every body line's start is a first-body-line tap, never a fence line's start.
        XCTAssertNotEqual(FigureLayout.caretLocation(
            figure: figures[0], layouts: layouts, fraction: CGPoint(x: 0, y: 0)), layouts[1].startUTF16)
        XCTAssertNotEqual(FigureLayout.caretLocation(
            figure: figures[0], layouts: layouts, fraction: CGPoint(x: 0, y: 1)), layouts[5].startUTF16)
    }

    func testTapFractionMapsToACharacterInsideAnInlineRun() {
        let provider = CoreMarkdownProvider()
        let text = "see $a+b$ here\n"
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        XCTAssertEqual(figures.count, 1)
        let run = figures[0].range
        for fraction in [0.0, 0.25, 0.5, 0.99, 1.0, -1, 2] {
            let location = FigureLayout.caretLocation(
                figure: figures[0], layouts: layouts, fraction: CGPoint(x: CGFloat(fraction), y: 0.5))
            XCTAssertTrue(run.contains(location), "fraction \(fraction) -> \(location)")
        }
        XCTAssertEqual(FigureLayout.caretLocation(
            figure: figures[0], layouts: layouts, fraction: CGPoint(x: 0, y: 0)), run.location)
    }

    func testTapOnAnEmptyBlockKeepsTheOpeningFence() {
        let provider = CoreMarkdownProvider()
        let text = "```mermaid\n```\n"
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        XCTAssertEqual(figures.count, 1)
        XCTAssertEqual(FigureLayout.caretLocation(
            figure: figures[0], layouts: layouts, fraction: CGPoint(x: 0.5, y: 0.9)), layouts[0].startUTF16)
    }

    func testLivenessIsCaretOrRevealedLines() {
        let figure = FigureBlock(kind: .mathDisplay, source: "x", lines: 2...4, range: NSRange(location: 0, length: 1))
        XCTAssertTrue(FigureLayout.isLive(figure, caretLine: 3, revealedLines: []))
        XCTAssertFalse(FigureLayout.isLive(figure, caretLine: 5, revealedLines: []))
        XCTAssertFalse(FigureLayout.isLive(figure, caretLine: nil, revealedLines: []))
        XCTAssertTrue(FigureLayout.isLive(figure, caretLine: 0, revealedLines: [4]))
        XCTAssertFalse(FigureLayout.isLive(figure, caretLine: 0, revealedLines: [1]))
    }

    func testBuildLivenessFollowsRevealedLines() {
        let text = "$$\n\\int_0^1 x^2\n$$\n"
        let figures = FigureBlock.detect(text: text)
        XCTAssertEqual(figures.count, 1)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 305, height: 322)
        )
        func layout(caret: Int?, revealed: Set<Int>) -> FigureLayout {
            FigureLayout.build(
                figures: figures, caretLine: caret, revealedLines: revealed, columnWidth: 300, scale: 3, dark: false,
                ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
            )
        }
        XCTAssertFalse(layout(caret: nil, revealed: []).placed[0].live)
        // A revealed line shows the block's source with the caret anywhere, and the figure previews below it.
        XCTAssertTrue(layout(caret: nil, revealed: [1]).placed[0].live)
        XCTAssertTrue(layout(caret: 2, revealed: []).placed[0].live)
        XCTAssertFalse(layout(caret: 7, revealed: []).placed[0].live)
    }

    func testLiveInlineFormulaPreviewsBelowItsLine() {
        let text = "see $e$ here\n"
        let figures = FigureBlock.detect(text: text)
        XCTAssertEqual(figures.count, 1)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 504, height: 144)
        )
        let layout = FigureLayout.build(
            figures: figures, caretLine: 0, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
        )
        XCTAssertTrue(layout.placed[0].live)
        // The source shows in its line, so no width is kerned in.
        XCTAssertTrue(layout.inlineWidths.isEmpty)
        // The preview is the formula's natural size (84 x 24 pt, under the column), with no header or magnifier of its own.
        XCTAssertEqual(layout.placed[0].displaySize.width, 84, accuracy: 0.01)
        XCTAssertEqual(layout.placed[0].displaySize.height, 24, accuracy: 0.01)
        // The line reserves its strip below it: the gap, the row as tall as the formula, and the gap.
        XCTAssertEqual(layout.spacing[0] ?? -1, FigureLayout.gap + 24 + FigureLayout.gap, accuracy: 0.01)
    }

    func testCapToColumnKeepsAspectAndLeavesFittingSizes() {
        XCTAssertEqual(
            FigureLayout.capToColumn(CGSize(width: 400, height: 100), columnWidth: 300),
            CGSize(width: 300, height: 75)
        )
        XCTAssertEqual(
            FigureLayout.capToColumn(CGSize(width: 200, height: 100), columnWidth: 300),
            CGSize(width: 200, height: 100)
        )
    }

    func testWideInlineFormulaIsCappedToTheColumn() {
        let text = "see $a+b$ here\n"
        let figures = FigureBlock.detect(text: text)
        XCTAssertEqual(figures.count, 1)
        // 12000 x 600 px at six pixels to the point is a 2000 x 100 pt formula: far wider than a 300 pt column.
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 12000, height: 600)
        )
        let layout = FigureLayout.build(
            figures: figures, caretLine: nil, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
        )
        let size = layout.placed[0].displaySize
        XCTAssertEqual(size.width, 300, accuracy: 0.01)
        // The aspect is kept: 2000 : 100 is 20 : 1, so the height is a twentieth of the width.
        XCTAssertEqual(size.height / size.width, 0.05, accuracy: 0.0001)
        // The kern reserves the capped width, so the line keeps the room the image draws in.
        XCTAssertEqual(layout.inlineWidths[figures[0].range.location] ?? -1, 300, accuracy: 0.01)
    }

    func testLivePreviewOfAWideFormulaFitsTheColumn() {
        let text = "see $a+b$ here\n"
        let figures = FigureBlock.detect(text: text)
        let stub = FigureCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 12000, height: 600)
        )
        let layout = FigureLayout.build(
            figures: figures, caretLine: 0, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in stub }
        )
        // The strip's formulas start after the caption, so a live preview fits the column less that indent.
        XCTAssertEqual(layout.placed[0].displaySize.width, 300 - FigureLayout.previewCaptionWidth - FigureLayout.gap,
                       accuracy: 0.01)
    }
}

final class FigureStylerTests: XCTestCase {
    private let light = UITraitCollection(userInterfaceStyle: .light)
    private let provider = CoreMarkdownProvider()
    private let stubImage = UIImage(systemName: "square")!

    private func styled(_ text: String, caretLine: Int?, showMarkers: Bool = true,
                        lookup: ((FigureCache.Request) -> FigureCache.Entry)? = nil)
        -> (storage: NSMutableAttributedString, layouts: [LineLayout], figures: FigureLayout) {
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        let layout = FigureLayout.build(
            figures: figures, caretLine: caretLine, tables: layouts.tableBlocks,
            showMarkersOnCaretLine: showMarkers, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16,
            lookup: lookup ?? { _ in .loading }
        )
        let storage = NSMutableAttributedString(string: text, attributes: [.font: UIFont.systemFont(ofSize: 16)])
        let styler = MarkdownStyler(provider: provider, textSize: 16, showMarkersOnCaretLine: showMarkers,
                                     traits: light, figureLayout: layout)
        styler.style(storage, layouts: layouts, lines: Array(layouts.indices), caretLine: caretLine)
        return (storage, layouts, layout)
    }

    private func isHidden(_ storage: NSAttributedString, _ index: Int) -> Bool {
        let font = storage.attribute(.font, at: index, effectiveRange: nil) as! UIFont
        let color = storage.attribute(.foregroundColor, at: index, effectiveRange: nil) as! UIColor
        return font.pointSize < 0.1 && color == .clear
    }

    private func spacingAfter(_ storage: NSAttributedString, line: LineLayout) -> CGFloat {
        (storage.attribute(.paragraphStyle, at: line.startUTF16, effectiveRange: nil) as? NSParagraphStyle)?
            .paragraphSpacing ?? 0
    }

    func testMermaidSourceHidesOffCaretAndReservesRoom() {
        let text = "```mermaid\nA --> B\n```\n"
        let ready = FigureCache.Entry.ready(image: stubImage, pixels: CGSize(width: 400, height: 200))
        let (storage, layouts, _) = styled(text, caretLine: nil, lookup: { _ in ready })
        XCTAssertTrue(isHidden(storage, 0))
        XCTAssertTrue(isHidden(storage, layouts[1].startUTF16))
        // No code box survives on a hidden figure.
        XCTAssertNil(storage.attribute(.inkCodeBlock, at: 0, effectiveRange: nil))
        // The probe renders at twice the natural size: 400x200 px is a 200x100 diagram, drawn as is.
        // The magnifier's band sits over the drawn diagram, so the button never covers it.
        XCTAssertEqual(spacingAfter(storage, line: layouts[2]), FigureLayout.gap + FigureLayout.magnifierBand + 100 + FigureLayout.gap, accuracy: 0.01)
    }

    func testMermaidSourceShowsOnCaret() {
        let text = "```mermaid\nA --> B\n```\n"
        let ready = FigureCache.Entry.ready(image: stubImage, pixels: CGSize(width: 400, height: 200))
        let (storage, layouts, _) = styled(text, caretLine: 1, lookup: { _ in ready })
        XCTAssertFalse(isHidden(storage, 0))
        // The figure still previews below the live source.
        XCTAssertGreaterThan(spacingAfter(storage, line: layouts[2]), 0)
    }

    func testInlineSourceHidesOffCaret() {
        let text = "see $a+b$ here\n"
        let ready = FigureCache.Entry.ready(image: stubImage, pixels: CGSize(width: 60, height: 30))
        let (storage, layouts, layout) = styled(text, caretLine: nil, lookup: { _ in ready })
        let run = (text as NSString).range(of: "$a+b$")
        XCTAssertTrue(isHidden(storage, run.location))
        let kern = storage.attribute(.kern, at: NSMaxRange(run) - 1, effectiveRange: nil) as? CGFloat
        XCTAssertEqual(kern, layout.inlineWidths[run.location])
        XCTAssertGreaterThan(kern ?? 0, 0)
    }

    func testInlineSourceShowsOnCaret() {
        let text = "see $a+b$ here\n"
        let ready = FigureCache.Entry.ready(image: stubImage, pixels: CGSize(width: 60, height: 30))
        let (storage, _, layout) = styled(text, caretLine: 0, lookup: { _ in ready })
        let run = (text as NSString).range(of: "$a+b$")
        XCTAssertFalse(isHidden(storage, run.location))
        XCTAssertTrue(layout.inlineWidths.isEmpty)
        XCTAssertNil(storage.attribute(.kern, at: NSMaxRange(run) - 1, effectiveRange: nil))
    }

    func testLiveInlineFormulaShowsSourceAndReservesItsPreview() {
        let text = "see $a+b$ here\n\nnext\n"
        let ready = FigureCache.Entry.ready(image: stubImage, pixels: CGSize(width: 60, height: 30))
        let (storage, layouts, layout) = styled(text, caretLine: 0, lookup: { _ in ready })
        let run = (text as NSString).range(of: "$a+b$")
        XCTAssertFalse(isHidden(storage, run.location))
        // The line reserves the preview's room below its source, the room the layout computed.
        XCTAssertGreaterThan(layout.spacing[0] ?? 0, 0)
        XCTAssertEqual(spacingAfter(storage, line: layouts[0]), layout.spacing[0] ?? -1, accuracy: 0.01)
    }

    func testFailedInlineStaysAsSource() {
        let text = "see $\\unknowncommand$ here\n"
        let (storage, _, layout) = styled(text, caretLine: nil, lookup: { _ in .failed })
        let run = (text as NSString).range(of: "$\\unknowncommand$")
        XCTAssertFalse(isHidden(storage, run.location))
        XCTAssertTrue(layout.inlineWidths.isEmpty)
    }

    func testFailedBlockReservesErrorRoom() {
        let text = "```mermaid\n[invalid mermaid syntax\n```\n"
        let (storage, layouts, layout) = styled(text, caretLine: nil, lookup: { _ in .failed })
        XCTAssertTrue(isHidden(storage, 0))
        XCTAssertEqual(layout.spacing[0], FigureLayout.gap + FigureLayout.errorHeight + FigureLayout.gap)
        XCTAssertGreaterThan(spacingAfter(storage, line: layouts[2]), 0)
    }

    func testTableBlocksAreListedInOrder() {
        let text = "| a |\n| - |\n\npara\n\n| b |\n| - |"
        XCTAssertEqual(provider.documentLayout(text).tableBlocks, [0...1, 5...6])
    }

    // A 600 x 30 px formula is 100 x 5 pt: wider than the header cell, so its column is the formula's.
    func testTableFormulaHidesOffCaretAndWidensItsColumn() {
        let text = "| a | b |\n| - | - |\n| $x$ | two |"
        let ready = FigureCache.Entry.ready(image: stubImage, pixels: CGSize(width: 600, height: 30))
        let (storage, _, layout) = styled(text, caretLine: nil, lookup: { _ in ready })
        let run = (text as NSString).range(of: "$x$")
        XCTAssertTrue(isHidden(storage, run.location))
        let width = layout.inlineWidths[run.location] ?? -1
        XCTAssertEqual(width, 100, accuracy: 0.01)
        XCTAssertEqual(storage.attribute(.kern, at: NSMaxRange(run) - 1, effectiveRange: nil) as? CGFloat ?? -1, width)
        // The formula is placed, not live, so its view draws over the kern in the cell.
        XCTAssertEqual(layout.placed.count, 1)
        XCTAssertFalse(layout.placed[0].live)

        // The leading pipe's spaces and the spaces before the trailing pipe are hidden, so the first column is the
        // formula and the space after it, and the second is " two", in the body's face. The gap between them and the
        // padding at the edges make up the table's width.
        let twoAt = (text as NSString).range(of: "two").location
        let face = storage.attribute(.font, at: twoAt, effectiveRange: nil) as! UIFont
        let space = (" " as NSString).size(withAttributes: [.font: face]).width
        let twoCell = (" two" as NSString).size(withAttributes: [.font: face]).width
        let mark = storage.attribute(.inkTableRow, at: 0, effectiveRange: nil) as? TableRowMark
        let expected = 2 * MarkdownStyler.tablePadding + (width + space) + 2 * MarkdownStyler.tablePadding + twoCell
        XCTAssertEqual(mark?.width ?? -1, expected, accuracy: 0.5)
    }

    func testTableFormulaShowsItsSourceOnTheCaret() {
        let text = "| a | b |\n| - | - |\n| $x$ | two |"
        let ready = FigureCache.Entry.ready(image: stubImage, pixels: CGSize(width: 600, height: 30))
        let run = (text as NSString).range(of: "$x$")
        for caret in [0, 2] {
            // The caret on the formula's row or on another row of the table: the raw Markdown shows, nothing draws.
            let (storage, _, layout) = styled(text, caretLine: caret, lookup: { _ in ready })
            XCTAssertFalse(isHidden(storage, run.location), "caret on line \(caret)")
            XCTAssertNil(storage.attribute(.kern, at: NSMaxRange(run) - 1, effectiveRange: nil), "caret on line \(caret)")
            XCTAssertTrue(layout.placed.isEmpty, "caret on line \(caret)")
            XCTAssertNil(storage.attribute(.inkTableRow, at: 0, effectiveRange: nil), "caret on line \(caret)")
        }
    }

    func testTableFormulaStaysHiddenWithTheSettingOff() {
        // With "Show Markdown on the live line" off, a caret in the table does not reveal it: the table is drawn and
        // its formula hides, as the table's own rule says (`MarkdownStyler.tableIsLive`).
        let text = "| a | b |\n| - | - |\n| $x$ | two |"
        let ready = FigureCache.Entry.ready(image: stubImage, pixels: CGSize(width: 600, height: 30))
        let (storage, _, layout) = styled(text, caretLine: 2, showMarkers: false, lookup: { _ in ready })
        XCTAssertTrue(isHidden(storage, (text as NSString).range(of: "$x$").location))
        XCTAssertEqual(layout.placed.count, 1)
        XCTAssertNotNil(storage.attribute(.inkTableRow, at: 0, effectiveRange: nil))
    }
}

/// Drives the editor's controller with figures: views appear under their blocks, and figure editing reports.
@MainActor
final class FigureControllerTests: XCTestCase {
    private var window: UIWindow?

    private func hosted(_ controller: MarkdownEditorController) {
        // Figures refresh through the window: host the text view, as the note does.
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        window.addSubview(controller.textView)
        controller.textView.frame = window.bounds
        controller.textView.layoutIfNeeded()
        self.window = window
    }

    private func figureViews(of controller: MarkdownEditorController) -> [FigureView] {
        controller.textView.subviews.compactMap { $0 as? FigureView }
    }

    func testFigureViewAppearsUnderItsBlock() {
        let controller = MarkdownEditorController()
        hosted(controller)
        let done = expectation(description: "renders land")
        done.expectedFulfillmentCount = 2
        let token = controller.figureCache.observeChanges { done.fulfill() }
        defer { controller.figureCache.removeObserver(token) }
        controller.update(text: "```mermaid\nflowchart LR\n  A --> B\n```\n")
        wait(for: [done], timeout: 30)
        let views = figureViews(of: controller)
        XCTAssertEqual(views.count, 1)
        XCTAssertGreaterThan(views[0].frame.height, 50)
        XCTAssertEqual(views[0].accessibilityLabel, nil) // the image inside carries the source
        let labels = views[0].subviews.compactMap { $0.accessibilityLabel }
        XCTAssertTrue(labels.contains("flowchart LR\n  A --> B"))
    }

    func testUnreadableFigureShowsAnErrorView() {
        let controller = MarkdownEditorController()
        hosted(controller)
        let done = expectation(description: "failure lands")
        let token = controller.figureCache.observeChanges { done.fulfill() }
        defer { controller.figureCache.removeObserver(token) }
        controller.update(text: "```mermaid\n[invalid mermaid syntax\n```\n")
        wait(for: [done], timeout: 30)
        let views = figureViews(of: controller)
        XCTAssertEqual(views.count, 1)
        XCTAssertEqual(views[0].frame.height, FigureLayout.gap + FigureLayout.errorHeight + FigureLayout.gap,
                       accuracy: 0.5)
    }


    func testTypingInABlockKeepsItsPreviewAndHeightWhileItReRenders() {
        let controller = MarkdownEditorController()
        hosted(controller)
        let done = expectation(description: "renders land")
        done.expectedFulfillmentCount = 2
        let token = controller.figureCache.observeChanges { done.fulfill() }
        defer { controller.figureCache.removeObserver(token) }
        controller.update(text: "```mermaid\nflowchart LR\n  A --> B\n```\n")
        wait(for: [done], timeout: 30)
        let before = figureViews(of: controller)
        XCTAssertEqual(before.count, 1)
        let height = before[0].frame.height
        XCTAssertGreaterThan(height, 20)
        // Type inside the block: the new source has not rendered yet (its landing cannot run on this
        // synchronous pass), so the stale image and height stand in: no blank 140 pt gap, no blink.
        let body = ("```mermaid\nflowchart LR" as NSString).length
        controller.textView.selectedRange = NSRange(location: body, length: 0)
        controller.selectionChanged()
        controller.textView.insertText("X")
        let during = figureViews(of: controller)
        XCTAssertEqual(during.count, 1, "the stale preview keeps drawing while the edit re-renders")
        XCTAssertEqual(during[0].frame.height, height, accuracy: 1)
    }

    func testCaretSteppingIntoInlineMathRevealsItsSourceWithoutMovingText() {
        let controller = MarkdownEditorController()
        hosted(controller)
        let text = "see $a+b$ here\n\nnext\n"
        let done = expectation(description: "render lands")
        let token = controller.figureCache.observeChanges { done.fulfill() }
        defer { controller.figureCache.removeObserver(token) }
        controller.update(text: text)
        wait(for: [done], timeout: 30)
        let storage = controller.textView.textStorage
        let run = (text as NSString).range(of: "$a+b$")
        func isHidden(_ index: Int) -> Bool {
            let font = storage.attribute(.font, at: index, effectiveRange: nil) as? UIFont
            return (font?.pointSize ?? 1) < 0.1
        }
        // Off the caret line the run's source hides behind the drawn formula...
        controller.textView.selectedRange = NSRange(location: (text as NSString).length - 1, length: 0)
        controller.selectionChanged()
        XCTAssertTrue(isHidden(run.location))
        // ...and stepping the caret char by char into the line (as the right arrow does) reveals it on
        // entry, with every offset and the text itself unchanged: there is no caret-into-hidden-run state.
        for location in stride(from: run.location - 1, through: NSMaxRange(run), by: 1) {
            controller.textView.selectedRange = NSRange(location: location, length: 0)
            controller.selectionChanged()
            XCTAssertEqual(storage.string, text, "text moved at location \(location)")
            XCTAssertEqual(controller.textView.selectedRange.location, location)
            if location >= run.location {
                XCTAssertFalse(isHidden(run.location), "source still hidden at location \(location)")
            }
        }
        // Stepping away to another line hides it again, still without moving the text. (Staying on the
        // same line keeps it live: the caret is still in the figure's line.)
        controller.textView.selectedRange = NSRange(location: 16, length: 0)
        controller.selectionChanged()
        XCTAssertTrue(isHidden(run.location))
        XCTAssertEqual(storage.string, text)
    }

    func testAnchoredOffsetKeepsTheAnchorAtItsScreenHeight() {
        // The content above the anchor grew by 100: the offset follows it down, so the anchor stays 200
        // below the visible top.
        XCTAssertEqual(MarkdownEditorController.anchoredOffset(anchorTop: 700, screenY: 200, minY: 0, maxY: 5000),
                       500, accuracy: 0.01)
        // It shrank: the offset follows up.
        XCTAssertEqual(MarkdownEditorController.anchoredOffset(anchorTop: 550, screenY: 200, minY: 0, maxY: 5000),
                       350, accuracy: 0.01)
        // Clamped to the top of the content.
        XCTAssertEqual(MarkdownEditorController.anchoredOffset(anchorTop: 60, screenY: 50, minY: 0, maxY: 5000),
                       10, accuracy: 0.01)
        XCTAssertEqual(MarkdownEditorController.anchoredOffset(anchorTop: 30, screenY: 200, minY: 0, maxY: 5000),
                       0, accuracy: 0.01)
        // And to the end of the content.
        XCTAssertEqual(MarkdownEditorController.anchoredOffset(anchorTop: 700, screenY: 200, minY: 0, maxY: 450),
                       450, accuracy: 0.01)
    }

    func testFigureEditingReports() {
        let controller = MarkdownEditorController()
        controller.update(text: "before\n\n```mermaid\nA --> B\n```\n")
        var editing: [Bool] = []
        controller.onFigureEditing = { editing.append($0) }
        controller.textView.selectedRange = NSRange(location: 0, length: 0)
        controller.selectionChanged()
        controller.textView.selectedRange = NSRange(location: 10, length: 0)
        controller.selectionChanged()
        XCTAssertEqual(editing, [true])
    }

    func testFigureHitUsesContentCoordinatesWithoutAddingTheScrollOffsetAgain() {
        let controller = MarkdownEditorController()
        hosted(controller)
        let done = expectation(description: "failure lands")
        let token = controller.figureCache.observeChanges { done.fulfill() }
        defer { controller.figureCache.removeObserver(token) }
        controller.update(text: "```mermaid\n[invalid mermaid syntax\n```\n")
        wait(for: [done], timeout: 30)
        let views = figureViews(of: controller)
        XCTAssertEqual(views.count, 1)
        let frame = views[0].frame
        let centre = CGPoint(x: frame.midX, y: frame.midY)
        // As a recognizer reports it (`location(in:)` is in content coordinates) it hits the figure,
        // scrolled or not: adding the offset again would miss by exactly that much.
        controller.textView.contentOffset = CGPoint(x: 0, y: 250)
        XCTAssertTrue(controller.figureViewHit(at: centre), "the figure's centre in content coordinates hits")
        XCTAssertFalse(controller.figureViewHit(at: CGPoint(x: centre.x, y: centre.y - 250)),
                       "the same point in bounds coordinates does not")
        XCTAssertFalse(controller.figureViewHit(at: CGPoint(x: frame.midX, y: frame.maxY + 40)))
    }

    func testReadingAfterFigureEditingDrawsTheFigureAndDropsTheDonePill() {
        let controller = MarkdownEditorController()
        hosted(controller)
        controller.readsFirst = true
        let text = "before\n\n```mermaid\nA --> B\n```\n"
        let done = expectation(description: "renders land")
        done.expectedFulfillmentCount = 2
        let token = controller.figureCache.observeChanges { done.fulfill() }
        defer { controller.figureCache.removeObserver(token) }
        var editing: [Bool] = []
        controller.onFigureEditing = { editing.append($0) }
        controller.update(text: text)
        wait(for: [done], timeout: 30)
        // Reading: the figure draws and its source hides, though the caret rests on line 0.
        XCTAssertEqual(figureViews(of: controller).count, 1, "the read note draws the figure")
        func sourceHidden() -> Bool {
            let font = controller.textView.textStorage.attribute(.font, at: 8, effectiveRange: nil) as? UIFont
            return (font?.pointSize ?? 1) < 0.1
        }
        XCTAssertTrue(sourceHidden(), "the read note hides the figure's source")

        // Tapping the figure edits it: source shows, Done reports.
        controller.beginEditing(at: 10)
        XCTAssertEqual(editing, [true])
        XCTAssertFalse(sourceHidden(), "figure editing shows the source")

        // Done: the keyboard goes and the note reads again: the figure draws, the source hides,
        // and the Done pill is told to go.
        controller.textViewDidEndEditing(controller.textView)
        XCTAssertEqual(editing, [true, false])
        XCTAssertTrue(sourceHidden(), "leaving figure editing hides the source again")
        XCTAssertEqual(figureViews(of: controller).count, 1, "the figure draws again once read")
    }

    func testTapOnABlockFigurePutsTheCaretOnTheTappedBodyLine() {
        let controller = MarkdownEditorController()
        hosted(controller)
        let text = "before\n\n```mermaid\nA --> B\nC --> D\n```\n\nafter\n"
        let done = expectation(description: "renders land")
        done.expectedFulfillmentCount = 2
        let token = controller.figureCache.observeChanges { done.fulfill() }
        defer { controller.figureCache.removeObserver(token) }
        controller.update(text: text)
        wait(for: [done], timeout: 30)
        let views = figureViews(of: controller)
        XCTAssertEqual(views.count, 1)
        // A tap near the bottom of the image reveals the last body line, not the opening fence.
        views[0].onTap?(CGPoint(x: 0.5, y: 0.95))
        let layouts = CoreMarkdownProvider().documentLayout(text)
        XCTAssertEqual(controller.textView.selectedRange.location, layouts[4].startUTF16)
        // A tap near the top reveals the first body line.
        views[0].onTap?(CGPoint(x: 0.5, y: 0.05))
        XCTAssertEqual(controller.textView.selectedRange.location, layouts[3].startUTF16)
    }

    func testInlineFigureViewSitsOverItsRun() {
        let controller = MarkdownEditorController()
        hosted(controller)
        let done = expectation(description: "render lands") // inline math renders once, no probe
        let token = controller.figureCache.observeChanges { done.fulfill() }
        defer { controller.figureCache.removeObserver(token) }
        // The caret leaves the formula's line, so the formula draws over its run.
        controller.update(text: "see $a+b$ here\n\nnext\n")
        wait(for: [done], timeout: 30)
        controller.textView.selectedRange = NSRange(location: 16, length: 0)
        controller.selectionChanged()
        let views = figureViews(of: controller)
        XCTAssertEqual(views.count, 1)
        XCTAssertGreaterThan(views[0].frame.width, 10)
        XCTAssertLessThanOrEqual(views[0].frame.height, 1.6 * 16 * FigureLayout.maxInlineShare + 1)
    }

    func testLiveInlineFormulaPreviewsBelowItsLine() {
        let controller = MarkdownEditorController()
        hosted(controller)
        let done = expectation(description: "render lands")
        let token = controller.figureCache.observeChanges { done.fulfill() }
        defer { controller.figureCache.removeObserver(token) }
        controller.update(text: "see $a+b$ here\n\nnext\n")
        wait(for: [done], timeout: 30)
        // The caret goes into the formula's source: the view is a preview below the line, never over the source.
        controller.textView.selectedRange = NSRange(location: 6, length: 0)
        controller.selectionChanged()
        let views = figureViews(of: controller)
        XCTAssertEqual(views.count, 1)
        // The formula sits in the line's strip, after the caption at the column's left edge, and draws no magnifier band:
        // its view is the formula alone, under the line.
        let inset = controller.textView.textContainerInset.left
        XCTAssertGreaterThanOrEqual(views[0].frame.minX, inset + FigureLayout.previewCaptionWidth - 0.5)
        XCTAssertLessThanOrEqual(views[0].frame.height, 1.6 * 16 * FigureLayout.maxInlineShare + 1)
        XCTAssertLessThanOrEqual(views[0].frame.maxX, inset + controller.textView.textContainer.size.width + 0.5)
    }
}

/// The repro diagram renders its node labels through the bundled fonts: the simulator has no
/// readable system fonts, so without registration the labels come out blank. Renders the same
/// diagram the manual run used and checks the PNG for label ink, attaching it to look at.
final class FigureFontRegistrationTests: XCTestCase {
    func testReproDiagramRendersLabelInk() throws {
        FigureFonts.registerOnce()
        let rendered = try InkunoCore.renderMermaid(
            source: "flowchart LR\n    A[Start] --> B{Ok?}\n    B -->|yes| C[Done]",
            dark: false,
            widthPx: 600
        )
        XCTAssertGreaterThan(rendered.width, 0)
        XCTAssertGreaterThan(rendered.height, 0)
        let png = Data(rendered.png)
        let attachment = XCTAttachment(data: png, uniformTypeIdentifier: "public.png")
        attachment.name = "mermaid-labels"
        attachment.lifetime = .keepAlways
        add(attachment)
        guard let image = UIImage(data: png), let source = image.cgImage else {
            return XCTFail("the render is not an image")
        }
        let (width, height) = (source.width, source.height)
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        guard let context = CGContext(
            data: &pixels, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return XCTFail("no drawing context")
        }
        context.draw(source, in: CGRect(x: 0, y: 0, width: width, height: height))
        // Label ink (#1c1c1c): the boxes (#f3f3f3), edges (#5c5c5c) and ground (#ffffff) all stay
        // above this threshold, so dark pixels are label text.
        var ink = 0
        for offset in stride(from: 0, to: pixels.count, by: 4) {
            if pixels[offset] < 70, pixels[offset + 1] < 70, pixels[offset + 2] < 70 {
                ink += 1
            }
        }
        XCTAssertGreaterThan(ink, 200, "the node labels draw as ink, not blank boxes")
    }
}

/// Inline math draws straight onto the note: the PNG is transparent, with no box of its own,
/// in both themes.
final class FigureMathTransparencyTests: XCTestCase {
    private func alphaPixels(dark: Bool) throws -> (transparent: Int, ink: Int) {
        FigureFonts.registerOnce()
        let rendered = try renderMath(
            source: "e^{i\\pi}+1=0", display: false,
            ink: FigureInk(red: dark ? 230 : 28, green: dark ? 230 : 28, blue: dark ? 230 : 28),
            sizePt: 16
        )
        guard let image = UIImage(data: Data(rendered.png)), let source = image.cgImage else {
            throw XCTSkip("the formula is not an image")
        }
        let (width, height) = (source.width, source.height)
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        guard let context = CGContext(
            data: &pixels, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            throw XCTSkip("no drawing context")
        }
        context.draw(source, in: CGRect(x: 0, y: 0, width: width, height: height))
        var transparent = 0
        var ink = 0
        for offset in stride(from: 0, to: pixels.count, by: 4) {
            if pixels[offset + 3] < 128 {
                transparent += 1
            } else {
                // No background is painted: every opaque pixel is formula ink,
                // dark in light mode (#1c1c1c) and light in dark mode (#e6e6e6).
                ink += 1
            }
        }
        return (transparent, ink)
    }

    func testInlineMathIsTransparentInBothThemes() throws {
        for dark in [false, true] {
            let (transparent, ink) = try alphaPixels(dark: dark)
            XCTAssertGreaterThan(transparent, 50, "no boxed background in \(dark ? "dark" : "light")")
            XCTAssertGreaterThan(ink, 20, "the formula still draws its ink")
        }
    }
}
