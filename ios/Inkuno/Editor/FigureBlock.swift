import Foundation

/// A Mermaid diagram or a math formula the editor draws. The v4 prototype draws them under their
/// block (or in the line, for inline math) instead of their Markdown source.
enum FigureKind: Equatable {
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
struct FigureBlock: Equatable {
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
