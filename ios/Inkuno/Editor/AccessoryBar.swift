import UIKit
import InkunoMarkdown

/// The actions of the keyboard accessory bar.
enum EditorAccessoryAction {
    case slash, hash, bullet, task, indent, outdent, undo, hideKeyboard
}

/// The bar above the keyboard: `/ # - task indent outdent undo`, then Done at the right, which puts the keyboard away
/// (prototype v6.1: the note's bar comes back). A bullet, not a `[[` link: bullets are far more common on the phone,
/// and a link to a note is one `/` away (Insert block). 44 pt, on the InkColor tokens.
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

    init() {
        super.init(frame: CGRect(x: 0, y: 0, width: 0, height: 44))
        autoresizingMask = .flexibleWidth
        backgroundColor = UIColor(InkColor.ground)

        let buttons = Self.items.enumerated().map { index, item in makeButton(index, item) }
        let stack = UIStackView(arrangedSubviews: buttons)
        stack.axis = .horizontal
        stack.distribution = .fillEqually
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
            stack.leadingAnchor.constraint(equalTo: leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: done.leadingAnchor),
            done.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6),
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
            button.titleLabel?.font = .monospacedSystemFont(ofSize: 17, weight: .medium)
        }
        if let symbol = item.symbol {
            button.setImage(UIImage(systemName: symbol), for: .normal)
        }
        button.tintColor = UIColor(InkColor.icon)
        button.accessibilityLabel = item.label
        button.tag = index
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
