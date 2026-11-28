import UIKit
import XCTest
@testable import Inkuno

final class FigureBlockTests: XCTestCase {
    private let provider = CoreMarkdownProvider()

    private func layouts(_ text: String) -> [LineLayout] {
        provider.documentLayout(text)
    }

    func testFindsMermaidBlock() {
        let text = "# T\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\ndone\n"
        let found = FigureBlock.detect(layouts: layouts(text), text: text)
        XCTAssertEqual(found.count, 1)
        let figure = found[0]
        XCTAssertEqual(figure.kind, .mermaid)
        XCTAssertEqual(figure.source, "flowchart LR\n  A --> B")
        XCTAssertEqual(figure.lines, 2...5)
    }

    func testMermaidInfoIsCaseInsensitiveAndIgnoresOtherFences() {
        let text = "```Mermaid\nA\n```\n\n```rust\nlet x = 1;\n```\n"
        let found = FigureBlock.detect(layouts: layouts(text), text: text)
        XCTAssertEqual(found.count, 1)
        XCTAssertEqual(found[0].kind, .mermaid)
        XCTAssertEqual(found[0].source, "A")
    }

    func testUnclosedFenceIsNoFigure() {
        let text = "```mermaid\nA --> B\n"
        XCTAssertTrue(FigureBlock.detect(layouts: layouts(text), text: text).isEmpty)
    }

    func testFindsSingleLineDisplayMath() {
        let text = "before\n\n$$\\int_0^1 x^2$$\n\nafter\n"
        let found = FigureBlock.detect(layouts: layouts(text), text: text)
        XCTAssertEqual(found.count, 1)
        XCTAssertEqual(found[0].kind, .mathDisplay)
        XCTAssertEqual(found[0].source, "\\int_0^1 x^2")
        XCTAssertEqual(found[0].lines, 2...2)
    }

    func testFindsMultilineDisplayMath() {
        let text = "$$\n\\frac{1}{2}\n$$\n"
        let found = FigureBlock.detect(layouts: layouts(text), text: text)
        XCTAssertEqual(found.count, 1)
        XCTAssertEqual(found[0].kind, .mathDisplay)
        XCTAssertEqual(found[0].source, "\n\\frac{1}{2}")
        XCTAssertEqual(found[0].lines, 0...2)
    }

    func testUnclosedDisplayMathIsNoFigure() {
        XCTAssertTrue(FigureBlock.detect(layouts: layouts("$$\nx\n"), text: "$$\nx\n").isEmpty)
    }

    func testNoMathInsideCodeBlocks() {
        // `$$x$$` in a plain fence is source, not math; in a mermaid fence it is the diagram's source.
        let text = "```\n$$x$$\n```\n\n```mermaid\n$$x$$\n```\n"
        let found = FigureBlock.detect(layouts: layouts(text), text: text)
        XCTAssertEqual(found.count, 1)
        XCTAssertEqual(found[0].kind, .mermaid)
        XCTAssertEqual(found[0].source, "$$x$$")
    }

    func testFindsInlineMath() {
        let text = "Euler's $e^{i\\pi}+1=0$ sits here.\n"
        let found = FigureBlock.detect(layouts: layouts(text), text: text)
        XCTAssertEqual(found.count, 1)
        XCTAssertEqual(found[0].kind, .mathInline)
        XCTAssertEqual(found[0].source, "e^{i\\pi}+1=0")
        let run = (text as NSString).substring(with: found[0].range)
        XCTAssertEqual(run, "$e^{i\\pi}+1=0$")
    }

    func testInlineMathSkipsCodeSpansAndDoubleDollars() {
        let text = "`$x$` and $$y$$ and $ $ and $z$.\n"
        let found = FigureBlock.detect(layouts: layouts(text), text: text)
        XCTAssertEqual(found.map(\.source), ["z"])
    }

    func testInvalidInlineStaysDetectableForTheCacheToRefuse() {
        // Detection finds the run; the render decides it is unreadable, and the line keeps its source.
        let text = "$\\unknowncommand$\n"
        let found = FigureBlock.detect(layouts: layouts(text), text: text)
        XCTAssertEqual(found.count, 1)
        XCTAssertEqual(found[0].source, "\\unknowncommand")
    }

    func testRangesAreOrdered() {
        let text = "$a$\n\n```mermaid\nB\n```\n\n$$c$$\n"
        let ranges = FigureBlock.detect(layouts: layouts(text), text: text).map(\.range.location)
        XCTAssertEqual(ranges, ranges.sorted())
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
        cache.onChange = { done.fulfill() }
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
        cache.onChange = { done.fulfill() }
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
        cache.onChange = { done.fulfill() }
        _ = cache.entry(for: request)
        wait(for: [done], timeout: 30)
        XCTAssertEqual(cache.entry(for: request), .failed)
    }

    func testStubbedRenderNeedsNoCore() {
        let cache = FigureCache()
        let image = UIImage(systemName: "square")!
        cache.render = { _ in .success((image, CGSize(width: 10, height: 10))) }
        let done = expectation(description: "stub lands")
        cache.onChange = { done.fulfill() }
        _ = cache.entry(for: mermaidRequest())
        wait(for: [done], timeout: 5)
        guard case .ready(let got, let pixels) = cache.entry(for: mermaidRequest()) else {
            return XCTFail("expected the stubbed image")
        }
        XCTAssertEqual(pixels, CGSize(width: 10, height: 10))
        XCTAssertEqual(got.size, image.size)
    }
}
