import UIKit
import XCTest
@testable import Inkuno
import InkunoMarkdown

/// Drives the live editor's text view the way the keyboard does, and reads back the text and the styling.
@MainActor
final class EditorControllerTests: XCTestCase {
    private var controller: MarkdownEditorController!

    override func setUp() async throws {
        try await super.setUp()
        controller = MarkdownEditorController()
    }

    override func tearDown() async throws {
        controller = nil
        try await super.tearDown()
    }

    private var view: EditorTextView { controller.textView }
    /// Retained while a test hosts the text view in a window.
    private var window: UIWindow?

    /// Hosts the text view in a window of note size, as the app does, so it lays out and scrolls.
    private func hosted() {
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 300))
        window.addSubview(view)
        view.frame = window.bounds
        view.layoutIfNeeded()
        self.window = window
    }

    private func place(_ location: Int) {
        view.selectedRange = NSRange(location: location, length: 0)
        controller.selectionChanged()
    }

    private func isHidden(_ index: Int) -> Bool {
        let font = view.textStorage.attribute(.font, at: index, effectiveRange: nil) as? UIFont
        return (font?.pointSize ?? 1) < 0.1
    }

    func testEnterContinuesABulletList() {
        controller.update(text: "- a")
        place(3)

        view.insertText("\n")

        XCTAssertEqual(view.textStorage.string, "- a\n- ")
    }

    func testEnterOnAnEmptyItemRemovesTheMarker() {
        controller.update(text: "- ")
        place(2)

        view.insertText("\n")

        XCTAssertEqual(view.textStorage.string, "")
    }

    func testTabIndentsTheCaretLine() {
        controller.update(text: "a")
        place(0)

        view.insertText("\t")

        XCTAssertEqual(view.textStorage.string, "    a")
    }

    func testTypingStylesTheCaretLineAndHidesItOnceLeft() {
        controller.update(text: "")
        view.insertText("# Title")
        XCTAssertFalse(isHidden(0), "the caret line shows its marker")

        view.insertText("\nbody")
        XCTAssertTrue(isHidden(0), "a line the caret left hides its marker")
        XCTAssertFalse(isHidden(8), "the body line is not a marker")
    }

    func testStylingDoesNotAddAnUndoStep() {
        controller.update(text: "# Title\nbody")
        place(10)
        place(2)

        XCTAssertFalse(view.undoManager?.canUndo ?? false)
    }

    func testUndoRestoresTheTextAndItsStyling() {
        controller.update(text: "# Title")
        place(7)
        view.insertText("!")
        XCTAssertEqual(view.textStorage.string, "# Title!")

        view.undoManager?.undo()

        XCTAssertEqual(view.textStorage.string, "# Title")
        XCTAssertFalse(isHidden(0))
    }

    func testInsertBlockAddsTheTaskMarkdown() {
        controller.update(text: "")

        controller.insertBlock(.task)

        XCTAssertEqual(view.textStorage.string, "- [ ] ")
    }

    func testInsertBlockGoesOnANewLineAfterText() {
        controller.update(text: "Note")
        place(4)

        controller.insertBlock(.code)

        XCTAssertEqual(view.textStorage.string, "Note\n```\n\n```")
        XCTAssertEqual(view.selectedRange, NSRange(location: 8, length: 0))
    }

    // MARK: Block menu

    func testCommentWritesTheDesktopSyntaxAfterTheLine() {
        controller.update(text: "Ship it\nnext")
        place(0)

        XCTAssertTrue(controller.commentLine(0, said: "Keep it short"))

        let written = CommentFormat.parse(view.textStorage.string)
        XCTAssertTrue(view.textStorage.string.hasPrefix("Ship it<!-- comment @"))
        XCTAssertTrue(view.textStorage.string.hasSuffix(" -->\nnext"))
        XCTAssertEqual(written.map(\.passage), ["Ship it"])
        XCTAssertEqual(written.map(\.text), ["Keep it short"])
    }

    func testAnEmptyCommentWritesNothing() {
        controller.update(text: "Ship it")

        XCTAssertFalse(controller.commentLine(0, said: "   "))
        XCTAssertEqual(view.textStorage.string, "Ship it")
    }

    func testDuplicateCopiesTheBlockBelowIt() {
        controller.update(text: "one\ntwo")
        place(1)

        controller.duplicateBlock()

        XCTAssertEqual(view.textStorage.string, "one\none\ntwo")
    }

    func testDeleteRemovesTheBlockAndItsBreak() {
        controller.update(text: "one\ntwo\nthree")
        place(5)

        controller.deleteBlock()

        XCTAssertEqual(view.textStorage.string, "one\nthree")
    }

    func testDeleteOfTheLastBlockTakesTheBreakBefore() {
        controller.update(text: "one\ntwo")
        place(6)

        controller.deleteBlock()

        XCTAssertEqual(view.textStorage.string, "one")
    }

    func testShowMarkdownRevealsTheCaretBlockUntilTheCaretLeaves() {
        controller.showMarkers = false
        controller.update(text: "**bold** here\nnext")
        place(2)
        XCTAssertTrue(isHidden(0), "with the setting off, the caret line hides its markers")
        controller.revealBlock()
        XCTAssertFalse(isHidden(0), "the revealed block shows its markers")

        place(16)
        XCTAssertTrue(isHidden(0), "the markers hide again once the caret leaves the block")
    }

    func testCodeBlockFencesShowWhileTheCaretEntersAndLeavesTheBlock() {
        controller.update(text: "```\ncode\n```\nafter")
        XCTAssertTrue(isHidden(0), "the fences are hidden with the caret outside the block")

        place(6)
        XCTAssertFalse(isHidden(0), "entering the block shows the opening fence")
        XCTAssertFalse(isHidden(9), "and the closing fence")

        place(14)
        XCTAssertTrue(isHidden(0), "leaving the block hides them again")
    }

    func testRevealedOutlineLineScrollsTheCaretThereWhileEditing() {
        hosted()
        window?.makeKeyAndVisible()
        controller.update(text: "# One\n\n## Two")
        controller.beginEditing(at: 0)
        XCTAssertTrue(view.isFirstResponder, "the editing case: keyboard up")

        controller.reveal(line: 2)

        XCTAssertEqual(view.selectedRange, NSRange(location: 7, length: 0))
    }

    func testRevealWhileReadingScrollsWithoutACaret() {
        hosted()
        controller.readsFirst = true
        controller.update(text: "# One\n\n## Two")
        place(0)

        controller.reveal(line: 2)

        XCTAssertEqual(view.selectedRange, NSRange(location: 0, length: 0), "no caret is placed while reading")
        XCTAssertFalse(view.isFirstResponder, "and no keyboard is raised")
        XCTAssertFalse(view.isEditable)
    }

    func testScrollLineToTopPutsTheLineAtTheTopWithoutACaret() {
        hosted()
        controller.update(text: (0..<60).map { "Line \($0)" }.joined(separator: "\n"))
        view.layoutIfNeeded()
        place(5)

        controller.scrollLineToTop(line: 40)
        // The correction pass (a main-queue turn) settles the offset once the lines above are laid out.
        let settled = expectation(description: "the scroll settles")
        DispatchQueue.main.async { settled.fulfill() }
        wait(for: [settled], timeout: 2)
        view.layoutIfNeeded()

        // Reading first: the caret stays where it was and the keyboard never came up.
        XCTAssertEqual(view.selectedRange, NSRange(location: 5, length: 0))
        XCTAssertFalse(view.isFirstResponder)
        let start = (0..<40).reduce(0) { $0 + ("Line \($1)\n" as NSString).length }
        // The target line's top in content space, from its laid-out segment (as the controller reads it).
        guard let manager = view.textLayoutManager, let content = manager.textContentManager,
              let at = content.location(content.documentRange.location, offsetBy: start),
              let next = content.location(at, offsetBy: ("Line 40\n" as NSString).length),
              let range = NSTextRange(location: at, end: next) else {
            return XCTFail("the target line has no laid-out range")
        }
        manager.ensureLayout(for: range)
        var segment: CGRect?
        manager.enumerateTextSegments(in: range, type: .standard, options: []) { _, frame, _, _ in
            segment = segment?.union(frame) ?? frame
            return true
        }
        guard let segment else { return XCTFail("the target line laid out no segment") }
        let lineTop = segment.minY + view.textContainerInset.top
        // At the top of the visible area, below the top edge: the 12 pt margin, within the estimate's slack.
        let belowTop = lineTop - view.contentOffset.y
        XCTAssertGreaterThanOrEqual(belowTop, -1, "the opened line is not cut off at the top")
        XCTAssertLessThanOrEqual(belowTop, 60, "the opened line sits at the top, not the bottom")
        XCTAssertGreaterThan(view.contentOffset.y, 0)
    }

    /// A reveal holds its line at the top across a restyle: figures landing (and the width settling) change
    /// the heights above the line after the jump, and the line must not be pushed down out of the screen.
    func testScrollLineToTopStaysAtTheTopAcrossARestyle() {
        hosted()
        controller.update(text: (0..<60).map { "Line \($0)" }.joined(separator: "\n"))
        view.layoutIfNeeded()
        place(5)

        controller.scrollLineToTop(line: 40)
        // A restyle as a landing render causes, taller now so every line above the target grows.
        controller.textSize = 22
        let settled = expectation(description: "the scroll settles after the restyle")
        DispatchQueue.main.async { settled.fulfill() }
        wait(for: [settled], timeout: 2)
        view.layoutIfNeeded()

        XCTAssertEqual(view.selectedRange, NSRange(location: 5, length: 0), "the caret stays where it was")
        XCTAssertFalse(view.isFirstResponder)
        let start = (0..<40).reduce(0) { $0 + ("Line \($1)\n" as NSString).length }
        guard let manager = view.textLayoutManager, let content = manager.textContentManager,
              let at = content.location(content.documentRange.location, offsetBy: start),
              let next = content.location(at, offsetBy: ("Line 40\n" as NSString).length),
              let range = NSTextRange(location: at, end: next) else {
            return XCTFail("the target line has no laid-out range")
        }
        manager.ensureLayout(for: range)
        var segment: CGRect?
        manager.enumerateTextSegments(in: range, type: .standard, options: []) { _, frame, _, _ in
            segment = segment?.union(frame) ?? frame
            return true
        }
        guard let segment else { return XCTFail("the target line laid out no segment") }
        let belowTop = segment.minY + view.textContainerInset.top - view.contentOffset.y
        XCTAssertGreaterThanOrEqual(belowTop, -1, "the opened line is not cut off at the top")
        XCTAssertLessThanOrEqual(belowTop, 60, "the opened line is still at the top after the restyle, not pushed down")
    }

    func testScrollLineToTopClampsToTheScrollableRange() {
        hosted()
        controller.update(text: (0..<60).map { "Line \($0)" }.joined(separator: "\n"))
        view.layoutIfNeeded()

        controller.scrollLineToTop(line: 59)
        // Settled, so the content size and the adjusted insets (the bottom scroll padding included) are
        // the range the scroll view itself enforces: the offset stays within it.
        view.layoutIfNeeded()

        let maxOffsetY = view.contentSize.height - view.bounds.height + view.adjustedContentInset.bottom
        XCTAssertLessThanOrEqual(view.contentOffset.y, maxOffsetY + 0.5)
        XCTAssertGreaterThanOrEqual(view.contentOffset.y, -view.adjustedContentInset.top - 0.5)
    }

    func testPageGutterLivesInTheSideInsets() {
        hosted()
        controller.pageGutter = 14
        view.layoutIfNeeded()

        // The gutter, not a SwiftUI padding: the view spans the screen (its scroll indicator at the edge),
        // and the column between the insets is the width the padding used to leave.
        XCTAssertEqual(view.textContainerInset.left, 14, accuracy: 0.5)
        XCTAssertEqual(view.textContainerInset.right, 14 + MarkdownLayoutFragment.commentDotMargin, accuracy: 0.5)
        XCTAssertEqual(view.textContainer.size.width, view.bounds.width - 14 - (14 + MarkdownLayoutFragment.commentDotMargin), accuracy: 2)
        XCTAssertEqual(view.frame.width, 390, "the text view itself is not padded")
    }

    func testReadingFirstLeavesATapWithoutACaretUntilAnEditIsAsked() {
        controller.readsFirst = true
        controller.update(text: "Hello world")
        XCTAssertFalse(view.isEditable, "a tap while reading puts no caret in")
        XCTAssertFalse(view.isSelectable, "and selects nothing")
        XCTAssertFalse(view.isFirstResponder, "and raises no keyboard")

        // What the long press does: the caret goes where the finger is, and editing starts.
        controller.beginEditing(at: 6)

        XCTAssertTrue(view.isEditable)
        XCTAssertTrue(view.isSelectable)
        XCTAssertEqual(view.selectedRange, NSRange(location: 6, length: 0))

        // Done: UIKit calls the delegate as the keyboard goes.
        controller.textViewDidEndEditing(view)

        XCTAssertFalse(view.isEditable, "the note reads again once the keyboard goes")
    }

    func testReadingHasNoLiveLineUntilEditingStartsAndAgainOnceItEnds() {
        controller.readsFirst = true
        controller.update(text: "# Title\n\nbody **bold**")
        // The caret sits on line 0, but reading has no live line: its marker hides.
        XCTAssertTrue(isHidden(0), "a read note hides the caret line's markers")

        controller.beginEditing(at: 0)
        XCTAssertFalse(isHidden(0), "editing makes the caret line live again")

        // Done: leaving editing re-renders as read, markers hidden once more.
        controller.textViewDidEndEditing(view)
        XCTAssertTrue(isHidden(0), "ending editing hides the last caret line's markers again")
        XCTAssertFalse(view.isEditable)
        XCTAssertFalse(view.isSelectable)
    }

    func testBlankNoteStartsEditingAtItsEnd() {
        controller.readsFirst = true
        controller.update(text: "")
        XCTAssertFalse(view.isEditable, "a blank note opens read until the host asks")

        XCTAssertTrue(controller.beginEditingIfBlank())
        XCTAssertTrue(view.isEditable)
        XCTAssertTrue(view.isSelectable)
        XCTAssertEqual(view.selectedRange, NSRange(location: 0, length: 0))
    }

    func testADailyNoteAsItStartsOpensReadyToWriteUnderItsHeading() {
        controller.readsFirst = true
        controller.update(text: "# 20261124\n\n")

        XCTAssertFalse(controller.beginEditingIfBlank(), "a heading in a note that did not start with it is text")
        XCTAssertTrue(controller.beginEditingIfBlank(draft: "# 20261124\n\n"))
        XCTAssertEqual(view.selectedRange.location, 12)
    }

    // MARK: The page holds still

    /// A long note with a table, a code block and formulas above and below the middle, scrolled to `line`.
    private func longNote(scrolledTo line: Int) {
        hosted()
        window?.makeKeyAndVisible()
        controller.readsFirst = true
        var lines: [String] = []
        for index in 0..<60 {
            switch index % 12 {
            case 3: lines.append("## Part \(index) with **bold** and *more*")
            case 5: lines += ["", "```swift", "let x = \(index)", "```", ""]
            case 7: lines += ["", "| a | b |", "| - | - |", "| \(index) | $x^2$ |", ""]
            case 9: lines.append("- [ ] a task \(index)")
            default: lines.append("Line \(index) has a formula $a_{\(index)}$ and enough words to take two rows on the screen of a phone.")
            }
        }
        controller.update(text: lines.joined(separator: "\n"))
        view.layoutIfNeeded()
        turn(0.6)
        controller.scrollLineToTop(line: line)
        turn(1.4)
        view.layoutIfNeeded()
    }

    /// Lets the main queue run: UIKit's and the controller's own later turns.
    private func turn(_ seconds: TimeInterval) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }

    /// Where the row of the character at `location` stands on the screen.
    private func screenY(_ location: Int) -> CGFloat {
        view.layoutIfNeeded()
        let position = view.position(from: view.beginningOfDocument, offset: location)!
        return view.caretRect(for: position).minY - view.contentOffset.y
    }

    /// The page's places since `followPage`, for a failure's message.
    private var trail: [String] = []

    private func followPage() {
        let start = Date()
        trail = []
        controller.onScroll = { [weak self] y in
            guard let self else { return }
            let own = view.isDragging ? " drag" : view.isDecelerating ? " glide" : ""
            trail.append("\(Int(Date().timeIntervalSince(start) * 1000)) ms: \(Int(y))\(own)")
        }
    }

    /// The page and the caret, for a failure's message.
    private var page: String {
        let caret = view.selectedTextRange.map { view.caretRect(for: $0.start) } ?? .null
        return "offset \(view.contentOffset.y), caret \(caret.minY)-\(caret.maxY) at \(view.selectedRange.location) "
            + "of \(view.textStorage.length), content \(view.contentSize.height), inset \(view.textContainerInset.bottom), "
            + "went \(trail.suffix(25).joined(separator: ", "))"
    }

    /// The start of a plain line about the middle of the screen.
    private func middleLocation() -> Int {
        let text = view.text as NSString
        let middle = view.closestPosition(to: CGPoint(x: 40, y: view.contentOffset.y + 120))!
        let at = view.offset(from: view.beginningOfDocument, to: middle)
        let plain = text.range(of: "\nLine ", range: NSRange(location: at, length: text.length - at))
        return plain.location + 6
    }

    func testStartingToEditTypingAndLeavingKeepThePageStill() {
        longNote(scrolledTo: 40)
        XCTAssertGreaterThan(view.contentOffset.y, 200, "the note is scrolled down")
        let caret = middleLocation()
        let before = screenY(caret)

        controller.beginEditing(at: caret)
        turn(0.3)
        XCTAssertEqual(screenY(caret), before, accuracy: 2, "the pressed row stays under the finger")

        for letter in ["a", "b", " ", "c"] {
            view.insertText(letter)
            turn(0.05)
        }
        XCTAssertEqual(view.selectedRange.location, caret + 4, "the caret follows the typing")
        XCTAssertEqual(screenY(caret), before, accuracy: 2, "typing does not move the page")

        view.deleteBackward()
        turn(0.05)
        XCTAssertEqual(screenY(caret), before, accuracy: 2, "nor does deleting")

        _ = view.resignFirstResponder()
        turn(0.3)
        XCTAssertEqual(screenY(caret), before, accuracy: 2, "nor does leaving the keyboard")
    }

    /// Fast typing over several rows: a word that wraps moves the caret down, never the page.
    func testTypingOverSeveralRowsKeepsThePageStill() {
        longNote(scrolledTo: 40)
        let caret = middleLocation()
        // The row above the caret's line is not touched by the typing.
        let above = (view.text as NSString).lineRange(for: NSRange(location: caret, length: 0)).location - 2
        controller.beginEditing(at: caret)
        turn(0.8)
        let before = screenY(above)
        for index in 0..<16 {
            for letter in ["w", "o", "r", " "] { view.insertText(letter) }
            turn(0.03)
            XCTAssertEqual(screenY(above), before, accuracy: 2, "after \(index + 1) words")
        }
        for _ in 0..<40 { view.deleteBackward() }
        turn(0.05)
        XCTAssertEqual(screenY(above), before, accuracy: 2, "nor does deleting them")
    }

    /// Return and letters at the end of a note: the page scrolls only to keep the caret in view.
    func testReturnAtTheEndOfANoteMovesThePageByNoMoreThanTheCaretNeeds() {
        longNote(scrolledTo: 90)
        controller.beginEditing(at: (view.text as NSString).length)
        turn(0.8)
        for _ in 0..<3 {
            followPage()
            view.insertText("\n")
            turn(0.05)
            let offset = view.contentOffset.y
            let before = page
            for letter in ["a", "b", "c"] {
                view.insertText(letter)
                turn(0.05)
                XCTAssertEqual(view.contentOffset.y, offset, accuracy: 8,
                               "a letter does not move the page by a row; before \(before), now \(page)")
            }
            let row = view.caretRect(for: view.selectedTextRange!.start)
            XCTAssertGreaterThanOrEqual(row.minY - view.contentOffset.y, 0)
            XCTAssertLessThanOrEqual(row.maxY - view.contentOffset.y, view.bounds.height)
        }
    }

    /// The line tapped stays under the finger while the one the caret leaves hides its markers, and shows them again.
    func testMovingTheCaretToAnotherLineKeepsThatLineStill() {
        longNote(scrolledTo: 43)
        let text = view.text as NSString
        let heading = text.range(of: "## Part 27").location + 9
        let below = text.range(of: "Line 28 ").location + 5
        controller.beginEditing(at: heading)
        turn(0.3)
        for tapped in [below, heading, below] {
            let before = screenY(tapped)
            XCTAssertGreaterThanOrEqual(before, 0, "the line tapped is on screen")
            XCTAssertLessThan(before, view.bounds.height - 40, "the line tapped is on screen")
            view.selectedRange = NSRange(location: tapped, length: 0)
            turn(0.05)
            XCTAssertEqual(screenY(tapped), before, accuracy: 2)
            turn(0.8)
            XCTAssertEqual(screenY(tapped), before, accuracy: 2, "nor does it move a moment later")
        }
    }

    /// The caret sent off screen (a hardware keyboard's arrows) is shown.
    func testACaretSentOffScreenIsShown() {
        longNote(scrolledTo: 43)
        let text = view.text as NSString
        controller.beginEditing(at: middleLocation())
        turn(0.3)
        let far = text.range(of: "Line 6 ").location
        followPage()
        view.selectedRange = NSRange(location: far, length: 0)
        turn(0.8)
        XCTAssertGreaterThanOrEqual(screenY(far), 0, page)
        XCTAssertLessThan(screenY(far), view.bounds.height, page)
    }

    func testAMergeFromAnotherDeviceKeepsThePageAndTheCaret() {
        longNote(scrolledTo: 40)
        let caret = middleLocation()
        controller.beginEditing(at: caret)
        turn(0.3)
        let before = screenY(caret)
        let added = "A line from the Mac 😀.\n"

        controller.merge(text: added + view.text)
        turn(0.1)

        XCTAssertTrue(view.text.hasPrefix(added))
        XCTAssertEqual(view.selectedRange.location, caret + (added as NSString).length)
        XCTAssertEqual(screenY(view.selectedRange.location), before, accuracy: 2)
        turn(0.8)
        XCTAssertEqual(screenY(view.selectedRange.location), before, accuracy: 2, "nor does it move a moment later")
    }

    /// A box ticked while reading: the page stays where it is, with no caret and no keyboard.
    func testTickingATaskWhileReadingKeepsThePageStill() {
        longNote(scrolledTo: 40)
        let text = view.text as NSString
        let box = text.range(of: "- [ ]", range: NSRange(location: middleLocation(), length: text.length - middleLocation()))
        let row = middleLocation()
        let before = screenY(row)

        controller.toggleTask(line: box.location)
        turn(0.3)

        XCTAssertTrue((view.text as NSString).substring(from: box.location).hasPrefix("- [x]"))
        XCTAssertFalse(view.isFirstResponder)
        XCTAssertEqual(screenY(row), before, accuracy: 2)
    }

    /// The keyboard takes the lower half of the page: a caret there moves just above it, and one the user scrolled
    /// away from does not pull the page back.
    func testTheKeyboardMovesThePageOnlyForACaretItCovers() {
        longNote(scrolledTo: 40)
        let caret = middleLocation()
        controller.beginEditing(at: caret)
        // Longer than the page is held after a change: the scrolling below is the user's.
        turn(0.8)
        let height = view.bounds.height
        // The caret near the bottom of the page.
        let row = view.caretRect(for: view.selectedTextRange!.start)
        func resize(_ height: CGFloat) {
            view.frame.size.height = height
            view.layoutIfNeeded()
            turn(0.1)
        }
        view.contentOffset.y = row.maxY + 20 - height
        turn(0.05)
        resize(height / 2)
        XCTAssertGreaterThanOrEqual(screenY(caret), 0)
        XCTAssertLessThanOrEqual(screenY(caret) + row.height, height / 2 + 1)

        turn(0.8)
        resize(height)
        view.contentOffset.y = max(0, view.contentOffset.y - 3 * height)
        turn(0.05)
        let away = view.contentOffset.y
        resize(height / 2)
        XCTAssertEqual(view.contentOffset.y, away, accuracy: 1)
    }

    /// A merge that lands while the keyboard composes a word: the word is committed, and the host hears the merge.
    func testAMergeWhileComposingLosesNothing() {
        hosted()
        window?.makeKeyAndVisible()
        controller.update(text: "one\n")
        controller.beginEditing(at: 4)
        view.setMarkedText("ka", selectedRange: NSRange(location: 2, length: 0))
        XCTAssertTrue(controller.isComposing)
        var heard = ""
        controller.onTextChange = { heard = $0 }

        controller.merge(text: "one\nMac\nka")

        XCTAssertFalse(controller.isComposing)
        XCTAssertEqual(view.text, "one\nMac\nka")
        XCTAssertEqual(heard, "one\nMac\nka")
    }

    func testAMergeNeverSplitsAnEmoji() {
        controller.update(text: "a 😀 b")
        controller.merge(text: "a 😁 b")
        XCTAssertEqual(view.text, "a 😁 b")
        controller.merge(text: "a 😁😀 b")
        XCTAssertEqual(view.text, "a 😁😀 b")
    }

    /// A note opened at a line near its end keeps room under it. That room is page, not a content inset: UIKit
    /// would take an inset as covered and scroll the caret to the top at every key.
    func testTheRoomUnderARevealedLineIsPartOfThePage() {
        longNote(scrolledTo: 70)
        XCTAssertEqual(view.contentInset.bottom, 0)
        XCTAssertGreaterThanOrEqual(view.textContainerInset.bottom, view.bounds.height)
    }

    func testTheCaretIsShownWithTheLeastScrolling() {
        func offset(_ top: CGFloat, _ bottom: CGFloat, at offset: CGFloat) -> CGFloat {
            MarkdownEditorController.offsetShowing(top: top, bottom: bottom, offset: offset, visibleTop: 0, visibleHeight: 300)
        }
        XCTAssertEqual(offset(500, 520, at: 400), 400, "on screen: nothing moves")
        XCTAssertEqual(offset(690, 710, at: 400), 422, "under the edge: just clear of it")
        XCTAssertEqual(offset(380, 400, at: 400), 368)
        XCTAssertEqual(offset(5, 25, at: 40), 0, "never past the top")
    }

    func testWhitespaceOnlyNoteStartsEditingAtItsEnd() {
        controller.readsFirst = true
        controller.update(text: " \n")

        XCTAssertTrue(controller.beginEditingIfBlank())
        XCTAssertEqual(view.selectedRange.location, 2, "the caret lands at the end")
    }

    func testNonBlankNoteStaysReading() {
        controller.readsFirst = true
        controller.update(text: "Hello")

        XCTAssertFalse(controller.beginEditingIfBlank())
        XCTAssertFalse(view.isEditable, "a note with text still opens to read")
    }

    func testBelowTheLastLineIsPastTheContentLessItsBottomInset() {
        // Content 500 tall with a 24 bottom inset: the last line ends at 476.
        XCTAssertTrue(MarkdownEditorController.isBelowLastLine(pointY: 477, contentHeight: 500, bottomInset: 24))
        XCTAssertTrue(MarkdownEditorController.isBelowLastLine(pointY: 900, contentHeight: 500, bottomInset: 24))
        XCTAssertFalse(MarkdownEditorController.isBelowLastLine(pointY: 476, contentHeight: 500, bottomInset: 24))
        XCTAssertFalse(MarkdownEditorController.isBelowLastLine(pointY: 100, contentHeight: 500, bottomInset: 24))
        XCTAssertFalse(MarkdownEditorController.isBelowLastLine(pointY: 100, contentHeight: 0, bottomInset: 24),
                       "no content yet is never below the last line")
    }

    func testReadingFirstIsOffByDefault() {
        controller.update(text: "Hello")

        XCTAssertTrue(view.isEditable, "an editor not opened to read edits as before")
        XCTAssertTrue(view.isSelectable)
    }

    func testCommentPassageIsTheTextBeforeItsComment() {
        let passages = MarkdownEditorController.passages(of: "Hello world<!-- comment @Ana 2026-11-24T10:02Z: nice -->")

        XCTAssertEqual(passages.first?.range, NSRange(location: 0, length: 11))
        XCTAssertEqual(passages.first?.comment.text, "nice")
    }

    func testBoldAndItalicWrapTheSelectionInTheEditor() {
        controller.update(text: "hello")
        view.selectedRange = NSRange(location: 0, length: 5)

        controller.apply(.bold)
        XCTAssertEqual(view.textStorage.string, "**hello**")

        view.selectedRange = NSRange(location: 2, length: 5)
        controller.toggleItalic()
        XCTAssertEqual(view.textStorage.string, "***hello***")
    }

    func testHeadingIsToggledOnTheCaretLineInTheEditor() {
        controller.update(text: "one\ntwo")
        place(5)

        controller.toggleHeading()
        XCTAssertEqual(view.textStorage.string, "one\n# two")

        controller.toggleHeading()
        XCTAssertEqual(view.textStorage.string, "one\ntwo")
    }

    func testFontChangeRestylesTheNoteWithoutChangingItsText() {
        let text = "# Title\n\nBody with $x^2$ and a line"
        controller.update(text: text)

        NotificationCenter.default.post(name: FontSettings.didChange, object: nil)
        // The observer is delivered on the main queue: a block queued after the post runs once it has.
        let done = expectation(description: "the font change is handled")
        DispatchQueue.main.async { done.fulfill() }
        wait(for: [done], timeout: 2)

        XCTAssertEqual(view.textStorage.string, text)
    }

    func testDroppedPicturesAreKeptAndLinkedOnTheirOwnLines() {
        controller.update(text: "# A\nText")
        place(8)
        var kept: [DroppedPicture] = []
        controller.onAttach = { picture, _ in
            kept.append(picture)
            return (name: "A - \(picture.name ?? "2026")", link: "Attachments/A%20-%20x.png")
        }

        controller.insertPictures([DroppedPicture(data: Data([1, 2]), name: "x.png", ext: "png")])

        XCTAssertEqual(kept.count, 1)
        XCTAssertEqual(view.textStorage.string, "# A\nText\n![A - x.png](Attachments/A%20-%20x.png)")
        XCTAssertEqual(view.selectedRange.location, (view.textStorage.string as NSString).length)
    }

    func testDroppedPicturesAreNamedFirstAndOneCanBeLeftOut() {
        controller.update(text: "# A\nText")
        var asked: [String] = []
        var saved: [String?] = []
        controller.onOfferName = { "A - \($0.name ?? "")" }
        controller.onAskName = { offered, answer in
            asked.append(offered)
            // The first keeps a name typed, the second is left out.
            answer(asked.count == 1 ? "Org chart" : nil)
        }
        controller.onAttach = { _, named in
            saved.append(named)
            return (name: "\(named ?? "?").png", link: "Attachments/x.png")
        }

        controller.dropPictures([
            DroppedPicture(data: Data([1]), name: "x", ext: "png"),
            DroppedPicture(data: Data([2]), name: "y", ext: "png"),
        ], at: NSRange(location: 3, length: 0))

        XCTAssertEqual(asked, ["A - x", "A - y"])
        XCTAssertEqual(saved, ["Org chart"])
        XCTAssertEqual(view.textStorage.string, "# A\n![Org chart.png](Attachments/x.png)\nText")
    }

}

