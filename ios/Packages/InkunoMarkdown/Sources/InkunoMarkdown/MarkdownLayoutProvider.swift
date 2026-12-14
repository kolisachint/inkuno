import Foundation

// The contract between the live editor and the Markdown layer. `CoreMarkdownProvider` implements it on
// the Rust core (`InkunoCore`, UniFFI). Offsets are UTF-16 units.

/// What a source line is, for styling.
public enum LineKind: Equatable {
    case para
    case heading
    case bullet
    case ordered
    case task(checked: Bool)
    case quote
    case fence
    case code
    case rule
    case table
    case meta
    /// The underline of a setext heading (`===` or `---` under a text line). Its whole text is its marker:
    /// hidden off the caret line, shown raw on it. The text line above it is a `.heading`.
    case setext
}

/// One source line. `lenUTF16` counts the trailing "\n", so the lines tile the text: a text that ends
/// in "\n" ends with an empty line, and an empty text has one empty line.
public struct LineLayout: Equatable {
    public var startUTF16: Int
    public var lenUTF16: Int
    public var kind: LineKind
    /// 1 to 6 for headings, 0 otherwise.
    public var headingLevel = 0
    /// The block marker at the start of the line ("## ", "  - [ ] ", "> ", "```"), counted from the line
    /// start, indentation included. Zero when there is none. For an ordered item this is the number and
    /// its dot; the editor keeps it visible.
    public var markerLenUTF16 = 0
    /// True for the fence lines and the code lines between them.
    public var inCodeBlock = false
    /// The info string of the block a code line is in ("rust"), empty otherwise. Picks the colouring.
    public var codeLang = ""
    /// The lines of the fenced code block the line is in, its fences included; nil when it is in none.
    public var codeBlock: ClosedRange<Int>?
    /// The lines of the table block the line is in (the run of table lines around it); nil off a table.
    public var tableBlock: ClosedRange<Int>?
    /// The kind of the callout the line belongs to ("note", "warning"…): the nearest `> [!TYPE]` line at or
    /// above it in its run of quote lines. Nil off a callout.
    public var callout: String?
    /// On a callout's opening line, its `[!TYPE]` marker, relative to the line start. Nil on the other lines.
    public var calloutMarker: Range<Int>?
    /// The block marker hidden off the live line, relative to the line start: a list item keeps its
    /// indentation, so the nesting shows, and an ordered item its number (empty then).
    public var hiddenMarker: Range<Int> = 0..<0
    /// The kind of the block the line holds: a quoted line's fence, code line or table row holds its block (`.fence`,
    /// `.code`, `.table`), while `kind` stays `.quote` for its bar and callout. `.para` on the other lines.
    public var inner: LineKind = .para
    /// The UTF-16 length of the quote markers at the start of the line (`> `); 0 when the line is not quoted.
    public var quotePrefixUTF16 = 0

    /// The kind the block styling reads: the block a quoted fence, code line or table row holds, else `kind`.
    /// A quote's bar and callout still read `kind`.
    public var content: LineKind {
        guard quotePrefixUTF16 > 0 else { return kind }
        switch inner {
        case .fence, .code, .table: return inner
        default: return kind
        }
    }

    /// Public, since the memberwise init of a package type is internal.
    public init(startUTF16: Int, lenUTF16: Int, kind: LineKind, headingLevel: Int = 0, markerLenUTF16: Int = 0, inCodeBlock: Bool = false, codeLang: String = "", codeBlock: ClosedRange<Int>? = nil, tableBlock: ClosedRange<Int>? = nil, callout: String? = nil, calloutMarker: Range<Int>? = nil, hiddenMarker: Range<Int> = 0..<0, inner: LineKind = .para, quotePrefixUTF16: Int = 0) {
        self.startUTF16 = startUTF16
        self.lenUTF16 = lenUTF16
        self.kind = kind
        self.headingLevel = headingLevel
        self.markerLenUTF16 = markerLenUTF16
        self.inCodeBlock = inCodeBlock
        self.codeLang = codeLang
        self.codeBlock = codeBlock
        self.tableBlock = tableBlock
        self.callout = callout
        self.calloutMarker = calloutMarker
        self.hiddenMarker = hiddenMarker
        self.inner = inner
        self.quotePrefixUTF16 = quotePrefixUTF16
    }
}

/// Bits of a `StyleRun`. The editor's own bits: `CoreMarkdownProvider` maps the core's bits onto them.
public enum StyleBit {
    public static let bold: UInt32 = 1 << 0
    public static let italic: UInt32 = 1 << 1
    public static let code: UInt32 = 1 << 2
    public static let strike: UInt32 = 1 << 3
    /// `[text](url)` and `[[wiki]]`: the text part.
    public static let link: UInt32 = 1 << 4
    /// `#tag`.
    public static let tag: UInt32 = 1 << 5
    /// `@2026-11-24`.
    public static let date: UInt32 = 1 << 6
    /// Syntax characters that are hidden off the live line: `**`, backticks, the brackets and URL of a link.
    public static let marker: UInt32 = 1 << 7
    /// Text that steps back but is still read: the address of a link. Hidden off the live line like a
    /// marker, except in front matter (`LineKind.meta`).
    public static let quiet: UInt32 = 1 << 8
    /// Code colouring, from `codeStyleRuns`: keyword, string, number, comment, type and function.
    public static let keyword: UInt32 = 1 << 9
    public static let string: UInt32 = 1 << 10
    public static let number: UInt32 = 1 << 11
    public static let comment: UInt32 = 1 << 12
    public static let type: UInt32 = 1 << 13
    public static let function: UInt32 = 1 << 14
    /// A task's chips, from `taskChipsOn`: its due date (plain, today, past), its priority and its repeat.
    public static let due: UInt32 = 1 << 15
    public static let dueToday: UInt32 = 1 << 16
    public static let dueLate: UInt32 = 1 << 17
    public static let p1: UInt32 = 1 << 18
    public static let p2: UInt32 = 1 << 19
    public static let p3: UInt32 = 1 << 20
    public static let repeats: UInt32 = 1 << 21
}

/// A span of one line, relative to the line start. Runs may overlap; their bits add up.
public struct StyleRun: Equatable {
    public var startUTF16: Int
    public var lenUTF16: Int
    public var bits: UInt32

    /// Public, since the memberwise init of a package type is internal.
    public init(startUTF16: Int, lenUTF16: Int, bits: UInt32) {
        self.startUTF16 = startUTF16
        self.lenUTF16 = lenUTF16
        self.bits = bits
    }
}

/// What Enter does on a line.
public enum EnterOutcome: Equatable {
    /// Insert a newline, then this text (a list continuation such as "- " or "2. ").
    case insert(String)
    /// The line is an empty list item: remove its block marker and insert no newline.
    case clear
    /// Ordinary Enter.
    case none
}

public protocol MarkdownLayoutProvider {
    /// The lines of `text`, in order.
    func documentLayout(_ text: String) -> [LineLayout]
    /// The embedded pictures (`![alt](src)`) of one line, without its newline. Offsets are relative to the line.
    func lineImages(line: String) -> [ImageRun]
    /// The inline spans of one line, without its newline. Offsets are relative to the line.
    func styleRuns(line: String) -> [StyleRun]
    /// The colouring of one line of a code block in language `lang`.
    func codeStyleRuns(line: String, lang: String) -> [StyleRun]
    /// What Enter does at `colUTF16` (relative to the line start) of `line`. `quoted`: the line is a quote line, so a
    /// code block it belongs to is inside the quote and Enter keeps the quote's markers.
    func onEnter(line: String, colUTF16: Int, inFence: Bool, quoted: Bool) -> EnterOutcome
    /// Indents (or outdents) every line the range touches. Returns the new text and the range that
    /// still covers the same lines.
    func indent(_ text: String, rangeUTF16: NSRange, outdent: Bool) -> (newText: String, newRange: NSRange)
}

extension Array where Element == LineLayout {
    /// The index of the line that holds `position`: the last line starting at or before it.
    /// Expects at least one line.
    public func lineIndex(containing position: Int) -> Int {
        var low = 0
        var high = count - 1
        while low < high {
            let mid = (low + high + 1) / 2
            if self[mid].startUTF16 <= position {
                low = mid
            } else {
                high = mid - 1
            }
        }
        return low
    }
}

extension Array where Element == LineLayout {
    /// The table blocks of the text, as the ranges of their lines, in order (`tableBlock(containing:)` of each table line).
    public var tableBlocks: [ClosedRange<Int>] {
        var blocks: [ClosedRange<Int>] = []
        for index in indices where self[index].content == .table {
            let block = tableBlock(containing: index)
            if block != blocks.last {
                blocks.append(block)
            }
        }
        return blocks
    }

    /// The fenced code blocks of the text, as the ranges of their lines with both fences, in order.
    public var codeBlocks: [ClosedRange<Int>] {
        var blocks: [ClosedRange<Int>] = []
        for line in self {
            if let block = line.codeBlock, block != blocks.last {
                blocks.append(block)
            }
        }
        return blocks
    }

    /// The fenced code block that holds line `index`, its fences included; nil when the line is in none.
    public func codeBlock(containing index: Int) -> ClosedRange<Int>? {
        indices.contains(index) ? self[index].codeBlock : nil
    }

    /// The lines of the table block that holds line `index` (a table line): the run of table lines around it.
    public func tableBlock(containing index: Int) -> ClosedRange<Int> {
        self[index].tableBlock ?? index...index
    }
}

extension MarkdownLayoutProvider {
    /// What Enter does on a line that is not a quote line (see `onEnter(line:colUTF16:inFence:quoted:)`).
    public func onEnter(line: String, colUTF16: Int, inFence: Bool) -> EnterOutcome {
        onEnter(line: line, colUTF16: colUTF16, inFence: inFence, quoted: false)
    }
}
