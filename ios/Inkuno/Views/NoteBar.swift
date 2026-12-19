import SwiftUI
import InkunoMarkdown

/// The bar at the bottom of a note (prototype v6.2 `renderNbar`), as Safari's: Back, the note's folder with a ▾ (a menu
/// with the whole path and the other notes there), the note options (sliders) and the open-notes button. A swipe along
/// it moves to the next older or newer open note. The note hides it while it scrolls down and while the keyboard is up.
struct NoteBar<Places: View, Options: View>: View {
    /// What the folder button reads: the folder's name, "Notes", "Daily" or "Scratch".
    let location: String
    /// The note has loaded: its options are live.
    let loaded: Bool
    let onBack: () -> Void
    /// A swipe along the bar: true toward older open notes (a swipe to the left).
    let onSwipe: (_ older: Bool) -> Void
    /// The folder button's menu: the path and the other notes of the folder.
    @ViewBuilder let places: () -> Places
    /// The note options menu.
    @ViewBuilder let options: () -> Options

    var body: some View {
        HStack(spacing: 2) {
            Button(action: onBack) {
                Image(systemName: "chevron.left")
                    .font(.system(size: 19, weight: .semibold))
                    .frame(width: 44, height: 44)
                    .contentShape(Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Back")
            .accessibilityIdentifier("note-back")

            Menu {
                places()
            } label: {
                HStack(spacing: 3) {
                    Text(location)
                        .font(InkType.scaled(15, weight: .semibold))
                        .foregroundStyle(InkColor.ink)
                        .lineLimit(1)
                    Image(systemName: "chevron.down")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(InkColor.soft)
                }
                .frame(maxWidth: .infinity, minHeight: 44)
                .contentShape(Capsule())
            }
            .accessibilityLabel("\(location): show the path")
            .accessibilityIdentifier("note-folder")

            Menu {
                options()
            } label: {
                Image(systemName: "slider.horizontal.3")
                    .font(.system(size: 18, weight: .medium))
                    .foregroundStyle(InkColor.ink)
                    .frame(width: 44, height: 44)
                    .contentShape(Circle())
            }
            .disabled(!loaded)
            .accessibilityLabel("Note options")
            .accessibilityIdentifier("note-options")

            OpenNotesButton()
        }
        .foregroundStyle(InkColor.ink)
        .padding(.horizontal, 6)
        .frame(height: 56)
        .background(FloatingBarBackground(shape: Capsule()))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("note-bar")
        .padding(.horizontal, 14)
        .simultaneousGesture(
            DragGesture(minimumDistance: 30).onEnded { value in
                let dx = value.translation.width, dy = value.translation.height
                guard abs(dx) >= 60, abs(dy) <= 50 else { return }
                onSwipe(dx < 0)
            }
        )
    }
}

/// Whether the note bar hides, from the note's scroll offset (prototype v6.1): it slides away once the note has
/// scrolled down `threshold` points past the top 80, and comes back once it scrolls up `threshold` points, or near the
/// top. A class, so a scroll step that changes nothing does not redraw the note.
final class NoteBarScroll {
    static let threshold: CGFloat = 12

    /// The bar is hidden.
    private(set) var hidden = false
    /// Where the scroll last turned, or last changed the bar: the threshold is measured from here.
    private var anchor: CGFloat = 0
    /// The last scroll offset seen.
    private(set) var lastY: CGFloat = 0

    /// The bar's new state after a scroll to `y`, or nil when it stays as it is.
    func update(y: CGFloat) -> Bool? {
        lastY = y
        var next = hidden
        if y < 40 {
            next = false
            anchor = y
        } else if hidden {
            if y > anchor {
                anchor = y
            } else if y < anchor - Self.threshold {
                next = false
                anchor = y
            }
        } else {
            if y < anchor {
                anchor = y
            } else if y > anchor + Self.threshold, y > 80 {
                next = true
                anchor = y
            }
        }
        guard next != hidden else { return nil }
        hidden = next
        return next
    }

    /// The bar shows again (the keyboard went down), measured from the last offset seen.
    func reset() {
        hidden = false
        anchor = lastY
    }
}
