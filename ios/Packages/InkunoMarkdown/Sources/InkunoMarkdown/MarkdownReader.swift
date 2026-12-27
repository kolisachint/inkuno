import InkunoCore
import SwiftUI
import UIKit

/// How a read-only note is shown: which lines show their Markdown markers. The same three modes as the
/// desktop's `inkuno_markdown::reader::Mode`.
public enum MarkdownReaderMode: String, CaseIterable, Identifiable, Sendable {
    /// No markers: the note reads as a page, and a tap opens a link.
    case read
    /// The tapped line shows its markers, as in Inkuno's editor.
    case live
    /// Every line shows its markers.
    case source

    public var id: String { rawValue }

    /// The mode's name, for a picker.
    public var title: String {
        switch self {
        case .read: "Read"
        case .live: "Live"
        case .source: "Source"
        }
    }
}

/// A heading of the note, for an outline.
public struct MarkdownHeading: Equatable, Identifiable, Sendable {
    /// 1 to 6.
    public let level: Int
    public let title: String
    /// The 0-based line it is on: give it to `MarkdownReaderController.reveal(line:)`.
    public let line: Int
    public var id: Int { line }
}

/// A read-only view of a Markdown note, drawn the way Inkuno's editor draws it: the same styling, figures,
/// tables and pictures, with no change allowed. Other apps (hoomate) show documents with it.
///
/// ponytail: the figure and picture placement is a copy of `MarkdownEditorController`'s, without the editing.
/// Both draw from `MarkdownStyler`, `FigureLayout` and `ImageLayout`, so they stay alike; moving the editor's
/// placement here as well would let them share it.
@MainActor
public final class MarkdownReaderController: NSObject, UIGestureRecognizerDelegate {
    private let provider: MarkdownLayoutProvider
    public let figureCache = FigureCache()
    public let imageCache = ImageCache()

    /// A tap on a wiki link, a note link or a tag (in Read, or off the live line): the link and its source text.
    /// A web address opens in the browser and a heading scrolls this note, so the host is not asked for those.
    public var onOpenLink: ((_ link: InkunoCore.LinkInfo, _ markup: String) -> Void)?
    /// The magnifier of a figure: its rendered image, for a fullscreen viewer.
    public var onViewFigure: ((UIImage) -> Void)?
    /// The folder the note is in: relative picture paths resolve against it.
    public var noteDirectory: URL?
    /// The root no picture is read outside of: paths with a leading `/` resolve against it.
    public var root: URL?

    public var mode: MarkdownReaderMode = .read {
        didSet {
            if oldValue != mode { restyleAll() }
        }
    }

    /// The Settings text size in points, before Dynamic Type scales it.
    public var textSize: CGFloat = 16 {
        didSet {
            if oldValue != textSize { restyleAll() }
        }
    }

    public private(set) lazy var textView: ReaderTextView = makeTextView()

    private var layouts: [LineLayout] = [LineLayout(startUTF16: 0, lenUTF16: 0, kind: .para)]
    /// The line that shows its markers in Live: the last one tapped.
    private var liveLine: Int?
    private var figures: [FigureBlock] = []
    private var figureLayout = FigureLayout(placed: [], spacing: [:], inlineWidths: [:], entries: [:])
    private var figureViews: [Int: FigureView] = [:]
    private var images: [EmbeddedImage] = []
    private var imageLayout = ImageLayout(placed: [], spacing: [:])
    private var imageViews: [Int: NoteImageView] = [:]
    private var styledColumnWidth: CGFloat = 0
    private let glyphLayout = MarkdownLayoutDelegate()
    private var figureObserver: UUID?
    private var imageObserver: UUID?
    /// A styling pass for landed figures and pictures is on its way.
    private var mediaPassPending = false
    /// How long landings wait for each other before their shared styling pass.
    private static let mediaPassDelay: TimeInterval = 0.1

    public init(provider: MarkdownLayoutProvider = CoreMarkdownProvider()) {
        self.provider = provider
        super.init()
    }

    private var scaledTextSize: CGFloat {
        InkType.scaledSize(textSize, compatibleWith: textView.traitCollection)
    }

    private func makeTextView() -> ReaderTextView {
        let view = ReaderTextView(usingTextLayoutManager: true)
        view.isEditable = false
        view.isSelectable = true
        view.accessibilityIdentifier = "reader.text"
        view.backgroundColor = UIColor(InkColor.sheet)
        view.tintColor = UIColor(InkColor.accent)
        view.textContainerInset = UIEdgeInsets(top: 12, left: 0, bottom: 24, right: MarkdownLayoutFragment.commentDotMargin)
        view.textContainer.lineFragmentPadding = 0
        view.textLayoutManager?.delegate = glyphLayout
        view.alwaysBounceVertical = true
        view.onTraitChange = { [weak self] in
            self?.figureCache.reset()
            self?.restyleAll()
        }
        view.onLayout = { [weak self] in self?.textViewDidLayout() }
        figureObserver = figureCache.observeChanges { [weak self] in self?.mediaDidLand() }
        imageObserver = imageCache.observeChanges { [weak self] in self?.mediaDidLand() }
        let tap = UITapGestureRecognizer(target: self, action: #selector(handleTap(_:)))
        tap.cancelsTouchesInView = false
        tap.delegate = self
        view.addGestureRecognizer(tap)
        return view
    }

    // MARK: Text

    /// Shows `text` when it differs from the view, from the top.
    public func show(text: String) {
        guard textView.textStorage.string != text else { return }
        textView.text = text
        liveLine = nil
        restyleAll()
        textView.setContentOffset(.zero, animated: false)
    }

    /// The text shown, to copy.
    public var text: String { textView.textStorage.string }

    /// The headings of the note, in order.
    public var outline: [MarkdownHeading] {
        layouts.indices.compactMap { index in
            let line = layouts[index]
            guard line.kind == .heading, line.headingLevel > 0 else { return nil }
            let raw = lineText(index)
            let skip = min(line.markerLenUTF16, (raw as NSString).length)
            let title = (raw as NSString).substring(from: skip).trimmingCharacters(in: .whitespacesAndNewlines)
            return MarkdownHeading(level: line.headingLevel, title: title, line: index)
        }
    }

    /// Scrolls to `line` (0-based), its top at the top of the view.
    public func reveal(line: Int) {
        guard !layouts.isEmpty else { return }
        let index = min(max(0, line), layouts.count - 1)
        if mode == .live, liveLine != index {
            liveLine = index
            restyleAll()
        }
        guard let frame = segmentFrame(for: NSRange(location: layouts[index].startUTF16, length: 0)) else { return }
        let top = max(0, min(frame.minY - textView.textContainerInset.top,
                             textView.contentSize.height - textView.bounds.height))
        textView.setContentOffset(CGPoint(x: 0, y: top), animated: true)
    }

    /// Restyles the whole note: after a load, a mode change, a size or an appearance change.
    public func restyleAll() {
        layouts = provider.documentLayout(textView.textStorage.string)
        if let line = liveLine, line >= layouts.count { liveLine = nil }
        style(Array(layouts.indices))
    }

    // MARK: Styling

    /// The line whose markers show, and the lines that show theirs whatever the caret: one by mode.
    private var caretLine: Int? { mode == .live ? liveLine : nil }
    private var revealedLines: Set<Int> { mode == .source ? Set(layouts.indices) : [] }

    private func style(_ lines: [Int]) {
        styledColumnWidth = textView.textContainer.size.width
        refreshFigureLayout()
        refreshImageLayout()
        let styler = MarkdownStyler(
            provider: provider,
            textSize: scaledTextSize,
            showMarkersOnCaretLine: mode != .read,
            traits: textView.traitCollection,
            figureLayout: figureLayout,
            imageLayout: imageLayout
        )
        styler.style(textView.textStorage, layouts: layouts, lines: lines, caretLine: caretLine,
                     revealedLines: revealedLines)
        syncFigureViews()
        syncImageViews()
    }

    /// A figure or picture landed. The pass restyles every figure and picture line, so landings close together share
    /// one: a pass for each kept the main thread busy for as long as a note with many figures rendered.
    private func mediaDidLand() {
        guard !mediaPassPending else { return }
        mediaPassPending = true
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.mediaPassDelay) { [weak self] in
            guard let self else { return }
            self.mediaPassPending = false
            self.restyleMedia()
        }
    }

    private func restyleMedia() {
        guard textView.window != nil else { return }
        style(Array(Set(figures.flatMap(\.lines)).union(images.map(\.line))))
    }

    private func textViewDidLayout() {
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

    private func lineText(_ index: Int) -> String {
        let line = layouts[index]
        let text = textView.textStorage.string as NSString
        let length = max(0, min(line.lenUTF16, text.length - line.startUTF16))
        return text.substring(with: NSRange(location: line.startUTF16, length: length))
            .trimmingCharacters(in: .newlines)
    }

    // MARK: Figures

    private func refreshFigureLayout() {
        figures = FigureBlock.detect(layouts: layouts, text: textView.textStorage.string)
        // A block figure takes two renders: its probe and its final size.
        figureCache.needed = figures.count * 2
        let traits = textView.traitCollection
        let scale = traits.displayScale > 0 ? traits.displayScale : UIScreen.main.scale
        var red: CGFloat = 0, green: CGFloat = 0, blue: CGFloat = 0, alpha: CGFloat = 0
        UIColor(InkColor.ink).resolvedColor(with: traits).getRed(&red, green: &green, blue: &blue, alpha: &alpha)
        let ink = FigureCache.Ink(red: UInt8(red * 255), green: UInt8(green * 255), blue: UInt8(blue * 255))
        let lines = layouts
        figureLayout = FigureLayout.build(
            figures: figures, caretLine: caretLine, revealedLines: revealedLines,
            tables: lines.tableBlocks, showMarkersOnCaretLine: mode != .read,
            columnWidth: textView.textContainer.size.width, scale: scale,
            dark: traits.userInterfaceStyle == .dark, ink: ink, bodySize: scaledTextSize,
            quoteInset: { lines.indices.contains($0) ? MarkdownStyler.quoteInset(of: lines[$0]) : 0 },
            remembered: { [weak self] in self?.figureCache.rememberedEntry(for: $0) ?? .loading },
            lookup: { [weak self] in self?.figureCache.entry(for: $0) ?? .loading }
        )
    }

    private func syncFigureViews() {
        let columnWidth = textView.textContainer.size.width
        guard columnWidth > 0 else { return }
        var seen: Set<Int> = []
        for placed in figureLayout.placed {
            let key = placed.figure.range.location
            seen.insert(key)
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
                continue
            }
            let view = figureViews[key] ?? {
                let created = FigureView()
                created.onMagnify = { [weak self] in
                    if case .ready(let image, _) = placed.entry { self?.onViewFigure?(image) }
                }
                textView.addSubview(created)
                figureViews[key] = created
                return created
            }()
            view.tight = placed.figure.kind == .mathInline
            view.quoteInset = indent
            view.calloutKind = placed.figure.kind == .mathInline ? nil : layouts[placed.figure.lines.lowerBound].callout
            view.frame = frame
            view.configure(placed: placed, columnWidth: columnWidth - indent)
        }
        for (key, view) in figureViews where !seen.contains(key) {
            view.removeFromSuperview()
            figureViews.removeValue(forKey: key)
        }
    }

    private func figureIndent(_ placed: PlacedFigure) -> CGFloat {
        guard placed.figure.kind != .mathInline, layouts.indices.contains(placed.figure.lines.lowerBound) else { return 0 }
        return MarkdownStyler.quoteInset(of: layouts[placed.figure.lines.lowerBound])
    }

    private func frameForFigure(_ placed: PlacedFigure) -> CGRect? {
        let inset = textView.textContainerInset
        let columnWidth = textView.textContainer.size.width
        if placed.figure.kind == .mathInline && !placed.live {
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
            return CGRect(x: segment.minX, y: baseline + below - size.height, width: size.width, height: size.height)
        }
        guard let bottom = lineBottom(of: layouts[placed.figure.lines.upperBound]) else { return nil }
        if placed.figure.kind == .mathInline {
            return CGRect(x: inset.left + placed.previewOrigin.x, y: bottom + placed.previewOrigin.y,
                          width: placed.displaySize.width, height: placed.displaySize.height)
        }
        let height = figureLayout.spacing[placed.figure.lines.lowerBound] ?? placed.displaySize.height
        let indent = figureIndent(placed)
        return CGRect(x: inset.left + indent, y: bottom, width: columnWidth - indent, height: height)
    }

    // MARK: Pictures

    private func refreshImageLayout() {
        images = EmbeddedImage.detect(
            layouts: layouts, text: textView.textStorage.string, figures: figures,
            lineImages: { [weak self] line in self?.provider.lineImages(line: line) ?? [] }
        )
        imageCache.needed = images.count
        let traits = textView.traitCollection
        let scale = traits.displayScale > 0 ? traits.displayScale : UIScreen.main.scale
        let column = textView.textContainer.size.width > 0 ? textView.textContainer.size.width : UIScreen.main.bounds.width
        var limit = 256
        while CGFloat(limit) < column * scale {
            limit *= 2
        }
        let live: Int? = mode == .source ? nil : caretLine
        imageLayout = ImageLayout.build(
            images: images, liveLine: live,
            columnWidth: textView.textContainer.size.width,
            noteDirectory: noteDirectory ?? URL(fileURLWithPath: "/"), vaultRoot: root,
            lookup: { [weak self] request in
                self?.imageCache.entry(for: ImageCache.Request(url: request.url, maxPixel: limit)) ?? .loading
            }
        )
    }

    private func syncImageViews() {
        let inset = textView.textContainerInset
        let columnWidth = textView.textContainer.size.width
        guard columnWidth > 0 else { return }
        var seen: Set<Int> = []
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
            guard layouts.indices.contains(placed.image.line) else { continue }
            let offset = stacked[placed.image.line, default: 0]
            stacked[placed.image.line] = offset + placed.room
            guard drawable, let bottom = lineBottom(of: layouts[placed.image.line]) else {
                imageViews[key]?.removeFromSuperview()
                imageViews.removeValue(forKey: key)
                continue
            }
            let view = imageViews[key] ?? {
                let created = NoteImageView()
                textView.addSubview(created)
                imageViews[key] = created
                return created
            }()
            view.frame = CGRect(x: inset.left, y: bottom + offset, width: columnWidth, height: placed.room)
            view.configure(placed: placed)
        }
        for (key, view) in imageViews where !seen.contains(key) {
            view.removeFromSuperview()
            imageViews.removeValue(forKey: key)
        }
    }

    // MARK: Geometry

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

    private func lineBaseline(at location: Int) -> CGFloat? {
        guard let manager = textView.textLayoutManager,
              let content = manager.textContentManager,
              let at = content.location(content.documentRange.location, offsetBy: location) else { return nil }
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

    private func segmentFrame(for range: NSRange) -> CGRect? {
        let length = (textView.text as NSString).length
        guard range.location >= 0, range.location <= length, NSMaxRange(range) <= length else { return nil }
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

    // MARK: Taps

    /// A tap opens a link (in Read, or off the live line). In Live it also makes the tapped line the live one.
    @objc private func handleTap(_ recognizer: UITapGestureRecognizer) {
        let point = recognizer.location(in: textView)
        let content = CGPoint(x: point.x + textView.contentOffset.x, y: point.y + textView.contentOffset.y)
        if figureViews.values.contains(where: { $0.frame.contains(content) }) { return }
        guard textView.selectedRange.length == 0,
              let position = textView.closestPosition(to: point) else { return }
        let offset = textView.offset(from: textView.beginningOfDocument, to: position)
        let index = layouts.lineIndex(containing: offset)
        let isLive = mode == .source || (mode == .live && liveLine == index)
        if !isLive, openLink(at: offset, line: index) { return }
        if mode == .live, liveLine != index {
            let before = liveLine
            liveLine = index
            style([before, index].compactMap { $0 })
        }
    }

    private func openLink(at offset: Int, line index: Int) -> Bool {
        guard !layouts[index].inCodeBlock else { return false }
        let text = lineText(index)
        let column = offset - layouts[index].startUTF16
        guard let link = InkunoCore.linkAt(line: text, colUtf16: UInt64(max(0, column))) else { return false }
        switch link.kind {
        case .url:
            if let url = URL(string: link.target) {
                UIApplication.shared.open(url)
            }
        case .heading:
            if let at = InkunoCore.linkPosition(text: self.text, anchor: .heading(title: link.target)) {
                reveal(line: layouts.lineIndex(containing: Int(at)))
            }
        case .footnote:
            return false
        case .wiki, .note, .tag:
            let markup = (text as NSString).substring(with: NSRange(location: Int(link.startUtf16), length: Int(link.lenUtf16)))
            onOpenLink?(link, markup)
        }
        return true
    }

    public func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer,
                                  shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        true
    }
}

/// The reader's text view: it reports its layout and appearance changes, so the figures follow the text.
public final class ReaderTextView: UITextView {
    var onLayout: (() -> Void)?
    var onTraitChange: (() -> Void)?

    public override func layoutSubviews() {
        super.layoutSubviews()
        onLayout?()
    }

    public override func traitCollectionDidChange(_ previous: UITraitCollection?) {
        super.traitCollectionDidChange(previous)
        if previous?.userInterfaceStyle != traitCollection.userInterfaceStyle
            || previous?.preferredContentSizeCategory != traitCollection.preferredContentSizeCategory {
            onTraitChange?()
        }
    }
}

/// The reader in SwiftUI. The host keeps the controller (for the outline, `reveal(line:)` and copy) and sets
/// the mode and the text.
public struct MarkdownReaderView: UIViewRepresentable {
    public let controller: MarkdownReaderController
    public let text: String
    public let mode: MarkdownReaderMode

    public init(controller: MarkdownReaderController, text: String, mode: MarkdownReaderMode) {
        self.controller = controller
        self.text = text
        self.mode = mode
    }

    public func makeUIView(context: Context) -> ReaderTextView {
        controller.mode = mode
        controller.show(text: text)
        return controller.textView
    }

    public func updateUIView(_ view: ReaderTextView, context: Context) {
        controller.show(text: text)
        controller.mode = mode
    }
}
