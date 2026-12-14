import UIKit
import XCTest
@testable import Inkuno
import InkunoMarkdown

private let testFolder = URL(fileURLWithPath: "/tmp/inkuno-image-tests", isDirectory: true)

// The detection and path rules (forms, code, tables, formulas, percent-decoding, `..`) are tested in Rust
// (`inkuno-logic` markdown/figures.rs, `inkuno-ffi` blocks.rs). These check the adapter and the URLs it builds.
final class EmbeddedImageDetectionTests: XCTestCase {
    private func detect(_ text: String) -> [EmbeddedImage] {
        let provider = CoreMarkdownProvider()
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        return EmbeddedImage.detect(layouts: layouts, text: text, figures: figures, lineImages: provider.lineImages)
    }

    func testFindsImageWithAltAndSource() {
        let found = detect("see ![A chart](media/chart.png) here\n")
        XCTAssertEqual(found.count, 1)
        let image = found[0]
        XCTAssertEqual(image.line, 0)
        XCTAssertEqual(image.alt, "A chart")
        XCTAssertEqual(image.src, "media/chart.png")
        XCTAssertEqual(image.caption, "A chart")
        XCTAssertFalse(image.isRemote)
        let run = ("see ![A chart](media/chart.png) here\n" as NSString).substring(with: image.range)
        XCTAssertEqual(run, "![A chart](media/chart.png)")
    }

    func testRemoteIsNeverResolved() {
        let found = detect("![Upstream](https://example.com/up.png)\n")
        XCTAssertEqual(found.count, 1)
        XCTAssertTrue(found[0].isRemote)
        XCTAssertNil(found[0].resolvedURL(noteDirectory: testFolder, vaultRoot: testFolder))
        XCTAssertEqual(found[0].caption, "Upstream")
    }

    func testResolvesRelativePathsAgainstTheNotesFolder() {
        let found = detect("![A chart](media/chart.png)\n")
        XCTAssertEqual(
            found[0].resolvedURL(noteDirectory: testFolder, vaultRoot: nil),
            testFolder.appendingPathComponent("media/chart.png")
        )
        // In a vault: relative to the note's folder, a leading `/` from the root.
        let notes = testFolder.appendingPathComponent("notes", isDirectory: true)
        XCTAssertEqual(
            found[0].resolvedURL(noteDirectory: notes, vaultRoot: testFolder),
            testFolder.appendingPathComponent("notes/media/chart.png")
        )
        let rooted = EmbeddedImage.detect(text: "![](/media/a%20b.png)\n", notePath: "notes/plan.md")
        XCTAssertEqual(rooted[0].vaultPath, "media/a b.png")
        XCTAssertEqual(
            rooted[0].resolvedURL(noteDirectory: notes, vaultRoot: testFolder),
            testFolder.appendingPathComponent("media/a b.png")
        )
        XCTAssertTrue(detect("plain text\n").isEmpty)
    }

    func testFallsBackToTheFileNameForABlankAlt() {
        let found = detect("![](media/chart.png)\n")
        XCTAssertEqual(found[0].alt, "")
        XCTAssertEqual(found[0].caption, "chart.png")
    }
}

final class ImageLayoutTests: XCTestCase {
    private let folder = URL(fileURLWithPath: "/tmp", isDirectory: true)

    private func image(_ text: String = "![A chart](media/chart.png)\n") -> EmbeddedImage {
        let provider = CoreMarkdownProvider()
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        return EmbeddedImage.detect(
            layouts: layouts, text: text, figures: figures, lineImages: provider.lineImages
        )[0]
    }

    func testBelowHalfTheColumnKeepsTheNaturalSize() {
        // 140 is below half of 300 (150): natural size, not scaled.
        XCTAssertEqual(
            ImageLayout.displaySize(natural: CGSize(width: 140, height: 70), columnWidth: 300),
            CGSize(width: 140, height: 70)
        )
    }

    func testAtHalfTheColumnFillsTheColumn() {
        // Exactly half: the picture fills the column, aspect kept (150x75 becomes 300x150).
        XCTAssertEqual(
            ImageLayout.displaySize(natural: CGSize(width: 150, height: 75), columnWidth: 300),
            CGSize(width: 300, height: 150)
        )
    }

    func testAboveHalfButNarrowerThanTheColumnFillsIt() {
        // 200 is above half of 300: it is scaled up to the column, as desktop does (200x100 becomes 300x150).
        XCTAssertEqual(
            ImageLayout.displaySize(natural: CGSize(width: 200, height: 100), columnWidth: 300),
            CGSize(width: 300, height: 150)
        )
    }

    func testWiderThanTheColumnShrinksToIt() {
        XCTAssertEqual(
            ImageLayout.displaySize(natural: CGSize(width: 400, height: 200), columnWidth: 300),
            CGSize(width: 300, height: 150)
        )
    }

    func testBuildReservesPictureAndCaptionRoom() {
        let ready = ImageCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 200, height: 100)
        )
        let layout = ImageLayout.build(
            images: [image()], liveLine: nil, columnWidth: 300,
            noteDirectory: folder, vaultRoot: nil, lookup: { _ in ready }
        )
        XCTAssertEqual(layout.placed.count, 1)
        // 200 is at or above half the 300 column: the picture fills it (300x150).
        XCTAssertEqual(layout.placed[0].displaySize, CGSize(width: 300, height: 150))
        let room = ImageLayout.gap + 150 + ImageLayout.captionGap + ImageLayout.captionHeight + ImageLayout.gap
        XCTAssertEqual(layout.spacing[0] ?? -1, room, accuracy: 0.01)
        XCTAssertEqual(layout.placed[0].caption, "A chart")
    }

    func testWidePictureReservesItsFittedHeight() {
        // 400x200 in a 300 column is drawn at 300x150: the room is that height, not the natural one.
        let ready = ImageCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 400, height: 200)
        )
        let layout = ImageLayout.build(
            images: [image()], liveLine: nil, columnWidth: 300,
            noteDirectory: folder, vaultRoot: nil, lookup: { _ in ready }
        )
        XCTAssertEqual(layout.placed[0].displaySize, CGSize(width: 300, height: 150))
        let room = ImageLayout.gap + 150 + ImageLayout.captionGap + ImageLayout.captionHeight + ImageLayout.gap
        XCTAssertEqual(layout.spacing[0] ?? -1, room, accuracy: 0.01)
    }

    func testRemoteAndBrokenDrawTheCaptionAlone() {
        let remote = ImageCache.Entry.broken
        let layout = ImageLayout.build(
            images: [image("![Upstream](https://example.com/up.png)\n")], liveLine: nil, columnWidth: 300,
            noteDirectory: folder, vaultRoot: nil, lookup: { _ in remote }
        )
        XCTAssertEqual(layout.placed[0].displaySize, .zero)
        XCTAssertEqual(layout.spacing[0], ImageLayout.gap + ImageLayout.captionHeight + ImageLayout.gap)
        XCTAssertEqual(layout.placed[0].caption, "Upstream")
    }

    func testLiveReservesNothing() {
        let ready = ImageCache.Entry.ready(
            image: UIImage(systemName: "square")!, pixels: CGSize(width: 200, height: 100)
        )
        let layout = ImageLayout.build(
            images: [image()], liveLine: 0, columnWidth: 300,
            noteDirectory: folder, vaultRoot: nil, lookup: { _ in ready }
        )
        XCTAssertTrue(layout.spacing.isEmpty)
        XCTAssertTrue(layout.placed[0].live)
    }
}

final class EmbeddedImageStylerTests: XCTestCase {
    private let light = UITraitCollection(userInterfaceStyle: .light)
    private let provider = CoreMarkdownProvider()
    private let picture = UIImage(systemName: "square")!

    private func styled(_ text: String, caretLine: Int?, lookup: ((ImageCache.Request) -> ImageCache.Entry)? = nil)
        -> (storage: NSMutableAttributedString, layouts: [LineLayout], layout: ImageLayout) {
        let layouts = provider.documentLayout(text)
        let figures = FigureBlock.detect(layouts: layouts, text: text)
        let figureLayout = FigureLayout.build(
            figures: figures, caretLine: caretLine, columnWidth: 300, scale: 3, dark: false,
            ink: FigureCache.Ink(red: 0, green: 0, blue: 0), bodySize: 16, lookup: { _ in .loading }
        )
        let images = EmbeddedImage.detect(
            layouts: layouts, text: text, figures: figures, lineImages: provider.lineImages
        )
        let layout = ImageLayout.build(
            images: images, liveLine: caretLine, columnWidth: 300,
            noteDirectory: URL(fileURLWithPath: "/tmp"), vaultRoot: nil,
            lookup: lookup ?? { _ in .loading }
        )
        let storage = NSMutableAttributedString(string: text, attributes: [.font: UIFont.systemFont(ofSize: 16)])
        let styler = MarkdownStyler(provider: provider, textSize: 16, showMarkersOnCaretLine: true,
                                     traits: light, figureLayout: figureLayout, imageLayout: layout)
        styler.style(storage, layouts: layouts, lines: Array(layouts.indices), caretLine: caretLine)
        return (storage, layouts, layout)
    }

    private func isHidden(_ storage: NSAttributedString, _ index: Int) -> Bool {
        let font = storage.attribute(.font, at: index, effectiveRange: nil) as! UIFont
        let color = storage.attribute(.foregroundColor, at: index, effectiveRange: nil) as! UIColor
        return font.pointSize < 0.1 && color == .clear
    }

    private func spacingAfter(_ storage: NSAttributedString, line: LineLayout) -> CGFloat {
        (storage.attribute(.paragraphStyle, at: line.startUTF16, effectiveRange: nil) as? NSParagraphStyle)?
            .paragraphSpacing ?? 0
    }

    func testImageSourceHidesOffCaretAndReservesRoom() {
        let text = "![A chart](media/chart.png)\n"
        let ready = ImageCache.Entry.ready(image: picture, pixels: CGSize(width: 200, height: 100))
        let (storage, layouts, layout) = styled(text, caretLine: nil, lookup: { _ in ready })
        XCTAssertTrue(isHidden(storage, 0))
        XCTAssertEqual(
            spacingAfter(storage, line: layouts[0]),
            layout.spacing[0], "the line reserves the picture's room"
        )
        XCTAssertGreaterThan(layout.spacing[0] ?? 0, 100)
    }

    func testImageSourceShowsOnCaret() {
        let text = "![A chart](media/chart.png)\n"
        let ready = ImageCache.Entry.ready(image: picture, pixels: CGSize(width: 200, height: 100))
        let (storage, _, layout) = styled(text, caretLine: 0, lookup: { _ in ready })
        XCTAssertFalse(isHidden(storage, 0))
        XCTAssertTrue(layout.spacing.isEmpty)
    }

    func testSurroundingTextStaysWhileTheSourceHides() {
        let text = "see ![A chart](media/chart.png) here\n"
        let ready = ImageCache.Entry.ready(image: picture, pixels: CGSize(width: 200, height: 100))
        let (storage, layouts, _) = styled(text, caretLine: nil, lookup: { _ in ready })
        let run = (text as NSString).range(of: "![A chart](media/chart.png)")
        XCTAssertTrue(isHidden(storage, run.location))
        XCTAssertFalse(isHidden(storage, 0), "the text around the picture stays")
        XCTAssertGreaterThan(spacingAfter(storage, line: layouts[0]), 100)
    }
}

/// Drives the editor's controller with pictures: views appear below their lines with captions.
@MainActor
final class EmbeddedImageControllerTests: XCTestCase {
    private var window: UIWindow?

    /// A decoded picture of `size` pixels, as the image cache's loader returns it.
    private func loaded(_ size: CGSize) -> ImageCache.Loaded {
        ImageCache.Loaded(image: picture(size), pixels: size)
    }

    private func picture(_ size: CGSize) -> UIImage {
        var format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        return UIGraphicsImageRenderer(size: size, format: format).image { context in
            UIColor.red.setFill()
            context.fill(CGRect(origin: .zero, size: size))
        }
    }

    private func hosted(_ controller: MarkdownEditorController) {
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        window.addSubview(controller.textView)
        controller.textView.frame = window.bounds
        controller.textView.layoutIfNeeded()
        self.window = window
    }

    private func imageViews(of controller: MarkdownEditorController) -> [NoteImageView] {
        controller.textView.subviews.compactMap { $0 as? NoteImageView }
    }

    func testPictureViewAppearsBelowItsLine() {
        let controller = MarkdownEditorController()
        hosted(controller)
        controller.imageCache.load = { [weak self] _ in self?.loaded(CGSize(width: 200, height: 100)) }
        let done = expectation(description: "load lands")
        let token = controller.imageCache.observeChanges { done.fulfill() }
        defer { controller.imageCache.removeObserver(token) }
        controller.noteDirectory = URL(fileURLWithPath: "/tmp")
        controller.update(text: "![A chart](media/chart.png)\n")
        wait(for: [done], timeout: 10)
        controller.textView.layoutIfNeeded()
        let views = imageViews(of: controller)
        XCTAssertEqual(views.count, 1)
        XCTAssertEqual(views[0].accessibilityLabel, "Image: A chart")
        XCTAssertGreaterThan(views[0].frame.height, 100)
    }

    func testLiveLineShowsTheSourceWithNoView() {
        let controller = MarkdownEditorController()
        hosted(controller)
        controller.imageCache.load = { [weak self] _ in self?.loaded(CGSize(width: 200, height: 100)) }
        controller.noteDirectory = URL(fileURLWithPath: "/tmp")
        controller.update(text: "![A chart](media/chart.png)\n")
        controller.textView.selectedRange = NSRange(location: 0, length: 0)
        controller.selectionChanged()
        controller.textView.layoutIfNeeded()
        XCTAssertTrue(imageViews(of: controller).isEmpty)
        let font = controller.textView.textStorage.attribute(.font, at: 0, effectiveRange: nil) as! UIFont
        XCTAssertGreaterThan(font.pointSize, 1, "the source shows on the live line")
    }
}
