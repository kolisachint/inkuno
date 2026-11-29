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
struct MarkdownStyler {
    /// Font size of a hidden marker. Zero would collapse the glyph and confuse the caret.
    static let hiddenFontSize: CGFloat = 0.01
    /// Body line height: 1.6 times the font, as in the prototype.
    static let lineHeightMultiple: CGFloat = 1.6
    /// The space between a table's border and its text, on each side: the prototype's cell padding.
    static let tablePadding: CGFloat = 10

    let provider: MarkdownLayoutProvider
    /// Note text size in points (14, 15, 16 or 18).
    let textSize: CGFloat
    /// The Settings toggle "Show Markdown on the live line".
    let showMarkersOnCaretLine: Bool
    /// Resolves the dynamic colours for the current appearance.
    let traits: UITraitCollection
    /// The passages of the note's comments, washed in `InkColor.commentWash` on every line they cover.
    var washes: [NSRange] = []
    /// The horizontal offset of each table block that is scrolled, keyed by the block's first line (`MarkdownEditorController`).
    var tableOffsets: [Int: CGFloat] = [:]
    /// The figures the editor draws instead of their source: hidden off the caret, shown as Preview on it.
    /// `MarkdownEditorController` rebuilds it on every styling pass from the render cache.
    var figureLayout: FigureLayout = FigureLayout(placed: [], spacing: [:], inlineWidths: [:], entries: [:])
    /// The embedded pictures the editor draws instead of their source: the source hides off the caret
    /// line, and the line reserves the picture's room. Rebuilt on every styling pass like the figures.
    var imageLayout: ImageLayout = ImageLayout(placed: [], spacing: [:])

    /// Restyles `lines` (indices into `layouts`) of `storage`, whose string must be the text `layouts` describe.
    /// `caretLine` is the line that holds the caret, if any. `revealedLines` show their markers whatever the
    /// setting (the block menu's Show Markdown).
    func style(_ storage: NSMutableAttributedString, layouts: [LineLayout], lines: [Int], caretLine: Int?,
               revealedLines: Set<Int> = []) {
        let text = NSString(string: storage.string)
        storage.beginEditing()
        var done: Set<Int> = []
        let codeBlocks = layouts.codeBlocks
        let caretBlock = caretLine.flatMap { line in codeBlocks.first { $0.contains(line) } }
        for index in lines where layouts.indices.contains(index) && !done.contains(index) {
            if layouts[index].kind == .table {
                // A table is styled as a whole: its columns are padded to the widest cell of each column.
                let block = layouts.tableBlock(containing: index)
                done.formUnion(block)
                let live = block.contains { revealedLines.contains($0) }
                    || (showMarkersOnCaretLine && caretLine.map { block.contains($0) } == true)
                for line in block {
                    styleLine(layouts[line], text: text, storage: storage, live: live)
                }
                if !live {
                    styleTable(block, layouts: layouts, text: text, storage: storage)
                }
            } else {
                // The fences of a code block show while the caret is anywhere in it, as the caret line's markers do.
                let block = codeBlocks.first { $0.contains(index) }
                let fenceLive = showMarkersOnCaretLine && layouts[index].kind == .fence && block != nil && block == caretBlock
                let live = revealedLines.contains(index) || (index == caretLine && showMarkersOnCaretLine) || fenceLive
                // A figure block off the caret shows its figure, not its source: the source hides and the last
                // line reserves the figure's room. On the caret the source shows and the figure previews below it.
                if let figure = figureLayout.placed.map(\.figure).first(where: { $0.kind != .mathInline && $0.lines.contains(index) }) {
                    let figureLive = figure.lines.contains(caretLine ?? -1)
                        || !revealedLines.isDisjoint(with: figure.lines)
                    if !figureLive {
                        styleHiddenFigureBlock(figure, index: index, layouts: layouts, text: text, storage: storage)
                        done.insert(index)
                        continue
                    }
                }
                let calloutLine = callout(at: index, layouts: layouts, text: text)
                let codeMark = block.map { block in
                    CodeBlockMark(isFirst: block.lowerBound == index, isLast: block.upperBound == index,
                                  holdsCopyButton: index == copyButtonLine(of: block, layouts: layouts, caretLine: caretLine,
                                                                           revealedLines: revealedLines))
                }
                styleLine(layouts[index], text: text, storage: storage, live: live, callout: calloutLine, codeBlock: codeMark)
                styleInlineFigure(at: index, layouts: layouts, text: text, storage: storage, caretLine: caretLine,
                                  revealedLines: revealedLines)
                if let first = figureLayout.placed.map(\.figure).first(where: { $0.kind != .mathInline && $0.lines.upperBound == index }),
                   let room = figureLayout.spacing[first.lines.lowerBound] {
                    reserveFigureRoom(room, line: layouts[index], text: text, storage: storage)
                }
                styleEmbeddedImages(at: index, layouts: layouts, text: text, storage: storage, caretLine: caretLine,
                                      revealedLines: revealedLines)
                done.insert(index)
            }
        }
        storage.endEditing()
    }

    /// Whether the fence line `index` shows its text: the caret is in its block (with the setting on), or the line is revealed.
    private func fenceShows(_ index: Int, block: ClosedRange<Int>, caretLine: Int?, revealedLines: Set<Int>) -> Bool {
        revealedLines.contains(index) || (showMarkersOnCaretLine && caretLine.map { block.contains($0) } == true)
    }

    /// The line of `block` that holds its copy button: the opening fence while it shows, or when the block holds no
    /// code line; otherwise the first code line, so the hidden fence stays a thin band and adds no blank line.
    func copyButtonLine(of block: ClosedRange<Int>, layouts: [LineLayout], caretLine: Int?, revealedLines: Set<Int>) -> Int {
        let first = block.lowerBound
        guard block.upperBound > first + 1,
              !fenceShows(first, block: block, caretLine: caretLine, revealedLines: revealedLines) else { return first }
        return first + 1
    }

    // MARK: One line

    /// A callout's line as the styler draws it: its mark, and on the opening line its marker and label.
    private struct CalloutLine {
        let mark: CalloutMark
        /// The `[!TYPE]` marker, relative to the line start. Nil on the quote lines after the opener.
        let marker: Range<Int>?
        /// The label that replaces the marker off the caret line (`MarkdownLayoutFragment` draws it).
        let label: NSAttributedString?
    }

    /// The callout that quote line `index` belongs to: the nearest `> [!TYPE]` line at or above it in the same quote
    /// run. Nil for a line that is not a quote, or a quote with no marker above it in its run.
    private func callout(at index: Int, layouts: [LineLayout], text: NSString) -> CalloutLine? {
        var opener = index
        while layouts[opener].kind == .quote {
            if let info = InkunoCore.lineCallout(line: lineString(layouts[opener], text: text)) {
                guard opener == index else {
                    return CalloutLine(mark: CalloutMark(kind: info.kind), marker: nil, label: nil)
                }
                let start = Int(info.startUtf16)
                let label = NSAttributedString(string: info.kind.capitalized, attributes: [
                    .font: UIFont.systemFont(ofSize: textSize * 0.95, weight: .semibold),
                    .foregroundColor: color(CalloutMark.color(for: info.kind)),
                ])
                return CalloutLine(mark: CalloutMark(kind: info.kind), marker: start..<start + Int(info.lenUtf16), label: label)
            }
            guard opener > 0 else { break }
            opener -= 1
        }
        return nil
    }

    /// The text of `line` without its line break.
    private func lineString(_ line: LineLayout, text: NSString) -> String {
        let range = NSRange(location: line.startUTF16, length: line.lenUTF16)
        guard NSMaxRange(range) <= text.length else { return "" }
        var length = line.lenUTF16
        if length > 0, text.character(at: NSMaxRange(range) - 1) == 10 {
            length -= 1
        }
        return text.substring(with: NSRange(location: line.startUTF16, length: length))
    }

    private func styleLine(_ line: LineLayout, text: NSString, storage: NSMutableAttributedString, live: Bool,
                           callout: CalloutLine? = nil, codeBlock: CodeBlockMark? = nil) {
        let lineRange = NSRange(location: line.startUTF16, length: line.lenUTF16)
        guard NSMaxRange(lineRange) <= text.length else { return }
        storage.setAttributes(baseAttributes(for: line, callout: callout?.mark), range: lineRange)
        // The block's fill is drawn by `MarkdownLayoutFragment` over the whole width, so the lines carry only its mark.
        if let codeBlock {
            storage.addAttribute(.inkCodeBlock, value: codeBlock, range: lineRange)
            // A hidden fence is a thin band of fill (`fencePadding`), so the block's text starts and ends close to its
            // rounded edges. A hidden opening fence that holds the copy button (an empty block) keeps the button's
            // height instead, inset included, so the button draws in full.
            if line.kind == .fence, !live,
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

        // A code line takes the core's colouring only; a fence line and the rest of a block take nothing.
        let runs: [StyleRun]
        if line.kind == .code {
            runs = provider.codeStyleRuns(line: lineText, lang: line.codeLang)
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

        let block = blockMarkerRange(line, lineText: lineText, length: length)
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
        // The block marker's last character takes the padding as its kern, so the text starts past the bar.
        if line.markerLenUTF16 > 0 {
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

    /// The block marker characters of the line, relative to the line start. A list item keeps its
    /// indentation visible, so the nesting shows.
    private func blockMarkerRange(_ line: LineLayout, lineText: String, length: Int) -> Range<Int> {
        switch line.kind {
        case .heading, .quote, .fence:
            return 0..<min(line.markerLenUTF16, length)
        case .bullet, .task:
            let indent = lineText.prefix { $0 == " " }.utf16.count
            return indent..<max(indent, min(line.markerLenUTF16, length))
        default:
            return 0..<0
        }
    }

    private func isListKind(_ kind: LineKind) -> Bool {
        switch kind {
        case .bullet, .task: return true
        default: return false
        }
    }

    // MARK: Attributes

    private struct FontSpec {
        var size: CGFloat
        var weight: UIFont.Weight = .regular
        var mono = false
        var italic = false

        func font() -> UIFont {
            var font = mono
                ? UIFont.monospacedSystemFont(ofSize: size, weight: weight)
                : UIFont.systemFont(ofSize: size, weight: weight)
            if italic {
                let traits = font.fontDescriptor.symbolicTraits.union(.traitItalic)
                if let descriptor = font.fontDescriptor.withSymbolicTraits(traits) {
                    font = UIFont(descriptor: descriptor, size: size)
                }
            }
            return font
        }
    }

    private func lineFont(_ line: LineLayout) -> FontSpec {
        switch line.kind {
        case .heading:
            let size = InkType.headingSize(line.headingLevel, base: textSize)
            return FontSpec(size: size, weight: line.headingLevel == 1 ? .bold : .semibold)
        case .fence, .code:
            return FontSpec(size: textSize * 0.82, mono: true)
        case .table:
            return FontSpec(size: textSize * 0.92, mono: true)
        default:
            return FontSpec(size: textSize)
        }
    }

    private func color(_ token: Color) -> UIColor {
        UIColor(token).resolvedColor(with: traits)
    }

    private func lineColor(_ line: LineLayout, callout: Bool = false) -> UIColor {
        if callout { return color(InkColor.ink) }
        switch line.kind {
        case .quote, .meta, .task(checked: true): return color(InkColor.soft)
        case .rule: return color(InkColor.faint)
        default: return color(InkColor.ink)
        }
    }

    /// Attributes for a whole line before its spans are styled: font, colour, paragraph, code background.
    private func baseAttributes(for line: LineLayout, callout: CalloutMark?) -> [NSAttributedString.Key: Any] {
        let paragraph = NSMutableParagraphStyle()
        paragraph.lineHeightMultiple = Self.lineHeightMultiple
        // A table line is not wrapped, so its columns keep their alignment; a wide one scrolls in its box (`TableRowMark`).
        paragraph.lineBreakMode = line.kind == .table ? .byClipping : .byWordWrapping
        // A wrapped line of a callout keeps the padding; its first line gets it from the kern in `styleCallout`.
        if callout != nil {
            paragraph.headIndent = CalloutMark.padding
        }
        // A code line keeps its text off the block's edges (`MarkdownLayoutFragment` draws the fill).
        if line.kind == .fence || line.kind == .code {
            paragraph.firstLineHeadIndent = MarkdownLayoutFragment.codePadding
            paragraph.headIndent = MarkdownLayoutFragment.codePadding
        }
        var attributes: [NSAttributedString.Key: Any] = [
            .font: lineFont(line).font(),
            .foregroundColor: lineColor(line, callout: callout != nil),
            .paragraphStyle: paragraph,
        ]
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
        if bits & StyleBit.code != 0 && line.kind != .fence && line.kind != .code && line.kind != .table {
            spec.size *= 0.86
            spec.mono = true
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
        if bits & StyleBit.tag != 0 {
            extra[.backgroundColor] = color(InkColor.chip)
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

    /// A table block off the caret line, drawn as a grid. The delimiter row (`| --- |`) collapses, and the outer
    /// pipes are hidden, with the spaces that follow the leading pipe. Each inner pipe is clear and keeps one
    /// character of width; its kern pads the cell before it to the widest cell of its column, so the columns line
    /// up in the table's monospace font. The header row is semibold. Each row carries a `TableRowMark` that
    /// `MarkdownLayoutFragment` draws the background, the rules and the border from.
    // ponytail: the padding counts visible characters, so a wide character (CJK, emoji) or a smaller inline code
    // span misaligns its column. A table wider than the text scrolls sideways inside its box, by the offset the
    // controller keeps; cells are not editable in v1 (the caret on the table shows its raw Markdown).
    private func styleTable(_ block: ClosedRange<Int>, layouts: [LineLayout], text: NSString, storage: NSMutableAttributedString) {
        struct Row {
            let index: Int
            /// UTF-16 start of the line in the storage, and the line's units without the line break.
            let start: Int
            let units: [UInt16]
            /// Characters that are hidden markers (`**`, a link's address…), which take no room.
            let hidden: [Bool]
            let pipes: [Int]
            let isDelimiter: Bool
            /// The leading units that take no room: an outer leading pipe and the spaces after it, so the first
            /// cell starts at the margin.
            let lead: Int
            /// Where the spaces before an outer trailing pipe start, so the last cell ends at the border.
            let tail: Int
        }

        var rows: [Row] = []
        for index in block {
            let line = layouts[index]
            let full = NSRange(location: line.startUTF16, length: line.lenUTF16)
            guard NSMaxRange(full) <= text.length else { continue }
            var length = line.lenUTF16
            if length > 0, text.character(at: NSMaxRange(full) - 1) == 10 {
                length -= 1
            }
            let lineText = text.substring(with: NSRange(location: line.startUTF16, length: length))
            let units = Array(lineText.utf16)
            var hidden = [Bool](repeating: false, count: units.count)
            for run in provider.styleRuns(line: lineText) where run.bits & (StyleBit.marker | StyleBit.quiet) != 0 {
                let low = max(0, run.startUTF16)
                let high = min(units.count, run.startUTF16 + run.lenUTF16)
                guard low < high else { continue }
                for unit in low..<high {
                    hidden[unit] = true
                }
            }
            let pipes = units.indices.filter { units[$0] == Self.pipe }
            var lead = 0
            if let first = pipes.first, units[..<first].allSatisfy(Self.isBlank) {
                lead = first + 1
                while lead < units.count, Self.isBlank(units[lead]) {
                    lead += 1
                }
            }
            for unit in 0..<lead {
                hidden[unit] = true
            }
            var tail = units.count
            if let last = pipes.last, units[(last + 1)...].allSatisfy(Self.isBlank) {
                tail = last
                while tail > lead, Self.isBlank(units[tail - 1]) {
                    tail -= 1
                }
                for unit in tail..<last {
                    hidden[unit] = true
                }
            }
            rows.append(Row(
                index: index,
                start: line.startUTF16,
                units: units,
                hidden: hidden,
                pipes: pipes,
                isDelimiter: Self.isDelimiter(lineText),
                lead: lead,
                tail: tail
            ))
        }
        guard !rows.isEmpty else { return }

        let tableFont = lineFont(layouts[block.lowerBound]).font()
        let advance = ("0" as NSString).size(withAttributes: [.font: tableFont]).width
        let clear = UIColor.clear
        let hiddenAttributes: [NSAttributedString.Key: Any] = [
            .font: UIFont.systemFont(ofSize: Self.hiddenFontSize),
            .foregroundColor: clear,
        ]

        /// The cells of a row: the spans between its pipes, the first before the first pipe, the last after the last.
        func spans(_ row: Row) -> [Range<Int>] {
            var result: [Range<Int>] = []
            var start = 0
            for pipe in row.pipes {
                result.append(start..<pipe)
                start = pipe + 1
            }
            result.append(start..<row.units.count)
            return result
        }
        func visibleWidth(_ row: Row, _ span: Range<Int>) -> Int {
            span.filter { !row.hidden[$0] }.count
        }
        /// An outer pipe: nothing but spaces lies between it and the line's edge.
        func isOuter(_ row: Row, pipe: Int, first: Bool) -> Bool {
            let rest = first ? row.units[..<pipe] : row.units[(pipe + 1)...]
            return rest.allSatisfy(Self.isBlank)
        }
        /// The pipe at `column` is an outer pipe, drawn as nothing.
        func isOuterPipe(_ row: Row, column: Int) -> Bool {
            let pipe = row.pipes[column]
            return (column == 0 && isOuter(row, pipe: pipe, first: true))
                || (column == row.pipes.count - 1 && isOuter(row, pipe: pipe, first: false))
        }

        var widths: [Int] = []
        for row in rows where !row.isDelimiter {
            for (column, span) in spans(row).enumerated() {
                if column == widths.count { widths.append(0) }
                widths[column] = max(widths[column], visibleWidth(row, span))
            }
        }
        // The rules span the table: its padded cells, and one character for each inner pipe. A trailing outer pipe
        // leaves a last cell of spaces, which is not counted.
        let innerPipes = rows.map { row in row.pipes.indices.filter { !isOuterPipe(row, column: $0) }.count }.max() ?? 0
        let trailing = rows.contains { row in !row.pipes.isEmpty && isOuterPipe(row, column: row.pipes.count - 1) }
        let ruleUnits = widths.dropLast(trailing ? 1 : 0).reduce(0, +) + innerPipes
        let ruleWidth = CGFloat(ruleUnits) * advance + 2 * Self.tablePadding

        // The header is the first row when the second is the delimiter row.
        let header = rows.count > 1 && rows[1].isDelimiter ? rows[0].index : nil
        let bodyRows = rows.filter { !$0.isDelimiter }
        for row in rows {
            let lineRange = NSRange(location: row.start, length: row.units.count)
            if row.isDelimiter {
                // The whole line, its break too: a collapsed line takes no height.
                let whole = NSRange(location: row.start, length: min(row.units.count + 1, storage.length - row.start))
                storage.addAttributes(hiddenAttributes, range: whole)
                continue
            }
            let mark = TableRowMark(isHeader: row.index == header,
                                    isLast: row.index == bodyRows.last?.index,
                                    width: ruleWidth,
                                    offset: tableOffsets[block.lowerBound] ?? 0)
            storage.addAttribute(.inkTableRow, value: mark, range: lineRange)
            // The text is inset from the border on both sides; the paragraph keeps its other attributes.
            let whole = NSRange(location: row.start, length: min(row.units.count + 1, storage.length - row.start))
            let paragraph = (storage.attribute(.paragraphStyle, at: row.start, effectiveRange: nil) as? NSParagraphStyle)?
                .mutableCopy() as? NSMutableParagraphStyle ?? NSMutableParagraphStyle()
            paragraph.firstLineHeadIndent = Self.tablePadding
            paragraph.headIndent = Self.tablePadding
            storage.addAttribute(.paragraphStyle, value: paragraph, range: whole)
            if row.index == header {
                // Semibold, keeping each run's size and the hidden markers hidden.
                var runs: [(NSRange, UIFont)] = []
                storage.enumerateAttribute(.font, in: lineRange) { value, range, _ in
                    if let font = value as? UIFont, font.pointSize >= 0.1 { runs.append((range, font)) }
                }
                for (range, font) in runs {
                    storage.addAttribute(.font, value: UIFont.monospacedSystemFont(ofSize: font.pointSize, weight: .semibold), range: range)
                }
            }
            if row.lead > 0 {
                storage.addAttributes(hiddenAttributes, range: NSRange(location: row.start, length: row.lead))
            }
            if let last = row.pipes.last, row.tail < last {
                storage.addAttributes(hiddenAttributes, range: NSRange(location: row.start + row.tail, length: last - row.tail))
            }

            let cells = spans(row)
            for (column, pipe) in row.pipes.enumerated() {
                let range = NSRange(location: row.start + pipe, length: 1)
                if isOuterPipe(row, column: column) {
                    storage.addAttributes(hiddenAttributes, range: range)
                    continue
                }
                // The pipe after cell `column` takes the cell's padding.
                let padding = column < cells.count ? widths[column] - visibleWidth(row, cells[column]) : 0
                var attributes: [NSAttributedString.Key: Any] = [.font: tableFont, .foregroundColor: clear]
                if padding > 0 {
                    attributes[.kern] = CGFloat(padding) * advance
                }
                storage.addAttributes(attributes, range: range)
            }
        }
    }

    private static let pipe: UInt16 = 124

    /// A space or a tab.
    private static func isBlank(_ unit: UInt16) -> Bool {
        unit == 32 || unit == 9
    }

    /// A delimiter row: dashes, colons, pipes and spaces, with at least one dash.
    private static func isDelimiter(_ line: String) -> Bool {
        let body = line.filter { !" \t|".contains($0) }
        return body.contains("-") && body.allSatisfy { $0 == "-" || $0 == ":" }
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
    /// figure's width as a kern, so the line keeps the figure's room. The line keeps its height, so the figure
    /// centres on it. On the caret the source shows as typed.
    private func styleInlineFigure(at index: Int, layouts: [LineLayout], text: NSString,
                                   storage: NSMutableAttributedString, caretLine: Int?, revealedLines: Set<Int>) {
        let line = layouts[index]
        let live = index == caretLine && showMarkersOnCaretLine || revealedLines.contains(index)
        guard !live else { return }
        var keptHeight = false
        for placed in figureLayout.placed where placed.figure.kind == .mathInline && placed.figure.lines.lowerBound == index {
            let run = placed.figure.range
            guard run.location >= line.startUTF16,
                  NSMaxRange(run) <= line.startUTF16 + line.lenUTF16,
                  run.length > 0, run.location < storage.length else { continue }
            storage.addAttributes([
                .font: UIFont.systemFont(ofSize: Self.hiddenFontSize),
                .foregroundColor: UIColor.clear,
            ], range: run)
            if let width = figureLayout.inlineWidths[run.location] {
                let last = NSRange(location: NSMaxRange(run) - 1, length: 1)
                storage.addAttribute(.kern, value: width, range: last)
            }
            keptHeight = true
        }
        guard keptHeight else { return }
        let whole = NSRange(location: line.startUTF16, length: min(line.lenUTF16, storage.length - line.startUTF16))
        let paragraph = (storage.attribute(.paragraphStyle, at: line.startUTF16, effectiveRange: nil) as? NSParagraphStyle)?
            .mutableCopy() as? NSMutableParagraphStyle ?? NSMutableParagraphStyle()
        paragraph.minimumLineHeight = textSize * Self.lineHeightMultiple
        storage.addAttribute(.paragraphStyle, value: paragraph, range: whole)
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
}
