import Foundation
import InkunoCore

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

    /// Finds every figure of `text`, in text order: ```mermaid blocks, `$$` blocks, and inline `$…$` runs,
    /// by the core's rules (`noteFigures`). An invalid inline run is still found: the cache reports the failure.
    static func detect(text: String) -> [FigureBlock] {
        InkunoCore.noteFigures(text: text).map { figure in
            FigureBlock(
                kind: FigureKind(figure.kind),
                source: figure.source,
                lines: Int(figure.firstLine)...Int(figure.lastLine),
                range: NSRange(location: Int(figure.startUtf16), length: Int(figure.lenUtf16))
            )
        }
    }

    /// `detect(text:)`; `layouts` is not read (the core reads the lines itself). Kept for the editor's callers.
    static func detect(layouts: [LineLayout], text: String) -> [FigureBlock] {
        detect(text: text)
    }
}

extension FigureKind {
    /// The editor's kind of a core figure kind.
    init(_ core: InkunoCore.FigureInfoKind) {
        switch core {
        case .mermaid: self = .mermaid
        case .mathDisplay: self = .mathDisplay
        case .mathInline: self = .mathInline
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
    /// The figure's source shows (`FigureLayout.isLive`): the caret is in its lines, or they are revealed. The
    /// figure then previews below its lines (block figures and inline math alike), never over the source.
    let live: Bool
    /// A live inline formula's preview: its x in the line's preview row, from the column's left edge. Formulas of one line
    /// preview side by side (`FigureLayout.build`); a block figure's is 0.
    var previewX: CGFloat = 0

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
    /// The room reserved after a figure's last line, keyed by its first line: a block's, or a live inline formula's
    /// preview under its line.
    let spacing: [Int: CGFloat]
    /// The width an off-caret inline run reserves with a kern, keyed by the run's location. A live run reserves none:
    /// its source shows as typed.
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
    /// The pixels a formula's PNG has per point of its natural size. `render_math` draws the SVG at three times
    /// its size, and `inkuno-figures`' `sharpen` doubles the SVG first, so the PNG is six pixels to the point
    /// (measured with the engine: 6.00 for every formula and size; the figure's own point size is what the desktop
    /// draws). Dividing by anything else makes a formula's box and its drawing too large.
    static let mathPixelsPerPoint: CGFloat = 6
    /// The pixels per point of a diagram's probe: `render_mermaid` at width 0 draws it at twice its natural size.
    static let mermaidProbePixelsPerPoint: CGFloat = 2

    /// A rendered image's size in points, from its pixel size and the pixels per point it was drawn at. Pure.
    static func naturalPoints(pixels: CGSize, pixelsPerPoint: CGFloat) -> CGSize {
        guard pixelsPerPoint > 0 else { return .zero }
        return CGSize(width: pixels.width / pixelsPerPoint, height: pixels.height / pixelsPerPoint)
    }

    /// Whether a figure's source shows: the caret is in its lines, or its lines are revealed (the block menu's Show
    /// Markdown). The one rule for both the layout and the styler, so `PlacedFigure.live` always matches what the
    /// styler hides. The "Show Markdown on the live line" setting does not gate it: a tap on a figure shows its
    /// source for editing whatever the setting. Pure.
    static func isLive(_ figure: FigureBlock, caretLine: Int?, revealedLines: Set<Int>) -> Bool {
        if let caretLine, figure.lines.contains(caretLine) { return true }
        return !revealedLines.isDisjoint(with: figure.lines)
    }

    /// Scales `size` down to `columnWidth` when it is wider, keeping its aspect; a size that fits is unchanged.
    /// Inline math never overflows the text column this way. Pure.
    static func capToColumn(_ size: CGSize, columnWidth: CGFloat) -> CGSize {
        guard size.width > columnWidth, columnWidth > 0, size.width > 0 else { return size }
        let scale = columnWidth / size.width
        return CGSize(width: columnWidth, height: size.height * scale)
    }

    /// The size of an off-caret inline formula in its line: its natural height, capped at `maxInlineShare` of the
    /// line, its width by aspect, then capped to the column. A render still loading takes the source's estimated
    /// aspect at the line's height. Pure.
    static func inlineSize(entry: FigureCache.Entry, source: String, lineHeight: CGFloat, columnWidth: CGFloat) -> CGSize {
        var height = min(lineHeight, maxInlineShare * lineHeight)
        var aspect = max(1, CGFloat(source.count) * 0.55)
        if case .ready(_, let pixels) = entry {
            if pixels.height > 0 {
                height = min(naturalPoints(pixels: pixels, pixelsPerPoint: mathPixelsPerPoint).height,
                             maxInlineShare * lineHeight)
            }
            if pixels.height > 0, pixels.width > 0 {
                aspect = pixels.width / pixels.height
            }
        }
        return capToColumn(CGSize(width: height * aspect, height: height), columnWidth: columnWidth)
    }

    /// The size of a live inline formula's preview below its line: its natural size, capped to the column width.
    /// Loading, it holds two lines' height at the source's estimated aspect. Pure.
    static func inlinePreviewSize(entry: FigureCache.Entry, source: String, lineHeight: CGFloat,
                                  columnWidth: CGFloat) -> CGSize {
        if case .ready(_, let pixels) = entry {
            let natural = naturalPoints(pixels: pixels, pixelsPerPoint: mathPixelsPerPoint)
            if natural.width > 0, natural.height > 0 {
                return capToColumn(natural, columnWidth: columnWidth)
            }
        }
        let height = 2 * lineHeight
        let aspect = max(1, CGFloat(source.count) * 0.55)
        return capToColumn(CGSize(width: height * aspect, height: height), columnWidth: columnWidth)
    }

    /// Builds the layout: `lookup` is the cache's synchronous entry (it kicks off missing renders).
    /// `caretLine` is the caret's line and `revealedLines` the lines the block menu revealed; together they decide
    /// each figure's `live` (`isLive`). `tables` are the note's table blocks (`MarkdownLayoutProvider`'s `tableBlocks`)
    /// and `showMarkersOnCaretLine` the styler's setting: a formula inside a table is live exactly when its table is
    /// (`MarkdownStyler.tableIsLive`), and a live one draws no view, since the table shows its raw Markdown.
    /// `columnWidth` is the text width in points, `scale` the screen scale, `ink` the text colour.
    static func build(figures: [FigureBlock], caretLine: Int?, revealedLines: Set<Int> = [],
                      tables: [ClosedRange<Int>] = [], showMarkersOnCaretLine: Bool = true,
                      columnWidth: CGFloat, scale: CGFloat,
                      dark: Bool, ink: FigureCache.Ink, bodySize: CGFloat,
                      lookup: (FigureCache.Request) -> FigureCache.Entry) -> FigureLayout {
        var placed: [PlacedFigure] = []
        var spacing: [Int: CGFloat] = [:]
        var inlineWidths: [Int: CGFloat] = [:]
        var entries: [FigureBlock: FigureCache.Entry] = [:]
        // The live previews of each line: the width its row has taken, and the row's height (the tallest preview).
        var previewRuns: [Int: CGFloat] = [:]
        var previewHeights: [Int: CGFloat] = [:]
        for figure in figures {
            let table: ClosedRange<Int>? = figure.kind == .mathInline
                ? tables.first(where: { $0.contains(figure.lines.lowerBound) }) : nil
            let live: Bool
            if let table {
                live = MarkdownStyler.tableIsLive(table, caretLine: caretLine, revealedLines: revealedLines,
                                                  showMarkersOnCaretLine: showMarkersOnCaretLine)
            } else {
                live = isLive(figure, caretLine: caretLine, revealedLines: revealedLines)
            }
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
                if table != nil, live {
                    // A live table shows its raw Markdown: the formula's source is the table's text, with no preview
                    // and no room, so nothing is placed (the styler hides nothing, and no view is drawn).
                    continue
                }
                let lineHeight = MarkdownStyler.bodyLineHeight(size: bodySize)
                if live {
                    // The source shows in its line, so the formula previews below the line as a block does: the
                    // line reserves the preview's room (the styler reads `spacing` on the run's line) and the view
                    // sits under it. Nothing draws over the source. The preview is the formula's inline size, as off the
                    // caret, and the formulas of one line preview side by side in one row, which the row's height holds.
                    let size = inlineSize(entry: entry, source: figure.source, lineHeight: lineHeight,
                                          columnWidth: columnWidth)
                    let line = figure.lines.lowerBound
                    // ponytail: a row wider than the column keeps its last formulas at the column's right edge, overlapping.
                    let x = min(previewRuns[line, default: 0], max(0, columnWidth - size.width))
                    previewRuns[line] = x + size.width + gap
                    let height = size.height + headerHeight(entry: entry, live: true)
                    previewHeights[line] = max(previewHeights[line, default: 0], height)
                    placed.append(PlacedFigure(figure: figure, request: request,
                                               displaySize: CGSize(width: size.width, height: height),
                                               entry: entry, live: true, previewX: x))
                } else {
                    // Off the caret the run's source hides and the formula draws in its line, kerned to its width.
                    let size = inlineSize(entry: entry, source: figure.source, lineHeight: lineHeight,
                                          columnWidth: columnWidth)
                    inlineWidths[figure.range.location] = size.width
                    placed.append(PlacedFigure(figure: figure, request: request, displaySize: size,
                                               entry: entry, live: false))
                }
            }
        }
        // A line's preview row reserves the room of its tallest formula.
        for (line, height) in previewHeights {
            spacing[line] = gap + height + gap
        }
        return FigureLayout(placed: placed, spacing: spacing, inlineWidths: inlineWidths, entries: entries)
    }

    /// The room over a block figure: the magnifier's band when it is drawn (the caption shares it), else the
    /// Preview caption on the caret, else none.
    static func headerHeight(entry: FigureCache.Entry, live: Bool) -> CGFloat {
        if case .ready = entry { return magnifierBand }
        return live ? captionHeight : 0
    }

    /// The display size of a block figure and the entry that draws it. The probe (rendered at width 0) gives the
    /// natural size, in the pixels per point its kind draws at; the final render targets the display width.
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
        let probeRate = figure.kind == .mathDisplay ? mathPixelsPerPoint : mermaidProbePixelsPerPoint
        let natural = naturalPoints(pixels: pixels, pixelsPerPoint: probeRate)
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
