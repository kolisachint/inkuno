import SwiftUI
import UIKit
import XCTest
@testable import Inkuno
import InkunoMarkdown

final class EditorStylerTests: XCTestCase {
    private let light = UITraitCollection(userInterfaceStyle: .light)
    private let provider = CoreMarkdownProvider()

    /// Styles every line of `text`, with the caret on `caretLine`.
    private func styled(_ text: String, caretLine: Int?, showMarkers: Bool = true) -> NSMutableAttributedString {
        let storage = NSMutableAttributedString(string: text, attributes: [.font: UIFont.systemFont(ofSize: 16)])
        let layouts = provider.documentLayout(text)
        let styler = MarkdownStyler(provider: provider, textSize: 16, showMarkersOnCaretLine: showMarkers, traits: light)
        styler.style(storage, layouts: layouts, lines: Array(layouts.indices), caretLine: caretLine)
        return storage
    }

    private func location(of needle: String, in text: String) -> Int {
        let range = (text as NSString).range(of: needle)
        XCTAssertNotEqual(range.location, NSNotFound, "\(needle) not in text")
        return range.location
    }

    private func font(_ storage: NSAttributedString, _ index: Int) -> UIFont {
        storage.attribute(.font, at: index, effectiveRange: nil) as! UIFont
    }

    private func color(_ storage: NSAttributedString, _ index: Int) -> UIColor {
        storage.attribute(.foregroundColor, at: index, effectiveRange: nil) as! UIColor
    }

    private func isHidden(_ storage: NSAttributedString, _ index: Int) -> Bool {
        font(storage, index).pointSize < 0.1 && color(storage, index) == .clear
    }

    private func resolved(_ token: Color) -> UIColor {
        UIColor(token).resolvedColor(with: light)
    }

    // MARK: Hidden and visible markers

    func testMarkersAreHiddenOffTheCaretLine() {
        let text = "# Title\n\nsome **bold** text"
        let storage = styled(text, caretLine: 1)

        XCTAssertTrue(isHidden(storage, 0), "# should be hidden")
        XCTAssertTrue(isHidden(storage, 1), "the space after # should be hidden")
        XCTAssertEqual(font(storage, 2).pointSize, 32, accuracy: 0.01)
        // InkFont.serif falls back to the system serif when the bundled face fails to load, so the family alone would pass
        // either way: the bundled face must load too.
        XCTAssertNotNil(UIFont(name: "SourceSerif4-Semibold", size: 12), "the bundled serif face is registered")
        XCTAssertEqual(font(storage, 2).familyName, InkFont.serif(size: 32).familyName, "H1 is the serif face")
        let stars = location(of: "**", in: text)
        XCTAssertTrue(isHidden(storage, stars))
        XCTAssertTrue(isHidden(storage, stars + 1))
        XCTAssertEqual(font(storage, location(of: "bold", in: text)).pointSize, 16, accuracy: 0.01)
    }

    // MARK: The desktop's tokens (docs/design/typography.md §1)

    private func paragraphStyle(_ storage: NSAttributedString, _ index: Int) -> NSParagraphStyle {
        storage.attribute(.paragraphStyle, at: index, effectiveRange: nil) as! NSParagraphStyle
    }

    func testBodyLinesHaveTheDesktopsAbsoluteHeight() {
        let text = "one\ntwo"
        let storage = styled(text, caretLine: 0)
        let body = paragraphStyle(storage, location(of: "two", in: text))

        XCTAssertEqual(body.lineHeightMultiple, 0)
        XCTAssertEqual(body.minimumLineHeight, 27, accuracy: 0.01, "body 27 on 16")
        XCTAssertEqual(body.maximumLineHeight, 27, accuracy: 0.01)
    }

    func testHeadingLinesAreTheirSizeTimesTheirLeading() {
        let storage = styled("# Title\n\nbody", caretLine: 2)

        XCTAssertEqual(paragraphStyle(storage, 2).minimumLineHeight, 32 * 1.2, accuracy: 0.01, "H1 32 at 1.2")
        XCTAssertEqual(paragraphStyle(storage, 2).maximumLineHeight, 32 * 1.2, accuracy: 0.01)
    }

    func testTheBlockGapComesAboveABodyBlock() {
        let text = "one\ntwo"
        let storage = styled(text, caretLine: 0)

        XCTAssertEqual(paragraphStyle(storage, 0).paragraphSpacingBefore, 0, accuracy: 0.01, "the first line has no gap")
        XCTAssertEqual(paragraphStyle(storage, location(of: "two", in: text)).paragraphSpacingBefore, 9, accuracy: 0.01)
    }

    func testABlankLineBetweenBlocksIsOnlyTheGap() {
        let text = "one\n\ntwo"
        let storage = styled(text, caretLine: 0)
        let blank = paragraphStyle(storage, 4)

        XCTAssertEqual(blank.minimumLineHeight, 9, accuracy: 0.01, "a collapsed blank line is the 9 point gap")
        XCTAssertEqual(blank.maximumLineHeight, 9, accuracy: 0.01)
        XCTAssertEqual(paragraphStyle(storage, location(of: "two", in: text)).paragraphSpacingBefore, 0, accuracy: 0.01,
                       "the block after a collapsed line takes the gap that line gives")
    }

    func testTheCaretsBlankLineKeepsItsRoom() {
        let text = "one\n\ntwo"
        let storage = styled(text, caretLine: 1)

        XCTAssertEqual(paragraphStyle(storage, 4).minimumLineHeight, 27, accuracy: 0.01)
        XCTAssertEqual(paragraphStyle(storage, location(of: "two", in: text)).paragraphSpacingBefore, 9, accuracy: 0.01)
    }

    func testATitleTakesItsRoomLessTheGapOfABlankLineBeforeIt() {
        let text = "one\n\n## two"
        let storage = styled(text, caretLine: 0)

        // H2's room is 22 on 16, less the 9 of the blank line before it.
        XCTAssertEqual(paragraphStyle(storage, location(of: "two", in: text)).paragraphSpacingBefore, 13, accuracy: 0.01)
    }

    func testMarkersShowFaintOnTheCaretLine() {
        let storage = styled("# Title\n\nsome **bold**", caretLine: 0)

        XCTAssertFalse(isHidden(storage, 0))
        XCTAssertEqual(color(storage, 0), resolved(InkColor.faint))
        XCTAssertEqual(color(storage, 2), resolved(InkColor.ink))
    }

    func testTheSettingOffHidesMarkersOnTheCaretLineToo() {
        let storage = styled("# Title\n\nsome", caretLine: 0, showMarkers: false)

        XCTAssertTrue(isHidden(storage, 0))
    }

    func testOnlyTheGivenLinesAreRestyled() {
        let text = "# Title\nbody"
        let storage = styled(text, caretLine: 0)
        let layouts = provider.documentLayout(text)
        let styler = MarkdownStyler(provider: provider, textSize: 15, showMarkersOnCaretLine: true, traits: light)

        // Line 1 gets the caret; line 0 is not among the lines given, so it keeps its live look.
        styler.style(storage, layouts: layouts, lines: [1], caretLine: 1)

        XCTAssertEqual(color(storage, 0), resolved(InkColor.faint))
        XCTAssertFalse(isHidden(storage, 0))
    }

    // MARK: Lists, tasks, fences, inline spans

    func testBulletDashBecomesAGlyphOffTheCaretLine() {
        let storage = styled("- item\n- other", caretLine: 1)

        XCTAssertEqual(storage.attribute(.inkunoGlyph, at: 0, effectiveRange: nil) as? NSNumber, NSNumber(value: MarkdownGlyph.bullet.rawValue))
        XCTAssertTrue(isHidden(storage, 1), "the space after the dash should be hidden")
        XCTAssertNil(storage.attribute(.inkunoGlyph, at: 7, effectiveRange: nil))
    }

    func testBulletDashIsPlainTextOnTheCaretLine() {
        let storage = styled("- item\n- other", caretLine: 0)

        XCTAssertNil(storage.attribute(.inkunoGlyph, at: 0, effectiveRange: nil))
        XCTAssertEqual(color(storage, 0), resolved(InkColor.faint))
    }

    func testIndentationOfANestedItemStaysVisible() {
        let storage = styled("- a\n  - b", caretLine: 0)

        XCTAssertFalse(isHidden(storage, 4))
        XCTAssertFalse(isHidden(storage, 5))
        XCTAssertNotNil(storage.attribute(.inkunoGlyph, at: 6, effectiveRange: nil))
    }

    func testTaskBoxesAreGlyphsAndCheckedTextIsStruck() {
        let text = "- [ ] open\n- [x] done"
        let storage = styled(text, caretLine: nil)

        XCTAssertEqual(storage.attribute(.inkunoGlyph, at: 0, effectiveRange: nil) as? NSNumber, NSNumber(value: MarkdownGlyph.openTask.rawValue))
        XCTAssertEqual(storage.attribute(.inkunoGlyph, at: location(of: "- [x]", in: text), effectiveRange: nil) as? NSNumber, NSNumber(value: MarkdownGlyph.checkedTask.rawValue))
        XCTAssertNil(storage.attribute(.strikethroughStyle, at: location(of: "open", in: text), effectiveRange: nil))
        XCTAssertNotNil(storage.attribute(.strikethroughStyle, at: location(of: "done", in: text), effectiveRange: nil))
    }

    // MARK: Tables

    func testTableOffTheCaretHidesOuterPipesAndTheDelimiterRow() {
        let text = "| a | b |\n| - | - |\n| 1 | two |\n\nafter"
        let storage = styled(text, caretLine: 4)
        let delimiter = (text as NSString).range(of: "| - |").location

        XCTAssertTrue(isHidden(storage, 0), "the leading pipe")
        XCTAssertTrue(isHidden(storage, delimiter), "the delimiter row collapses")
        XCTAssertTrue(isHidden(storage, delimiter + 3), "the delimiter row collapses")
        XCTAssertFalse(isHidden(storage, location(of: "a", in: text)))
        XCTAssertEqual(color(storage, location(of: "after", in: text)), resolved(InkColor.ink))
    }

    func testTableColumnsArePaddedToTheirWidestCell() {
        // The first column's widest cell is " ab ", so the narrower " 1 " below takes the difference in its pipe's kern:
        // each cell with its pipe reaches the same column edge.
        let text = "| ab | b |\n| - | - |\n| 1 | two |"
        let storage = styled(text, caretLine: nil)
        let widest = (text as NSString).range(of: "| b").location
        let narrow = (text as NSString).range(of: "| two").location
        let widestKern = storage.attribute(.kern, at: widest, effectiveRange: nil) as? CGFloat ?? 0
        let narrowKern = storage.attribute(.kern, at: narrow, effectiveRange: nil) as? CGFloat ?? 0
        let face = font(storage, location(of: "ab", in: text))
        // Each cell as drawn, in its own row's face (the header is semibold): the leading space after the outer pipe
        // is hidden, so a cell is its text and the space before its pipe.
        let widestCell = storage.attributedSubstring(from: NSRange(location: location(of: "ab", in: text), length: 3)).size().width
        let narrowCell = storage.attributedSubstring(from: NSRange(location: location(of: "1", in: text), length: 2)).size().width

        XCTAssertGreaterThan(narrowKern, widestKern)
        XCTAssertEqual(widestCell + widestKern, narrowCell + narrowKern, accuracy: 0.01)
        XCTAssertFalse(face.fontDescriptor.symbolicTraits.contains(.traitMonoSpace), "the table is set in the text face")
    }

    func testInlineCodeIsTheCodeFaceAtTheInlineScaleOfItsLine() {
        let text = "some `code` here\n\n| a `b` |\n| - |\n| `c` |"
        let storage = styled(text, caretLine: nil)
        let codeFamily = InkFont.ui(.code, size: 12).familyName
        let tableSize = InkType.tablePoints * 16 / InkType.bodyPoints

        let body = font(storage, location(of: "code", in: text))
        XCTAssertEqual(body.familyName, codeFamily)
        XCTAssertEqual(body.pointSize, 16 * InkType.inlineCodeScale, accuracy: 0.01, "inline code sits at Inter's size")
        XCTAssertEqual(font(storage, location(of: "some", in: text)).pointSize, 16, accuracy: 0.01)
        XCTAssertNotNil(storage.attribute(.backgroundColor, at: location(of: "code", in: text), effectiveRange: nil))

        let header = font(storage, location(of: "b`", in: text))
        XCTAssertEqual(header.familyName, codeFamily, "the header's semibold keeps inline code in the code face")
        XCTAssertEqual(header.pointSize, tableSize * InkType.inlineCodeScale, accuracy: 0.01)
        let cell = font(storage, location(of: "c`", in: text))
        XCTAssertEqual(cell.familyName, codeFamily)
        XCTAssertEqual(cell.pointSize, tableSize * InkType.inlineCodeScale, accuracy: 0.01)
        XCTAssertEqual(font(storage, location(of: "a `", in: text)).pointSize, tableSize, accuracy: 0.01)
    }

    func testTheCaretOnATableShowsItsRawMarkdown() {
        let text = "| a | b |\n| - | - |\n| 1 | two |"
        let storage = styled(text, caretLine: 1)

        XCTAssertFalse(isHidden(storage, 0))
        XCTAssertFalse(isHidden(storage, (text as NSString).range(of: "| -").location))
    }

    func testTableRowsCarryTheirPlaceAndOneWidth() {
        let text = "| a | b |\n| - | - |\n| 1 | two |\n\nafter"
        let storage = styled(text, caretLine: 4)
        func mark(_ needle: String) -> TableRowMark? {
            storage.attribute(.inkTableRow, at: location(of: needle, in: text), effectiveRange: nil) as? TableRowMark
        }

        let header = mark("| a")
        let last = mark("| 1")
        XCTAssertEqual(header?.isHeader, true)
        XCTAssertEqual(header?.isLast, false)
        XCTAssertEqual(last?.isHeader, false)
        XCTAssertEqual(last?.isLast, true)
        XCTAssertNil(storage.attribute(.inkTableRow, at: location(of: "| -", in: text), effectiveRange: nil))
        XCTAssertNil(storage.attribute(.inkTableRow, at: location(of: "after", in: text), effectiveRange: nil))
        XCTAssertNotNil(header)
        XCTAssertEqual(header?.width, last?.width)
        XCTAssertGreaterThan(header?.width ?? 0, 0)
        XCTAssertNil(storage.attribute(.underlineStyle, at: location(of: "a", in: text), effectiveRange: nil),
                     "the rules are drawn by the layout, not underlined")
    }

    func testTableTextIsInsetFromItsBorder() {
        let text = "| a | b |\n| - | - |\n| 1 | two |"
        let storage = styled(text, caretLine: nil)
        let style = storage.attribute(.paragraphStyle, at: location(of: "a", in: text), effectiveRange: nil) as? NSParagraphStyle

        XCTAssertEqual(style?.firstLineHeadIndent, MarkdownStyler.tablePadding)
        XCTAssertEqual(style?.headIndent, MarkdownStyler.tablePadding)
    }

    func testTableLastCellEndsAtTheBorder() {
        let text = "| a | b |\n| - | - |\n| 1 | two |"
        let storage = styled(text, caretLine: nil)

        XCTAssertTrue(isHidden(storage, (text as NSString).range(of: "b |").location + 1), "the space before the trailing pipe")
        XCTAssertFalse(isHidden(storage, location(of: "b", in: text)))
    }

    func testTheCollapsedDelimiterRowTakesNoHeight() {
        let text = "| a | b |\n| - | - |\n| 1 | two |"
        let storage = styled(text, caretLine: nil)
        let delimiter = paragraphStyle(storage, location(of: "| -", in: text))

        XCTAssertEqual(delimiter.minimumLineHeight, MarkdownStyler.collapsedLineHeight)
        XCTAssertEqual(delimiter.maximumLineHeight, MarkdownStyler.collapsedLineHeight)
        XCTAssertEqual(delimiter.paragraphSpacing, 0)
        XCTAssertEqual(delimiter.paragraphSpacingBefore, 0)
    }

    func testTableRowsArePaddedAboveAndBelow() {
        let text = "| a | b |\n| - | - |\n| 1 | two |"
        let storage = styled(text, caretLine: nil)
        // The table line at the reference size 16 holds each row's text, which sits centred in it; the padding above and
        // below each row is paragraph spacing, so the text is not pushed to one edge of a taller line.
        let line = InkType.tableLine * 16 / InkType.bodyPoints
        let header = paragraphStyle(storage, location(of: "a", in: text))
        let body = paragraphStyle(storage, location(of: "1", in: text))

        XCTAssertEqual(header.minimumLineHeight, line, accuracy: 0.01)
        XCTAssertEqual(body.minimumLineHeight, header.minimumLineHeight, accuracy: 0.01)
        XCTAssertEqual(body.maximumLineHeight, body.minimumLineHeight, accuracy: 0.01)
        XCTAssertEqual(header.paragraphSpacingBefore, MarkdownStyler.tableRowPadding, accuracy: 0.01)
        XCTAssertEqual(header.paragraphSpacing, MarkdownStyler.tableRowPadding, accuracy: 0.01)
        XCTAssertEqual(body.paragraphSpacingBefore, MarkdownStyler.tableRowPadding, accuracy: 0.01)
    }

    func testAPlainQuoteLineCarriesItsBarAndIndentsItsText() {
        let text = "> quoted\n\nafter"
        let storage = styled(text, caretLine: nil)
        let at = location(of: "quoted", in: text)

        XCTAssertNotNil(storage.attribute(.inkQuote, at: at, effectiveRange: nil))
        XCTAssertNil(storage.attribute(.inkQuote, at: location(of: "after", in: text), effectiveRange: nil))
        XCTAssertEqual(paragraphStyle(storage, at).firstLineHeadIndent, MarkdownLayoutFragment.quotePadding)
        XCTAssertEqual(paragraphStyle(storage, at).headIndent, MarkdownLayoutFragment.quotePadding)
    }

    func testTableHasNoRowMarkWhileTheCaretIsOnIt() {
        let text = "| a | b |\n| - | - |\n| 1 | two |"
        let storage = styled(text, caretLine: 1)

        XCTAssertNil(storage.attribute(.inkTableRow, at: location(of: "| a", in: text), effectiveRange: nil))
    }

    func testEveryRowOfALiveTableHasTheSameSpacingAbove() {
        // The caret on the table shows its raw rows, with no grid: no row takes the grid's padding, so all of them
        // keep the same space above (none, within a block).
        let text = "para\n\n| a | b |\n| - | - |\n| 1 | two |"
        let storage = styled(text, caretLine: 3)
        let spacings = ["| a", "| -", "| 1"].map {
            paragraphStyle(storage, location(of: $0, in: text)).paragraphSpacingBefore
        }

        XCTAssertNil(storage.attribute(.inkTableRow, at: location(of: "| a", in: text), effectiveRange: nil))
        XCTAssertEqual(spacings[0], spacings[1], accuracy: 0.01)
        XCTAssertEqual(spacings[1], spacings[2], accuracy: 0.01)
        XCTAssertEqual(spacings[0], 0, accuracy: 0.01)
    }

    func testTableFirstCellStartsAtTheMargin() {
        let text = "| a | b |\n| - | - |\n| 1 | two |"
        let storage = styled(text, caretLine: nil)

        XCTAssertTrue(isHidden(storage, 0), "the leading pipe")
        XCTAssertTrue(isHidden(storage, 1), "the space after the leading pipe")
        XCTAssertFalse(isHidden(storage, location(of: "a", in: text)))
        let second = (text as NSString).range(of: "| 1").location
        XCTAssertTrue(isHidden(storage, second + 1), "the space after the leading pipe of the body row")
    }

    func testCheckedTaskContentIsStruck() {
        let text = "- [x] done"
        let storage = styled(text, caretLine: 1)

        let index = location(of: "done", in: text)
        XCTAssertEqual(storage.attribute(.strikethroughStyle, at: index, effectiveRange: nil) as? Int,
                       NSUnderlineStyle.single.rawValue)
    }

    func testLinkAndTagAreStyled() {
        let text = "see [site](https://x.y) #tag"
        let storage = styled(text, caretLine: 1)

        XCTAssertEqual(color(storage, location(of: "site", in: text)), resolved(InkColor.link))
        XCTAssertEqual(storage.attribute(.backgroundColor, at: location(of: "tag", in: text), effectiveRange: nil) as? UIColor,
                       resolved(InkColor.accent.opacity(0.10)))
        XCTAssertEqual(color(storage, location(of: "tag", in: text)), resolved(InkColor.accent))
        XCTAssertTrue(isHidden(storage, location(of: "](", in: text)))
    }

    func testTaskPriorityAndRepeatAreColouredPills() {
        let text = "- [ ] Walk every day p1"
        let storage = styled(text, caretLine: 1)

        XCTAssertEqual(color(storage, location(of: "p1", in: text)), resolved(InkColor.alertCaution))
        XCTAssertEqual(storage.attribute(.backgroundColor, at: location(of: "p1", in: text), effectiveRange: nil) as? UIColor,
                       resolved(InkColor.alertCaution.opacity(0.11)))
        XCTAssertEqual(color(storage, location(of: "every", in: text)), resolved(InkColor.soft))
    }

    func testFenceMarkersAreHiddenWhileTheCaretIsOutsideTheBlock() {
        let text = "```\ncode\n```\nafter"
        let storage = styled(text, caretLine: 3)

        XCTAssertTrue(isHidden(storage, 0))
        XCTAssertTrue(isHidden(storage, location(of: "```\nafter", in: text)), "the closing fence is hidden too")
        XCTAssertEqual(font(storage, location(of: "code", in: text)).pointSize, 14, accuracy: 0.01)
    }

    func testFenceLinesShowWhileTheCaretIsAnywhereInTheBlock() {
        let text = "```rust\ncode\n```\nafter"
        for caret in [0, 1, 2] {
            let storage = styled(text, caretLine: caret)
            XCTAssertFalse(isHidden(storage, 0), "the opening fence shows with the caret on line \(caret)")
            XCTAssertFalse(isHidden(storage, location(of: "```\nafter", in: text)), "the closing fence shows with the caret on line \(caret)")
        }
        XCTAssertEqual(color(styled(text, caretLine: 1), 0), resolved(InkColor.faint), "the live fence reads as syntax")
        XCTAssertTrue(isHidden(styled(text, caretLine: 1, showMarkers: false), 0), "with the setting off the fences stay hidden")
    }

    func testCodeBlockLinesCarryTheirBlockMarkWithoutAGlyphBackground() {
        let text = "```\ncode\n```\nafter"
        let storage = styled(text, caretLine: nil)

        let first = storage.attribute(.inkCodeBlock, at: 0, effectiveRange: nil) as? CodeBlockMark
        let body = storage.attribute(.inkCodeBlock, at: location(of: "code", in: text), effectiveRange: nil) as? CodeBlockMark
        let last = storage.attribute(.inkCodeBlock, at: location(of: "```\nafter", in: text), effectiveRange: nil) as? CodeBlockMark
        XCTAssertEqual([first?.isFirst, first?.isLast], [true, false])
        XCTAssertEqual([body?.isFirst, body?.isLast], [false, false])
        XCTAssertEqual([last?.isFirst, last?.isLast], [false, true])
        XCTAssertNil(storage.attribute(.inkCodeBlock, at: location(of: "after", in: text), effectiveRange: nil))
        XCTAssertNil(storage.attribute(.backgroundColor, at: 0, effectiveRange: nil), "the fill is drawn over the full width, not per glyph")
    }

    func testCodeBlocksAreTheRangesOfTheirLinesWithFences() {
        let layouts = provider.documentLayout("```\na\n```\n```\nb\n```\ntext")
        XCTAssertEqual(layouts.codeBlocks, [0...2, 3...5])
        XCTAssertEqual(layouts.codeBlock(containing: 4), 3...5)
        XCTAssertNil(layouts.codeBlock(containing: 6))
    }

    func testLayoutCarriesTheCoresTableAndCalloutBlocks() {
        let layouts = provider.documentLayout("| a |\n| - |\n> [!NOTE] Hi\n> body\n```rust\nlet x\n```")
        XCTAssertEqual(layouts.tableBlock(containing: 1), 0...1)
        XCTAssertEqual(layouts[2].callout, "note")
        XCTAssertEqual(layouts[2].calloutMarker, 2..<9)
        XCTAssertEqual(layouts[3].callout, "note")
        XCTAssertNil(layouts[3].calloutMarker)
        XCTAssertEqual(layouts[5].codeLang, "rust")
    }

    func testTheCopyButtonSitsInsideTheBlockFill() {
        let frame = MarkdownLayoutFragment.copyButtonFrame(top: 40, lineHeight: 30, containerRight: 300)
        XCTAssertEqual(frame.maxX, 300 - MarkdownLayoutFragment.copyButtonInset)
        XCTAssertEqual(frame.midY, 55, "centred on the first line of the line that holds it")
        XCTAssertEqual(frame.size, CGSize(width: 26, height: 26))
    }

    /// The copy button sits on the first code line while the opening fence is hidden, so the fence stays a thin band
    /// of fill and adds no blank line; on the opening fence while it shows, or when the block has no code line.
    func testTheCopyButtonLineAndTheHiddenFenceBand() {
        let text = "```\ncode\n```\nafter"
        func mark(_ storage: NSAttributedString, _ at: Int) -> CodeBlockMark? {
            storage.attribute(.inkCodeBlock, at: at, effectiveRange: nil) as? CodeBlockMark
        }
        func lineHeight(_ storage: NSAttributedString, _ at: Int) -> CGFloat? {
            (storage.attribute(.paragraphStyle, at: at, effectiveRange: nil) as? NSParagraphStyle)?.maximumLineHeight
        }
        let hidden = styled(text, caretLine: 3)
        let code = location(of: "code", in: text)
        let closing = location(of: "```\nafter", in: text)
        XCTAssertEqual(mark(hidden, 0)?.holdsCopyButton, false)
        XCTAssertEqual(mark(hidden, code)?.holdsCopyButton, true)
        XCTAssertEqual(lineHeight(hidden, 0), MarkdownLayoutFragment.fencePadding)
        XCTAssertEqual(lineHeight(hidden, closing), MarkdownLayoutFragment.fencePadding)

        let live = styled(text, caretLine: 1)
        XCTAssertEqual(mark(live, 0)?.holdsCopyButton, true)
        XCTAssertEqual(mark(live, code)?.holdsCopyButton, false)
        // The code line at the test's text size (16, the reference body): a shown fence line is code text.
        XCTAssertEqual(lineHeight(live, 0), InkType.codeLine * 16 / InkType.bodyPoints, "a shown fence takes the code line height")

        let empty = styled("```\n```\nafter", caretLine: 2)
        XCTAssertEqual(mark(empty, 0)?.holdsCopyButton, true)
        XCTAssertEqual(lineHeight(empty, 0), MarkdownLayoutFragment.copyButtonSize + 2 * MarkdownLayoutFragment.copyButtonInset)
    }

    func testTheCopyButtonHitAreaIs44Points() {
        let button = MarkdownLayoutFragment.copyButtonFrame(top: 40, lineHeight: 20, containerRight: 300)
        let hit = MarkdownLayoutFragment.copyButtonHitFrame(for: button)
        XCTAssertEqual(hit.size, CGSize(width: 44, height: 44))
        XCTAssertEqual(hit.midX, button.midX, accuracy: 0.01)
        XCTAssertEqual(hit.midY, button.midY, accuracy: 0.01)
    }

    // MARK: Text and attributes stay in sync

    func testTextIsNotChangedByStyling() {
        let text = "# Title\n- [ ] task\n**bold**"
        let storage = styled(text, caretLine: 2)

        XCTAssertEqual(storage.string, text)
    }

    func testTextChangeFindsTheEditedPart() {
        let change = TextChange(from: NSString(string: "hello world"), to: NSString(string: "hello big world"))

        XCTAssertEqual(change.prefix, 6)
        XCTAssertEqual(change.oldEnd, 6)
        XCTAssertEqual(change.newEnd, 10)
        XCTAssertEqual(change.map(8), 12)
    }

    // MARK: Code lines, quiet text and dates

    func testInlineStylesAreNotAppliedInsideCodeLines() {
        let text = "```\nlet **x** = `y`\n```\nafter"
        let storage = styled(text, caretLine: 3)

        let stars = location(of: "**x", in: text)
        XCTAssertFalse(isHidden(storage, stars), "the stars of a code line are code, not markers")
        XCTAssertFalse(isHidden(storage, location(of: "`y", in: text)), "backticks in code stay")
        XCTAssertEqual(font(storage, stars).pointSize, 14, accuracy: 0.01, "code lines keep the code size")
        XCTAssertNil(storage.attribute(.strikethroughStyle, at: stars, effectiveRange: nil))
    }

    func testCodeLinesTakeTheSyntaxColours() {
        let text = "```rust\nlet s = \"a\";\n```\nafter"
        let storage = styled(text, caretLine: 3)

        XCTAssertEqual(color(storage, location(of: "let", in: text)), resolved(InkColor.syntaxKeyword))
        XCTAssertEqual(color(storage, location(of: "\"a\"", in: text)), resolved(InkColor.syntaxString))
    }

    func testLinkAddressIsHiddenOffTheCaretLine() {
        let text = "see [site](https://x.y)\nnext"
        let storage = styled(text, caretLine: 1)

        XCTAssertTrue(isHidden(storage, location(of: "https", in: text)), "a link address is quiet, hidden off the caret line")
        XCTAssertEqual(color(storage, location(of: "site", in: text)), resolved(InkColor.link), "the link text stays")
    }

    func testLinkAddressShowsOnTheCaretLine() {
        let text = "see [site](https://x.y)\nnext"
        let storage = styled(text, caretLine: 0)

        XCTAssertFalse(isHidden(storage, location(of: "https", in: text)))
    }

    func testFrontMatterKeepsItsQuietTextVisible() {
        let text = "---\nsource: [x](https://x.y)\n---\n# Title"
        let storage = styled(text, caretLine: 3)

        XCTAssertFalse(isHidden(storage, location(of: "https", in: text)), "front matter is read as it is")
    }

    func testAtDatesKeepTheAccent() {
        let text = "meet @2026-11-24 and @nonsense\nnext"
        let storage = styled(text, caretLine: 1)

        XCTAssertEqual(color(storage, location(of: "2026-11-24", in: text)), resolved(InkColor.accent))
        XCTAssertNotEqual(color(storage, location(of: "nonsense", in: text)), resolved(InkColor.accent))
    }

    // MARK: Blocks in a quote: their content kind, offset by the markers

    func testTheLayoutGivesEachQuotedLineTheKindOfItsContent() {
        let layouts = provider.documentLayout("> ```rust\n> let x = 1;\n> ```\n> | a |\n> plain")
        XCTAssertEqual(layouts.map(\.content), [.fence, .code, .fence, .table, .quote])
        XCTAssertEqual(layouts.map(\.kind), [.quote, .quote, .quote, .quote, .quote], "the bar reads the quote")
        XCTAssertEqual(layouts[1].codeLang, "rust")
        XCTAssertEqual(layouts.map(\.quotePrefixUTF16), [2, 2, 2, 2, 2])
    }

    func testAQuotedFenceIsAStyledCodeBlockInItsQuote() {
        let text = "> ```rust\n> let x = 1;\n> ```\n\nafter"
        let storage = styled(text, caretLine: 4)
        let code = location(of: "let", in: text)

        // The markers and the fences are hidden off the caret, as a top-level fence's are.
        XCTAssertTrue(isHidden(storage, 0), "the quote marker")
        XCTAssertTrue(isHidden(storage, location(of: "```rust", in: text)), "the opening fence")
        XCTAssertTrue(isHidden(storage, location(of: "```\n\nafter", in: text)), "the closing fence")
        XCTAssertEqual(font(storage, code).pointSize, 14, accuracy: 0.01, "code keeps the code size")
        // The fill starts past the quote's bar, and the text past the fill's edge.
        let mark = storage.attribute(.inkCodeBlock, at: code, effectiveRange: nil) as? CodeBlockMark
        XCTAssertEqual(mark?.inset, MarkdownLayoutFragment.quotePadding)
        XCTAssertNotNil(storage.attribute(.inkQuote, at: code, effectiveRange: nil), "the quote's bar stays")
        XCTAssertEqual(paragraphStyle(storage, code).firstLineHeadIndent,
                       MarkdownLayoutFragment.quotePadding + MarkdownLayoutFragment.codePadding)
        XCTAssertEqual(paragraphStyle(storage, code).headIndent, paragraphStyle(storage, code).firstLineHeadIndent)
    }

    func testAQuotedCodeLineIsColouredAfterItsMarkers() {
        let text = "> ```rust\n> let s = \"a\";\n> ```\n\nafter"
        let storage = styled(text, caretLine: 4)

        XCTAssertEqual(color(storage, location(of: "let", in: text)), resolved(InkColor.syntaxKeyword))
        XCTAssertEqual(color(storage, location(of: "\"a\"", in: text)), resolved(InkColor.syntaxString))
    }

    func testAQuotedTableIsAGridInItsQuote() {
        let text = "> | a | b |\n> | - | - |\n> | 1 | two |\n\nafter"
        let storage = styled(text, caretLine: 4)
        let a = location(of: "a", in: text)

        XCTAssertTrue(isHidden(storage, 0), "the quote marker")
        XCTAssertTrue(isHidden(storage, (text as NSString).range(of: "| - |").location), "the delimiter row collapses")
        XCTAssertFalse(isHidden(storage, a))
        let mark = storage.attribute(.inkTableRow, at: location(of: "| a", in: text), effectiveRange: nil) as? TableRowMark
        XCTAssertEqual(mark?.inset, MarkdownLayoutFragment.quotePadding)
        XCTAssertEqual(paragraphStyle(storage, a).firstLineHeadIndent,
                       MarkdownLayoutFragment.quotePadding + MarkdownStyler.tablePadding)
        XCTAssertNotNil(storage.attribute(.inkQuote, at: a, effectiveRange: nil))
    }

    func testACodeBlockInAnAlertIsInsetPastTheCallout() {
        let text = "> [!NOTE]\n> ```\n> x\n> ```\n\nafter"
        let storage = styled(text, caretLine: 5)
        let code = location(of: "x", in: text)

        let mark = storage.attribute(.inkCodeBlock, at: code, effectiveRange: nil) as? CodeBlockMark
        XCTAssertEqual(mark?.inset, CalloutMark.padding)
        XCTAssertNotNil(storage.attribute(.inkCallout, at: code, effectiveRange: nil), "the alert's box stays")
        XCTAssertEqual(paragraphStyle(storage, code).firstLineHeadIndent,
                       CalloutMark.padding + MarkdownLayoutFragment.codePadding)
    }

    func testAFigureInAQuoteIsInsetPastItsQuote() {
        let layouts = provider.documentLayout("> $$\n> x\n> $$\n\nafter")
        XCTAssertEqual(MarkdownStyler.quoteInset(of: layouts[0]), MarkdownLayoutFragment.quotePadding)
        XCTAssertEqual(MarkdownStyler.quoteInset(of: layouts[4]), 0)
    }
}
