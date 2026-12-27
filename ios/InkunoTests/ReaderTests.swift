import InkunoCore
import UIKit
import XCTest
@testable import Inkuno
import InkunoMarkdown

// The package's read-only view, which other apps (hoomate) show documents with.
@MainActor
final class ReaderTests: XCTestCase {
    private let note = "# Plan\n\nSome **bold** text.\n\n## Steps\n\n- one\n- two\n\nSetext\n===\n"

    func testShowsTheTextReadOnly() {
        let reader = MarkdownReaderController()
        reader.show(text: note)
        XCTAssertEqual(reader.text, note)
        XCTAssertFalse(reader.textView.isEditable)
        XCTAssertTrue(reader.textView.isSelectable)
    }

    func testOutlineListsTheHeadingsWithTheirLines() {
        let reader = MarkdownReaderController()
        reader.show(text: note)
        XCTAssertEqual(reader.outline.map(\.title), ["Plan", "Steps", "Setext"])
        XCTAssertEqual(reader.outline.map(\.level), [1, 2, 1])
        XCTAssertEqual(reader.outline.map(\.line), [0, 4, 9])
    }

    func testModesKeepTheText() {
        let reader = MarkdownReaderController()
        reader.show(text: note)
        for mode in MarkdownReaderMode.allCases {
            reader.mode = mode
            XCTAssertEqual(reader.text, note)
        }
        XCTAssertEqual(MarkdownReaderMode.allCases.map(\.title), ["Read", "Live", "Source"])
    }

    // A note with more figures than the cache keeps: each figure renders once. When the cache dropped a figure the
    // note still shows, every landing asked for a dropped one again, and the main thread never came to rest.
    func testANoteWithManyFiguresComesToRest() {
        let count = FigureCache.capacity + 16
        let reader = MarkdownReaderController()
        let renders = Counter()
        let image = UIImage(systemName: "square")!
        reader.figureCache.render = { _ in
            renders.add()
            return .success((image, CGSize(width: 60, height: 60)))
        }
        let window = show((0..<count).map { "Line $x_{\($0)}$ here" }.joined(separator: "\n\n"), in: reader)
        settle(3)
        XCTAssertEqual(renders.value, count)
        window.isHidden = true
    }

    // Renders that land close together share a styling pass: one pass over every figure line per landing made a
    // note with N figures cost N passes.
    func testLandingsShareAStylingPass() {
        let count = 40
        let provider = CountingProvider()
        let reader = MarkdownReaderController(provider: provider)
        let image = UIImage(systemName: "square")!
        reader.figureCache.render = { _ in .success((image, CGSize(width: 60, height: 60))) }
        let window = show((0..<count).map { "Line $x_{\($0)}$ here" }.joined(separator: "\n\n"), in: reader)
        settle(2)
        // The passes of the load (the text, its first width) and a few for the landings.
        XCTAssertLessThan(provider.styled.value, count * 12)
        // The last landing is drawn.
        XCTAssertEqual(reader.textView.subviews.filter { $0 is FigureView }.count, count)
        window.isHidden = true
    }

    private func show(_ text: String, in reader: MarkdownReaderController) -> UIWindow {
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        reader.textView.frame = window.bounds
        window.addSubview(reader.textView)
        window.isHidden = false
        reader.show(text: text)
        return window
    }

    private func settle(_ seconds: TimeInterval) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}

/// A count the render queue and the main thread both touch.
private final class Counter {
    private let lock = NSLock()
    private var count = 0
    var value: Int { lock.withLock { count } }
    func add() { lock.withLock { count += 1 } }
}

/// The core's provider, counting the lines it styles.
private struct CountingProvider: MarkdownLayoutProvider {
    let styled = Counter()
    private let core = CoreMarkdownProvider()
    func documentLayout(_ text: String) -> [LineLayout] { core.documentLayout(text) }
    func lineImages(line: String) -> [ImageRun] { core.lineImages(line: line) }
    func styleRuns(line: String) -> [StyleRun] {
        styled.add()
        return core.styleRuns(line: line)
    }
    func codeStyleRuns(line: String, lang: String) -> [StyleRun] { core.codeStyleRuns(line: line, lang: lang) }
    func onEnter(line: String, colUTF16: Int, inFence: Bool, quoted: Bool) -> EnterOutcome {
        core.onEnter(line: line, colUTF16: colUTF16, inFence: inFence, quoted: quoted)
    }
    func indent(_ text: String, rangeUTF16: NSRange, outdent: Bool) -> (newText: String, newRange: NSRange) {
        core.indent(text, rangeUTF16: rangeUTF16, outdent: outdent)
    }
}
