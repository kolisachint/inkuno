import SwiftUI
import UIKit

/// The live editor's text view: TextKit 2. It asks its controller about Enter and Tab from the keyboard,
/// so a list continues as one undo step.
final class EditorTextView: UITextView {
    /// Called with "\n" or "\t" as the user types. Returns true when the controller handled it.
    var onTypedText: ((String) -> Bool)?
    /// Called when the colour scheme or the content size category (Dynamic Type) changes: the note is re-styled.
    var onTraitChange: (() -> Void)?
    /// Called after the text view lays out: the controller repositions its figure views.
    var onLayout: (() -> Void)?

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
        controller.textSize = textSize
        controller.showMarkers = showMarkers
        controller.update(text: text)
    }
}
