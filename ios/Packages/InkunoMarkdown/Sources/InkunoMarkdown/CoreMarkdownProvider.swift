import Foundation
import InkunoCore

// The live editor's Markdown layer, backed by the Rust core (`crates/inkuno-ffi`, UniFFI). The core's
// records use its own names and offsets; this adapter turns them into the editor's types. The core
// module is `InkunoCore` (ios/Generated, built by scripts/build-ios-core.sh). Its types are spelled
// `InkunoCore.X` where the editor has a type of the same name.

public struct CoreMarkdownProvider: MarkdownLayoutProvider {

    /// The core's bit of each style, read from the core once. Nothing here assumes the core's numbers.
    private static let coreBits = InkunoCore.styleBits()

    /// (core bit, editor bit) for each inline style the editor draws. Core styles with no editor bit
    /// (highlight, underline, checkboxes) are dropped.
    private static let bitMap: [(core: UInt32, editor: UInt32)] = [
        (coreBits.bold, StyleBit.bold),
        (coreBits.italic, StyleBit.italic),
        (coreBits.code, StyleBit.code),
        (coreBits.strike, StyleBit.strike),
        (coreBits.link, StyleBit.link),
        (coreBits.tag, StyleBit.tag),
        // The core dims the syntax characters (`**`, backticks, the brackets of a link).
        (coreBits.dim, StyleBit.marker),
        // The core's quiet text: the address of a link. Hidden off the caret line, except in front matter.
        (coreBits.quiet, StyleBit.quiet),
    ]

    /// (core bit, editor bit) for a code line's colouring. Only the colours and the italics of a comment:
    /// the core's code runs also carry `DIM` and `QUIET` on comments, which must not hide them.
    private static let codeBitMap: [(core: UInt32, editor: UInt32)] = [
        (coreBits.keyword, StyleBit.keyword),
        (coreBits.string, StyleBit.string),
        (coreBits.number, StyleBit.number),
        (coreBits.comment, StyleBit.comment),
        (coreBits.typeName, StyleBit.type),
        (coreBits.function, StyleBit.function),
        (coreBits.italic, StyleBit.italic),
    ]

    public func documentLayout(_ text: String) -> [LineLayout] {
        let lines = InkunoCore.documentLayout(text: text).lines
        func range(_ span: LineSpan?) -> ClosedRange<Int>? {
            span.map { Int($0.first)...Int($0.last) }
        }
        return lines.enumerated().map { index, line in
            let kind = LineKind(line.kind)
            let markerStart = Int(line.calloutMarkerStartUtf16)
            let hiddenStart = Int(line.hiddenMarkerStartUtf16)
            let inner = LineKind(line.inner)
            return LineLayout(
                startUTF16: Int(line.startUtf16),
                // The core's length leaves out the line break; the editor's counts it, except on the last line.
                lenUTF16: Int(line.lenUtf16) + (index < lines.count - 1 ? 1 : 0),
                kind: kind,
                headingLevel: Int(line.headingLevel),
                markerLenUTF16: Int(line.markerLenUtf16),
                inCodeBlock: line.inCodeBlock,
                codeLang: inner == .code ? line.codeLang : "",
                codeBlock: range(line.codeBlock),
                tableBlock: range(line.tableBlock),
                callout: line.callout,
                calloutMarker: line.calloutMarkerLenUtf16 > 0
                    ? markerStart..<markerStart + Int(line.calloutMarkerLenUtf16) : nil,
                hiddenMarker: hiddenStart..<hiddenStart + Int(line.hiddenMarkerLenUtf16),
                inner: inner,
                quotePrefixUTF16: Int(line.quotePrefixUtf16)
            )
        }
    }

    public func lineImages(line: String) -> [ImageRun] {
        InkunoCore.lineImages(line: line).map { image in
            ImageRun(startUTF16: Int(image.startUtf16), lenUTF16: Int(image.lenUtf16),
                      alt: image.alt, src: image.src)
        }
    }

    public func styleRuns(line: String) -> [StyleRun] {
        let runs = InkunoCore.lineStyleRuns(line: line).compactMap { run in
            Self.run(run.startUtf16, run.lenUtf16, run.bits, Self.bitMap)
        }
        return runs + Self.dateRuns(in: line) + Self.taskChipRuns(in: line)
    }

    /// The chips of a task line (`taskChipsOn`): its due date, priority and repeat, drawn as coloured pills. Tags
    /// already come with the core's tag bit.
    private static func taskChipRuns(in line: String) -> [StyleRun] {
        guard line.contains("[ ]") || line.contains("[x]") || line.contains("[X]") else { return [] }
        return InkunoCore.taskChipsOn(line: line, todayIso: DayISO.of(.now)).compactMap { chip in
            let bit: UInt32
            switch chip.kind {
            case "due": bit = StyleBit.due
            case "due-today": bit = StyleBit.dueToday
            case "due-late": bit = StyleBit.dueLate
            case "p1": bit = StyleBit.p1
            case "p2": bit = StyleBit.p2
            case "p3": bit = StyleBit.p3
            case "repeat": bit = StyleBit.repeats
            default: return nil
            }
            return StyleRun(startUTF16: Int(chip.startUtf16), lenUTF16: Int(chip.lenUtf16), bits: bit)
        }
    }

    public func codeStyleRuns(line: String, lang: String) -> [StyleRun] {
        InkunoCore.codeStyleRuns(line: line, lang: lang).compactMap { run in
            Self.run(run.startUtf16, run.lenUtf16, run.bits, Self.codeBitMap)
        }
    }


    public func onEnter(line: String, colUTF16: Int, inFence: Bool, quoted: Bool) -> EnterOutcome {
        switch InkunoCore.onEnterIn(line: line, colUtf16: UInt64(max(0, colUTF16)), inFence: inFence, quoted: quoted) {
        case .clear:
            return .clear
        case .insert(let text):
            // The core's text starts with the line break. A plain Enter is left to UIKit.
            guard text.hasPrefix("\n"), text != "\n" else { return .none }
            return .insert(String(text.dropFirst()))
        }
    }

    public func indent(_ text: String, rangeUTF16 range: NSRange, outdent: Bool) -> (newText: String, newRange: NSRange) {
        let edit = InkunoCore.indentLines(
            text: text,
            startUtf16: UInt64(range.location),
            endUtf16: UInt64(NSMaxRange(range)),
            outdent: outdent
        )
        let replaced = NSRange(
            location: Int(edit.startUtf16),
            length: Int(edit.endUtf16) - Int(edit.startUtf16)
        )
        let newText = (text as NSString).replacingCharacters(in: replaced, with: edit.replacement)
        let selection = NSRange(
            location: Int(edit.selectionStartUtf16),
            length: Int(edit.selectionEndUtf16) - Int(edit.selectionStartUtf16)
        )
        return (newText, selection)
    }

    private static func run(_ start: UInt64, _ length: UInt64, _ bits: UInt32, _ map: [(core: UInt32, editor: UInt32)]) -> StyleRun? {
        let editor = editorBits(bits, map)
        guard editor != 0 else { return nil }
        return StyleRun(startUTF16: Int(start), lenUTF16: Int(length), bits: editor)
    }

    /// The runs of the `@` words of `line` that name a day (`lineDateRuns`): `@2026-11-24`, `@tomorrow`.
    /// ponytail: the core has no date bit in its style runs yet, so the date runs come apart.
    private static func dateRuns(in line: String) -> [StyleRun] {
        guard line.contains("@") else { return [] }
        return InkunoCore.lineDateRuns(line: line, today: CoreDates.ymd(.now)).map { run in
            StyleRun(startUTF16: Int(run.startUtf16), lenUTF16: Int(run.lenUtf16), bits: StyleBit.date)
        }
    }

    /// The day a `@` word names: a whole day name or a written date, the words the styler reads as a date.
    /// Nil otherwise: the core completes prefixes ("mo" for Monday), but only a whole word is a day.
    public static func day(named word: String) -> InkunoCore.DateSuggestion? {
        InkunoCore.dayNamed(word: word, today: CoreDates.ymd(.now))
    }

    /// The editor's bits for the core bits of `bits`, through `map`.
    private static func editorBits(_ bits: UInt32, _ map: [(core: UInt32, editor: UInt32)]) -> UInt32 {
        map.reduce(into: UInt32(0)) { result, pair in
            if bits & pair.core != 0 {
                result |= pair.editor
            }
        }
    }

    /// Public, since the memberwise init of a package type is internal.
    public init() {}
}

extension LineKind {
    /// The editor's kind of a core line kind. The heading level is carried by `LineLayout.headingLevel`.
    public init(_ core: InkunoCore.LineKind) {
        switch core {
        case .para: self = .para
        case .heading: self = .heading
        case .bullet: self = .bullet
        case .ordered: self = .ordered
        case .task(let checked): self = .task(checked: checked)
        case .quote: self = .quote
        case .fence: self = .fence
        case .code: self = .code
        case .rule: self = .rule
        case .table: self = .table
        case .meta: self = .meta
        case .setext: self = .setext
        }
    }
}
