import InkunoCore
import SwiftUI
import UIKit

/// Styles the lines of a Markdown text storage for the live editor. A pure pass over attributes, so the
/// tests read them without a view. The editor passes only the lines an edit touched and the caret lines.
///
/// Markers are the syntax characters of `StyleBit.marker` and the block markers of the layout. Off the
/// caret line, or with the setting off, they are hidden: 0.01 pt font, clear colour, no background. On the
/// caret line they show in `faint`. A bullet or task marker keeps its first character, clear, with a kern for
/// its slot; `MarkdownLayoutFragment` draws the disc or the box there, so the stored text does not change.
/// A table block off the caret is drawn as a grid (`styleTable`). A callout's quote lines get a box and a bar
/// (`styleCallout`), and its `[!TYPE]` marker shows as a label off the caret line. A fenced code block is drawn as a
/// box over the text width; its fences show while the caret is anywhere in the block.
public struct MarkdownStyler {
    /// Font size of a hidden marker. Zero would collapse the glyph and confuse the caret.
    public static let hiddenFontSize: CGFloat = 0.01
    /// Line height of a line hidden off the caret whole (a setext underline): a point, so the line keeps a row.
    public static let hiddenLineHeight: CGFloat = 1
    /// The body line height for a body of `size` points: 27 on the reference 16 (`InkType.bodyLine`), scaled. Absolute,
    /// not a multiple of the font, so a line is as tall here as on the desktop (the v2.3 type scale).
    public static func bodyLineHeight(size: CGFloat) -> CGFloat {
        size * InkType.bodyLine / InkType.bodyPoints
    }
    /// The space between a table's border and its text, on each side: the prototype's cell padding.
    public static let tablePadding: CGFloat = 10
    /// The space above and below a table row's text, added to its line height: a row is a padded band, not a bare line.
    public static let tableRowPadding: CGFloat = 6
    /// The height of a collapsed table line (the delimiter row `| --- |`): a sliver, so the grid has no blank row.
    public static let collapsedLineHeight: CGFloat = 0.01

    public let provider: MarkdownLayoutProvider
    /// Note text size in points: the Settings size (14 to 18, 17 by default) scaled for Dynamic Type by the editor
    /// (`InkType.scaledSize`). Headings, code, tables, line spacing and the callout label all derive from it.
    public let textSize: CGFloat
    /// The Settings toggle "Show Markdown on the live line".
    public let showMarkersOnCaretLine: Bool
    /// Resolves the dynamic colours for the current appearance.
    public let traits: UITraitCollection
    /// The passages of the note's comments, washed in `InkColor.commentWash` on every line they cover.
    public var washes: [NSRange] = []
    /// The horizontal offset of each table block that is scrolled, keyed by the block's first line (`MarkdownEditorController`).
    public var tableOffsets: [Int: CGFloat] = [:]
    /// The figures the editor draws instead of their source: hidden off the caret, shown as Preview on it.
    /// `MarkdownEditorController` rebuilds it on every styling pass from the render cache.
    public var figureLayout: FigureLayout = FigureLayout(placed: [], spacing: [:], inlineWidths: [:], entries: [:])
    /// The embedded pictures the editor draws instead of their source: the source hides off the caret
    /// line, and the line reserves the picture's room. Rebuilt on every styling pass like the figures.
    public var imageLayout: ImageLayout = ImageLayout(placed: [], spacing: [:])

    /// Restyles `lines` (indices into `layouts`) of `storage`, whose string must be the text `layouts` describe.
    /// `caretLine` is the line that holds the caret, if any. `revealedLines` show their markers whatever the
    /// setting (the block menu's Show Markdown).
    public func style(_ storage: NSMutableAttributedString, layouts: [LineLayout], lines: [Int], caretLine: Int?,
               revealedLines: Set<Int> = []) {
        let text = NSString(string: storage.string)
        storage.beginEditing()
        var done: Set<Int> = []
        let caretBlock = caretLine.flatMap { layouts.codeBlock(containing: $0) }
        for index in lines where layouts.indices.contains(index) && !done.contains(index) {
            if layouts[index].content == .table {
                // A table is styled as a whole: its columns are padded to the widest cell of each column. A table in a
                // quote or an alert takes its callout the same way as the quote's other lines.
                let block = layouts.tableBlock(containing: index)
                done.formUnion(block)
                let live = Self.tableIsLive(block, caretLine: caretLine, revealedLines: revealedLines,
                                            showMarkersOnCaretLine: showMarkersOnCaretLine)
                for line in block {
                    styleLine(layouts[line], text: text, storage: storage, live: live, callout: callout(of: layouts[line]))
                }
                if !live {
                    // The formulas hide before `styleTable` measures the cells, so each column fits its formula.
                    styleTableFormulas(block, storage: storage)
                    styleTable(block, layouts: layouts, text: text, storage: storage)
                }
            } else {
                // The fences of a code block show while the caret is anywhere in it, as the caret line's markers do.
                let block = layouts[index].codeBlock
                let fenceLive = showMarkersOnCaretLine && layouts[index].content == .fence && block != nil && block == caretBlock
                let live = revealedLines.contains(index) || (index == caretLine && showMarkersOnCaretLine) || fenceLive
                // A figure block off the caret shows its figure, not its source: the source hides and the last
                // line reserves the figure's room. On the caret the source shows and the figure previews below it.
                // The layout decides liveness (`FigureLayout.isLive`), so the source hides exactly when the layout drew the figure.
                if let placed = figureLayout.placed.first(where: { $0.figure.kind != .mathInline && $0.figure.lines.contains(index) }),
                   !placed.live {
                    styleHiddenFigureBlock(placed.figure, index: index, layouts: layouts, text: text, storage: storage)
                    done.insert(index)
                    continue
                }
                let calloutLine = callout(of: layouts[index])
                let codeMark = block.map { block in
                    CodeBlockMark(isFirst: block.lowerBound == index, isLast: block.upperBound == index,
                                  holdsCopyButton: index == copyButtonLine(of: block, layouts: layouts, caretLine: caretLine,
                                                                           revealedLines: revealedLines),
                                  inset: Self.quoteInset(of: layouts[index]))
                }
                styleLine(layouts[index], text: text, storage: storage, live: live, callout: calloutLine, codeBlock: codeMark)
                styleInlineFigure(at: index, layouts: layouts, text: text, storage: storage)
                if let first = figureLayout.placed.map(\.figure).first(where: { $0.kind != .mathInline && $0.lines.upperBound == index }),
                   let room = figureLayout.spacing[first.lines.lowerBound] {
                    reserveFigureRoom(room, line: layouts[index], text: text, storage: storage)
                }
                // A live inline formula previews below its line: the line reserves the preview's room, as a block's last line does.
                if figureLayout.placed.contains(where: { $0.live && $0.figure.kind == .mathInline && $0.figure.lines.lowerBound == index }),
                   let room = figureLayout.spacing[index] {
                    reserveFigureRoom(room, line: layouts[index], text: text, storage: storage)
                }
                styleEmbeddedImages(at: index, layouts: layouts, text: text, storage: storage, caretLine: caretLine,
                                      revealedLines: revealedLines)
                done.insert(index)
            }
        }
        // The gaps come last: a line's gap depends on the line before it, which an edit or a caret move can change, so
        // the next line takes its gap again with the touched ones.
        let rhythm = RhythmContext(layouts: layouts, text: text, caretLine: caretLine, revealedLines: revealedLines,
                                   scale: textSize / InkType.bodyPoints,
                                   figureLines: Set(figureLayout.placed.filter { $0.figure.kind != .mathInline }
                                       .flatMap { Array($0.figure.lines) }),
                                   imageLines: Set(imageLayout.placed.map { $0.image.line }))
        for index in Set(lines.flatMap { [$0, $0 + 1] }).sorted() where layouts.indices.contains(index) {
            applyRhythm(index, context: rhythm, storage: storage)
        }
        storage.endEditing()
    }

    /// Whether the fence line `index` shows its text: the caret is in its block (with the setting on), or the line is revealed.
    private func fenceShows(_ index: Int, block: ClosedRange<Int>, caretLine: Int?, revealedLines: Set<Int>) -> Bool {
        revealedLines.contains(index) || (showMarkersOnCaretLine && caretLine.map { block.contains($0) } == true)
    }

    /// The line of `block` that holds its copy button: the opening fence while it shows, or when the block holds no
    /// code line; otherwise the first code line, so the hidden fence stays a thin band and adds no blank line.
    public func copyButtonLine(of block: ClosedRange<Int>, layouts: [LineLayout], caretLine: Int?, revealedLines: Set<Int>) -> Int {
        let first = block.lowerBound
        guard block.upperBound > first + 1,
              !fenceShows(first, block: block, caretLine: caretLine, revealedLines: revealedLines) else { return first }
        return first + 1
    }

    // MARK: One line

    /// A callout's line as the styler draws it: its mark, and on the opening line its marker and label.
    private struct CalloutLine {
        public let mark: CalloutMark
        /// The `[!TYPE]` marker, relative to the line start. Nil on the quote lines after the opener.
        public let marker: Range<Int>?
        /// The label that replaces the marker off the caret line (`MarkdownLayoutFragment` draws it).
        public let label: NSAttributedString?
    }

    /// The callout `line` belongs to, as the layout gives it: its mark, and on the opening line its marker and label.
    private func callout(of line: LineLayout) -> CalloutLine? {
        guard let kind = line.callout else { return nil }
        guard let marker = line.calloutMarker else {
            return CalloutLine(mark: CalloutMark(kind: kind), marker: nil, label: nil)
        }
        let label = NSAttributedString(string: kind.capitalized, attributes: [
            .font: InkFont.ui(.text, size: textSize * 0.95, weight: .semibold),
            .foregroundColor: color(CalloutMark.color(for: kind)),
        ])
        return CalloutLine(mark: CalloutMark(kind: kind), marker: marker, label: label)
    }

    private func styleLine(_ line: LineLayout, text: NSString, storage: NSMutableAttributedString, live: Bool,
                           callout: CalloutLine? = nil, codeBlock: CodeBlockMark? = nil) {
        let lineRange = NSRange(location: line.startUTF16, length: line.lenUTF16)
        guard NSMaxRange(lineRange) <= text.length else { return }
        storage.setAttributes(baseAttributes(for: line, callout: callout?.mark), range: lineRange)
        // A plain quote line carries the mark of its bar, which `MarkdownLayoutFragment` draws at the left edge.
        if line.kind == .quote, callout == nil {
            storage.addAttribute(.inkQuote, value: NSNumber(value: true), range: lineRange)
        }
        // The underline of a setext heading is all markup: off the caret its line takes no room, as the desktop's does.
        if line.kind == .setext, !live,
           let base = storage.attribute(.paragraphStyle, at: lineRange.location, effectiveRange: nil) as? NSParagraphStyle,
           let paragraph = base.mutableCopy() as? NSMutableParagraphStyle {
            paragraph.lineHeightMultiple = 0
            paragraph.minimumLineHeight = Self.hiddenLineHeight
            paragraph.maximumLineHeight = Self.hiddenLineHeight
            storage.addAttribute(.paragraphStyle, value: paragraph, range: lineRange)
        }
        // The block's fill is drawn by `MarkdownLayoutFragment` over the whole width, so the lines carry only its mark.
        if let codeBlock {
            storage.addAttribute(.inkCodeBlock, value: codeBlock, range: lineRange)
            // A hidden fence is a thin band of fill (`fencePadding`), so the block's text starts and ends close to its
            // rounded edges. A hidden opening fence that holds the copy button (an empty block) keeps the button's
            // height instead, inset included, so the button draws in full.
            if line.content == .fence, !live,
               let base = storage.attribute(.paragraphStyle, at: lineRange.location, effectiveRange: nil) as? NSParagraphStyle,
               let paragraph = base.mutableCopy() as? NSMutableParagraphStyle {
                let height = codeBlock.holdsCopyButton
                    ? MarkdownLayoutFragment.copyButtonSize + 2 * MarkdownLayoutFragment.copyButtonInset
                    : MarkdownLayoutFragment.fencePadding
                paragraph.lineHeightMultiple = 0
                paragraph.minimumLineHeight = height
                paragraph.maximumLineHeight = height
                storage.addAttribute(.paragraphStyle, value: paragraph, range: lineRange)
            }
        }
        // The wash goes under the runs: a tag or a code span keeps its own background over it. A line that holds a
        // comment's passage carries `.inkComment`, and `MarkdownLayoutFragment` marks it with a dot at the right edge.
        for wash in washes {
            let range = NSIntersectionRange(wash, lineRange)
            if range.length > 0 {
                storage.addAttribute(.backgroundColor, value: color(InkColor.commentWash), range: range)
                storage.addAttribute(.inkComment, value: NSNumber(value: true), range: lineRange)
            }
        }

        var length = line.lenUTF16
        if length > 0, text.character(at: NSMaxRange(lineRange) - 1) == 10 {
            length -= 1
        }
        guard length > 0 else { return }
        let lineText = text.substring(with: NSRange(location: line.startUTF16, length: length))

        // A code line takes the core's colouring only; a fence line and the rest of a block take nothing. A quoted code
        // line is coloured after its markers, so its runs move past them.
        let runs: [StyleRun]
        if line.content == .code {
            let prefix = min(line.quotePrefixUTF16, length)
            let code = (lineText as NSString).substring(from: prefix)
            runs = provider.codeStyleRuns(line: code, lang: line.codeLang).map { run in
                StyleRun(startUTF16: run.startUTF16 + prefix, lenUTF16: run.lenUTF16, bits: run.bits)
            }
        } else if line.inCodeBlock {
            runs = []
        } else {
            runs = provider.styleRuns(line: lineText)
        }

        var bits = [UInt32](repeating: 0, count: length)
        for run in runs {
            let low = max(0, run.startUTF16)
            let high = min(length, run.startUTF16 + run.lenUTF16)
            guard low < high else { continue }
            for index in low..<high {
                bits[index] |= run.bits
            }
        }

        // The block marker hidden off the live line (the core's `hiddenMarker`), within the line's text.
        let block = line.hiddenMarker.clamped(to: 0..<length)
        let isListMarker = block.lowerBound < block.upperBound && isListKind(line.kind)
        let glyph = isListMarker ? block.lowerBound : -1
        if case .task(checked: true) = line.kind {
            for index in block.upperBound..<length {
                bits[index] |= StyleBit.strike
            }
        }

        var index = 0
        while index < length {
            let isBlock = block.contains(index)
            if index == glyph && !live {
                let range = NSRange(location: line.startUTF16 + index, length: 1)
                let character = (lineText as NSString).substring(with: NSRange(location: index, length: 1))
                storage.addAttributes(glyphAttributes(for: line, character: character), range: range)
                index += 1
                continue
            }
            var end = index + 1
            while end < length, end != glyph, block.contains(end) == isBlock, bits[end] == bits[index] {
                end += 1
            }
            let attributes = self.attributes(bits: bits[index], isBlockMarker: isBlock, line: line, live: live,
                                             callout: callout != nil)
            storage.addAttributes(attributes, range: NSRange(location: line.startUTF16 + index, length: end - index))
            index = end
        }
        if let callout {
            styleCallout(callout, line: line, storage: storage, live: live)
        }
    }

    /// The marks of a callout line: the text starts past the bar, and the `[!TYPE]` marker of the opening line is
    /// hidden off the caret line, its first character taking the label's width as a kern (`MarkdownLayoutFragment`
    /// draws the label there). On the caret line the marker shows faint, as the other syntax does.
    private func styleCallout(_ callout: CalloutLine, line: LineLayout, storage: NSMutableAttributedString, live: Bool) {
        // The block marker's last character takes the padding as its kern, so the text starts past the bar. A code or
        // table line takes its indent from its paragraph style instead (`contentInset`).
        if line.markerLenUTF16 > 0, !Self.holdsBlock(line) {
            storage.addAttribute(.kern, value: CalloutMark.padding,
                                 range: NSRange(location: line.startUTF16 + line.markerLenUTF16 - 1, length: 1))
        }
        guard let marker = callout.marker, !marker.isEmpty else { return }
        let range = NSRange(location: line.startUTF16 + marker.lowerBound, length: marker.count)
        if live {
            storage.addAttribute(.foregroundColor, value: color(InkColor.faint), range: range)
            return
        }
        storage.addAttributes([.font: UIFont.systemFont(ofSize: Self.hiddenFontSize), .foregroundColor: UIColor.clear], range: range)
        if let label = callout.label {
            storage.addAttributes([.inkCalloutLabel: label, .kern: label.size().width],
                                  range: NSRange(location: range.location, length: 1))
        }
    }

    /// Whether a line holds a code or table block's content (a fence, a code line, a table row): its text is indented by
    /// `contentInset`, the same off a quote and in one.
    private static func holdsBlock(_ line: LineLayout) -> Bool {
        switch line.content {
        case .fence, .code, .table: return true
        default: return false
        }
    }

    /// The inset of a quoted line's content past the quote's left edge: the callout's padding on an alert's line, the
    /// quote's padding on a plain quote line, 0 off a quote. A code block or table the quote holds is drawn from it.
    public static func quoteInset(of line: LineLayout) -> CGFloat {
        guard line.quotePrefixUTF16 > 0 else { return 0 }
        return line.callout != nil ? CalloutMark.padding : MarkdownLayoutFragment.quotePadding
    }

    /// The left inset of a line's text: its quote's inset (`quoteInset`), then the block's own padding (`codePadding` of a
    /// code line, `tablePadding` of a table row). The same on a top-level block as in a quote.
    public static func contentInset(of line: LineLayout) -> CGFloat {
        switch line.content {
        case .fence, .code: return quoteInset(of: line) + MarkdownLayoutFragment.codePadding
        case .table: return quoteInset(of: line) + tablePadding
        default: return quoteInset(of: line)
        }
    }

    private func isListKind(_ kind: LineKind) -> Bool {
        switch kind {
        case .bullet, .task: return true
        default: return false
        }
    }

    // MARK: Vertical rhythm

    /// What the vertical rhythm of a pass reads: the lines, their text, the caret and the figures' and pictures' lines.
    private struct RhythmContext {
        public let layouts: [LineLayout]
        public let text: NSString
        public let caretLine: Int?
        public let revealedLines: Set<Int>
        /// The note's text size over the desktop's body size (`InkType.bodyPoints`).
        public let scale: CGFloat
        /// The lines of display figures. A block formula takes no gap, as on the desktop.
        public let figureLines: Set<Int>
        /// The lines of embedded pictures, which take no gap either.
        public let imageLines: Set<Int>
    }

    /// Sets a line's space above, and for a collapsed blank line its height, from the lines around it, as the desktop
    /// lays them out (`crates/inkuno/src/views/editor/layout.rs`): a body block (paragraph, list item, task, quote)
    /// takes the block gap above it, a heading its title room, the line after a table the table gap, and a blank
    /// line between blocks is only the block gap. The paragraph keeps its other attributes (a figure's room after
    /// its line, a code fill).
    private func applyRhythm(_ index: Int, context: RhythmContext, storage: NSMutableAttributedString) {
        let line = context.layouts[index]
        guard line.lenUTF16 > 0, line.startUTF16 < storage.length else { return }
        let range = NSRange(location: line.startUTF16, length: min(line.lenUTF16, storage.length - line.startUTF16))
        var before: CGFloat = 0
        var height: CGFloat?
        if isCollapsedBlank(index, context: context) {
            height = InkType.blockGap * context.scale
        } else if index > 0 && !context.figureLines.contains(index) && !context.imageLines.contains(index) {
            before = spacingBefore(index, context: context)
        }
        let paragraph = (storage.attribute(.paragraphStyle, at: range.location, effectiveRange: nil) as? NSParagraphStyle)?
            .mutableCopy() as? NSMutableParagraphStyle ?? NSMutableParagraphStyle()
        paragraph.paragraphSpacingBefore = before
        // A grid row keeps the padding above its text that `styleTable` gave it, on top of the rhythm's gap; the
        // collapsed delimiter row takes none, and a live table (its rows raw, no grid) carries no `TableRowMark`.
        if height == nil, line.content == .table, paragraph.maximumLineHeight != Self.collapsedLineHeight,
           storage.attribute(.inkTableRow, at: range.location, effectiveRange: nil) != nil {
            paragraph.paragraphSpacingBefore = before + Self.tableRowPadding
        }
        if let height {
            paragraph.lineHeightMultiple = 0
            paragraph.minimumLineHeight = height
            paragraph.maximumLineHeight = height
        }
        storage.addAttribute(.paragraphStyle, value: paragraph, range: range)
    }

    /// The space above line `index` (`index > 0`), from the lines before it. See `applyRhythm`.
    private func spacingBefore(_ index: Int, context: RhythmContext) -> CGFloat {
        let line = context.layouts[index]
        let previous = context.layouts[index - 1]
        let gap = InkType.blockGap * context.scale
        if line.headingLevel > 0 {
            let room = InkType.headingRoom[min(line.headingLevel, 6) - 1] * context.scale
            // A blank line before the title gives its gap, so the title takes the room less that gap.
            return isCollapsedBlank(index - 1, context: context) ? max(0, room - gap) : room
        }
        switch line.content {
        case .para, .bullet, .ordered, .task, .quote: break
        default: return 0
        }
        // The line after a table takes the table gap, or its own block gap when that is larger.
        if previous.content == .table { return max(InkType.tableGap, gap) }
        // A blank line that is not collapsed keeps its own room. A block after a collapsed line takes the gap it gives.
        if isBlank(index, context: context) || isCollapsedBlank(index - 1, context: context) { return 0 }
        // A callout's body follows its label, and so does a quote under it: no gap between them.
        if line.kind == .quote && line.calloutMarker == nil && previous.callout != nil { return 0 }
        return gap
    }

    /// Whether `index` is a blank paragraph line the desktop draws as the block gap: not the caret's or revealed, and
    /// not after another blank line (the second and later blank lines keep their room).
    private func isCollapsedBlank(_ index: Int, context: RhythmContext) -> Bool {
        guard context.layouts.indices.contains(index), context.layouts[index].kind == .para,
              index != context.caretLine, !context.revealedLines.contains(index),
              isBlank(index, context: context) else { return false }
        return index == 0 || !isBlank(index - 1, context: context)
    }

    /// Whether line `index` holds nothing but white space (its line break aside).
    private func isBlank(_ index: Int, context: RhythmContext) -> Bool {
        let line = context.layouts[index]
        let range = NSRange(location: line.startUTF16, length: line.lenUTF16)
        guard NSMaxRange(range) <= context.text.length else { return false }
        return context.text.substring(with: range).trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    // MARK: Attributes

    private struct FontSpec {
        public var size: CGFloat
        public var weight: UIFont.Weight = .regular
        public var mono = false
        public var italic = false
        /// H1 and H2: the bundled serif (SemiBold). Inline code in a heading stays mono; a bold run keeps the serif.
        public var serif = false

        public func font() -> UIFont {
            if serif && !mono {
                let font = InkFont.serif(size: size)
                return italic ? InkFont.italicized(font) : font
            }
            return InkFont.ui(mono ? .code : .text, size: size, weight: weight, italic: italic)
        }
    }

    private func lineFont(_ line: LineLayout) -> FontSpec {
        let scale = textSize / InkType.bodyPoints
        switch line.content {
        case .heading:
            let level = min(max(line.headingLevel, 1), 6)
            let size = InkType.headingSize(level, base: textSize)
            return FontSpec(size: size, weight: .semibold, serif: InkType.isSerifHeading(level))
        case .fence, .code:
            return FontSpec(size: InkType.codePoints * scale, mono: true)
        case .table:
            return FontSpec(size: InkType.tablePoints * scale)
        case .meta:
            return FontSpec(size: InkType.metaPoints * scale)
        default:
            return FontSpec(size: textSize)
        }
    }

    /// The absolute line height of a line at the type scale (`InkType`): a heading's size times its leading, a
    /// code, table or front matter line its fixed 22, a body line 27 (scaled). Absolute, so the line is the same
    /// height on the desktop; the line's text is centred by the font's own leading.
    private func lineHeight(_ line: LineLayout) -> CGFloat {
        let scale = textSize / InkType.bodyPoints
        switch line.content {
        case .heading:
            let level = min(max(line.headingLevel, 1), 6)
            return InkType.headingPoints[level - 1] * InkType.headingLeading[level - 1] * scale
        case .fence, .code:
            return InkType.codeLine * scale
        case .table:
            return InkType.tableLine * scale
        case .meta:
            return InkType.metaLine * scale
        default:
            return Self.bodyLineHeight(size: textSize)
        }
    }

    private func color(_ token: Color) -> UIColor {
        UIColor(token).resolvedColor(with: traits)
    }

    private func lineColor(_ line: LineLayout, callout: Bool = false) -> UIColor {
        if callout { return color(InkColor.ink) }
        // Heading six is soft (the type scale's H6 colour, the desktop's `soft` token).
        if line.headingLevel == 6 { return color(InkColor.soft) }
        switch line.content {
        case .quote, .meta, .task(checked: true): return color(InkColor.soft)
        case .rule: return color(InkColor.faint)
        default: return color(InkColor.ink)
        }
    }

    /// Attributes for a whole line before its spans are styled: font, colour, paragraph, code background.
    private func baseAttributes(for line: LineLayout, callout: CalloutMark?) -> [NSAttributedString.Key: Any] {
        let paragraph = NSMutableParagraphStyle()
        // An absolute line height (min = max), not a multiple of the font: see `lineHeight`.
        let height = lineHeight(line)
        paragraph.lineHeightMultiple = 0
        paragraph.minimumLineHeight = height
        paragraph.maximumLineHeight = height
        // A table line is not wrapped, so its columns keep their alignment; a wide one scrolls in its box (`TableRowMark`).
        paragraph.lineBreakMode = line.content == .table ? .byClipping : .byWordWrapping
        // A wrapped line of a callout keeps the padding; its first line gets it from the kern in `styleCallout`.
        if callout != nil {
            paragraph.headIndent = CalloutMark.padding
        }
        // A quote's text starts past its bar (`MarkdownLayoutFragment.quotePadding`), on every line of the quote.
        if line.kind == .quote, callout == nil {
            paragraph.firstLineHeadIndent = MarkdownLayoutFragment.quotePadding
            paragraph.headIndent = MarkdownLayoutFragment.quotePadding
        }
        // A code line keeps its text off the block's edges (`MarkdownLayoutFragment` draws the fill), past its quote's inset.
        if line.content == .fence || line.content == .code {
            paragraph.firstLineHeadIndent = Self.contentInset(of: line)
            paragraph.headIndent = Self.contentInset(of: line)
        }
        var attributes: [NSAttributedString.Key: Any] = [
            .font: lineFont(line).font(),
            .foregroundColor: lineColor(line, callout: callout != nil),
            .paragraphStyle: paragraph,
        ]
        // A heading's letter-spacing: its em from the type scale, as a kern in points on its size (H1 -0.02em, H2 -0.01em).
        if line.kind == .heading {
            let level = min(max(line.headingLevel, 1), 6)
            let tracking = InkType.headingTracking[level - 1]
            if tracking != 0 {
                attributes[.kern] = lineFont(line).size * tracking
            }
        }
        if let callout {
            attributes[.inkCallout] = callout
        }
        return attributes
    }

    /// Attributes for one run of characters that share their style bits and block-marker state.
    private func attributes(bits: UInt32, isBlockMarker: Bool, line: LineLayout, live: Bool,
                            callout: Bool = false) -> [NSAttributedString.Key: Any] {
        // Quiet text (a link's address) is hidden like a marker. Front matter is read as it is: its
        // syntax and quiet text stay visible, since the core dims a link there too.
        let readAsIs = line.kind == .meta
        let quiet = bits & StyleBit.quiet != 0 && !readAsIs
        let syntax = bits & StyleBit.marker != 0 && !readAsIs
        let isMarker = isBlockMarker || syntax || quiet
        if isMarker && !live {
            return [.font: UIFont.systemFont(ofSize: Self.hiddenFontSize), .foregroundColor: UIColor.clear]
        }

        var spec = lineFont(line)
        var foreground = lineColor(line, callout: callout)
        var extra: [NSAttributedString.Key: Any] = [:]
        // Inline code, in a line of text or a table cell, is JetBrains Mono at `InkType.inlineCodeScale` of its line, so it
        // sits at Inter's size as in the prototype (`code.ic`, 0.86 em); the desktop draws the same (`typography.md` §1).
        if bits & StyleBit.code != 0 && line.content != .fence && line.content != .code {
            spec.mono = true
            spec.size *= InkType.inlineCodeScale
            extra[.backgroundColor] = color(InkColor.codeBackground)
        }
        if bits & StyleBit.bold != 0 {
            spec.weight = .bold
        }
        if bits & StyleBit.italic != 0 {
            spec.italic = true
        }
        if bits & StyleBit.link != 0 {
            foreground = color(InkColor.link)
            extra[.underlineStyle] = NSUnderlineStyle.single.rawValue
        }
        // Tags, due dates, priorities and repeats are pills, as the prototype draws them: the text in its colour on a
        // soft wash of it. On the caret's line they are the raw text, coloured, with no wash, so editing reads clearly.
        if bits & StyleBit.tag != 0 {
            foreground = color(InkColor.accent)
            if !live { extra[.backgroundColor] = color(InkColor.accent.opacity(0.10)) }
        }
        if let chip = taskChipColors(bits) {
            foreground = color(chip.ink)
            if !live { extra[.backgroundColor] = color(chip.wash) }
        }
        if bits & StyleBit.date != 0 {
            foreground = color(InkColor.accent)
        }
        if let syntax = syntaxColor(bits) {
            foreground = color(syntax)
        }
        if bits & StyleBit.strike != 0 {
            extra[.strikethroughStyle] = NSUnderlineStyle.single.rawValue
        }
        if isMarker {
            foreground = color(InkColor.faint)
        }
        extra[.font] = spec.font()
        extra[.foregroundColor] = foreground
        return extra
    }

    /// The text colour and the wash of a task chip: p1 red, p2 amber, p3 blue; a due date grey, the accent when it is
    /// today, red when it is past; a repeat grey. Nil for a run that is no chip.
    private func taskChipColors(_ bits: UInt32) -> (ink: Color, wash: Color)? {
        if bits & StyleBit.p1 != 0 { return (InkColor.alertCaution, InkColor.alertCaution.opacity(0.11)) }
        if bits & StyleBit.p2 != 0 { return (InkColor.alertWarning, InkColor.alertWarning.opacity(0.12)) }
        if bits & StyleBit.p3 != 0 { return (InkColor.alertNote, InkColor.alertNote.opacity(0.12)) }
        if bits & StyleBit.dueLate != 0 { return (InkColor.red, InkColor.red.opacity(0.11)) }
        if bits & StyleBit.dueToday != 0 { return (InkColor.accent, InkColor.accent.opacity(0.12)) }
        if bits & (StyleBit.due | StyleBit.repeats) != 0 { return (InkColor.soft, InkColor.chip) }
        return nil
    }

    /// The colour of a code token, the first of its bits that is set. Comment, keyword, string, number,
    /// type, then function (a token holds one of them).
    private func syntaxColor(_ bits: UInt32) -> Color? {
        if bits & StyleBit.comment != 0 { return InkColor.syntaxComment }
        if bits & StyleBit.keyword != 0 { return InkColor.syntaxKeyword }
        if bits & StyleBit.string != 0 { return InkColor.syntaxString }
        if bits & StyleBit.number != 0 { return InkColor.syntaxNumber }
        if bits & StyleBit.type != 0 { return InkColor.syntaxType }
        if bits & StyleBit.function != 0 { return InkColor.syntaxFunction }
        return nil
    }

    // MARK: Bullet and task glyphs

    /// The attributes of the character of a bullet or task marker while the line is not live: clear, with the
    /// glyph's slot as a kern (the character's own width is taken off), and the `.inkunoGlyph` mark that the
    /// layout fragment draws over it.
    private func glyphAttributes(for line: LineLayout, character: String) -> [NSAttributedString.Key: Any] {
        guard let glyph = MarkdownGlyph(line.kind) else { return [:] }
        let font = lineFont(line).font()
        // The slot of a bullet is one em, of a task box 1.3 em, as in the prototype.
        let slot = textSize * (glyph == .bullet ? 1.0 : 1.3)
        let width = (character as NSString).size(withAttributes: [.font: font]).width
        return [
            .font: font,
            .foregroundColor: UIColor.clear,
            .inkunoGlyph: NSNumber(value: glyph.rawValue),
            .kern: slot - width,
        ]
    }

    // MARK: Tables

    /// Whether the table block `block` shows its raw Markdown: a line of it is revealed, or the caret is in it with the
    /// setting on. The one rule for the styler and `FigureLayout.build`, so a formula in a table is live exactly when its
    /// table is. Pure.
    public static func tableIsLive(_ block: ClosedRange<Int>, caretLine: Int?, revealedLines: Set<Int>,
                            showMarkersOnCaretLine: Bool) -> Bool {
        revealedLines.contains { block.contains($0) }
            || (showMarkersOnCaretLine && caretLine.map { block.contains($0) } == true)
    }

    /// A table block off the caret line, drawn as a grid (`InkunoCore.tableGrid` reads its rows and pipes). The delimiter
    /// row (`| --- |`) collapses, and the outer pipes are hidden, with the spaces that follow the leading pipe. The table
    /// is set in the text face, so its columns are measured, not counted: after the inline styling and the header's
    /// semibold, each cell's visible width is measured (hidden markers take no room), the widest cell of each column
    /// sets the column, and each inner pipe is clear with a kern that pads its cell to the column plus a gap of
    /// `2 * tablePadding`. The table's width (`ruleWidth`) is its columns, the gaps between them and the padding at both
    /// edges. Each row carries a `TableRowMark` that `MarkdownLayoutFragment` draws the background, the rules and the
    /// border from.
    // ponytail: columns are keyed by a cell's index in its row (the index of the pipe after it, as the core reads the
    // pipes), so rows with and without a leading outer pipe in one table misalign. Widths come from the storage's runs,
    // so kerning across a run boundary (bold, code) can differ by a fraction of a point. Numbers are proportional, not
    // tabular, and a column is not right-aligned: a column aligns at its cells' starts. A table wider than the text
    // scrolls sideways inside its box, by the offset the controller keeps; cells are not editable in v1 (the caret on the
    // table shows its raw Markdown).
    private func styleTable(_ block: ClosedRange<Int>, layouts: [LineLayout], text: NSString, storage: NSMutableAttributedString) {
        /// A row's line and its UTF-16 start and length in the storage, without the line break.
        var rows: [(index: Int, start: Int, length: Int)] = []
        var lineTexts: [String] = []
        for index in block {
            let line = layouts[index]
            let full = NSRange(location: line.startUTF16, length: line.lenUTF16)
            guard NSMaxRange(full) <= text.length else { continue }
            var length = line.lenUTF16
            if length > 0, text.character(at: NSMaxRange(full) - 1) == 10 {
                length -= 1
            }
            rows.append((index, line.startUTF16, length))
            lineTexts.append(text.substring(with: NSRange(location: line.startUTF16, length: length)))
        }
        guard !rows.isEmpty else { return }
        let grid = InkunoCore.tableGrid(rows: lineTexts)

        let tableFont = lineFont(layouts[block.lowerBound]).font()
        let pipeWidth = ("|" as NSString).size(withAttributes: [.font: tableFont]).width
        let gap = 2 * Self.tablePadding
        let clear = UIColor.clear
        let hiddenAttributes: [NSAttributedString.Key: Any] = [
            .font: UIFont.systemFont(ofSize: Self.hiddenFontSize),
            .foregroundColor: clear,
        ]
        let header = grid.header.map { rows[Int($0)].index }
        let lastBody = grid.rows.indices.last { !grid.rows[$0].isDelimiter }.map { rows[$0].index }

        // First the syntax hides and the header takes its face, so every cell is measured as it is drawn.
        for (position, row) in rows.enumerated() {
            let cells = grid.rows[position]
            if cells.isDelimiter {
                // A collapsed line takes no height: the whole line, its break too. Its paragraph style is replaced, so the
                // table line's own height (`lineHeight`) and its spacing do not keep a blank row in the grid.
                let whole = NSRange(location: row.start, length: min(row.length + 1, storage.length - row.start))
                storage.addAttributes(hiddenAttributes, range: whole)
                let collapsed = NSMutableParagraphStyle()
                collapsed.lineHeightMultiple = 0
                collapsed.minimumLineHeight = Self.collapsedLineHeight
                collapsed.maximumLineHeight = Self.collapsedLineHeight
                storage.addAttribute(.paragraphStyle, value: collapsed, range: whole)
                continue
            }
            for span in cells.hiddenUtf16 {
                storage.addAttributes(hiddenAttributes,
                                      range: NSRange(location: row.start + Int(span.startUtf16), length: Int(span.lenUtf16)))
            }
            if row.index == header {
                // Semibold in the text face, keeping each run's size and the hidden markers hidden; inline code keeps its face.
                let lineRange = NSRange(location: row.start, length: row.length)
                var runs: [(NSRange, UIFont)] = []
                storage.enumerateAttribute(.font, in: lineRange) { value, range, _ in
                    if let font = value as? UIFont, font.pointSize >= 0.1 { runs.append((range, font)) }
                }
                let codeFamily = InkFont.ui(.code, size: tableFont.pointSize).familyName
                for (range, font) in runs {
                    let mono = font.familyName == codeFamily
                    storage.addAttribute(.font, value: InkFont.ui(mono ? .code : .text, size: font.pointSize, weight: .semibold),
                                         range: range)
                }
            }
        }

        // Then each cell is measured. A cell is the text between two pipes, the first before the first pipe and the last
        // after the last; an outer pipe at the row's edge leaves its edge cell out. A cell is keyed by its index in the row.
        var cellWidths: [Int: [Int: CGFloat]] = [:]
        var columns: [Int: CGFloat] = [:]
        for (position, row) in rows.enumerated() {
            let cells = grid.rows[position]
            if cells.isDelimiter { continue }
            let bars = cells.pipes.map { Int($0.atUtf16) }
            let leadingOuter = cells.pipes.first?.outer == true
            let trailingOuter = cells.pipes.last?.outer == true
            var ranges: [(key: Int, range: NSRange)] = []
            var start = 0
            for (key, bar) in bars.enumerated() {
                ranges.append((key, NSRange(location: start, length: bar - start)))
                start = bar + 1
            }
            ranges.append((bars.count, NSRange(location: start, length: row.length - start)))
            var widths: [Int: CGFloat] = [:]
            for (key, range) in ranges {
                if (key == 0 && leadingOuter) || (key == bars.count && trailingOuter) { continue }
                let width = visibleWidth(NSRange(location: row.start + range.location, length: range.length), in: storage)
                widths[key] = width
                columns[key] = max(columns[key] ?? 0, width)
            }
            cellWidths[position] = widths
        }
        // The padding at both edges, the columns, and a gap between each pair of columns.
        let ruleWidth = 2 * Self.tablePadding + columns.values.reduce(CGFloat(0), +) + gap * CGFloat(max(columns.count - 1, 0))

        for (position, row) in rows.enumerated() {
            let cells = grid.rows[position]
            if cells.isDelimiter { continue }
            let lineRange = NSRange(location: row.start, length: row.length)
            // The whole line, its break too.
            let whole = NSRange(location: row.start, length: min(row.length + 1, storage.length - row.start))
            let mark = TableRowMark(isHeader: row.index == header,
                                    isLast: row.index == lastBody,
                                    width: ruleWidth,
                                    offset: tableOffsets[block.lowerBound] ?? 0,
                                    inset: Self.quoteInset(of: layouts[row.index]))
            storage.addAttribute(.inkTableRow, value: mark, range: lineRange)
            // The text is inset from the border on both sides; the paragraph keeps its other attributes.
            let paragraph = (storage.attribute(.paragraphStyle, at: row.start, effectiveRange: nil) as? NSParagraphStyle)?
                .mutableCopy() as? NSMutableParagraphStyle ?? NSMutableParagraphStyle()
            paragraph.firstLineHeadIndent = Self.contentInset(of: layouts[row.index])
            paragraph.headIndent = Self.contentInset(of: layouts[row.index])
            // The row's text keeps its own line height, so it sits centred in the line. The padding above and below is
            // paragraph spacing, which the row's fragment covers: a taller line height would push the text to one edge,
            // since the extra leading lands above the glyphs.
            let height = lineHeight(layouts[row.index])
            paragraph.lineHeightMultiple = 0
            paragraph.minimumLineHeight = height
            paragraph.maximumLineHeight = height
            paragraph.paragraphSpacingBefore = Self.tableRowPadding
            paragraph.paragraphSpacing = Self.tableRowPadding
            storage.addAttribute(.paragraphStyle, value: paragraph, range: whole)
            // The leading pipe with its spaces, the spaces before the trailing pipe, and the inline syntax take no room.
            let widths = cellWidths[position] ?? [:]
            for (key, pipe) in cells.pipes.enumerated() {
                let range = NSRange(location: row.start + Int(pipe.atUtf16), length: 1)
                if pipe.outer {
                    storage.addAttributes(hiddenAttributes, range: range)
                    continue
                }
                // The pipe after a cell takes the cell's padding: its advance is the column plus the gap, less the cell.
                let kern = (columns[key] ?? 0) + gap - (widths[key] ?? 0) - pipeWidth
                let attributes: [NSAttributedString.Key: Any] = [.font: tableFont, .foregroundColor: clear, .kern: kern]
                storage.addAttributes(attributes, range: range)
            }
        }
    }

    /// The width of the shown text of `range`: its runs whose font is not a hidden marker's, laid out as one line. A
    /// hidden run that carries a kern adds that kern: an inline formula hides its source and keeps its width as the
    /// kern of its last character (`hideInlineFigure`), so the cell's column counts the formula.
    private func visibleWidth(_ range: NSRange, in storage: NSMutableAttributedString) -> CGFloat {
        guard range.length > 0 else { return 0 }
        let shown = NSMutableAttributedString()
        var hiddenKerns: CGFloat = 0
        storage.enumerateAttributes(in: range) { attributes, run, _ in
            guard let font = attributes[.font] as? UIFont, font.pointSize >= 0.1 else {
                hiddenKerns += attributes[.kern] as? CGFloat ?? 0
                return
            }
            shown.append(storage.attributedSubstring(from: run))
        }
        return shown.size().width + hiddenKerns
    }

    /// The inline formulas of the table block `block` off the caret: each `$…$` source hides and keeps the formula's
    /// width as a kern (`hideInlineFigure`), as a line's formulas do. Run before `styleTable` measures the cells.
    /// The formula's view draws over that kern (`MarkdownEditorController.frameForFigure`).
    private func styleTableFormulas(_ block: ClosedRange<Int>, storage: NSMutableAttributedString) {
        for placed in figureLayout.placed where placed.figure.kind == .mathInline && !placed.live
            && block.contains(placed.figure.lines.lowerBound) {
            hideInlineFigure(placed, storage: storage)
        }
    }

    // MARK: Figures

    /// A figure block off the caret: its source hides (the figure draws instead of it) and its last line reserves
    /// the figure's room. No code fill: the figure replaces the block's box, borderless like the prototype.
    private func styleHiddenFigureBlock(_ figure: FigureBlock, index: Int, layouts: [LineLayout], text: NSString,
                                        storage: NSMutableAttributedString) {
        let line = layouts[index]
        let range = NSRange(location: line.startUTF16, length: min(line.lenUTF16, text.length - line.startUTF16))
        // Set, not added: no code fill, wash or callout from an earlier pass survives on a hidden figure.
        storage.setAttributes([
            .font: UIFont.systemFont(ofSize: Self.hiddenFontSize),
            .foregroundColor: UIColor.clear,
            .paragraphStyle: NSMutableParagraphStyle(),
        ], range: range)
        if index == figure.lines.upperBound,
           let room = figureLayout.spacing[figure.lines.lowerBound] {
            reserveFigureRoom(room, line: line, text: text, storage: storage)
        }
    }

    /// Reserves `room` points after a block's last line, where the figure draws. The paragraph keeps its
    /// other attributes.
    private func reserveFigureRoom(_ room: CGFloat, line: LineLayout, text: NSString, storage: NSMutableAttributedString) {
        let whole = NSRange(location: line.startUTF16, length: min(line.lenUTF16, storage.length - line.startUTF16))
        guard whole.length > 0 else { return }
        let paragraph = (storage.attribute(.paragraphStyle, at: line.startUTF16, effectiveRange: nil) as? NSParagraphStyle)?
            .mutableCopy() as? NSMutableParagraphStyle ?? NSMutableParagraphStyle()
        paragraph.paragraphSpacing = room
        storage.addAttribute(.paragraphStyle, value: paragraph, range: whole)
    }

    /// An inline formula of `index` off the caret: its `$…$` source hides and its last character carries the
    /// figure's width as a kern, so the line keeps the figure's room. The line keeps its own height (`lineHeight`),
    /// so the figure centres on it. A live run shows its source as typed (`PlacedFigure.live`).
    private func styleInlineFigure(at index: Int, layouts: [LineLayout], text: NSString,
                                   storage: NSMutableAttributedString) {
        let line = layouts[index]
        for placed in figureLayout.placed where placed.figure.kind == .mathInline && placed.figure.lines.lowerBound == index && !placed.live {
            let run = placed.figure.range
            guard run.location >= line.startUTF16,
                  NSMaxRange(run) <= line.startUTF16 + line.lenUTF16,
                  run.length > 0, run.location < storage.length else { continue }
            hideInlineFigure(placed, storage: storage)
        }
    }

    /// Hides the source of an off-caret inline formula over its `$…$` run and kerns the run's last character by the
    /// formula's width, so the text after the formula starts past it.
    private func hideInlineFigure(_ placed: PlacedFigure, storage: NSMutableAttributedString) {
        let run = placed.figure.range
        guard run.length > 0, NSMaxRange(run) <= storage.length else { return }
        storage.addAttributes([
            .font: UIFont.systemFont(ofSize: Self.hiddenFontSize),
            .foregroundColor: UIColor.clear,
        ], range: run)
        if let width = figureLayout.inlineWidths[run.location] {
            let last = NSRange(location: NSMaxRange(run) - 1, length: 1)
            storage.addAttribute(.kern, value: width, range: last)
        }
    }

    /// The embedded pictures of `index` off the caret: each `![alt](src)` source hides and the line
    /// reserves the pictures' room below itself, so the views draw there. On the caret the source shows
    /// as typed. A line holding nothing but pictures collapses, so no blank line sits above them.
    private func styleEmbeddedImages(at index: Int, layouts: [LineLayout], text: NSString,
                                     storage: NSMutableAttributedString, caretLine: Int?, revealedLines: Set<Int>) {
        let line = layouts[index]
        let live = index == caretLine && showMarkersOnCaretLine || revealedLines.contains(index)
        guard !live else { return }
        let placed = imageLayout.placed.filter { $0.image.line == index }
        guard !placed.isEmpty else { return }
        for item in placed {
            let run = item.image.range
            guard run.location >= line.startUTF16,
                  NSMaxRange(run) <= line.startUTF16 + line.lenUTF16,
                  run.length > 0, run.location < storage.length else { continue }
            storage.addAttributes([
                .font: UIFont.systemFont(ofSize: Self.hiddenFontSize),
                .foregroundColor: UIColor.clear,
            ], range: run)
            // A code box never survives on a hidden picture's source.
            storage.removeAttribute(.inkCodeBlock, range: run)
        }
        let whole = NSRange(location: line.startUTF16, length: min(line.lenUTF16, storage.length - line.startUTF16))
        guard whole.length > 0 else { return }
        let visible = text.substring(with: whole)
        if visible.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            // Nothing but pictures: the line collapses, and the room below it holds them.
            storage.setAttributes([
                .font: UIFont.systemFont(ofSize: Self.hiddenFontSize),
                .foregroundColor: UIColor.clear,
                .paragraphStyle: NSParagraphStyle.default,
            ], range: whole)
        }
        if let room = imageLayout.spacing[index] {
            reserveFigureRoom(room, line: line, text: text, storage: storage)
        }
    }

    /// Public, since the memberwise init of a package type is internal.
    public init(provider: MarkdownLayoutProvider, textSize: CGFloat, showMarkersOnCaretLine: Bool, traits: UITraitCollection, washes: [NSRange] = [], tableOffsets: [Int: CGFloat] = [:], figureLayout: FigureLayout = FigureLayout(placed: [], spacing: [:], inlineWidths: [:], entries: [:]), imageLayout: ImageLayout = ImageLayout(placed: [], spacing: [:])) {
        self.provider = provider
        self.textSize = textSize
        self.showMarkersOnCaretLine = showMarkersOnCaretLine
        self.traits = traits
        self.washes = washes
        self.tableOffsets = tableOffsets
        self.figureLayout = figureLayout
        self.imageLayout = imageLayout
    }
}
