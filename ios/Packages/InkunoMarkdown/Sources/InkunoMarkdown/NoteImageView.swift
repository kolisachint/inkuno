import UIKit

/// An embedded picture of the note: the picture fitted to the text width and centred, with the alt
/// text (or the file name) as a dimmed centred caption below. A remote picture, or one whose file
/// does not decode, shows the caption alone. Taps go to the editor (reveal the source).
public final class NoteImageView: UIView {
    /// A tap on the view: reveal the picture's source.
    public var onTap: (() -> Void)?

    private let picture = UIImageView()
    private let captionLabel = UILabel()
    /// The fitted picture's size in points, as `ImageLayout` placed it.
    private var pictureSize: CGSize = .zero

    public override init(frame: CGRect) {
        super.init(frame: frame)
        // The view itself is the accessible image, labelled "Image: <caption>"; the inner
        // picture and caption stay out of the tree so the row reads as one element.
        isAccessibilityElement = true
        accessibilityTraits = .image
        picture.contentMode = .scaleAspectFit
        picture.isAccessibilityElement = false
        addSubview(picture)
        captionLabel.font = .systemFont(ofSize: 13)
        captionLabel.textAlignment = .center
        captionLabel.numberOfLines = 1
        addSubview(captionLabel)
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
        addGestureRecognizer(tap)
    }

    @available(*, unavailable)
    public required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    /// Shows `placed`: the picture centred over the caption, or the caption alone.
    public func configure(placed: PlacedImage) {
        picture.image = nil
        picture.isHidden = true
        pictureSize = .zero
        captionLabel.textColor = .secondaryLabel
        if case .ready(let image, _) = placed.entry, placed.drawsImage {
            picture.isHidden = false
            picture.image = image
            pictureSize = placed.displaySize
            picture.accessibilityLabel = placed.caption
        }
        captionLabel.text = placed.caption
        accessibilityLabel = "Image: \(placed.caption)"
        setNeedsLayout()
    }

    public override func layoutSubviews() {
        super.layoutSubviews()
        var top = ImageLayout.gap
        if !picture.isHidden {
            // The picture takes its fitted size, centred in the column: the height `ImageLayout` reserved.
            let width = min(pictureSize.width, bounds.width)
            picture.frame = CGRect(x: max(0, (bounds.width - width) / 2), y: top, width: width, height: pictureSize.height)
            top += pictureSize.height + ImageLayout.captionGap
        }
        captionLabel.frame = CGRect(x: 0, y: top, width: bounds.width, height: ImageLayout.captionHeight)
    }

    @objc private func tapped() {
        onTap?()
    }
}
