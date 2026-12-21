import UIKit
import InkunoMarkdown

/// The actions of the keyboard accessory bar.
enum EditorAccessoryAction {
    case slash, hash, bullet, task, indent, outdent, undo, hideKeyboard
}

/// The bar above the keyboard: `/ # - task indent outdent undo`, then Done at the right, which puts the keyboard away
/// (prototype v6.1: the note's bar comes back). A bullet, not a `[[` link: bullets are far more common on the phone,
/// and a link to a note is one `/` away (Insert block). 44 pt, on the InkColor tokens.
///
/// Every key is the same fixed-width button, and the stack spreads them evenly from the leading inset to Done, so the
/// row reads as one rhythm rather than a cluster at the left. Symbols and the text keys share one point size and weight.
final class EditorAccessoryBar: UIView {
    var onAction: ((EditorAccessoryAction) -> Void)?

    private typealias Item = (action: EditorAccessoryAction, title: String?, symbol: String?, label: String)

    private static let items: [Item] = [
        (.slash, "/", nil, "Insert block"),
        (.hash, "#", nil, "Tag"),
        (.bullet, "-", nil, "Bullet"),
        (.task, nil, "checkmark.square", "Task"),
        (.indent, nil, "increase.indent", "Indent"),
        (.outdent, nil, "decrease.indent", "Outdent"),
        (.undo, nil, "arrow.uturn.backward", "Undo"),
    ]

    /// The point size and weight of every key's glyph, symbol or text: one size, so the keys look alike.
    private static let keySize: CGFloat = 18
    private static let keyWeight = UIImage.SymbolWeight.medium
    /// The fixed width of one key button: the same for all, so the gaps between them are equal.
    private static let keyWidth: CGFloat = 40
    /// The room before the first key and after Done.
    private static let edgeInset: CGFloat = 8

    init() {
        super.init(frame: CGRect(x: 0, y: 0, width: 0, height: 44))
        autoresizingMask = .flexibleWidth
        backgroundColor = UIColor(InkColor.ground)

        let buttons = Self.items.enumerated().map { index, item in makeButton(index, item) }
        let stack = UIStackView(arrangedSubviews: buttons)
        stack.axis = .horizontal
        // Equal fixed-width keys, spread evenly across the bar from the leading inset to Done.
        stack.distribution = .equalSpacing
        stack.alignment = .fill
        stack.translatesAutoresizingMaskIntoConstraints = false

        // Done, in the accent, as text: it hides the keyboard (`hideKeyboard`).
        let done = UIButton(type: .system)
        done.setTitle("Done", for: .normal)
        done.titleLabel?.font = InkFont.ui(.text, size: 16, weight: .semibold)
        done.tintColor = UIColor(InkColor.accent)
        done.accessibilityIdentifier = "editor.done"
        done.addTarget(self, action: #selector(doneTapped), for: .touchUpInside)
        done.translatesAutoresizingMaskIntoConstraints = false

        // Below the required ones: the bar is first laid out 0 pt wide, before it takes the keyboard's width.
        let doneWidth = done.widthAnchor.constraint(greaterThanOrEqualToConstant: 64)
        doneWidth.priority = .defaultHigh

        let hairline = UIView()
        hairline.backgroundColor = UIColor(InkColor.line)
        hairline.translatesAutoresizingMaskIntoConstraints = false

        addSubview(stack)
        addSubview(done)
        addSubview(hairline)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Self.edgeInset),
            stack.trailingAnchor.constraint(equalTo: done.leadingAnchor, constant: -Self.edgeInset),
            done.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Self.edgeInset),
            done.topAnchor.constraint(equalTo: topAnchor),
            done.bottomAnchor.constraint(equalTo: bottomAnchor),
            doneWidth,
            stack.topAnchor.constraint(equalTo: topAnchor),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor),
            hairline.leadingAnchor.constraint(equalTo: leadingAnchor),
            hairline.trailingAnchor.constraint(equalTo: trailingAnchor),
            hairline.topAnchor.constraint(equalTo: topAnchor),
            hairline.heightAnchor.constraint(equalToConstant: 1),
        ])
    }

    required init?(coder: NSCoder) {
        super.init(coder: coder)
    }

    override var intrinsicContentSize: CGSize {
        CGSize(width: UIView.noIntrinsicMetric, height: 44)
    }

    private func makeButton(_ index: Int, _ item: Item) -> UIButton {
        let button = UIButton(type: .system)
        if let title = item.title {
            button.setTitle(title, for: .normal)
            button.titleLabel?.font = .monospacedSystemFont(ofSize: Self.keySize, weight: .medium)
        }
        if let symbol = item.symbol {
            let configuration = UIImage.SymbolConfiguration(pointSize: Self.keySize, weight: Self.keyWeight)
            button.setImage(UIImage(systemName: symbol, withConfiguration: configuration), for: .normal)
        }
        button.tintColor = UIColor(InkColor.icon)
        // The glyph stays centred in its button, at the same size whether it is a symbol or a text key.
        button.contentHorizontalAlignment = .center
        button.contentVerticalAlignment = .center
        button.accessibilityLabel = item.label
        button.tag = index
        button.translatesAutoresizingMaskIntoConstraints = false
        button.widthAnchor.constraint(equalToConstant: Self.keyWidth).isActive = true
        button.addTarget(self, action: #selector(tapped(_:)), for: .touchUpInside)
        return button
    }

    @objc private func tapped(_ sender: UIButton) {
        onAction?(Self.items[sender.tag].action)
    }

    @objc private func doneTapped() {
        onAction?(.hideKeyboard)
    }
}
