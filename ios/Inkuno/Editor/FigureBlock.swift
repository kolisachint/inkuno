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
                let lineHeight = MarkdownStyler.bodyLineHeight(size: bodySize)
                let height: CGFloat
                if case .ready(_, let pixels) = entry, pixels.height > 0 {
                    height = min(naturalPoints(pixels: pixels, pixelsPerPoint: mathPixelsPerPoint).height,
                                 maxInlineShare * lineHeight)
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
