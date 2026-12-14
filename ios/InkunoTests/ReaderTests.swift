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
}
