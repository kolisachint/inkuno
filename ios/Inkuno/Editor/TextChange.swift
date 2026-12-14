import Foundation
import InkunoCore
import InkunoMarkdown

/// The changed part of an edit, found by comparing the old and the new text: everything before
/// `prefix` and after the changed part is the same in both. The editor uses it to restyle only the
/// lines an edit touched, whatever made the edit (typing, paste, undo, a replaced range). The diff is the
/// core's (`editSpan`, `editSpanMap`), so the desktop and the iPhone agree on it.
struct TextChange: Equatable {
    /// The core's span of the change, in UTF-16 units.
    private let span: EditSpan

    init(from old: NSString, to new: NSString) {
        span = InkunoCore.editSpan(old: old as String, new: new as String)
    }

    /// UTF-16 length of the unchanged start.
    var prefix: Int { Int(span.prefixUtf16) }

    /// End of the changed part in the old text.
    var oldEnd: Int { Int(span.oldEndUtf16) }

    /// End of the changed part in the new text.
    var newEnd: Int { Int(span.newEndUtf16) }

    var isChanged: Bool {
        prefix < oldEnd || prefix < newEnd
    }

    /// Whether the changed part, with two characters around it, holds a code fence in either text: a fence
    /// changes how every later line reads.
    var touchesFence: Bool {
        span.touchesFence
    }

    /// Maps a position of the old text to the new text. A position inside the changed part maps to its end.
    func map(_ position: Int) -> Int {
        Int(InkunoCore.editSpanMap(span: span, position: UInt64(max(0, position))))
    }
}
