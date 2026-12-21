import UIKit

/// A figure drawn under its block (or in its line): the rendered image with a magnifier, or the error
/// with Show source. Taps go to the editor (reveal the source, open fullscreen); the view never edits text.
public final class FigureView: UIView {
    /// A tap on the figure itself (not a button): reveal its source. The point is the tap's fraction
    /// (0...1 on both axes) within the drawn image, so the editor can put the caret on the source line
    /// (block) or character (inline) the user tapped.
    public var onTap: ((CGPoint) -> Void)?
    /// A tap on the magnifier: open the fullscreen viewer.
    public var onMagnify: (() -> Void)?
    /// A tap on Show source: reveal the source of an unreadable figure.
    public var onShowSource: (() -> Void)?

    /// The side of the magnifier button: a 44 pt hit area, as the prototype.
    public static let magnifierSize: CGFloat = 44
    /// The height of the Show source button: a 44 pt hit area, as the prototype.
    public static let showSourceHeight: CGFloat = 44

    private let scrollView = UIScrollView()
    private let imageView = UIImageView()
    private let fade = CAGradientLayer()
    private let indicator = UIView()
    private let thumb = UIView()
    private let captionLabel = UILabel()
    private let magnifier = UIButton(type: .system)
    private let errorLabel = UILabel()
    private let showSource = UIButton(type: .system)

    private var contentWidth: CGFloat = 0
    /// The drawn image's frame in this view's bounds, as last laid out (0 while nothing draws): the area
    /// `onTap` fractions are taken within.
    private var imageRect: CGRect = .zero
    /// The bar of a figure in a quote, drawn at the quote's left edge: the view starts `quoteInset` past it. 0 off a quote,
    /// and then no bar is drawn.
    public var quoteInset: CGFloat = 0 {
        didSet {
            quoteBar.isHidden = quoteInset <= 0
            calloutTint.isHidden = calloutKind == nil || quoteInset <= 0
            setNeedsLayout()
        }
    }
    private let quoteBar = UIView()
    /// The kind of the callout (`> [!TYPE]`) a block figure sits in, if any: its bar takes the kind's colour and its
    /// background the same tint as the callout's lines (`MarkdownLayoutFragment.drawCallout`), since the figure's source
    /// hides and the styler drops the callout's attributes from its lines. Nil off a callout: the plain quote bar.
    public var calloutKind: String? {
        didSet {
            updateBarColours()
            setNeedsLayout()
        }
    }
    private let calloutTint = UIView()
    /// An inline formula draws tight: no gaps, no header, no magnifier. Off the caret it sits in its line; live, it
    /// sits in its line's preview strip. A block figure sits below its line with the gaps, the Preview caption and the magnifier.
    public var tight = false
    /// A live inline formula, drawn in its line's preview strip. Its caption (only on the strip's first formula) sits
    /// at the quote's text edge (the column's left edge off a quote), `captionX` from the view's left edge, beside the formulas.
    private var strip = false
    private var captionX: CGFloat = 0

    public override init(frame: CGRect) {
        super.init(frame: frame)
        scrollView.showsHorizontalScrollIndicator = false
        scrollView.showsVerticalScrollIndicator = false
        // Sideways only, and only while the image is wider than the column (`layoutSubviews`): a vertical drag over the
        // figure scrolls the note, and a horizontal one scrolls the figure once it locks to that direction.
        scrollView.alwaysBounceVertical = false
        scrollView.alwaysBounceHorizontal = false
        scrollView.isDirectionalLockEnabled = true
        scrollView.delegate = self
        // The callout's tint sits behind the figure, from the bar to the column's right edge (`layoutSubviews`).
        calloutTint.isHidden = true
        addSubview(calloutTint)
        addSubview(scrollView)
        scrollView.addSubview(imageView)
        imageView.isAccessibilityElement = true
        imageView.contentMode = .scaleAspectFit
        captionLabel.font = .systemFont(ofSize: 13)
        captionLabel.text = "Preview"
        captionLabel.isHidden = true
        addSubview(captionLabel)
        magnifier.setImage(UIImage(systemName: "arrow.up.left.and.arrow.down.right"), for: .normal)
        magnifier.accessibilityLabel = "View full screen"
        magnifier.addTarget(self, action: #selector(magnify), for: .touchUpInside)
        magnifier.tintColor = .secondaryLabel
        addSubview(magnifier)
        errorLabel.font = .systemFont(ofSize: 14)
        errorLabel.textColor = .secondaryLabel
        errorLabel.isHidden = true
        addSubview(errorLabel)
        showSource.titleLabel?.font = .systemFont(ofSize: 14, weight: .semibold)
        showSource.addTarget(self, action: #selector(showSourceTapped), for: .touchUpInside)
        showSource.isHidden = true
        addSubview(showSource)
        quoteBar.backgroundColor = UIColor(InkColor.line)
        quoteBar.layer.cornerRadius = MarkdownLayoutFragment.quoteBarWidth / 2
        quoteBar.isHidden = true
        addSubview(quoteBar)
        indicator.backgroundColor = UIColor.tertiaryLabel
        indicator.layer.cornerRadius = 1
        indicator.isHidden = true
        addSubview(indicator)
        indicator.addSubview(thumb)
        thumb.backgroundColor = UIColor.secondaryLabel
        thumb.layer.cornerRadius = 1
        // The tap must not cancel touches: a cancelled touch would stop the magnifier and Show source buttons, which
        // sit under it. The delegate hands the buttons' own taps to the buttons (`shouldReceive`).
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
        tap.cancelsTouchesInView = false
        tap.delegate = self
        addGestureRecognizer(tap)
    }

    @available(*, unavailable)
    public required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    /// Shows `placed` in `columnWidth` points: the image (scrolling with a right fade when wider), or the
    /// error with Show source (hidden on the caret, where the source already shows).
    public func configure(placed: PlacedFigure, columnWidth: CGFloat) {
        imageView.accessibilityLabel = placed.figure.source
        errorLabel.accessibilityLabel = placed.figure.source
        strip = placed.figure.kind == .mathInline && placed.live
        // The strip's caption starts at the line's text edge: past a quote's inset, so it does not sit over the bar.
        captionX = placed.previewInset - placed.previewOrigin.x
        // A block's caption shows while its source does; a strip's shows on its first formula only.
        captionLabel.isHidden = !placed.live || (tight && !placed.previewCaption)
        magnifier.isHidden = tight
        scrollView.isHidden = true
        imageView.isHidden = true
        magnifier.isHidden = true
        errorLabel.isHidden = true
        showSource.isHidden = true
        indicator.isHidden = true
        switch placed.entry {
        case .ready(let image, _):
            scrollView.isHidden = false
            imageView.isHidden = false
            magnifier.isHidden = tight
            imageView.image = image
            contentWidth = placed.displaySize.width
            errorLabel.text = nil
        case .failed:
            errorLabel.isHidden = false
            errorLabel.text = placed.figure.kind.unreadable
            // On the caret the error drops its duplicate Show source (the source already shows above it).
            showSource.isHidden = placed.live
            showSource.setTitle("Show source", for: .normal)
        case .loading:
            break
        }
        setNeedsLayout()
    }

    public override func layoutSubviews() {
        super.layoutSubviews()
        imageRect = .zero
        // The quote's bar sits left of the view, in the quote's inset (`quoteInset`), over the whole figure.
        quoteBar.frame = CGRect(x: -quoteInset, y: 0, width: MarkdownLayoutFragment.quoteBarWidth, height: bounds.height)
        calloutTint.frame = CGRect(x: -quoteInset, y: 0, width: quoteInset + bounds.width, height: bounds.height)
        var top: CGFloat = tight ? 0 : FigureLayout.gap
        // The magnifier's band sits over the figure, so the button never covers it; the caption shares the band. A strip's
        // caption sits beside its formula at the column's left edge, so the formula takes the whole view.
        let header = strip ? 0
            : (magnifier.isHidden ? (captionLabel.isHidden ? 0 : FigureLayout.captionHeight) : FigureLayout.magnifierBand)
        if !captionLabel.isHidden {
            captionLabel.frame = strip
                ? CGRect(x: captionX, y: 0, width: FigureLayout.previewCaptionWidth, height: FigureLayout.captionHeight)
                : CGRect(x: 0, y: top, width: bounds.width - Self.magnifierSize, height: header)
        }
        // The 44 pt hit area is centred on the band.
        magnifier.frame = CGRect(
            x: bounds.width - Self.magnifierSize, y: top + (FigureLayout.magnifierBand - Self.magnifierSize) / 2,
            width: Self.magnifierSize, height: Self.magnifierSize
        )
        top += header
        if !scrollView.isHidden {
            // Tight (inline math) keeps no gap below either: the image fills its frame, so the
            // formula's baseline lands where the editor placed it, on the text's.
            // The image takes exactly the height the layout reserved: the scroll indicator sits in the bottom gap
            // (4 pt below the image, 2 pt high), so it never shrinks the image.
            let bottomGap = tight ? 0 : FigureLayout.gap
            let imageHeight = max(0, bounds.height - top - bottomGap)
            scrollView.frame = CGRect(x: 0, y: top, width: bounds.width, height: imageHeight)
            // A wider image is the content, so it scrolls sideways at its display width; one that fits is centred and
            // does not scroll (the scroll view is disabled, so the note's own pan is the only one over it).
            let overflows = contentWidth > scrollView.bounds.width + 1
            scrollView.isScrollEnabled = overflows
            scrollView.contentSize = CGSize(width: max(contentWidth, scrollView.bounds.width), height: imageHeight)
            if overflows {
                indicator.isHidden = false
                imageView.frame = CGRect(x: 0, y: 0, width: contentWidth, height: imageHeight)
            } else {
                imageView.frame = CGRect(
                    x: max(0, (scrollView.bounds.width - contentWidth) / 2), y: 0,
                    width: min(contentWidth, scrollView.bounds.width), height: imageHeight
                )
            }
            imageRect = imageView.frame.offsetBy(dx: scrollView.frame.minX - scrollView.contentOffset.x,
                                                 dy: scrollView.frame.minY - scrollView.contentOffset.y)
            indicator.frame = CGRect(x: 0, y: scrollView.frame.maxY + 4, width: bounds.width, height: 2)
            updateFade()
        }
        if !errorLabel.isHidden {
            errorLabel.sizeToFit()
            errorLabel.frame = CGRect(
                x: 0, y: top, width: showSource.isHidden ? bounds.width : bounds.width - 140,
                height: FigureLayout.errorHeight
            )
            if !showSource.isHidden {
                showSource.frame = CGRect(
                    x: bounds.width - 132, y: top, width: 132, height: Self.showSourceHeight
                )
            }
        }
    }

    /// The bar and the tint of the figure's quote: the callout's colour under an alert, else the soft quote bar.
    private func updateBarColours() {
        guard let calloutKind else {
            quoteBar.backgroundColor = UIColor(InkColor.line)
            quoteBar.layer.cornerRadius = MarkdownLayoutFragment.quoteBarWidth / 2
            calloutTint.isHidden = true
            return
        }
        // The callout's bar is square, as `drawCallout` draws it; its tint is the kind's colour at a tenth.
        let colour = UIColor(CalloutMark.color(for: calloutKind))
        quoteBar.backgroundColor = colour
        quoteBar.layer.cornerRadius = 0
        calloutTint.backgroundColor = colour.withAlphaComponent(0.1)
        calloutTint.isHidden = quoteInset <= 0
    }

    /// The tap's fraction within the drawn image, clamped to 0...1 on both axes (within the view when
    /// no image draws, as for an error box).
    private func imageFraction(for point: CGPoint) -> CGPoint {
        let rect = imageRect.width > 0 && imageRect.height > 0 ? imageRect : bounds
        guard rect.width > 0, rect.height > 0 else { return .zero }
        func fraction(_ value: CGFloat, _ origin: CGFloat, _ length: CGFloat) -> CGFloat {
            min(max((value - origin) / length, 0), 1)
        }
        return CGPoint(x: fraction(point.x, rect.minX, rect.width),
                       y: fraction(point.y, rect.minY, rect.height))
    }

    @objc private func tapped(_ recognizer: UITapGestureRecognizer) {
        onTap?(imageFraction(for: recognizer.location(in: self)))
    }

    @objc private func magnify() {
        onMagnify?()
    }

    @objc private func showSourceTapped() {
        onShowSource?()
    }
}

extension FigureView: UIGestureRecognizerDelegate {
    /// A touch on a button is the button's: the figure's tap ignores it, so the magnifier does not also reveal the source.
    public func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        guard let view = touch.view else { return true }
        return !(view.isDescendant(of: magnifier) || view.isDescendant(of: showSource))
    }
}

extension FigureView: UIScrollViewDelegate {
    public func scrollViewDidScroll(_ scrollView: UIScrollView) {
        updateFade()
    }

    /// The right fade while more content sits to the right, and the position thumb under it.
    private func updateFade() {
        let overflow = contentWidth - scrollView.bounds.width
        guard overflow > 1 else {
            scrollView.layer.mask = nil
            indicator.isHidden = true
            return
        }
        let moreRight = scrollView.contentOffset.x + scrollView.bounds.width < contentWidth - 2
        if moreRight {
            fade.colors = [UIColor.black.cgColor, UIColor.black.cgColor, UIColor.clear.cgColor]
            fade.locations = [0, 0.85, 1]
            fade.frame = scrollView.bounds
            scrollView.layer.mask = fade
        } else {
            scrollView.layer.mask = nil
        }
        indicator.isHidden = false
        let width = scrollView.bounds.width
        thumb.frame = CGRect(
            x: width * scrollView.contentOffset.x / contentWidth,
            y: 0, width: width * width / contentWidth, height: 2
        )
    }
}
