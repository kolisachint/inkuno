import Foundation

/// A Mermaid diagram or a math formula the editor draws. The v4 prototype draws them under their
/// block (or in the line, for inline math) instead of their Markdown source.
enum FigureKind: Hashable {
    /// A ```mermaid fenced block.
    case mermaid
    /// A `$$` display block, centred under its block.
    case mathDisplay
    /// An inline `$…$` run, drawn in the line.
    case mathInline

    /// The error the figure shows when its source does not render.
    var unreadable: String {
        switch self {
        case .mermaid: return "Unreadable figure"
        case .mathDisplay: return "Unreadable formula"
        case .mathInline: return "Unreadable formula"
        }
    }
}

/// A figure found in the text: its kind, its source, and where it sits.
struct FigureBlock: Hashable {
    let kind: FigureKind
    /// The diagram or formula source, without fences or dollars.
    let source: String
    /// The lines covered, fences included for block figures, the one line for inline math.
    let lines: ClosedRange<Int>
    /// The UTF-16 range covered: the whole block for block figures, the full `$…$` run for inline math.
    let range: NSRange

    /// Finds every figure of `text`: ```mermaid blocks, `$$` display blocks, and inline `$…$` runs.
    /// `layouts` must describe `text`. A fence that never closes opens no block, and `$…$` inside code
    /// or code spans is source, not a figure; an invalid inline run stays as source (no block here would
    /// wrongly figure-ize it, the cache reports the failure instead).
    static func detect(layouts: [LineLayout], text: String) -> [FigureBlock] {
        let lines = text.components(separatedBy: "\n")
        var found: [FigureBlock] = []
        var displayLines: Set<Int> = []
        for block in mathDisplayBlocks(layouts: layouts, lines: lines) {
            displayLines.formUnion(block.lines)
            found.append(block)
        }
        for block in layouts.codeBlocks {
            guard layouts[block.lowerBound].kind == .fence,
                  fenceInfo(lines[block.lowerBound]) == "mermaid"
            else { continue }
            let source = (block.lowerBound + 1..<block.upperBound).map { lines[$0] }.joined(separator: "\n")
            found.append(FigureBlock(
                kind: .mermaid,
                source: source,
                lines: block,
                range: blockRange(block, layouts: layouts)
            ))
        }
        for index in layouts.indices where !displayLines.contains(index) {
            let line = layouts[index]
            guard line.kind != .fence, line.kind != .code, !line.inCodeBlock else { continue }
            guard index < lines.count else { continue }
            found += inlineFigures(line: index, text: lines[index], startUTF16: line.startUTF16)
        }
        return found.sorted { $0.range.location < $1.range.location }
    }

    /// The UTF-16 range of a block's lines, the line breaks after each line included except the last line's.
    private static func blockRange(_ block: ClosedRange<Int>, layouts: [LineLayout]) -> NSRange {
        let start = layouts[block.lowerBound].startUTF16
        let last = layouts[block.upperBound]
        return NSRange(location: start, length: last.startUTF16 + last.lenUTF16 - start)
    }

    /// The info word of a fence line ("mermaid" of "```mermaid"), lowercased, else nil.
    private static func fenceInfo(_ line: String) -> String? {
        var rest = line.drop { $0 == " " || $0 == "\t" }
        guard rest.first == "`" || rest.first == "~" else { return nil }
        let fence = rest.first!
        rest = rest.drop { $0 == fence }
        return rest.split(separator: " ", maxSplits: 1).first.map { $0.lowercased() }
    }

    /// The `$$` display blocks: a `$$…$$` line on its own, or an opener line starting with `$$` up to the
    /// next line starting with `$$`. Lines in code blocks are not math. An opener with no closer is source.
    static func mathDisplayBlocks(layouts: [LineLayout], lines: [String]) -> [FigureBlock] {
        var found: [FigureBlock] = []
        var index = 0
        while index < layouts.count, index < lines.count {
            let line = layouts[index]
            guard !line.inCodeBlock, line.kind != .fence, line.kind != .code else {
                index += 1
                continue
            }
            let trimmed = lines[index].trimmingCharacters(in: .whitespaces)
            guard trimmed.hasPrefix("$$") else {
                index += 1
                continue
            }
            if let single = Self.singleDisplay(trimmed) {
                found.append(FigureBlock(
                    kind: .mathDisplay,
                    source: single,
                    lines: index...index,
                    range: NSRange(location: line.startUTF16, length: line.lenUTF16)
                ))
                index += 1
                continue
            }
            var end = index + 1
            while end < layouts.count, end < lines.count {
                let candidate = layouts[end]
                if !candidate.inCodeBlock, candidate.kind != .fence, candidate.kind != .code,
                   lines[end].trimmingCharacters(in: .whitespaces).hasPrefix("$$") {
                    break
                }
                end += 1
            }
            guard end < layouts.count, end < lines.count else { break }
            let opener = String(trimmed.dropFirst(2))
            let body = ([opener] + (index + 1..<end).map { lines[$0] }).joined(separator: "\n")
            found.append(FigureBlock(
                kind: .mathDisplay,
                source: body,
                lines: index...end,
                range: blockRange(index...end, layouts: layouts)
            ))
            index = end + 1
        }
        return found
    }

    /// The formula of a `$$…$$` line on its own, nil when the line is not one.
    private static func singleDisplay(_ trimmed: String) -> String? {
        guard trimmed.hasPrefix("$$"), trimmed.hasSuffix("$$"), trimmed.count >= 4 else { return nil }
        let inner = String(trimmed.dropFirst(2).dropLast(2))
        guard !inner.contains("$$") else { return nil }
        return inner
    }

    /// A `$…$` run: an opening `$` with a non-space after it, up to a non-space before the closing `$`,
    /// on one line. Neither dollar touches another dollar, and the opener is not an escape or `$$`.
    private static let inlineMath = try? NSRegularExpression(
        pattern: #"(?:^|(?<![\$\n\\]))\$(?=\S)([^$\n]*?\S)\$(?!\$)"#
    )
    /// A code span on one line: `` `…` `` or ` ``…`` `, which never holds a formula.
    private static let codeSpan = try? NSRegularExpression(pattern: "`+[^`\n]*`+")

    /// The inline formulas of one line: their inner source and the full `$…$` range in the text.
    static func inlineFigures(line: Int, text: String, startUTF16: Int) -> [FigureBlock] {
        guard let inlineMath, text.contains("$") else { return [] }
        let lineNSString = text as NSString
        let full = NSRange(location: 0, length: lineNSString.length)
        let spans = (codeSpan?.matches(in: text, range: full) ?? []).map { $0.range }
        return inlineMath.matches(in: text, range: full).compactMap { match -> FigureBlock? in
            let inner = match.range(at: 1)
            guard inner.location != NSNotFound,
                  !spans.contains(where: { NSIntersectionRange($0, match.range).length > 0 })
            else { return nil }
            let source = lineNSString.substring(with: inner)
            return FigureBlock(
                kind: .mathInline,
                source: source,
                lines: line...line,
                range: NSRange(location: startUTF16 + match.range.location, length: match.range.length)
            )
        }
    }
}

/// Where the editor draws one figure: its display size, and whether its source shows (its line is live).
struct PlacedFigure: Equatable {
    let figure: FigureBlock
    /// The request that renders the figure at its display size.
    let request: FigureCache.Request
    /// The image size in points. A block wider than the column scrolls sideways at this size.
    let displaySize: CGSize
    /// The render this size draws: ready, loading, or failed.
    let entry: FigureCache.Entry
    /// The caret is in the figure's lines: the source shows above it as Preview.
    let live: Bool

    /// The larger render the fullscreen viewer zooms into: formulas at 30 pt, diagrams twice as wide.
    var largeRequest: FigureCache.Request {
        var large = request
        switch figure.kind {
        case .mermaid:
            large.widthPx = min(2400, max(large.widthPx * 2, 1200))
        case .mathDisplay, .mathInline:
            large.display = true
            large.sizePt = 30
        }
        return large
    }
}

/// The layout of a note's figures: what the styler hides and reserves, and what the views draw.
/// Built fresh on every styling pass from the cache's synchronous lookups; a render that lands rebuilds it.
struct FigureLayout: Equatable {
    /// The figures to draw, in text order.
    let placed: [PlacedFigure]
    /// The room reserved after a block's last line, keyed by the block's first line.
    let spacing: [Int: CGFloat]
    /// The width an inline run reserves with a kern, keyed by the run's location.
    let inlineWidths: [Int: CGFloat]
    /// The entry each placed figure draws, keyed by the figure.
    let entries: [FigureBlock: FigureCache.Entry]

    /// The gap above a figure and below it, in points.
    static let gap: CGFloat = 8
    /// The height of the Preview caption over a live figure.
    static let captionHeight: CGFloat = 20
    /// The band over a drawn block figure that holds its magnifier at the right (prototype v4, Full screen):
    /// the button never covers the figure. The Preview caption of a live figure sits in the same band.
    static let magnifierBand: CGFloat = 36
    /// The height of an error box ("Unreadable figure" + Show source).
    static let errorHeight: CGFloat = 64
    /// The estimated height of a block figure while its render lands.
    static let estimatedBlockHeight: CGFloat = 140
    /// Inline math never grows past this share of the line height.
    static let maxInlineShare: CGFloat = 1.6

    /// Builds the layout: `lookup` is the cache's synchronous entry (it kicks off missing renders).
    /// `columnWidth` is the text width in points, `scale` the screen scale, `ink` the text colour.
    static func build(figures: [FigureBlock], caretLine: Int?, columnWidth: CGFloat, scale: CGFloat,
                      dark: Bool, ink: FigureCache.Ink, bodySize: CGFloat,
                      lookup: (FigureCache.Request) -> FigureCache.Entry) -> FigureLayout {
        var placed: [PlacedFigure] = []
        var spacing: [Int: CGFloat] = [:]
        var inlineWidths: [Int: CGFloat] = [:]
        var entries: [FigureBlock: FigureCache.Entry] = [:]
        for figure in figures {
            let live = figure.lines.contains(caretLine ?? -1)
            switch figure.kind {
            case .mermaid, .mathDisplay:
                let sized = blockSize(
                    figure: figure, columnWidth: columnWidth, scale: scale, dark: dark,
                    ink: ink, bodySize: bodySize, lookup: lookup
                )
                entries[figure] = sized.entry
                // An unreadable block is an error box, not its source; on the caret the error drops its
                // Show source button (the source already shows above it).
                let height = sized.size.height + headerHeight(entry: sized.entry, live: live)
                placed.append(PlacedFigure(figure: figure, request: sized.request,
                                            displaySize: CGSize(width: sized.size.width, height: height),
                                            entry: sized.entry, live: live))
                spacing[figure.lines.lowerBound] = gap + height + gap
            case .mathInline:
                let request = FigureCache.Request(
                    kind: figure.kind, source: figure.source, dark: dark,
                    widthPx: Int((columnWidth * scale).rounded()), display: false, ink: ink, sizePt: bodySize
                )
                let entry = lookup(request)
                entries[figure] = entry
                if case .failed = entry {
                    // An invalid inline run stays as source.
                    continue
                }
                let lineHeight = bodySize * MarkdownStyler.lineHeightMultiple
                // The core renders math at three times the size: a third of its pixels is the display size.
                let height: CGFloat
                if case .ready(_, let pixels) = entry, pixels.height > 0 {
                    height = min(pixels.height / 3, maxInlineShare * lineHeight)
                } else {
                    height = min(lineHeight, maxInlineShare * lineHeight)
                }
                let aspect: CGFloat
                if case .ready(_, let pixels) = entry, pixels.height > 0, pixels.width > 0 {
                    aspect = pixels.width / pixels.height
                } else {
                    aspect = max(1, CGFloat(figure.source.count) * 0.55)
                }
                let width = height * aspect
                if !live {
                    inlineWidths[figure.range.location] = width
                }
                placed.append(PlacedFigure(figure: figure, request: request,
                                           displaySize: CGSize(width: width, height: height),
                                           entry: entry, live: live))
            }
        }
        return FigureLayout(placed: placed, spacing: spacing, inlineWidths: inlineWidths, entries: entries)
    }

    /// The room over a block figure: the magnifier's band when it is drawn (the caption shares it), else the
    /// Preview caption on the caret, else none.
    static func headerHeight(entry: FigureCache.Entry, live: Bool) -> CGFloat {
        if case .ready = entry { return magnifierBand }
        return live ? captionHeight : 0
    }

    /// The display size of a block figure and the entry that draws it. The probe (rendered at width 0, twice
    /// the SVG's natural size) gives the natural size; the final render targets the display width.
    static func blockSize(figure: FigureBlock, columnWidth: CGFloat, scale: CGFloat, dark: Bool,
                          ink: FigureCache.Ink, bodySize: CGFloat,
                          lookup: (FigureCache.Request) -> FigureCache.Entry)
        -> (size: CGSize, entry: FigureCache.Entry, request: FigureCache.Request) {
        let probe = FigureCache.Request(
            kind: figure.kind, source: figure.source, dark: dark, widthPx: 0,
            display: figure.kind == .mathDisplay, ink: ink,
            sizePt: figure.kind == .mathDisplay ? bodySize : 16
        )
        let probed = lookup(probe)
        guard case .ready(_, let pixels) = probed, pixels.width > 0, pixels.height > 0 else {
            if case .failed = probed {
                return (CGSize(width: columnWidth, height: errorHeight), probed, probe)
            }
            return (CGSize(width: columnWidth, height: estimatedBlockHeight), probed, probe)
        }
        // The probe renders at twice the SVG's natural size: half its pixels are the natural size in units,
        // and a unit draws as a point.
        let natural = CGSize(width: pixels.width / 2, height: pixels.height / 2)
        let size = displaySize(natural: natural, columnWidth: columnWidth)
        let request = FigureCache.Request(
            kind: figure.kind, source: figure.source, dark: dark,
            widthPx: max(1, Int((size.width * scale).rounded())),
            display: figure.kind == .mathDisplay, ink: ink,
            sizePt: figure.kind == .mathDisplay ? bodySize : 16
        )
        let entry = lookup(request)
        return (size, entry, request)
    }

    /// The size a natural diagram or formula draws at in a column: its natural size when it fits, the column
    /// width down to a 0.75 scale, else 0.75 in a sideways scroll. Pure, so the tests read it without renders.
    static func displaySize(natural: CGSize, columnWidth: CGFloat) -> CGSize {
        guard natural.width > 0, natural.height > 0, columnWidth > 0 else {
            return CGSize(width: columnWidth, height: estimatedBlockHeight)
        }
        if natural.width <= columnWidth {
            return natural
        }
        if columnWidth / natural.width >= 0.75 {
            return CGSize(width: columnWidth, height: columnWidth * natural.height / natural.width)
        }
        let width = natural.width * 0.75
        return CGSize(width: width, height: width * natural.height / natural.width)
    }
}
