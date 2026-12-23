import SwiftUI
import UIKit
import UniformTypeIdentifiers
import InkunoMarkdown

/// The live editor's text view: TextKit 2. It asks its controller about Enter and Tab from the keyboard,
/// so a list continues as one undo step.
final class EditorTextView: UITextView {
    /// Called with "\n" or "\t" as the user types. Returns true when the controller handled it.
    var onTypedText: ((String) -> Bool)?
    /// Called when the colour scheme or the content size category (Dynamic Type) changes: the note is re-styled.
    var onTraitChange: (() -> Void)?
    /// Called after the text view lays out: the controller repositions its figure views.
    var onLayout: (() -> Void)?
    /// Called with the pictures pasted on the note (when the clipboard holds a picture and no text), on the main
    /// thread once their bytes are read. Nil: pictures are not taken.
    var onPictures: (([DroppedPicture]) -> Void)?

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if action == #selector(paste(_:)), isEditable, onPictures != nil, UIPasteboard.general.hasImages {
            return true
        }
        return super.canPerformAction(action, withSender: sender)
    }

    override func paste(_ sender: Any?) {
        let board = UIPasteboard.general
        if isEditable, let onPictures, board.hasImages, !board.hasStrings {
            DroppedPicture.load(board.itemProviders, then: onPictures)
            return
        }
        super.paste(sender)
    }

    /// A paste through the paste configuration of pictures: they go to the controller; anything else is UIKit's.
    /// (A drop of pictures is the controller's text drop delegate, which asks for their names.)
    override func paste(itemProviders: [NSItemProvider]) {
        let pictures = itemProviders.filter { DroppedPicture.imageType(of: $0) != nil }
        if isEditable, let onPictures, !pictures.isEmpty {
            DroppedPicture.load(pictures, then: onPictures)
            return
        }
        super.paste(itemProviders: itemProviders)
    }

    /// Called as VoiceOver scrolls the note with three fingers: the scroll is the user's.
    var onAccessibilityScroll: (() -> Void)?

    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        onAccessibilityScroll?()
        return super.accessibilityScroll(direction)
    }

    /// The controller holds the page where it is for a moment after a change: UIKit starts no scroll of its own then.
    var isPageHeld: (() -> Bool)?

    override func setContentOffset(_ contentOffset: CGPoint, animated: Bool) {
        if animated, isPageHeld?() == true { return }
        super.setContentOffset(contentOffset, animated: animated)
    }

    override func scrollRectToVisible(_ rect: CGRect, animated: Bool) {
        if animated, isPageHeld?() == true { return }
        super.scrollRectToVisible(rect, animated: animated)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        onLayout?()
    }

    override func insertText(_ text: String) {
        // During composition (marked text) the input method owns the text: never intercept.
        if markedTextRange == nil, onTypedText?(text) == true {
            return
        }
        super.insertText(text)
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        if previousTraitCollection?.userInterfaceStyle != traitCollection.userInterfaceStyle
            || previousTraitCollection?.preferredContentSizeCategory != traitCollection.preferredContentSizeCategory {
            onTraitChange?()
        }
    }
}

/// SwiftUI wrapper. The controller owns the text view and writes edits back to `text`.
struct LiveMarkdownEditor: UIViewRepresentable {
    @Binding var text: String
    let controller: MarkdownEditorController
    let textSize: CGFloat
    let showMarkers: Bool
    let isEditable: Bool
    /// The page gutter, held in the text view's side insets so the scroll indicator reaches the screen edge.
    var gutter: CGFloat = InkMetrics.gutterNormal
    let onSlash: () -> Void
    let onComment: (_ line: Int, _ text: String) -> Void
    var onViewFigure: ((PlacedFigure, UIImage) -> Void)?
    var onFigureEditing: ((Bool) -> Void)?
    var onFlash: ((String) -> Void)?

    func makeUIView(context: Context) -> EditorTextView {
        controller.textView
    }

    func updateUIView(_ view: EditorTextView, context: Context) {
        controller.onTextChange = { text = $0 }
        controller.onSlash = onSlash
        controller.onComment = onComment
        controller.onViewFigure = onViewFigure
        controller.onFigureEditing = onFigureEditing
        controller.onFlash = onFlash
        controller.isEditable = isEditable
        controller.pageGutter = gutter
        controller.textSize = textSize
        controller.showMarkers = showMarkers
        controller.update(text: text)
    }
}

/// A picture dropped or pasted on the note: its bytes, the name it came with (nil for most pasted pictures) and
/// its file extension.
struct DroppedPicture: Sendable {
    let data: Data
    let name: String?
    let ext: String

    /// The first image type the provider offers.
    static func imageType(of provider: NSItemProvider) -> UTType? {
        provider.registeredTypeIdentifiers.lazy.compactMap { UTType($0) }.first { $0.conforms(to: .image) }
    }

    /// Reads the providers' pictures off the main thread, then hands them over on it, in their order. A provider
    /// whose bytes cannot be read is skipped.
    static func load(_ providers: [NSItemProvider], then deliver: @escaping ([DroppedPicture]) -> Void) {
        let group = DispatchGroup()
        let read = Slots<DroppedPicture?>(count: providers.count, empty: nil)
        for (index, provider) in providers.enumerated() {
            guard let type = imageType(of: provider) else { continue }
            group.enter()
            let name = provider.suggestedName
            let ext = type.preferredFilenameExtension ?? "png"
            _ = provider.loadDataRepresentation(forTypeIdentifier: type.identifier) { data, _ in
                defer { group.leave() }
                guard let data else { return }
                let named = name.map { ($0 as NSString).pathExtension.isEmpty ? "\($0).\(ext)" : $0 }
                read.set(index, DroppedPicture(data: data, name: named, ext: ext))
            }
        }
        group.notify(queue: .main) {
            let pictures = read.values.compactMap { $0 }
            if !pictures.isEmpty { deliver(pictures) }
        }
    }
}
