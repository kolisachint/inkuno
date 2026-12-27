import InkunoCore
import SwiftUI
import UIKit
import UniformTypeIdentifiers
import InkunoMarkdown

/// The formatting the palette's Formatting group applies to the open note.
enum EditorFormat: Equatable {
    /// `**` around the selection.
    case bold
    /// `*` around the selection.
    case italic
    /// `# ` at the start of the caret's line.
    case heading
}

/// Drives the live editor's text view. After every change and caret move it restyles only the lines the
/// edit touched and the caret lines, and it performs the editing actions: list continuation, indent,
/// the accessory bar, the slash blocks, the formatting (Bold, Italic, Heading) and the block menu (Comment,
/// Show Markdown, Duplicate, Delete). Plain UIKit, so the tests drive it without SwiftUI.
@MainActor
final class MarkdownEditorController: NSObject {
    private let provider: MarkdownLayoutProvider
    /// The renders of the note's figures, cached by their source hash.
    let figureCache = FigureCache()
    /// The figures of the current text, in order.
    private var figures: [FigureBlock] = []
    /// The layout of the figures: what the styler hides and reserves, and what the views draw.
    private var figureLayout = FigureLayout(placed: [], spacing: [:], inlineWidths: [:], entries: [:])
    /// The figure views under their blocks (or live formula lines) and over their off-caret runs, keyed by the figure's location.
    private var figureViews: [Int: FigureView] = [:]
    /// The figures and the pictures as the last styling pass drew them (`changedLines`).
    private var styledFigures: [StyledMedia] = []
    private var styledImages: [StyledMedia] = []
    /// How many lines the text had on the last styling pass.
    private var styledLineCount = 1
    /// A figure or picture as a styling pass drew it: what its lines' attributes depend on, and those lines.
    private struct StyledMedia {
        struct Look: Equatable {
            let source: String
            let live: Bool
            let size: CGSize
            let room: CGFloat
            let state: Int
        }
        let look: Look
        let lines: ClosedRange<Int>
    }
    /// A figure's last drawn size (the image alone, no header band) and image, by its position: its first
    /// line for a block figure, its run's location for inline math. While an edited source re-renders, the
    /// layout stands this in (`FigureLayout.build`'s `fallback`), so the preview keeps its height and image
    /// instead of collapsing to the estimate and blinking out.
    private struct FigureFallbackKey: Hashable {
        let kind: FigureKind
        let position: Int
        init(_ figure: FigureBlock) {
            kind = figure.kind
            position = figure.kind == .mathInline ? figure.range.location : figure.lines.lowerBound
        }
    }
    private var figureFallbacks: [FigureFallbackKey: (size: CGSize, entry: FigureCache.Entry)] = [:]
    /// The caret is in a figure's lines: the note shows Done in the nav bar.
    private var figureEditing = false
    /// Observes the figure renders landing.
    private var figureObserver: UUID?
    /// The picture files of the note's embedded images, cached by their URL.
    let imageCache = ImageCache()
    /// The embedded pictures of the current text, in order.
    private var images: [EmbeddedImage] = []
    /// The layout of the pictures: what the styler hides and reserves, and what the views draw.
    private var imageLayout = ImageLayout(placed: [], spacing: [:])
    /// The picture views below their lines, keyed by the picture's location.
    private var imageViews: [Int: NoteImageView] = [:]
    /// Observes the picture loads landing.
    private var imageObserver: UUID?
    /// Observes `FontSettings.didChange` (a face changed in Settings). Removed in `deinit`.
    /// `nonisolated(unsafe)`: `deinit` is not main-actor isolated and must remove it; only `init` writes it.
    nonisolated(unsafe) private var fontObserver: NSObjectProtocol?
    /// The folder the note is in: relative picture paths resolve against it.
    var noteDirectory: URL?
    /// The vault root: picture paths with a leading `/` resolve against it.
    var vaultRoot: URL?

    var onTextChange: ((String) -> Void)?
    var onSlash: (() -> Void)?
    /// Comment from the block menu: the block's line index, its text, and whether it is a table line.
    var onComment: ((_ line: Int, _ text: String) -> Void)?
    /// A tap on a wiki link, a Markdown link to a note, or a tag, on a line that is not live. The host opens it.
    /// The markup is the link's source text (`[[Plan#Intro]]`), which keeps a wiki link's heading. A `.url` opens
    /// in the browser and a `.heading` scrolls this note, so the host is not asked for those.
    var onOpenLink: ((_ link: InkunoCore.LinkInfo, _ markup: String) -> Void)?
    /// A tap on an `@` day on a line that is not live: the word after the `@`, as written (`2026-11-24`, `monday`).
    var onOpenDate: ((String) -> Void)?
    /// A tap on the passage of a comment on a line that is not live: the comment, to show its popover.
    var onOpenComment: ((NoteComment) -> Void)?
    /// The magnifier of a figure: the placed figure and its rendered image, for the fullscreen viewer.
    var onViewFigure: ((PlacedFigure, UIImage) -> Void)?
    /// The caret entered or left a figure's lines: the note shows Done in the nav bar while figure editing.
    var onFigureEditing: ((Bool) -> Void)?
    /// A short notice for the stack ("Copied image"): the host flashes it.
    var onFlash: ((String) -> Void)?
    /// The text view took the keyboard (true) or gave it back (false): the note hides its bars while typing.
    var onEditingChanged: ((Bool) -> Void)?
    /// The note scrolled: its vertical offset, for the note bar that hides while the note scrolls down.
    var onScroll: ((CGFloat) -> Void)?
    /// Keeps a dropped or pasted picture in the vault (`VaultStore.saveAttachment`), under the name the user gave it
    /// when dropped (nil: the name it comes with): its saved name and its address from the note. Nil (a note
    /// outside the vault): pictures are not taken.
    var onAttach: ((_ picture: DroppedPicture, _ named: String?) throws -> (name: String, link: String))?
    /// The name a dropped picture is offered under, for the user to keep or change (`VaultStore.attachmentOffer`).
    /// Nil, or a nil answer: the picture is kept under its own name without asking.
    var onOfferName: ((DroppedPicture) -> String?)?
    /// Asks for a dropped picture's name, the offered one filled in; answers the name, or nil to leave the picture
    /// out. Nil: an alert asks (`askName`). Tests answer here.
    var onAskName: ((_ offered: String, _ answer: @escaping (String?) -> Void) -> Void)?

    /// The Settings text size in points, the base before Dynamic Type scales it (`scaledTextSize`).
    var textSize: CGFloat = 16 {
        didSet {
            if oldValue != textSize { restyleAll() }
        }
    }

    /// The text size the note draws at: `textSize` scaled for the content size category of the text view.
    /// Headings, code, tables and line spacing are all derived from it.
    var scaledTextSize: CGFloat {
        InkType.scaledSize(textSize, compatibleWith: textView.traitCollection)
    }

    var showMarkers = true {
        didSet {
            if oldValue != showMarkers { restyleAll() }
        }
    }

    var isEditable = true {
        didSet { applyEditability() }
    }

    /// The page gutter in points (the Settings page width), held in the text container's side insets
    /// instead of padding the text view: the view then spans the screen, so its scroll indicator sits at
    /// the screen edge, and the text column keeps the width the padding used to leave it.
    var pageGutter: CGFloat = InkMetrics.gutterNormal {
        didSet {
            guard oldValue != pageGutter else { return }
            applyPageGutter()
        }
    }

    /// The gutter becomes the left inset, and the right inset is the gutter plus the comment dot's margin,
    /// so a comment's dot still sits just past the column's right edge (`MarkdownLayoutFragment`).
    private func applyPageGutter() {
        let inset = textView.textContainerInset
        textView.textContainerInset = UIEdgeInsets(
            top: inset.top, left: pageGutter, bottom: inset.bottom,
            right: pageGutter + MarkdownLayoutFragment.commentDotMargin
        )
    }

    /// The note opens to read: a tap scrolls or opens what it hit (a link, a day, a task box, a figure), and the
    /// caret and keyboard come only from a long press or an explicit edit request. The note screen turns it on.
    var readsFirst = false {
        didSet {
            if !textView.isFirstResponder { reading = readsFirst }
            applyEditability()
        }
    }

    /// True while the note is read: the text view takes no caret from a tap and no keyboard. Cleared when
    /// editing starts (`enterEditing`), and set again when the keyboard goes (`textViewDidEndEditing`).
    private var reading = false

    /// The text view takes input unless the note is being read. While reading it is neither editable nor
    /// selectable, so a tap scrolls and places no caret: the tap handling (`handleTap`) still opens what it hits.
    private func applyEditability() {
        let takesInput = isEditable && !reading
        textView.isEditable = takesInput
        textView.isSelectable = takesInput
    }

    /// The line that is live for styling: the caret's line while editing, and no line while reading, so a
    /// read note shows every figure drawn and every marker hidden (revealed lines aside), whatever line the
    /// caret was left on. Nil while reading, as `MarkdownStyler.style` and `FigureLayout.build` take it.
    private var liveCaretLine: Int? {
        reading ? nil : layouts.lineIndex(containing: styledCaret)
    }

    /// Created on first use, so the controller is cheap to build inside SwiftUI state.
    private(set) lazy var textView: EditorTextView = makeTextView()
    private lazy var accessory = EditorAccessoryBar()
    /// Draws the bullet and task glyphs in each paragraph's layout fragment (`MarkdownLayoutFragment`).
    private let glyphLayout = MarkdownLayoutDelegate()

    /// The lines of the text as last styled. Valid whenever the text storage matches `styledText`.
    private var layouts: [LineLayout] = [LineLayout(startUTF16: 0, lenUTF16: 0, kind: .para)]
    /// The text and caret as of the last styling pass; the next pass diffs against them.
    private var styledText = NSString()
    private var styledCaret = 0
    /// The lines whose Markdown the block menu's Show Markdown made visible. Kept while the caret stays in them.
    private var revealedLines: Set<Int> = []
    /// The caret line when the current touch began. A tap on a line that was not the caret's keeps its markup.
    private var touchCaretLine = 0
    /// The passage of each comment of the text as last styled, with its range: what is washed and tapped.
    private var commentPassages: [(range: NSRange, comment: NoteComment)] = []
    /// The horizontal offset of each table block the pan has scrolled, keyed by the block's first line.
    private var tableOffsets: [Int: CGFloat] = [:]
    /// The first line of the table the horizontal pan is scrolling, from the pan's start.
    private var scrollingTable: Int?
    /// True while a sideways table pan restyles its rows. A pan moves nothing up or down, so a figure view that is already
    /// placed keeps its height in the note: right after the restyle TextKit 2 can hand back frames from before it for the
    /// lines below the table, and a formula further down would jump into another table's rows.
    private var keepingFigureRows = false
    /// Each figure view's last height in the note, by its figure's key: kept through a table pan even while the view is
    /// scrolled out of its table's box, so a formula that scrolls back in returns to its row.
    private var figureRows: [Int: CGFloat] = [:]
    /// Scrolls a table sideways. It begins only on a table row, and only when it moves mostly sideways.
    private var tablePan: UIPanGestureRecognizer?
    /// The long press that starts editing while reading (`handleLongPress`).
    private var readingPress: UILongPressGestureRecognizer?
    /// True while `update(text:)` assigns the text. The selection change that assignment fires must not restyle: the
    /// restyle after it styles everything.
    private var replacingText = false
    /// The transient wash shown on a line opened from elsewhere (`scrollLineToTop`); it fades on its own.
    private var lineHighlight: UIView?
    /// The line a reading reveal is holding at the top of the screen, and until when. Figures and pictures
    /// landing after the reveal change the heights above the line, so it is re-pinned after every restyle
    /// until the window ends, the user scrolls, or editing starts (`pinPendingReveal`).
    private var pendingRevealLine: Int?
    private var pendingRevealUntil = Date.distantPast
    /// A reveal asked for a line near the end to reach the top: the note then keeps a screen of room under
    /// its last line (`textViewDidLayout`). A note opened plainly ends at its last line.
    private var revealPadding = false
    /// The room under the last line of a note opened plainly.
    private static let pageBottom: CGFloat = 24
    /// The view's height at its last layout: a smaller one means the keyboard came up (`textViewDidLayout`).
    private var laidOutHeight: CGFloat = 0
    /// The row the page is held by after a change, until `heldUntil` (`holdPage`).
    private var heldAnchor: ScrollAnchor?
    private var heldUntil = Date.distantPast
    private var placingPage = false
    /// A finger started the last scroll, and it has not come to rest (`isUserScrolling`).
    private var fingerScrolled = false
    /// The end of a scroll the user asked for without a drag (`letPageScroll`).
    private var scrollsUntil = Date.distantPast

    // MARK: Setup

    /// `provider` is the Markdown layer: the Rust core unless a test passes another one.
    init(provider: MarkdownLayoutProvider = CoreMarkdownProvider()) {
        self.provider = provider
        super.init()
        fontObserver = NotificationCenter.default.addObserver(
            forName: FontSettings.didChange, object: nil, queue: .main
        ) { [weak self] _ in
            // The queue is .main, so this runs on the main actor the class is isolated to.
            MainActor.assumeIsolated { self?.fontsDidChange() }
        }
    }

    deinit {
        if let fontObserver {
            NotificationCenter.default.removeObserver(fontObserver)
        }
    }

    /// A text, code or math face changed in Settings. The math figures are cached as images drawn with the old
    /// math family, so they are dropped and render again; then the whole note restyles with the new faces.
    private func fontsDidChange() {
        figureCache.reset()
        restyleAll()
    }

    private func makeTextView() -> EditorTextView {
        let view = EditorTextView(usingTextLayoutManager: true)
        view.delegate = self
        view.accessibilityIdentifier = "editor.text"
        view.backgroundColor = UIColor(InkColor.sheet)
        // The caret, the selection handles and the selection wash all come from the tint: the accent, which reads
        // in both appearances. Inherited from the app, the tint was the pale accent wash, and a selection barely
        // showed on the page.
        view.tintColor = UIColor(InkColor.accent)
        // The side insets hold the page gutter; past the right gutter sits each comment's dot, so a
        // full-width line wraps before it.
        view.textContainerInset = UIEdgeInsets(top: InkMetrics.pageTopSpacing, left: pageGutter, bottom: Self.pageBottom, right: pageGutter + MarkdownLayoutFragment.commentDotMargin)
        view.textContainer.lineFragmentPadding = 0
        view.textLayoutManager?.delegate = glyphLayout
        // Smart punctuation would corrupt Markdown: "--" to a dash, straight quotes to curly ones.
        view.smartQuotesType = .no
        view.smartDashesType = .no
        view.smartInsertDeleteType = .no
        view.autocapitalizationType = .sentences
        // Dynamic Type: no `adjustsFontForContentSizeCategory` (it only scales `font`, and the text is
        // attributed); the editor re-styles on a content size change instead (`onTraitChange`).
        view.alwaysBounceVertical = true
        view.keyboardDismissMode = .interactive
        view.inputAccessoryView = accessory
        view.onTypedText = { [weak self] text in self?.handleTyped(text) ?? false }
        view.onTraitChange = { [weak self] in
            self?.figureCache.reset()
            self?.restyleAll()
        }
        view.isPageHeld = { [weak self] in
            guard let self else { return false }
            return heldAnchor != nil && Date() <= heldUntil && !isUserScrolling && textView.markedTextRange == nil
        }
        view.onAccessibilityScroll = { [weak self] in self?.letPageScroll() }
        view.onLayout = { [weak self] in
            self?.textViewDidLayout()
        }
        view.onPictures = { [weak self] pictures in self?.insertPictures(pictures) }
        // A drop of pictures is taken here, not by the text view's own drop (which turns pictures away): each
        // one is named first (`dropPictures`).
        view.textDropDelegate = self
        // Pictures are accepted by a drop and a paste, besides text.
        view.pasteConfiguration = UIPasteConfiguration(acceptableTypeIdentifiers: [
            UTType.image.identifier, UTType.plainText.identifier, UTType.text.identifier,
            UTType.utf8PlainText.identifier, UTType.url.identifier, UTType.rtf.identifier,
        ])
        figureObserver = figureCache.observeChanges { [weak self] in self?.figuresDidRender() }
        imageObserver = imageCache.observeChanges { [weak self] in self?.imagesDidRender() }
        let tap = UITapGestureRecognizer(target: self, action: #selector(handleTap(_:)))
        tap.cancelsTouchesInView = false
        tap.delegate = self
        view.addGestureRecognizer(tap)
        // The text view's double-tap (word selection) must fail before a single tap acts. Otherwise the first tap
        // of a double-tap opens a link, tag, day or comment, or toggles a task box, as well as selecting the word.
        for case let doubleTap as UITapGestureRecognizer in view.gestureRecognizers ?? [] where doubleTap.numberOfTapsRequired == 2 {
            tap.require(toFail: doubleTap)
        }
        // Reading first: a long press puts the caret in and raises the keyboard. While editing the system's own
        // long press selects text, so this one fails there (`gestureRecognizerShouldBegin`). It never cancels the
        // touches, so a tap still opens a link or toggles a task, and a drag still scrolls.
        let press = UILongPressGestureRecognizer(target: self, action: #selector(handleLongPress(_:)))
        press.minimumPressDuration = 0.4
        press.cancelsTouchesInView = false
        press.delaysTouchesBegan = false
        press.delaysTouchesEnded = false
        press.delegate = self
        view.addGestureRecognizer(press)
        readingPress = press
        // The note opens to read: VoiceOver edits through this action, as a tap does not put the caret in.
        view.accessibilityCustomActions = [
            UIAccessibilityCustomAction(name: "Edit", target: self, selector: #selector(editFromAccessibility)),
        ]
        let pan = UIPanGestureRecognizer(target: self, action: #selector(handleTablePan(_:)))
        pan.delegate = self
        view.addGestureRecognizer(pan)
        // The text view's scroll pan waits for the table pan to fail, so a vertical drag fails the table pan at once
        // (`gestureRecognizerShouldBegin`) and the note scrolls; a horizontal drag on a table is not scrolled by both.
        view.panGestureRecognizer.require(toFail: pan)
        tablePan = pan
        accessory.onAction = { [weak self] action in self?.perform(action) }
        return view
    }

    // MARK: Text in and out

    /// Shows `text` when it differs from the view. Never during composition.
    func update(text: String) {
        guard textView.markedTextRange == nil, textView.textStorage.string != text else { return }
        replacingText = true
        textView.text = text
        replacingText = false
        // A new text has no pending reveal: the line it named belongs to the note that was showing.
        pendingRevealLine = nil
        heldAnchor = nil
        tableOffsets = [:]
        restyleAll()
    }

    /// True while the keyboard composes text (a marked range): the text must not be replaced under it.
    var isComposing: Bool { textView.markedTextRange != nil }

    /// Builds an editor and styles a short sample in it, once the app has launched. The first note opened after launch
    /// otherwise pays for TextKit, the fonts and the core's first parse while its text is shown.
    static func warmUp() {
        let editor = MarkdownEditorController()
        let view = editor.textView
        view.frame = CGRect(x: 0, y: 0, width: UIScreen.main.bounds.width, height: 800)
        editor.update(text: """
        # Heading

        A paragraph with **bold**, *italic*, `code` and a [[link]].

        - [ ] a task
        - a bullet

        ```swift
        let x = 1
        print(x)
        ```

        | a | b |
        | - | - |
        | 1 | 2 |
        """)
        view.layoutIfNeeded()
    }

    /// Replaces the text with a merge of it (another device's change folded in), keeping the page and the caret on the
    /// text they were on. Only the changed part is replaced: a whole new text would lay the note out again from the
    /// top, and the page would jump there.
    func merge(text: String) {
        // What the keyboard composes is in the merge already: it is committed, and the host hears the merged text last.
        if textView.markedTextRange != nil {
            textView.unmarkText()
            defer { onTextChange?(textView.text) }
            merge(text: text)
            return
        }
        // A copy: the storage's own string follows the change made below.
        let old = NSString(string: textView.textStorage.string)
        let new = text as NSString
        let change = TextChange(from: old, to: new)
        guard change.isChanged else { return }
        var (start, oldEnd, newEnd) = (change.prefix, change.oldEnd, change.newEnd)
        // Never between the two halves of a character outside the basic plane (an emoji).
        func splits(_ text: NSString, _ at: Int) -> Bool {
            at > 0 && at < text.length && UTF16.isTrailSurrogate(text.character(at: at))
        }
        if splits(old, start) || splits(new, start) { start -= 1 }
        if splits(old, oldEnd) || splits(new, newEnd) { (oldEnd, newEnd) = (oldEnd + 1, newEnd + 1) }
        let inserted = new.substring(with: NSRange(location: start, length: newEnd - start))
        func moved(_ location: Int) -> Int {
            Self.caretAfterMerge(old: old as String, new: text, caret: location)
        }
        let anchor = captureScrollAnchor(at: textView.selectedRange.location)
        let caret = moved(textView.selectedRange.location)
        pendingRevealLine = nil
        replacingText = true
        textView.textStorage.replaceCharacters(in: NSRange(location: start, length: oldEnd - start), with: inserted)
        // The undo steps were recorded against the text before the merge.
        textView.undoManager?.removeAllActions()
        textView.selectedRange = NSRange(location: caret, length: 0)
        replacingText = false
        restyleAfterEdit()
        restoreScrollAnchor(anchor.map { ScrollAnchor(location: moved($0.location), screenY: $0.screenY) })
    }

    /// Where a caret at `caret` (UTF-16) in `old` stands in `new`: unmoved up to the first changed character,
    /// shifted by the change in length after it, never past the end.
    nonisolated static func caretAfterMerge(old: String, new: String, caret: Int) -> Int {
        let a = old as NSString, b = new as NSString
        var same = 0
        let shortest = min(a.length, b.length)
        while same < shortest, a.character(at: same) == b.character(at: same) { same += 1 }
        let moved = caret <= same ? caret : caret + (b.length - a.length)
        return max(0, min(moved, b.length))
    }

    /// Restyles the whole text: after a load, a settings change or an appearance change.
    func restyleAll() {
        guard textView.markedTextRange == nil else { return }
        let text = textView.textStorage.string
        layouts = provider.documentLayout(text)
        commentPassages = Self.passages(of: text)
        styledText = NSString(string: text)
        styledCaret = textView.selectedRange.location
        style(Array(layouts.indices))
    }

    /// Restyles after the text changed, whatever changed it (typing, paste, undo, a replaced range).
    /// It diffs against the last pass, so only the touched lines are restyled. During composition it does
    /// nothing: the marked text belongs to the input method, and the change is restyled once committed.
    private func restyleAfterEdit() {
        guard textView.markedTextRange == nil else { return }
        // Keys are first lines, which an edit can move: a table re-entered after an edit starts unscrolled.
        let scrolledTables = !tableOffsets.isEmpty
        tableOffsets = [:]
        let old = styledText
        let new = NSString(string: textView.textStorage.string)
        let change = TextChange(from: old, to: new)
        let previousCaret = change.map(styledCaret)

        layouts = provider.documentLayout(new as String)
        commentPassages = Self.passages(of: new as String)
        styledText = new
        styledCaret = textView.selectedRange.location

        var lines: Set<Int> = [
            layouts.lineIndex(containing: previousCaret),
            layouts.lineIndex(containing: styledCaret),
        ]
        if change.isChanged {
            if change.touchesFence {
                // A fence changes how every later line reads, so restyle the lot.
                lines = Set(layouts.indices)
            } else {
                let low = layouts.lineIndex(containing: change.prefix)
                let high = layouts.lineIndex(containing: max(change.prefix, change.newEnd))
                lines.formUnion(low...high)
            }
        }
        if scrolledTables {
            // The offsets were cleared, so every table is drawn at offset 0 from now on. Restyle them all, or a
            // table the edit did not touch keeps drawing at the offset the pan left it at.
            lines.formUnion(layouts.indices.filter { layouts[$0].content == .table })
        }
        // A character of the edited line or below can be on another row now (the word typed wrapped): the page is not
        // held by it, but by where the caret's row is now.
        if change.isChanged, let held = heldAnchor,
           held.location >= new.lineRange(for: NSRange(location: change.prefix, length: 0)).location {
            heldAnchor = nil
        }
        // The restyle can change the height of lines above the caret (a figure's, a heading's): the caret stays put.
        let anchor = captureScrollAnchor(at: styledCaret)
        style(lines.sorted())
        restoreScrollAnchor(anchor)
        keepCaretVisible()
    }

    /// Restyles after the caret moved. Only the line it left and the line it entered change, and the
    /// revealed lines when the caret leaves them.
    func selectionChanged() {
        // The assignment in `update(text:)` changes the selection; `restyleAll` right after styles every line.
        guard !replacingText else { return }
        guard textView.markedTextRange == nil else { return }
        guard textView.textStorage.string == (styledText as String) else {
            restyleAfterEdit()
            return
        }
        let caret = textView.selectedRange.location
        let before = layouts.lineIndex(containing: styledCaret)
        let after = layouts.lineIndex(containing: caret)
        let moved = caret != styledCaret
        styledCaret = caret
        var changed: Set<Int> = before != after ? [before, after] : []
        // The fences of a code block show while the caret is in it: entering or leaving a block restyles its fences,
        // and its first code line, which holds the copy button while the opening fence is hidden.
        let blocks = [layouts.codeBlock(containing: before), layouts.codeBlock(containing: after)]
        if blocks[0] != blocks[1] {
            for block in blocks.compactMap({ $0 }) {
                changed.formUnion(block.filter { layouts[$0].content == .fence || $0 == block.lowerBound + 1 })
            }
        }
        if !revealedLines.isEmpty, !revealedLines.contains(after) {
            changed.formUnion(revealedLines)
            revealedLines = []
        }
        guard !changed.isEmpty else {
            // Moved in its line, which can be taller than the screen: UIKit scrolls to it, unhindered.
            // So does the end of a selection stretched down.
            if moved || textView.selectedRange.length > 0 { heldAnchor = nil }
            return
        }
        let anchor = captureScrollAnchor(at: caret)
        style(changed.sorted())
        restoreScrollAnchor(anchor)
        if textView.selectedRange.length == 0, !isTouchMovingText {
            keepCaretVisible()
        } else {
            // A selection being stretched, or a caret dragged, scrolls the page itself.
            heldAnchor = nil
        }
    }

    /// Jumps to `line` (0-based, as the outline and the comments give it). While editing (the text view is
    /// first responder) the caret goes to its start and scrolls there. While reading, no caret is placed
    /// and no keyboard raised: the line only scrolls to the top (`scrollLineToTop`).
    func reveal(line: Int) {
        guard !layouts.isEmpty else { return }
        let index = min(max(0, line), layouts.count - 1)
        guard textView.isFirstResponder else {
            scrollLineToTop(line: index)
            return
        }
        pendingRevealLine = nil
        let location = layouts[index].startUTF16
        textView.selectedRange = NSRange(location: location, length: 0)
        selectionChanged()
        heldAnchor = nil
        textView.scrollRangeToVisible(NSRange(location: location, length: 0))
    }

    /// Scrolls so `line` (0-based) sits at the top of the visible area, a small margin below the top
    /// content inset, clamped to the scrollable range. A note opened from a task or a link lands here:
    /// reading first, so no selection is set and the text view does not become first responder; the line
    /// is washed briefly so the eye finds it. The line's layout is made current first, as the text view
    /// may not have laid it out yet on the first frame.
    func scrollLineToTop(line: Int) {
        guard !layouts.isEmpty else { return }
        let index = min(max(0, line), layouts.count - 1)
        guard (textView.text as NSString).length > 0 else { return }
        // The line is held at the top for a short window (`pinPendingReveal`): renders landing and restyles
        // after the jump would otherwise push it down out of the screen with the heights above it.
        heldAnchor = nil
        pendingRevealLine = index
        pendingRevealUntil = Date().addingTimeInterval(5)
        if !revealPadding {
            revealPadding = true
            applyRevealPadding()
        }
        pinPendingReveal()
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.pinPendingReveal()
            guard self.pendingRevealLine == index,
                  let settled = self.segmentFrame(for: self.lineRange(index)) else { return }
            self.flashLine(frame: settled)
        }
        // One later re-pin for a layout that settles without a restyle of its own (the content size and the
        // adjusted insets catching up after the first layout).
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { [weak self] in
            self?.pinPendingReveal()
        }
    }

    /// The range of `index` for reading its frame, clamped to the text: an empty last line starts at the
    /// end of the text, so the character before it is read.
    private func lineRange(_ index: Int) -> NSRange {
        let textLength = (textView.text as NSString).length
        let location = min(layouts[index].startUTF16, max(0, textLength - 1))
        let length = min(max(1, layouts[index].lenUTF16), max(0, textLength - location))
        return NSRange(location: location, length: length)
    }

    /// True while a reveal is holding its line at the top: not expired, not superseded by editing, and the
    /// user is not scrolling (a drag or a deceleration is theirs, never fought).
    private var pendingRevealIsActive: Bool {
        guard let index = pendingRevealLine, layouts.indices.contains(index),
              Date() <= pendingRevealUntil, !textView.isFirstResponder,
              !isUserScrolling else { return false }
        return true
    }

    /// Puts the pending reveal's line back at the top. The layout is made current from the start of the
    /// document through the line first: TextKit 2 reports estimated frames for a line whose predecessors
    /// are not laid out, and the estimates are far off once figures and tables above it reserve their room.
    private func pinPendingReveal() {
        guard pendingRevealIsActive, let index = pendingRevealLine else {
            if pendingRevealLine != nil, !layouts.indices.contains(pendingRevealLine ?? -1) {
                pendingRevealLine = nil
            }
            return
        }
        ensureLayout(lines: 0...index)
        textView.layoutIfNeeded()
        guard let frame = segmentFrame(for: lineRange(index)) else { return }
        scrollTop(of: frame)
    }

    /// Scrolls so `frame` (content space) sits a small margin below the top content inset, clamped to the
    /// scrollable range.
    private func scrollTop(of frame: CGRect) {
        let margin: CGFloat = 12
        let topInset = textView.adjustedContentInset.top
        let minOffsetY = -topInset
        var offsetY = frame.minY - topInset - margin
        if textView.bounds.height > 0 {
            // The laid-out usage bounds count beside the content size, as in `restoreScrollAnchor`: a stale,
            // too-small height would clamp a line near the end below the top it was scrolled to.
            let laidOut = (textView.textLayoutManager?.usageBoundsForTextContainer.height ?? 0)
                + textView.textContainerInset.top + textView.textContainerInset.bottom
            let contentHeight = max(textView.contentSize.height, laidOut)
            let maxOffsetY = max(minOffsetY, contentHeight - textView.bounds.height + textView.adjustedContentInset.bottom)
            offsetY = min(max(offsetY, minOffsetY), maxOffsetY)
        }
        textView.setContentOffset(CGPoint(x: textView.contentOffset.x, y: offsetY), animated: false)
    }

    /// A brief wash over the line just scrolled to, fading out over about a second. A view over the text,
    /// not an attribute: the styling pass owns the text's attributes, and a landed edit must not strand it.
    private func flashLine(frame: CGRect) {
        lineHighlight?.removeFromSuperview()
        let wash = UIView(frame: CGRect(
            x: textView.textContainerInset.left,
            y: frame.minY,
            width: textView.textContainer.size.width,
            height: frame.height
        ))
        wash.backgroundColor = UIColor(InkColor.accent).withAlphaComponent(0.16)
        wash.layer.cornerRadius = 4
        wash.isUserInteractionEnabled = false
        textView.addSubview(wash)
        lineHighlight = wash
        UIView.animate(withDuration: 1, delay: 0.15, options: .curveEaseOut, animations: {
            wash.alpha = 0
        }, completion: { [weak self] _ in
            if self?.lineHighlight === wash { self?.lineHighlight = nil }
            wash.removeFromSuperview()
        })
    }

    /// The text column width the figures and pictures were last styled for. A change (rotation, a split view,
    /// the first layout) re-fits them, and the room they reserve, so the styling is redone.
    private var styledColumnWidth: CGFloat = 0

    /// Room of a full screen under the last line once a reveal asked for it, so the note's last lines can scroll
    /// to the top (where the reveal lands them) instead of stopping a screenful short at the clamped offset. It is
    /// part of the page (the container's inset), not a content inset: under a content inset as tall as the view
    /// UIKit takes the whole view as covered, and scrolled the caret to the top at every key typed.
    /// Only ever set on change, and never made smaller, so setting it from the layout pass cannot re-enter it and
    /// the keyboard coming up does not move the page.
    private func applyRevealPadding() {
        guard revealPadding else { return }
        let bottom = Self.pageBottom + textView.bounds.height
        if bottom - textView.textContainerInset.bottom > 0.5 {
            textView.textContainerInset.bottom = bottom
        }
    }

    /// The text view laid out: the views follow the text. A column that changed width since the last styling
    /// restyles first (the fitted sizes and the reserved room depend on the width); the restyle runs after the
    /// layout pass, never inside it.
    private func textViewDidLayout() {
        applyRevealPadding()
        let height = textView.bounds.height
        if height != laidOutHeight, !placingPage {
            let before = laidOutHeight
            laidOutHeight = height
            // The keyboard came up over the line the caret is on: it moves just above the keyboard, now, and not
            // at the first key typed. A caret scrolled away from stays where it is, off screen.
            placeHeldPage(settling: false)
            if height < before { keepCaretVisible(ifSeenAt: before) }
        }
        placeHeldPage(settling: false)
        let width = textView.textContainer.size.width
        if width != styledColumnWidth, width > 0 {
            DispatchQueue.main.async { [weak self] in
                guard let self, self.textView.textContainer.size.width != self.styledColumnWidth else { return }
                self.restyleAll()
            }
        }
        syncFigureViews()
        syncImageViews()
    }

    /// Styles `lines` with the caret as last recorded. Undo registration is off while styling, so a
    /// style change never becomes an undo step.
    private func style(_ lines: [Int]) {
        styledColumnWidth = textView.textContainer.size.width
        refreshFigureLayout()
        refreshImageLayout()
        // A figure's lines restyle with the touched ones when it is drawn another way than on the last pass: hidden
        // when the caret leaves, shown again when it enters, and gone when the block is deleted or the render lands. A
        // picture's line does the same. The others keep their attributes: setting them again, the same, makes TextKit
        // lay those lines out again, and the lines above the screen come back at an estimated height, so the page
        // jumped while typing under a figure.
        let drawnFigures = figureLayout.placed.map { Self.drawnFigure($0, in: figureLayout) }
        let drawnImages = imageLayout.placed.map { Self.drawnImage($0) }
        let whole = lines.count >= layouts.count
        let styled = whole ? Set(lines) : Set(lines)
            .union(changedLines(from: styledFigures, to: drawnFigures))
            .union(changedLines(from: styledImages, to: drawnImages))
        styledFigures = drawnFigures
        styledImages = drawnImages
        styledLineCount = layouts.count
        firstStyledLine = styled.min() ?? 0
        let styler = MarkdownStyler(
            provider: provider,
            textSize: scaledTextSize,
            showMarkersOnCaretLine: showMarkers,
            traits: textView.traitCollection,
            washes: commentPassages.map { $0.range },
            tableOffsets: tableOffsets,
            figureLayout: figureLayout,
            imageLayout: imageLayout
        )
        let undo = textView.undoManager
        undo?.disableUndoRegistration()
        styler.style(
            textView.textStorage,
            layouts: layouts,
            lines: Array(styled),
            caretLine: liveCaretLine,
            revealedLines: revealedLines
        )
        undo?.enableUndoRegistration()
        syncFigureViews()
        // A reveal still holding its line at the top wins over every restyle: the heights above it changed
        // with this pass, so the line is pinned again from its settled frame (not during a table pan, whose
        // own pass re-lays the rows out after styling).
        if !keepingFigureRows { pinPendingReveal() }
    }

    /// The first line the last styling pass touched: the heights from there down may have changed.
    private var firstStyledLine = 0

    private static func drawnFigure(_ placed: PlacedFigure, in layout: FigureLayout) -> StyledMedia {
        let state: Int
        switch placed.entry {
        case .loading: state = 0
        case .ready: state = 1
        case .failed: state = 2
        }
        let look = StyledMedia.Look(
            source: placed.figure.source, live: placed.live, size: placed.displaySize,
            room: layout.spacing[placed.figure.lines.lowerBound] ?? 0, state: state
        )
        return StyledMedia(look: look, lines: placed.figure.lines)
    }

    private static func drawnImage(_ placed: PlacedImage) -> StyledMedia {
        let state: Int
        switch placed.entry {
        case .loading: state = 0
        case .ready: state = 1
        case .broken: state = 2
        }
        let look = StyledMedia.Look(
            source: placed.image.src, live: placed.live, size: placed.displaySize, room: placed.room, state: state
        )
        return StyledMedia(look: look, lines: placed.image.line...placed.image.line)
    }

    /// The lines of the figures (or pictures) drawn another way in `new` than in `old`, the last pass: those between
    /// the ones both start with and the ones both end with. The lines of the ones that are gone are named as they
    /// were and as an edit above them moved them.
    private func changedLines(from old: [StyledMedia], to new: [StyledMedia]) -> Set<Int> {
        let shortest = min(old.count, new.count)
        var first = 0
        while first < shortest, old[first].look == new[first].look { first += 1 }
        var last = 0
        while last < shortest - first, old[old.count - 1 - last].look == new[new.count - 1 - last].look { last += 1 }
        var lines = Set(new[first..<(new.count - last)].flatMap(\.lines))
        let moved = layouts.count - styledLineCount
        for gone in old[first..<(old.count - last)] {
            for line in gone.lines { lines.formUnion([line, line + moved]) }
        }
        return lines.filter { layouts.indices.contains($0) }
    }

    /// The passage of each comment of `text` with its UTF-16 range, and the comment. A comment on its own has no
    /// passage and is left out. Pure apart from the core's parse, so the tests read it without a view.
    static func passages(of text: String) -> [(range: NSRange, comment: NoteComment)] {
        CommentFormat.parse(text).compactMap { comment -> (range: NSRange, comment: NoteComment)? in
            let length = comment.passage.utf16.count
            guard length > 0 else { return nil }
            return (range: NSRange(location: Int(comment.startUtf16), length: length), comment: comment)
        }
    }

    // MARK: Figures

    /// Finds the note's figures and lays them out from the cache, kicking off missing renders. A render that
    /// lands rebuilds the layout through `figuresDidRender`.
    private func refreshFigureLayout() {
        figures = FigureBlock.detect(layouts: layouts, text: textView.textStorage.string)
        // A block figure takes two renders: its probe and its final size.
        figureCache.needed = figures.count * 2
        let caret = liveCaretLine
        let traits = textView.traitCollection
        let scale = traits.displayScale > 0 ? traits.displayScale : UIScreen.main.scale
        let dark = traits.userInterfaceStyle == .dark
        var red: CGFloat = 0, green: CGFloat = 0, blue: CGFloat = 0, alpha: CGFloat = 0
        UIColor(InkColor.ink).resolvedColor(with: traits).getRed(&red, green: &green, blue: &blue, alpha: &alpha)
        let ink = FigureCache.Ink(red: UInt8(red * 255), green: UInt8(green * 255), blue: UInt8(blue * 255))
        // The same caret and revealed lines the styling pass uses (`style`), so each figure's `live` matches the styler's.
        let lines = self.layouts
        figureLayout = FigureLayout.build(
            figures: figures, caretLine: caret, revealedLines: revealedLines,
            tables: lines.tableBlocks, showMarkersOnCaretLine: showMarkers,
            columnWidth: textView.textContainer.size.width, scale: scale, dark: dark, ink: ink,
            bodySize: scaledTextSize,
            quoteInset: { lines.indices.contains($0) ? MarkdownStyler.quoteInset(of: lines[$0]) : 0 },
            remembered: { [weak self] in self?.figureCache.rememberedEntry(for: $0) ?? .loading },
            fallback: { [weak self] figure in self?.figureFallbacks[FigureFallbackKey(figure)] },
            lookup: { [weak self] in self?.figureCache.entry(for: $0) ?? .loading }
        )
        // Every figure that drew ready refreshes its stand-in; figures that are gone lose theirs.
        var current: Set<FigureFallbackKey> = []
        for placed in figureLayout.placed {
            let key = FigureFallbackKey(placed.figure)
            current.insert(key)
            if case .ready = placed.entry {
                let imageHeight = max(0, placed.displaySize.height
                    - FigureLayout.headerHeight(entry: placed.entry, live: placed.live))
                figureFallbacks[key] = (CGSize(width: placed.displaySize.width, height: imageHeight), placed.entry)
            }
        }
        figureFallbacks = figureFallbacks.filter { current.contains($0.key) }
        let editing = caret.map { line in figures.contains { $0.lines.contains(line) } } ?? false
        if editing != figureEditing {
            figureEditing = editing
            onFigureEditing?(editing)
        }
    }

    /// A render landed or failed: rebuild the layout, restyle the figures, and reposition their views.
    private func figuresDidRender() {
        restyleMedia()
    }

    /// A figure or picture landed: one styling pass over the figure and picture lines only (`style` adds them, and
    /// rebuilds both layouts). A whole-note restyle per landing made opening a note with N figures cost N full passes.
    /// Not during composition: the storage then holds the input method's marked text, which the layouts do not.
    private func restyleMedia() {
        guard textView.window != nil, textView.markedTextRange == nil else { return }
        let anchor = captureScrollAnchor(at: styledCaret)
        style([])
        syncImageViews()
        restoreScrollAnchor(anchor)
    }

    /// Where the page stood before a change, so the change does not move it: a character of the text and its height
    /// on the screen. A restyle that hides or shows a figure or a marker changes the height of the lines above, and
    /// UIKit has already placed the caret against the old heights, so without this the note jumps.
    private struct ScrollAnchor {
        let location: Int
        let screenY: CGFloat
    }

    /// Captures the scroll anchor against the current layout: the row of the character at `location` (the caret's)
    /// when it is on screen, else the first row on screen, as the user is then reading elsewhere. The row, not its
    /// whole paragraph: a paragraph can be taller than the screen. Nil while the user scrolls (never fight that), and
    /// while nothing is laid out. A finger down without a drag does not count: that is a tap placing the caret.
    private func captureScrollAnchor(at location: Int) -> ScrollAnchor? {
        // A change right after another one starts from where the page is held, not from where a layout just put it.
        placeHeldPage(settling: false)
        return scrollAnchor(at: location)
    }

    /// `captureScrollAnchor`, from where the page is now.
    private func scrollAnchor(at location: Int) -> ScrollAnchor? {
        let view = textView
        guard !isUserScrolling,
              view.bounds.height > 0, view.textContainer.size.width > 0, !layouts.isEmpty else { return nil }
        let top = view.contentOffset.y + view.adjustedContentInset.top
        let bottom = view.contentOffset.y + view.bounds.height - view.adjustedContentInset.bottom
        // At the end of the text there is no character: the page is held by the last one that is not a line break. TextKit
        // gives the row of a break before an empty last line in one place, then in another once that line is laid out.
        var held = location
        if location >= view.textStorage.length {
            let text = view.textStorage.mutableString
            held = max(0, view.textStorage.length - 1)
            while held > 0, text.character(at: held) == 10 { held -= 1 }
        }
        if let row = rowFrame(at: held), row.maxY > top, row.minY < bottom {
            return ScrollAnchor(location: held, screenY: row.minY - view.contentOffset.y)
        }
        let point = CGPoint(x: view.textContainerInset.left, y: top + 1)
        guard let position = view.closestPosition(to: point) else { return nil }
        let first = view.offset(from: view.beginningOfDocument, to: position)
        guard let row = rowFrame(at: first) else { return nil }
        return ScrollAnchor(location: first, screenY: row.minY - view.contentOffset.y)
    }

    /// Puts the page back where `captureScrollAnchor` found it: the anchor's row keeps its height on the screen, within
    /// the scrollable range. It is held there for a moment (`holdPage`).
    private func restoreScrollAnchor(_ anchor: ScrollAnchor?) {
        // A pending reveal's line, not the captured anchor, is where the note is meant to stand: re-pin it
        // and leave the anchor (measured against the frames before this restyle) alone.
        if pendingRevealIsActive {
            heldAnchor = nil
            pinPendingReveal()
            return
        }
        holdPage(by: anchor)
        placeHeldPage(settling: true)
    }

    /// Holds the page by `anchor` for the next layouts. After a change TextKit gives the lines off screen an estimated
    /// height and corrects it as it lays them out, a layout or two later, and UIKit scrolls to the caret on its own as
    /// the keyboard comes up: each moved the page once more after it was put back. The user's scrolling, another
    /// change and a jump to a line end the hold.
    private func holdPage(by anchor: ScrollAnchor?) {
        // A glide stopped by a touch ends without a word from UIKit.
        if !textView.isDragging, !textView.isDecelerating { fingerScrolled = false }
        heldAnchor = anchor
        heldUntil = Date().addingTimeInterval(0.6)
    }

    /// The user's finger scrolls the page, or the page still glides from it. `isDragging` and `isDecelerating` alone can
    /// hold for a scroll UIKit animates on its own.
    private var isUserScrolling: Bool {
        Date() < scrollsUntil || (fingerScrolled && (textView.isDragging || textView.isDecelerating))
    }

    /// The user asked for a scroll UIKit animates (a tap on the status bar, VoiceOver's three fingers): the page goes.
    private func letPageScroll() {
        (pendingRevealLine, heldAnchor) = (nil, nil)
        scrollsUntil = Date().addingTimeInterval(0.6)
    }

    /// A finger drags the caret or a selection handle (a gesture of UIKit's on the text, not a scroll nor a tap).
    private var isTouchMovingText: Bool {
        (textView.gestureRecognizers ?? []).contains {
            $0 !== textView.panGestureRecognizer && ($0.state == .began || $0.state == .changed)
        }
    }

    /// Puts the held page back where it is held, if a layout moved it. `settling` lays the view out and looks again,
    /// until it stays; not from inside a layout.
    private func placeHeldPage(settling: Bool) {
        guard let anchor = heldAnchor, !placingPage else { return }
        guard Date() <= heldUntil, !isUserScrolling, textView.bounds.height > 0,
              textView.markedTextRange == nil, !layouts.isEmpty else {
            heldAnchor = nil
            return
        }
        // Between a change of the text and its restyle, the held character is not known to be the same.
        guard textView.textStorage.length == styledText.length else { return }
        placingPage = true
        defer { placingPage = false }
        for _ in 0..<(settling ? 4 : 1) {
            let offset = textView.contentOffset.y
            placePage(by: anchor)
            guard settling else { return }
            textView.layoutIfNeeded()
            if abs(textView.contentOffset.y - offset) <= 0.5 { return }
        }
    }

    private func placePage(by anchor: ScrollAnchor) {
        // The rows from the first restyled line to the anchor's are laid out first: TextKit only estimates the height
        // of a line it has not laid out again, and the anchor's place is the sum of those above it.
        let line = layouts.lineIndex(containing: anchor.location)
        ensureLayout(lines: min(firstStyledLine, line)...line)
        guard let row = rowFrame(at: anchor.location) else { return }
        guard abs(row.minY - anchor.screenY - textView.contentOffset.y) > 0.5 else { return }
        let inset = textView.adjustedContentInset
        let minY = -inset.top
        // The text view's content height may not have caught up with the restyle yet (its layout pass runs
        // later), so the laid-out usage bounds also count: a stale, too-small height would clamp the offset
        // to the top and jump the note there, the very jump this anchoring exists to stop.
        let laidOut = (textView.textLayoutManager?.usageBoundsForTextContainer.height ?? 0)
            + textView.textContainerInset.top + textView.textContainerInset.bottom
        let contentHeight = max(textView.contentSize.height, laidOut)
        let maxY = max(minY, contentHeight - textView.bounds.height + inset.bottom)
        let offset = Self.anchoredOffset(anchorTop: row.minY, screenY: anchor.screenY, minY: minY, maxY: maxY)
        // Not `contentOffset`: this also ends a scroll UIKit has under way.
        textView.setContentOffset(CGPoint(x: textView.contentOffset.x, y: offset), animated: false)
    }

    /// The row holding the character at `location` (the one before it at the end of the text), in the text view's
    /// content space. Nil while it is not laid out.
    private func rowFrame(at location: Int) -> CGRect? {
        let length = textView.textStorage.length
        guard length > 0 else { return nil }
        return segmentFrame(for: NSRange(location: min(max(0, location), length - 1), length: 1))
    }

    /// Scrolls just enough for the caret to show, a little clear of the edges, when it is off screen; nothing moves
    /// when it shows. Only while editing, with no text selected, and never against the user's own scrolling. With
    /// `height` (from inside a layout), only a caret that showed while the view was that high.
    private func keepCaretVisible(ifSeenAt height: CGFloat? = nil) {
        guard textView.isFirstResponder, textView.selectedRange.length == 0,
              !isUserScrolling, textView.bounds.height > 0,
              !layouts.isEmpty, !placingPage else { return }
        placingPage = true
        defer { placingPage = false }
        let before = textView.contentOffset.y
        var start = before
        let line = layouts.lineIndex(containing: textView.selectedRange.location)
        // TextKit estimates where a line it has not laid out is. So the page is laid out where the caret seems to be,
        // and the caret looked for again, until it is where it seemed; each time from where the page was at first. A
        // caret more than a screen away needs every line above it laid out, as a jump to a line does
        // (`pinPendingReveal`); the rows on screen can move with that, and the page's first place with them.
        var first = min(firstStyledLine, line)
        for _ in 0..<(height == nil ? 5 : 1) {
            if height == nil {
                ensureLayout(lines: first...line)
                textView.layoutIfNeeded()
            }
            guard let position = textView.selectedTextRange?.start else { break }
            let caret = textView.caretRect(for: position)
            guard !caret.isNull, !caret.isInfinite, caret.height > 0 else { break }
            let inset = textView.adjustedContentInset
            func showing(in height: CGFloat) -> CGFloat {
                Self.offsetShowing(
                    top: caret.minY, bottom: caret.maxY, offset: start,
                    visibleTop: inset.top, visibleHeight: height - inset.top - inset.bottom
                )
            }
            if let height, abs(showing(in: height) - start) > 0.5 { return }
            let offset = showing(in: textView.bounds.height)
            if abs(offset - textView.contentOffset.y) <= 0.5 { break }
            if height == nil, first > 0, abs(offset - start) > textView.bounds.height {
                first = 0
                let shown = scrollAnchor(at: textView.selectedRange.location)
                ensureLayout(lines: 0...max(line, shown.map { layouts.lineIndex(containing: $0.location) } ?? line))
                if let shown, let row = rowFrame(at: shown.location) {
                    start += row.minY - shown.screenY - textView.contentOffset.y
                }
                continue
            }
            textView.setContentOffset(CGPoint(x: textView.contentOffset.x, y: offset), animated: false)
        }
        if abs(textView.contentOffset.y - before) > 0.5 {
            holdPage(by: scrollAnchor(at: textView.selectedRange.location))
        }
    }

    /// The content offset nearest to `offset` that shows the caret between `top` and `bottom`, 12 points clear of the
    /// edges: `offset` itself when it already shows. The visible part starts `visibleTop` below the view's top.
    /// Pure, so the tests check it without a layout.
    nonisolated static func offsetShowing(top: CGFloat, bottom: CGFloat, offset: CGFloat, visibleTop: CGFloat,
                                          visibleHeight: CGFloat) -> CGFloat {
        let margin: CGFloat = 12
        let (first, last) = (offset + visibleTop, offset + visibleTop + visibleHeight)
        if top >= first, bottom <= last { return offset }
        if bottom > last { return min(bottom + margin - visibleHeight, top) - visibleTop }
        return max(top - margin, 0) - visibleTop
    }

    /// The content offset that keeps an anchor line at the same screen y across a restyle: the line now
    /// starts at `anchorTop`, and it sat `screenY` below the visible top before. Clamped to the
    /// scrollable range `[minY, maxY]`. Pure, so the tests check it without a layout.
    nonisolated static func anchoredOffset(anchorTop: CGFloat, screenY: CGFloat, minY: CGFloat, maxY: CGFloat) -> CGFloat {
        min(max(anchorTop - screenY, minY), maxY)
    }

    /// Creates, configures and positions the figure views: under their block or live formula line (the room the
    /// styler reserved), and over an off-caret formula's run. Views of figures that are gone, or still loading,
    /// are removed.
    private func syncFigureViews() {
        let columnWidth = textView.textContainer.size.width
        guard columnWidth > 0 else { return }
        var seen: Set<Int> = []
        for placed in figureLayout.placed {
            let key = placed.figure.range.location
            seen.insert(key)
            // A block figure in a quote is inset past the quote, and its bar is drawn at the quote's edge (`FigureView`).
            let indent = figureIndent(placed)
            let drawable: Bool
            switch placed.entry {
            case .ready: drawable = true
            case .failed: drawable = placed.figure.kind != .mathInline
            case .loading: drawable = false
            }
            guard drawable, let frame = frameForFigure(placed) else {
                figureViews[key]?.removeFromSuperview()
                figureViews.removeValue(forKey: key)
                if !keepingFigureRows {
                    figureRows.removeValue(forKey: key)
                }
                continue
            }
            let view = figureViews[key] ?? {
                let created = FigureView()
                created.onTap = { [weak self] fraction in
                    guard let self else { return }
                    // The view is reused across restyles, so resolve the figure it draws now, not at creation.
                    let current = figureLayout.placed.first {
                        $0.figure.range.location == placed.figure.range.location
                    }?.figure ?? placed.figure
                    revealFigure(current, tapFraction: fraction)
                }
                created.onMagnify = { [weak self] in self?.openFigure(placed) }
                created.onShowSource = { [weak self] in self?.revealFigure(placed.figure) }
                textView.addSubview(created)
                figureViews[key] = created
                return created
            }()
            // A formula draws tight: an off-caret one in its line, a live one in its preview strip (no gaps, no header).
            view.tight = placed.figure.kind == .mathInline
            view.quoteInset = indent
            view.calloutKind = calloutKind(of: placed)
            var placedFrame = frame
            if keepingFigureRows, let row = figureRows[key] {
                placedFrame.origin.y = row
            }
            figureRows[key] = placedFrame.origin.y
            view.frame = placedFrame
            view.configure(placed: placed, columnWidth: columnWidth - indent)
        }
        for (key, view) in figureViews where !seen.contains(key) {
            view.removeFromSuperview()
            figureViews.removeValue(forKey: key)
        }
        figureRows = figureRows.filter { seen.contains($0.key) }
    }

    // MARK: Images

    /// Finds the note's embedded pictures and lays them out from the cache, kicking off missing loads.
    /// A load that lands rebuilds the layout through `imagesDidRender`.
    private func refreshImageLayout() {
        let text = textView.textStorage.string
        images = EmbeddedImage.detect(
            layouts: layouts, text: text, figures: figures,
            lineImages: { [weak self] line in
                self?.provider.lineImages(line: line) ?? []
            }
        )
        imageCache.needed = images.count
        let folder = noteDirectory ?? URL(fileURLWithPath: "/")
        // A picture decodes as a thumbnail no larger than the column in pixels, not at its full size. The limit is the
        // next power of two up from the column, so it holds while the column settles on its first layout (a changed key
        // would drop the picture until its new decode lands). Before the first layout the column is zero wide, so the
        // screen bounds it (an upper bound).
        let traits = textView.traitCollection
        let scale = traits.displayScale > 0 ? traits.displayScale : UIScreen.main.scale
        let column = textView.textContainer.size.width > 0 ? textView.textContainer.size.width : UIScreen.main.bounds.width
        var limit = 256
        while CGFloat(limit) < column * scale {
            limit *= 2
        }
        imageLayout = ImageLayout.build(
            images: images, liveLine: showMarkers ? liveCaretLine : nil,
            columnWidth: textView.textContainer.size.width,
            noteDirectory: folder, vaultRoot: vaultRoot,
            lookup: { [weak self] request in
                self?.imageCache.entry(for: ImageCache.Request(url: request.url, maxPixel: limit)) ?? .loading
            }
        )
    }

    /// A load landed or failed: rebuild the layout, restyle the pictures, and reposition their views.
    private func imagesDidRender() {
        restyleMedia()
    }

    /// Creates, configures and positions the picture views: below their line, stacked in text order.
    /// Views of pictures that are gone, live or still loading are removed.
    private func syncImageViews() {
        let inset = textView.textContainerInset
        let columnWidth = textView.textContainer.size.width
        guard columnWidth > 0 else { return }
        var seen: Set<Int> = []
        // Each line's pictures stack from the line's bottom, in text order; `stacked` is the room the pictures
        // before it on the line reserve (loading ones included, as they hold their room while they load).
        var stacked: [Int: CGFloat] = [:]
        for placed in imageLayout.placed {
            let key = placed.image.range.location
            seen.insert(key)
            let drawable: Bool
            switch placed.entry {
            case .ready: drawable = true
            case .broken: drawable = !placed.live
            case .loading: drawable = false
            }
            let line = layouts[placed.image.line]
            let offset = stacked[placed.image.line, default: 0]
            stacked[placed.image.line] = offset + placed.room
            guard drawable, let bottom = lineBottom(of: line) else {
                imageViews[key]?.removeFromSuperview()
                imageViews.removeValue(forKey: key)
                continue
            }
            let top = bottom + offset
            let view = imageViews[key] ?? {
                let created = NoteImageView()
                created.onTap = { [weak self] in self?.reveal(line: placed.image.line) }
                textView.addSubview(created)
                imageViews[key] = created
                return created
            }()
            view.frame = CGRect(x: inset.left, y: top, width: columnWidth, height: placed.room)
            view.configure(placed: placed)
        }
        for (key, view) in imageViews where !seen.contains(key) {
            view.removeFromSuperview()
            imageViews.removeValue(forKey: key)
        }
    }

    /// The frame of a figure's view, in the text view's content space: over the inline run when off the caret, else
    /// under the figure's last line (a block's, or a live formula's preview). Nil while the text is not laid out there yet.
    private func frameForFigure(_ placed: PlacedFigure) -> CGRect? {
        let inset = textView.textContainerInset
        let columnWidth = textView.textContainer.size.width
        if placed.figure.kind == .mathInline && !placed.live {
            // Anchors at the run's start; the hidden source lays out as nothing. The formula's own
            // baseline (the core's `baselinePx`, carried on the image) sits on the line's text baseline,
            // so a superscript rises above the text instead of lifting the whole formula.
            guard let segment = segmentFrame(for: placed.figure.range) else { return nil }
            let size = placed.displaySize
            let font = InkFont.ui(.text, size: scaledTextSize)
            let lineHeight = MarkdownStyler.bodyLineHeight(size: scaledTextSize)
            let baseline = lineBaseline(at: placed.figure.range.location)
                ?? segment.minY + (lineHeight + font.ascender + font.descender) / 2
            var below = size.height / 2 - font.xHeight / 2
            if case .ready(let image, let pixels) = placed.entry, pixels.height > 0 {
                below = image.baselineOffsetFromBottom.map { $0 * size.height / pixels.height } ?? below
            }
            let rect = CGRect(x: segment.minX, y: baseline + below - size.height, width: size.width, height: size.height)
            // In a table the cells scroll under the box: the formula moves with its cell, and one scrolled out of the box
            // is not drawn (`TableRowMark`). ponytail: a formula half out of the box is hidden whole, not cut at its edge.
            guard let box = tableScroll(line: placed.figure.lines.lowerBound) else { return rect }
            let shifted = rect.offsetBy(dx: -box.offset, dy: 0)
            guard shifted.minX >= box.left, shifted.maxX <= box.left + box.width else { return nil }
            return shifted
        }
        // The room is the paragraph spacing after the block's last line: the figure starts where that line ends.
        guard let bottom = lineBottom(of: layouts[placed.figure.lines.upperBound]) else { return nil }
        if placed.figure.kind == .mathInline {
            // A live formula's view sits in its line's preview strip, at the origin the layout gave it, at its own size.
            return CGRect(x: inset.left + placed.previewOrigin.x, y: bottom + placed.previewOrigin.y,
                          width: placed.displaySize.width, height: placed.displaySize.height)
        }
        let height = figureLayout.spacing[placed.figure.lines.lowerBound] ?? placed.displaySize.height
        let indent = figureIndent(placed)
        return CGRect(x: inset.left + indent, y: bottom, width: columnWidth - indent, height: height)
    }

    /// The kind of the callout a block figure sits in, from its first line's layout: its bar and tint take the kind's colour.
    /// Nil for a formula (its line keeps the callout's own attributes) and off a callout.
    private func calloutKind(of placed: PlacedFigure) -> String? {
        guard placed.figure.kind != .mathInline, layouts.indices.contains(placed.figure.lines.lowerBound) else { return nil }
        return layouts[placed.figure.lines.lowerBound].callout
    }

    /// How far a block figure is inset from the column's left edge: its quote's inset when its lines are quoted, else 0.
    /// Inline formulas sit in their line's text, which already holds the quote's inset.
    private func figureIndent(_ placed: PlacedFigure) -> CGFloat {
        guard placed.figure.kind != .mathInline, layouts.indices.contains(placed.figure.lines.lowerBound) else { return 0 }
        return MarkdownStyler.quoteInset(of: layouts[placed.figure.lines.lowerBound])
    }

    /// The visible box and scroll offset of the table row on `line`, in the text view's content space: the table's
    /// visible width and how far its text is scrolled (`TableRowMark`, as the row draws it). Nil off a table.
    private func tableScroll(line: Int) -> (left: CGFloat, width: CGFloat, offset: CGFloat)? {
        let storage = textView.textStorage
        let start = layouts[line].startUTF16
        guard start >= 0, start < storage.length,
              let mark = storage.attribute(.inkTableRow, at: start, effectiveRange: nil) as? TableRowMark else { return nil }
        let fit = textView.textContainer.size.width - 1 - mark.inset
        let visible = fit > 0 ? min(mark.width, fit) : mark.width
        let offset = min(max(0, mark.offset), max(0, mark.width - visible))
        return (textView.textContainerInset.left + mark.inset, visible, offset)
    }

    /// Makes the layout of the source `lines` current, so their fragments hold the frames the figures read. Nothing is
    /// laid out when the lines are not in the document.
    private func ensureLayout(lines: ClosedRange<Int>) {
        guard let manager = textView.textLayoutManager,
              let content = manager.textContentManager,
              lines.upperBound < layouts.count else { return }
        let first = layouts[lines.lowerBound]
        let last = layouts[lines.upperBound]
        guard let start = content.location(content.documentRange.location, offsetBy: first.startUTF16),
              // The empty last line has no character: the layout goes to the end of the text.
              let range = NSTextRange(
                  location: start,
                  end: content.location(content.documentRange.location, offsetBy: last.startUTF16 + max(1, last.lenUTF16))
                      ?? content.documentRange.endLocation
              ) else { return }
        manager.ensureLayout(for: range)
    }

    /// The bottom of a source line's text, in the text view's content space, without the paragraph spacing after
    /// it: the room a figure or picture reserves starts exactly here. Read from the line's own fragment (its last
    /// line fragment), not from a text segment, which may or may not run through the spacing. Nil while not laid out.
    private func lineBottom(of line: LineLayout) -> CGFloat? {
        guard let manager = textView.textLayoutManager,
              let content = manager.textContentManager,
              let start = content.location(content.documentRange.location, offsetBy: line.startUTF16),
              let end = content.location(start, offsetBy: max(1, line.lenUTF16)),
              let range = NSTextRange(location: start, end: end) else { return nil }
        manager.ensureLayout(for: range)
        guard let fragment = manager.textLayoutFragment(for: start),
              let last = fragment.textLineFragments.last else { return nil }
        return textView.textContainerInset.top + fragment.layoutFragmentFrame.minY + last.typographicBounds.maxY
    }

    /// The text baseline of the line holding `location`, in the text view's space. Nil while it is not laid out.
    private func lineBaseline(at location: Int) -> CGFloat? {
        guard let manager = textView.textLayoutManager,
              let content = manager.textContentManager,
              let at = content.location(content.documentRange.location, offsetBy: location) else { return nil }
        // The character's own layout is made current before its fragment's frame is read, as `lineBottom` does: a row
        // restyled by a table scroll would otherwise hand back a frame from before the restyle.
        if let next = content.location(at, offsetBy: 1), let range = NSTextRange(location: at, end: next) {
            manager.ensureLayout(for: range)
        }
        guard let fragment = manager.textLayoutFragment(for: at),
              let paragraph = fragment.textElement?.elementRange else { return nil }
        let offset = content.offset(from: paragraph.location, to: at)
        guard let line = fragment.textLineFragments.first(where: { $0.characterRange.contains(offset) })
            ?? fragment.textLineFragments.first else { return nil }
        let frame = fragment.layoutFragmentFrame
        return textView.textContainerInset.top + frame.minY + line.typographicBounds.minY + line.glyphOrigin.y
    }

    /// The union of `range`'s laid-out segments in the text view's content space. Nil while it is not laid
    /// out yet. `firstRect(for:)` stays null offscreen, so the layout manager's segments are read instead.
    private func segmentFrame(for range: NSRange) -> CGRect? {
        let length = (textView.text as NSString).length
        guard range.location >= 0, range.location <= length,
              NSMaxRange(range) <= length else { return nil }
        guard let manager = textView.textLayoutManager,
              let content = manager.textContentManager,
              let start = content.location(content.documentRange.location, offsetBy: range.location),
              let end = content.location(start, offsetBy: max(1, range.length)),
              let textRange = NSTextRange(location: start, end: end) else { return nil }
        manager.ensureLayout(for: textRange)
        var union: CGRect?
        manager.enumerateTextSegments(in: textRange, type: .standard, options: []) { _, frame, _, _ in
            union = union?.union(frame) ?? frame
            return true
        }
        guard let frame = union, !frame.isNull, !frame.isInfinite else { return nil }
        let inset = textView.textContainerInset
        return frame.offsetBy(dx: inset.left, dy: inset.top)
    }

    /// A tap on a figure shows its source: the caret moves into the block and the figure previews below it.
    /// `tapFraction` is the tap within the drawn image (`FigureView.onTap`): the caret lands on the source
    /// line/character tapped (`FigureLayout.caretLocation`), not always the block's first line.
    /// An explicit edit request, so it enters editing even while reading.
    private func revealFigure(_ figure: FigureBlock, tapFraction: CGPoint? = nil) {
        let location: Int
        if let tapFraction {
            location = FigureLayout.caretLocation(figure: figure, layouts: layouts, fraction: tapFraction)
        } else if figure.kind == .mathInline {
            location = figure.range.location
        } else {
            location = layouts[figure.lines.lowerBound].startUTF16
        }
        beginEditing(at: location)
        DispatchQueue.main.async { [weak self] in
            guard let self, let frame = self.figureViews[figure.range.location]?.frame else { return }
            let source = self.segmentFrame(for: NSRange(location: location, length: 0)) ?? frame
            self.heldAnchor = nil
            self.textView.scrollRectToVisible(source.union(frame).insetBy(dx: 0, dy: -FigureLayout.gap), animated: true)
        }
    }

    // MARK: Editing in

    /// Leaves reading for editing, if the note is reading: the text view takes the caret and the keyboard.
    private func enterEditing() {
        guard reading else { return }
        reading = false
        applyEditability()
    }

    /// Starts editing with the caret at `location`: a long press on the text, or an explicit edit request (a
    /// figure tap, a slash block, the backlink picker). The keyboard comes up.
    func beginEditing(at location: Int) {
        pendingRevealLine = nil
        scrollsUntil = .distantPast
        let wasReading = reading
        let caret = max(0, min(location, textView.textStorage.length))
        // The row under the finger stays under it: the markers and figures of its line show their source now, and
        // UIKit scrolls on its own when the text view takes the keyboard.
        let anchor = captureScrollAnchor(at: caret)
        enterEditing()
        textView.selectedRange = NSRange(location: caret, length: 0)
        selectionChanged()
        // Leaving reading on the line the caret was left on changes no line index, so `selectionChanged`
        // restyles nothing: the line (and a figure on it) would stay drawn over the source being typed.
        if wasReading {
            style(liveLines(around: styledCaret))
        }
        _ = textView.becomeFirstResponder()
        restoreScrollAnchor(anchor)
        keepCaretVisible()
    }

    /// The lines drawn another way while the caret is at `location`: its line, and the whole code block it is in.
    private func liveLines(around location: Int) -> [Int] {
        let line = layouts.lineIndex(containing: location)
        return Array(layouts.codeBlock(containing: line) ?? line...line)
    }

    /// A long press on the text while reading: the caret goes where the finger is, and the keyboard comes up.
    /// A press on a figure is the figure's own (it shows its source).
    @objc private func handleLongPress(_ recognizer: UILongPressGestureRecognizer) {
        guard recognizer.state == .began, reading else { return }
        let point = recognizer.location(in: textView)
        if figureViewHit(at: point) { return }
        guard let position = textView.closestPosition(to: point) else { return }
        beginEditing(at: textView.offset(from: textView.beginningOfDocument, to: position))
    }

    /// Starts editing at the end when the note holds no text (only whitespace): new, scratch and today
    /// notes open ready to write instead of as a blank read page. `draft` is the text the app started a new
    /// note with (a daily note's heading): it counts as nothing written. The note screen calls this once the
    /// text has loaded. True when editing started.
    @discardableResult
    func beginEditingIfBlank(draft: String = "") -> Bool {
        let text = textView.textStorage.string
        guard InkunoCore.scratchIsBlank(text: text) || (!draft.isEmpty && text == draft) else { return false }
        beginEditing(at: (textView.textStorage.string as NSString).length)
        return true
    }

    /// VoiceOver: the note opens to read, so editing is offered as an action on the text.
    @objc private func editFromAccessibility() -> Bool {
        beginEditing(at: textView.selectedRange.location)
        return true
    }

    /// The magnifier of a figure: the fullscreen viewer, through the host.
    private func openFigure(_ placed: PlacedFigure) {
        guard case .ready(let image, _) = placed.entry else { return }
        onViewFigure?(placed, image)
    }

    /// The rendered block figure holding `location`, for the long-press menu. Inline math has none.
    private func renderedFigure(at location: Int) -> PlacedFigure? {
        figureLayout.placed.first { placed in
            guard placed.figure.kind != .mathInline, case .ready = placed.entry else { return false }
            return placed.figure.lines.contains(layouts.lineIndex(containing: location))
        }
    }

    /// Copies a rendered figure's image to the pasteboard.
    private func copyFigure(_ placed: PlacedFigure) {
        guard case .ready(let image, _) = placed.entry else { return }
        UIPasteboard.general.image = image
        onFlash?("Copied image")
    }

    /// Leaves figure editing from the note's Done button: the keyboard goes.
    func endFigureEditing() {
        textView.resignFirstResponder()
    }

    /// True when `pointY` (in the text view's content coordinates) is below the last line: past the
    /// content's end less its bottom inset. Pure, so the tests check it without a layout.
    nonisolated static func isBelowLastLine(pointY: CGFloat, contentHeight: CGFloat, bottomInset: CGFloat) -> Bool {
        contentHeight > 0 && pointY > contentHeight - bottomInset
    }

    /// A tap inside a figure view belongs to the figure, not to the text under it. `point` is a recognizer's
    /// `location(in: textView)`, already in the text view's content coordinates — the space the figure
    /// views' frames live in — so no scroll offset is added.
    func figureViewHit(at point: CGPoint) -> Bool {
        figureViews.values.contains { $0.frame.contains(point) }
    }

    // MARK: Edits

    /// Replaces `range` through UIKit, so the change is one undo step. Then restyles and reports the text.
    /// The caret shows afterwards, unless the edit is not made at it (`atCaret`).
    private func replace(_ range: NSRange, with string: String, selection: NSRange? = nil, atCaret: Bool = true) {
        guard let start = textView.position(from: textView.beginningOfDocument, offset: range.location),
              let end = textView.position(from: start, offset: range.length),
              let target = textView.textRange(from: start, to: end)
        else { return }
        // UIKit scrolls to the end of what it replaced, wherever the page was: the page goes back, held by the start
        // of the edited line, which no edit in the line moves.
        let line = layouts[layouts.lineIndex(containing: range.location)]
        let anchor = captureScrollAnchor(at: line.startUTF16)
        textView.replace(target, withText: string)
        if let selection {
            textView.selectedRange = selection
        }
        restyleAfterEdit()
        restoreScrollAnchor(anchor)
        if atCaret { keepCaretVisible() }
        onTextChange?(textView.text)
        // A box ticked while reading: UIKit's own scroll can come a turn later.
        guard !textView.isFirstResponder else { return }
        DispatchQueue.main.async { [weak self] in
            guard let self, !textView.isFirstResponder, !textView.isTracking else { return }
            restoreScrollAnchor(anchor)
        }
    }

    /// The text of line `index`, without its newline.
    private func lineText(_ index: Int) -> String {
        let line = layouts[index]
        let hasNewline = index < layouts.count - 1
        let length = line.lenUTF16 - (hasNewline ? 1 : 0)
        return textView.textStorage.string.substring(startUTF16: line.startUTF16, lengthUTF16: length)
    }

    /// Enter and Tab from the keyboard. Returns true when the controller did the work.
    private func handleTyped(_ typed: String) -> Bool {
        guard textView.markedTextRange == nil else { return false }
        switch typed {
        case "\n":
            return continueList()
        case "\t":
            indent(outdent: false)
            return true
        default:
            return false
        }
    }

    private func continueList() -> Bool {
        let caret = textView.selectedRange
        let index = layouts.lineIndex(containing: caret.location)
        let line = layouts[index]
        let outcome = provider.onEnter(
            line: lineText(index),
            colUTF16: caret.location - line.startUTF16,
            inFence: line.inCodeBlock,
            quoted: line.kind == .quote
        )
        switch outcome {
        case .none:
            return false
        case .insert(let next):
            replace(caret, with: "\n" + next)
        case .clear:
            replace(
                NSRange(location: line.startUTF16, length: line.markerLenUTF16),
                with: "",
                selection: NSRange(location: line.startUTF16, length: 0)
            )
        }
        return true
    }

    private func indent(outdent: Bool) {
        let old = textView.textStorage.string
        let (newText, newRange) = provider.indent(old, rangeUTF16: textView.selectedRange, outdent: outdent)
        let change = TextChange(from: NSString(string: old), to: NSString(string: newText))
        guard change.isChanged else {
            textView.selectedRange = newRange
            return
        }
        let inserted = (newText as NSString).substring(
            with: NSRange(location: change.prefix, length: change.newEnd - change.prefix)
        )
        replace(
            NSRange(location: change.prefix, length: change.oldEnd - change.prefix),
            with: inserted,
            selection: newRange
        )
    }

    // MARK: Formatting

    /// Bold: wraps the selection in `**`, or unwraps it when it is already wrapped.
    func toggleBold() {
        applyStyle(.bold)
    }

    /// Italic: wraps the selection in `*`, or unwraps it when it is already wrapped.
    func toggleItalic() {
        applyStyle(.italic)
    }

    /// Heading: adds `# ` to the start of the caret's line, or removes it when the line already has it.
    func toggleHeading() {
        let sel = textView.selectedRange
        applyEdit(InkunoCore.toggleHeading(
            text: textView.textStorage.string,
            startUtf16: UInt64(sel.location),
            endUtf16: UInt64(NSMaxRange(sel)),
            level: 1
        ))
    }

    /// Applies `format` to the note, as the palette's Formatting group asks.
    func apply(_ format: EditorFormat) {
        switch format {
        case .bold: toggleBold()
        case .italic: toggleItalic()
        case .heading: toggleHeading()
        }
    }

    /// Puts `style` on the selection, or takes it off when it is already there (the core's rule, `toggleStyle`).
    private func applyStyle(_ style: InlineStyle) {
        let sel = textView.selectedRange
        applyEdit(InkunoCore.toggleStyle(
            text: textView.textStorage.string,
            startUtf16: UInt64(sel.location),
            endUtf16: UInt64(NSMaxRange(sel)),
            style: style
        ))
    }

    /// Applies an edit the core computed, through `replace`, so it is one undo step. `keepSelection`: the caret stays
    /// where it is (a tap on a task box); else the edit's selection is set. An edit that changes nothing only moves the caret.
    private func applyEdit(_ edit: TextEdit, keepSelection: Bool = false) {
        let range = NSRange(location: Int(edit.startUtf16), length: Int(edit.endUtf16 - edit.startUtf16))
        let selection = keepSelection
            ? textView.selectedRange
            : NSRange(location: Int(edit.selectionStartUtf16), length: Int(edit.selectionEndUtf16 - edit.selectionStartUtf16))
        let current = (textView.textStorage.string as NSString).substring(with: range)
        guard current != edit.replacement else {
            textView.selectedRange = selection
            return
        }
        replace(range, with: edit.replacement, selection: selection, atCaret: !keepSelection)
    }

    // MARK: Block menu

    /// The lines the selection touches: the block the menu acts on. A caret alone is its own line.
    private func selectedLines() -> ClosedRange<Int> {
        let selection = textView.selectedRange
        let first = layouts.lineIndex(containing: selection.location)
        let end = selection.length > 0 ? NSMaxRange(selection) - 1 : selection.location
        let last = layouts.lineIndex(containing: max(selection.location, end))
        return first...max(first, last)
    }

    /// Comment: asks the host for the comment text of the block's line.
    func beginComment() {
        let index = selectedLines().lowerBound
        onComment?(index, lineText(index))
    }

    /// Writes the comment on line `index` as `passage<!-- comment @author time: said -->`, the passage being the
    /// line, the author the one in Settings and the time now (`CommentFormat.commented`).
    /// False (and nothing written) when the line cannot take a comment or `said` is empty.
    @discardableResult
    func commentLine(_ index: Int, said: String) -> Bool {
        guard layouts.indices.contains(index) else { return false }
        let line = layouts[index]
        let text = lineText(index)
        guard let commented = CommentFormat.commented(line: text, said: said) else { return false }
        replace(
            NSRange(location: line.startUTF16, length: text.utf16.count),
            with: commented,
            selection: NSRange(location: line.startUTF16 + commented.utf16.count, length: 0)
        )
        return true
    }

    /// Show Markdown: the block's markers show while the caret stays in it.
    func revealBlock() {
        let lines = selectedLines()
        revealedLines = Set(lines)
        style(Array(lines))
    }

    /// Copy: the block's text on the pasteboard, without its line break (the core's `selectedLinesText`).
    func copyBlock() {
        let sel = textView.selectedRange
        UIPasteboard.general.string = InkunoCore.selectedLinesText(
            text: textView.textStorage.string,
            startUtf16: UInt64(sel.location),
            endUtf16: UInt64(NSMaxRange(sel))
        )
    }

    /// Duplicate: a copy of the block goes right after it, and the caret moves to the copy.
    func duplicateBlock() {
        let sel = textView.selectedRange
        applyEdit(InkunoCore.duplicateLines(
            text: textView.textStorage.string,
            startUtf16: UInt64(sel.location),
            endUtf16: UInt64(NSMaxRange(sel))
        ))
    }

    /// Delete: the block goes, with its line break (or the one before it, for the last line of the note).
    func deleteBlock() {
        let sel = textView.selectedRange
        applyEdit(InkunoCore.deleteLines(
            text: textView.textStorage.string,
            startUtf16: UInt64(sel.location),
            endUtf16: UInt64(NSMaxRange(sel))
        ))
    }

    /// Keeps the pictures in the vault (`onAttach`) and writes `![name](address)` for each at the caret, each on a
    /// line of its own, as one undo step. A picture that cannot be kept is skipped and said so.
    func insertPictures(_ pictures: [DroppedPicture], named: [String?] = []) {
        guard isEditable, let onAttach else { return }
        var lines: [String] = []
        for (index, picture) in pictures.enumerated() {
            do {
                let saved = try onAttach(picture, index < named.count ? named[index] : nil)
                let label = saved.name.replacingOccurrences(of: "[", with: "").replacingOccurrences(of: "]", with: "")
                lines.append("![\(label)](\(saved.link))")
            } catch {
                onFlash?(error.localizedDescription)
            }
        }
        guard !lines.isEmpty else { return }
        let text = textView.textStorage.string as NSString
        let selection = textView.selectedRange
        let lead = selection.location > 0 && text.character(at: selection.location - 1) != 10 ? "\n" : ""
        let end = NSMaxRange(selection)
        let tail = end < text.length && text.character(at: end) != 10 ? "\n" : ""
        let inserted = lead + lines.joined(separator: "\n") + tail
        let caret = selection.location + (inserted as NSString).length
        replace(selection, with: inserted, selection: NSRange(location: caret, length: 0))
    }

    /// Pictures dropped on the note at `range`: each one's name is asked in turn, the name it would get filled in
    /// (`onOfferName`); a picture left out (Cancel) is not kept. The rest go in at `range` as one undo step.
    func dropPictures(_ pictures: [DroppedPicture], at range: NSRange) {
        guard isEditable, onAttach != nil, !pictures.isEmpty else { return }
        var named: [String?] = []
        var kept: [DroppedPicture] = []
        func next(_ index: Int) {
            guard index < pictures.count else {
                guard !kept.isEmpty, isEditable else { return }
                // The note may have changed while the names were asked: the place is kept within it.
                let length = (textView.textStorage.string as NSString).length
                let location = min(range.location, length)
                textView.selectedRange = NSRange(location: location, length: min(range.length, length - location))
                insertPictures(kept, named: named)
                return
            }
            let picture = pictures[index]
            guard let offered = onOfferName?(picture) else {
                kept.append(picture)
                named.append(nil)
                return next(index + 1)
            }
            askName(offered) { answer in
                if let answer {
                    kept.append(picture)
                    named.append(answer)
                }
                next(index + 1)
            }
        }
        next(0)
    }

    /// Asks for a dropped picture's name in an alert over the note, `offered` filled in and selected: Add keeps
    /// the name typed (blank keeps `offered`), Cancel leaves the picture out. With nothing to show the alert on,
    /// the offered name is kept.
    private func askName(_ offered: String, answer: @escaping (String?) -> Void) {
        if let onAskName { return onAskName(offered, answer) }
        guard var presenter = sequence(first: textView as UIResponder, next: { $0.next })
            .first(where: { $0 is UIViewController }) as? UIViewController
        else { return answer(offered) }
        while let shown = presenter.presentedViewController, !shown.isBeingDismissed { presenter = shown }
        let alert = UIAlertController(
            title: "Name the picture",
            message: nil,
            preferredStyle: .alert
        )
        alert.addTextField { field in
            field.text = offered
            field.placeholder = "File name"
            field.clearButtonMode = .whileEditing
            field.autocapitalizationType = .sentences
            field.returnKeyType = .done
            // The whole name selected, so typing replaces it.
            DispatchQueue.main.async { field.selectAll(nil) }
        }
        alert.addAction(UIAlertAction(title: "Cancel", style: .cancel) { _ in answer(nil) })
        let add = UIAlertAction(title: "Add", style: .default) { [weak alert] _ in
            let typed = alert?.textFields?.first?.text ?? ""
            answer(typed.trimmingCharacters(in: .whitespaces).isEmpty ? offered : typed)
        }
        alert.addAction(add)
        alert.preferredAction = add
        presenter.present(alert, animated: true)
    }

    /// Inserts a slash block at the caret line: into the line when it is empty, else on a new line after it.
    /// The core writes the Markdown and places the caret (`insertBlock`, by the block's id).
    func insertBlock(_ item: SlashItem) {
        enterEditing()
        applyEdit(InkunoCore.insertBlock(
            text: textView.textStorage.string,
            caretUtf16: UInt64(textView.selectedRange.location),
            blockId: item.blockId
        ))
        _ = textView.becomeFirstResponder()
    }

    /// Writes `markdown` (a link the backlink picker made) at the caret, in place of the selection, as one undo step.
    /// The caret goes after it, and the keyboard comes back.
    func insertLink(_ markdown: String) {
        guard isEditable, !markdown.isEmpty else { return }
        enterEditing()
        let length = (textView.textStorage.string as NSString).length
        let selection = textView.selectedRange
        // The note may have changed while the picker was up: the place is kept within it.
        let location = min(selection.location, length)
        let range = NSRange(location: location, length: min(selection.length, length - location))
        let caret = location + (markdown as NSString).length
        replace(range, with: markdown, selection: NSRange(location: caret, length: 0))
        _ = textView.becomeFirstResponder()
    }

    private func perform(_ action: EditorAccessoryAction) {
        let selection = textView.selectedRange
        switch action {
        case .slash:
            onSlash?()
        case .hash:
            replace(selection, with: "#")
        case .bullet:
            applyEdit(InkunoCore.turnLine(
                text: textView.textStorage.string,
                startUtf16: UInt64(selection.location),
                endUtf16: UInt64(NSMaxRange(selection)),
                turn: .bullet
            ))
        case .task:
            applyEdit(InkunoCore.turnLine(
                text: textView.textStorage.string,
                startUtf16: UInt64(selection.location),
                endUtf16: UInt64(NSMaxRange(selection)),
                turn: .task
            ))
        case .indent:
            indent(outdent: false)
        case .outdent:
            indent(outdent: true)
        case .undo:
            textView.undoManager?.undo()
            restyleAfterEdit()
            onTextChange?(textView.text)
        case .hideKeyboard:
            _ = textView.resignFirstResponder()
        }
    }

    /// The word after the `@` of the day run of `text` that holds `column`, when the core reads it as a day.
    private func dateWord(in text: String, column: Int) -> String? {
        let run = provider.styleRuns(line: text).first { run in
            run.bits & StyleBit.date != 0 && column >= run.startUTF16 && column < run.startUTF16 + run.lenUTF16
        }
        guard let run else { return nil }
        return text.substring(startUTF16: run.startUTF16 + 1, lengthUTF16: run.lenUTF16 - 1)
    }

    /// Opens the link, the day or the comment under `offset` on the non-live line `index`. False when none is there.
    private func openMarkup(at offset: Int, line index: Int) -> Bool {
        guard !layouts[index].inCodeBlock else { return false }
        let text = lineText(index)
        let column = offset - layouts[index].startUTF16
        if let link = InkunoCore.linkAt(line: text, colUtf16: UInt64(max(0, column))) {
            switch link.kind {
            case .url:
                if let url = URL(string: link.target) {
                    UIApplication.shared.open(url)
                }
            case .heading:
                if let at = InkunoCore.linkPosition(text: textView.textStorage.string, anchor: .heading(title: link.target)) {
                    reveal(line: layouts.lineIndex(containing: Int(at)))
                }
            case .footnote:
                return false
            case .wiki, .note, .tag:
                let markup = text.substring(startUTF16: Int(link.startUtf16), lengthUTF16: Int(link.lenUtf16))
                onOpenLink?(link, markup)
            }
            return true
        }
        if let word = dateWord(in: text, column: column) {
            onOpenDate?(word)
            return true
        }
        guard let passage = commentPassages.first(where: { comment in
            offset >= comment.range.location && offset < NSMaxRange(comment.range)
        }) else { return false }
        onOpenComment?(passage.comment)
        return true
    }

    /// Copies the body of the code block whose copy button is under `point`, at the top right of the block: on the
    /// line that holds it (`CodeBlockMark.holdsCopyButton`). The 44 pt tap area reaches past that line, so the
    /// button is found from the block under the point. False when the point is not on such a button.
    private func copyCodeBlock(at point: CGPoint) -> Bool {
        let inset = textView.textContainerInset
        let inContainer = CGPoint(x: point.x - inset.left, y: point.y - inset.top)
        guard let manager = textView.textLayoutManager, let content = manager.textContentManager,
              let under = manager.textLayoutFragment(for: inContainer),
              let start = under.textElement?.elementRange?.location else { return false }
        let index = layouts.lineIndex(containing: content.offset(from: content.documentRange.location, to: start))
        guard let block = layouts.codeBlock(containing: index) else { return false }
        let storage = textView.textStorage
        let holder = block.first { line in
            let at = layouts[line].startUTF16
            return at < storage.length && (storage.attribute(.inkCodeBlock, at: at, effectiveRange: nil) as? CodeBlockMark)?.holdsCopyButton == true
        }
        guard let holder,
              let location = content.location(content.documentRange.location, offsetBy: layouts[holder].startUTF16),
              let fragment = manager.textLayoutFragment(for: location),
              let line = fragment.textLineFragments.first else { return false }
        let frame = fragment.layoutFragmentFrame
        let button = MarkdownLayoutFragment.copyButtonHitFrame(for: MarkdownLayoutFragment.copyButtonFrame(
            top: frame.minY + line.typographicBounds.minY, lineHeight: line.typographicBounds.height,
            containerRight: textView.textContainer.size.width
        ))
        guard button.contains(inContainer) else { return false }
        UIPasteboard.general.string = InkunoCore.codeBlockBody(text: textView.textStorage.string, line: UInt64(block.lowerBound)) ?? ""
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        return true
    }

    /// A tap on a link, a tag or a day opens it (`openMarkup`) when the line is not live and no text is
    /// selected. A tap on the box of a task line that is not live toggles it: `[ ]` to `[x]` and back. A tap on
    /// a code block's copy button copies its body.
    @objc private func handleTap(_ recognizer: UITapGestureRecognizer) {
        guard textView.markedTextRange == nil else { return }
        let point = recognizer.location(in: textView)
        // A tap on a figure belongs to the figure (reveal its source, open it fullscreen).
        if figureViewHit(at: point) { return }
        if copyCodeBlock(at: point) { return }
        // A tap on the empty area below the last line while reading starts writing at the end: the common
        // way to begin. A cheap content-height check (`point` is in content coordinates): no layout needed.
        if reading, Self.isBelowLastLine(pointY: point.y, contentHeight: textView.contentSize.height,
                                          bottomInset: textView.textContainerInset.bottom) {
            beginEditing(at: (textView.text as NSString).length)
            return
        }
        guard let position = textView.closestPosition(to: point) else { return }
        let offset = textView.offset(from: textView.beginningOfDocument, to: position)
        let index = layouts.lineIndex(containing: offset)
        let line = layouts[index]
        let isLive = showMarkers && index == touchCaretLine
        if !isLive, textView.selectedRange.length == 0, openMarkup(at: offset, line: index) {
            return
        }
        guard case .task = line.kind else { return }
        guard !isLive else { return }

        guard let box = InkunoCore.taskBox(line: lineText(index)) else { return }
        let glyph = line.startUTF16 + Int(box.glyphUtf16)
        guard offset == glyph || offset == glyph + 1 else { return }
        toggleTask(line: line.startUTF16)
    }

    /// Ticks or clears the box of the task line that starts at `start`, with no caret and no keyboard. A repeating
    /// task (`every Friday`) moves its due date to the next day and stays open; another flips its box.
    func toggleTask(line start: Int) {
        if let edit = InkunoCore.completeTask(
            text: textView.textStorage.string,
            lineStartUtf16: UInt64(start),
            todayIso: DayISO.of(.now)
        ) {
            // A tap on a box edits even while reading: the text view is editable for this edit alone, so the
            // box flips without a caret and without the keyboard.
            textView.isEditable = true
            // Restore through applyEditability, so isSelectable returns too: while reading the tap edit
            // must leave the view neither editable nor selectable, with no caret and no keyboard.
            defer { applyEditability() }
            applyEdit(edit, keepSelection: true)
        }
    }

    /// The first line of the table block under `point` in the text view, when the point is on a table row.
    private func tableStart(at point: CGPoint) -> Int? {
        guard let position = textView.closestPosition(to: point) else { return nil }
        let index = layouts.lineIndex(containing: textView.offset(from: textView.beginningOfDocument, to: position))
        guard layouts[index].content == .table else { return nil }
        return layouts.tableBlock(containing: index).lowerBound
    }

    /// The width of the table block at `start`, and the width its box shows in the text container (as
    /// `MarkdownLayoutFragment` draws it).
    private func tableWidths(_ start: Int) -> (table: CGFloat, visible: CGFloat)? {
        let storage = textView.textStorage
        for index in layouts.tableBlock(containing: start) {
            let at = layouts[index].startUTF16
            guard at < storage.length,
                  let mark = storage.attribute(.inkTableRow, at: at, effectiveRange: nil) as? TableRowMark
            else { continue }
            // The box is the container less the quote's inset, as `tableScroll` reads it: a table in a quote scrolls to its end.
            let fit = textView.textContainer.size.width - 1 - mark.inset
            return (mark.width, fit > 0 ? min(mark.width, fit) : mark.width)
        }
        return nil
    }

    /// Moves the table the pan began on by the drag, kept within its box, and restyles its lines with the new offset.
    @objc private func handleTablePan(_ recognizer: UIPanGestureRecognizer) {
        if recognizer.state == .began {
            scrollingTable = tableStart(at: recognizer.location(in: textView))
        }
        guard recognizer.state == .began || recognizer.state == .changed else {
            scrollingTable = nil
            return
        }
        guard let start = scrollingTable, let widths = tableWidths(start) else { return }
        let dragged = recognizer.translation(in: textView).x
        recognizer.setTranslation(.zero, in: textView)
        let scrollable = max(0, widths.table - widths.visible)
        tableOffsets[start] = min(max(0, (tableOffsets[start] ?? 0) - dragged), scrollable)
        // Restyling the table's lines sets their new offset, and the text view redraws the fragments that show it.
        let block = layouts.tableBlock(containing: start)
        keepingFigureRows = true
        defer { keepingFigureRows = false }
        style(Array(block))
        // The restyle invalidates the table's layout and the estimated frames of the lines after it: every line down to
        // the bottom of the screen is laid out again before the formulas are placed, so the formulas of this table and of
        // the blocks below it stay in their rows and do not read frames from before the scroll.
        var last = block.upperBound
        if let bottom = textView.closestPosition(to: CGPoint(x: 0, y: textView.bounds.maxY)) {
            let offset = textView.offset(from: textView.beginningOfDocument, to: bottom)
            last = max(last, min(layouts.lineIndex(containing: offset), layouts.count - 1))
        }
        ensureLayout(lines: block.lowerBound...last)
        syncFigureViews()
        textView.setNeedsDisplay()
    }
}

extension MarkdownEditorController: UIGestureRecognizerDelegate {
    /// Records the caret line as a touch begins, before the text view moves the caret for it.
    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        // While reading there is no live line for a tap to keep (`handleTap`'s isLive): -1 matches nothing.
        touchCaretLine = liveCaretLine ?? -1
        return true
    }

    /// The table pan begins only when it moves mostly sideways and starts on a table row. Its direction is the
    /// translation once it has moved; the velocity is used only while the translation is still zero.
    /// The reading long press begins only while reading: editing keeps the system's selection long press.
    func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        if gestureRecognizer === readingPress {
            return reading
        }
        guard let pan = tablePan, gestureRecognizer === pan else { return true }
        var motion = pan.translation(in: textView)
        if motion == .zero {
            motion = pan.velocity(in: textView)
        }
        guard abs(motion.x) > abs(motion.y) else { return false }
        return tableStart(at: pan.location(in: textView)) != nil
    }

    /// The table pan does not recognise together with any other gesture: the text view's scroll pan waits for it to fail
    /// (`require(toFail:)`), so a vertical drag scrolls the note and a sideways drag on a table scrolls the table alone.
    /// The tap needs no overlap with a pan, so nothing is allowed to recognise with the table pan.
    /// The reading long press yields to scrolling: a hold that turns into a drag scrolls the note.
    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer,
                           shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        if gestureRecognizer === readingPress || other === readingPress {
            return gestureRecognizer is UIPanGestureRecognizer || other is UIPanGestureRecognizer
        }
        return false
    }
}

extension MarkdownEditorController: UITextDropDelegate {
    /// A drop that holds pictures is the controller's (`dropPictures`); any other drop is the text view's own.
    func textDroppableView(_ textDroppableView: UIView & UITextDroppable,
                           proposalForDrop drop: UITextDropRequest) -> UITextDropProposal {
        guard isEditable, onAttach != nil,
              drop.dropSession.hasItemsConforming(toTypeIdentifiers: [UTType.image.identifier])
        else { return drop.suggestedProposal }
        let proposal = UITextDropProposal(operation: .copy)
        proposal.dropAction = .insert
        proposal.dropPerformer = .delegate
        return proposal
    }

    func textDroppableView(_ textDroppableView: UIView & UITextDroppable, willPerformDrop drop: UITextDropRequest) {
        guard isEditable, onAttach != nil else { return }
        let providers = drop.dropSession.items.map(\.itemProvider)
            .filter { DroppedPicture.imageType(of: $0) != nil }
        guard !providers.isEmpty else { return }
        let at = textView.offset(from: textView.beginningOfDocument, to: drop.dropPosition)
        let range = NSRange(location: max(0, at), length: 0)
        DroppedPicture.load(providers) { [weak self] pictures in self?.dropPictures(pictures, at: range) }
    }
}

extension MarkdownEditorController: UITextViewDelegate {
    func textViewDidChange(_ textView: UITextView) {
        scrollsUntil = .distantPast
        restyleAfterEdit()
        onTextChange?(textView.text)
    }

    func textViewDidChangeSelection(_ textView: UITextView) {
        selectionChanged()
    }

    func textViewDidBeginEditing(_ textView: UITextView) {
        onEditingChanged?(true)
    }

    func textViewDidEndEditing(_ textView: UITextView) {
        // The keyboard is gone: the note reads again, unless it never opens to read.
        if readsFirst {
            let anchor = captureScrollAnchor(at: styledCaret)
            reading = true
            applyEditability()
            touchCaretLine = -1
            if textView.textStorage.string == styledText as String, textView.markedTextRange == nil {
                // As read: no live line, so its markers hide and a figure draws again, and the figure Done pill goes
                // with the caret leaving the figure (`refreshFigureLayout`). Only the caret's lines change: a restyle
                // of the whole note would lay it all out again, and the page would jump.
                style(liveLines(around: styledCaret) + revealedLines.sorted())
            } else {
                restyleAll()
            }
            restoreScrollAnchor(anchor)
        }
        onEditingChanged?(false)
    }

    func scrollViewShouldScrollToTop(_ scrollView: UIScrollView) -> Bool {
        letPageScroll()
        return true
    }

    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        fingerScrolled = true
    }

    func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate decelerate: Bool) {
        if !decelerate { fingerScrolled = false }
    }

    func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) {
        // A second flick can start before the first glide's end is told.
        if !scrollView.isDragging { fingerScrolled = false }
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        // The user is scrolling: the reveal lets go, so no later restyle pulls the note back to its line.
        if isUserScrolling { (pendingRevealLine, heldAnchor) = (nil, nil) }
        // UIKit animates a scroll of its own to the caret after a key, to where it guessed the caret (past the end of the
        // note for a new last line): undone in the same frame while the page is held.
        placeHeldPage(settling: false)
        onScroll?(scrollView.contentOffset.y)
    }

    /// The edit menu of a selection: the system's actions, then the block actions (Comment, Show
    /// Markdown, Copy, Duplicate, and Delete last, destructive). A table block says Edit as Markdown: the same
    /// reveal, since a table is drawn as a grid until its markup shows.
    /// The long-press that selects a block's text opens this menu, so the block menu needs no gesture of its own:
    /// a UIContextMenuInteraction on the text view would compete with the system's selection long-press.
    func textView(_ textView: UITextView, editMenuForTextIn range: NSRange, suggestedActions: [UIMenuElement]) -> UIMenu? {
        let isTable = layouts[layouts.lineIndex(containing: textView.selectedRange.location)].content == .table
        var items: [UIMenuElement] = [
            UIAction(title: "Comment", image: UIImage(systemName: "text.bubble")) { [weak self] _ in
                self?.beginComment()
            },
            UIAction(
                title: isTable ? "Edit as Markdown" : "Show Markdown",
                image: UIImage(systemName: "chevron.left.forwardslash.chevron.right")
            ) { [weak self] _ in
                self?.revealBlock()
            },
        ]
        // A rendered figure's long-press menu holds Copy image and View full screen.
        if let figure = renderedFigure(at: textView.selectedRange.location) {
            items.append(UIAction(title: "Copy image", image: UIImage(systemName: "doc.on.doc")) { [weak self] _ in
                self?.copyFigure(figure)
            })
            items.append(UIAction(title: "View full screen", image: UIImage(systemName: "arrow.up.left.and.arrow.down.right")) { [weak self] _ in
                self?.openFigure(figure)
            })
        }
        items.append(UIAction(title: "Copy", image: UIImage(systemName: "doc.on.doc")) { [weak self] _ in
            self?.copyBlock()
        })
        items.append(UIAction(title: "Duplicate", image: UIImage(systemName: "plus.square.on.square")) { [weak self] _ in
            self?.duplicateBlock()
        })
        let block = UIMenu(options: .displayInline, children: items)
        let delete = UIMenu(options: .displayInline, children: [
            UIAction(title: "Delete", image: UIImage(systemName: "trash"), attributes: .destructive) { [weak self] _ in
                self?.deleteBlock()
            },
        ])
        return UIMenu(children: suggestedActions + [block, delete])
    }
}

private extension String {
    /// The UTF-16 slice `[startUTF16, startUTF16 + lengthUTF16)`.
    func substring(startUTF16: Int, lengthUTF16: Int) -> String {
        (self as NSString).substring(with: NSRange(location: startUTF16, length: lengthUTF16))
    }
}
