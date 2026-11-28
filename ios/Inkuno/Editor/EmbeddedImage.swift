import Foundation

// The provider's report of one `![alt](src)` run of a line, from the core (`lineImages`).
struct ImageRun: Equatable {
    var startUTF16: Int
    var lenUTF16: Int
    var alt: String
    var src: String
}

/// An embedded picture of the note (`![alt](src)`). Off the live line the source hides and the
/// picture draws fitted to the text width (never upscaled past its natural size), centred, with
/// the alt text (or the file name) as a dimmed centred caption below; on the live line the source
/// shows. Relative paths resolve against the note's folder; remote URLs are never fetched, and
/// show the caption only.
struct EmbeddedImage: Hashable {
    /// The 0-based line holding the markup.
    let line: Int
    /// The whole `![alt](src)` run in the text.
    let range: NSRange
    /// The text between the brackets, as written.
    let alt: String
    /// The address between the parentheses, as written.
    let src: String

    /// Whether `src` names a remote file: anything with a scheme (`https:`, `data:`), which is never
    /// fetched and shows the caption only.
    var isRemote: Bool {
        src.range(of: "^[A-Za-z][A-Za-z0-9+.-]*:", options: .regularExpression) != nil
    }

    /// The caption under the picture: the alt text, or the file name when it is blank.
    func caption(noteDirectory: URL, vaultRoot: URL?) -> String {
        guard !alt.isEmpty else {
            return resolvedURL(noteDirectory: noteDirectory, vaultRoot: vaultRoot)?.lastPathComponent ?? src
        }
        return alt
    }

    /// The file the picture loads from: `src` percent-decoded against the note's folder, or against
    /// the vault root for a leading `/`. Nil for a remote URL or an unresolvable path.
    func resolvedURL(noteDirectory: URL, vaultRoot: URL?) -> URL? {
        guard !isRemote else { return nil }
        let path = src.removingPercentEncoding ?? src
        guard !path.isEmpty else { return nil }
        if path.hasPrefix("/") {
            guard let vaultRoot else { return nil }
            return vaultRoot.appendingPathComponent(String(path.dropFirst()))
        }
        return noteDirectory.appendingPathComponent(path)
    }

    /// Finds the note's embedded pictures: one `![alt](src)` run per core report, in text order.
    /// `lineImages` reports the runs of one line of `text`. Lines in code blocks, tables and figure
    /// blocks hold source, not pictures, and a run inside inline math belongs to the formula.
    static func detect(layouts: [LineLayout], text: String, figures: [FigureBlock],
                       lineImages: (String) -> [ImageRun]) -> [EmbeddedImage] {
        let lines = text.components(separatedBy: "\n")
        let mathRanges = figures.filter { $0.kind == .mathInline }.map(\.range)
        var found: [EmbeddedImage] = []
        for index in layouts.indices {
            let line = layouts[index]
            guard line.kind != .fence, line.kind != .code, line.kind != .table, !line.inCodeBlock else { continue }
            guard !figures.contains(where: { $0.kind != .mathInline && $0.lines.contains(index) }) else { continue }
            guard index < lines.count else { continue }
            let startUTF16 = line.startUTF16
            for run in lineImages(lines[index]) {
                let range = NSRange(location: startUTF16 + run.startUTF16, length: run.lenUTF16)
                guard !mathRanges.contains(where: { NSIntersectionRange($0, range).length > 0 }) else { continue }
                found.append(EmbeddedImage(line: index, range: range, alt: run.alt, src: run.src))
            }
        }
        return found.sorted { $0.range.location < $1.range.location }
    }
}

/// Where the editor draws one picture: its fitted display size and its caption, or the caption alone
/// while the picture loads, fails or is remote.
struct PlacedImage: Equatable {
    let image: EmbeddedImage
    /// The note's folder the path resolves against, and the vault root for a leading `/`.
    let noteDirectory: URL
    let vaultRoot: URL?
    /// The picture's display size in points, zero when only the caption draws.
    let displaySize: CGSize
    /// The room the line reserves below itself: the picture, the caption and the gaps around them.
    let room: CGFloat
    /// The render this size draws: ready, loading, or broken (missing file, remote, undecodable).
    let entry: ImageCache.Entry
    /// The caret is on the picture's line: the source shows, and nothing else draws.
    let live: Bool

    /// The caption under the picture: the alt text, or the file name when it is blank.
    var caption: String {
        image.caption(noteDirectory: noteDirectory, vaultRoot: vaultRoot)
    }

    /// Whether the picture draws: ready with a size, and off the live line.
    var drawsImage: Bool {
        !live && displaySize.width > 0 && displaySize.height > 0
    }
}

/// The layout of a note's embedded pictures: what the styler hides and reserves, and what the views
/// draw. Built on every styling pass from the cache's synchronous lookups; a load that lands rebuilds it.
struct ImageLayout: Equatable {
    /// The pictures to draw, in text order.
    let placed: [PlacedImage]
    /// The room reserved below each picture's line, keyed by the line.
    let spacing: [Int: CGFloat]

    /// The gap above a picture and below its caption, in points.
    static let gap: CGFloat = 8
    /// The gap between a picture and its caption.
    static let captionGap: CGFloat = 4
    /// The height of the caption line.
    static let captionHeight: CGFloat = 18
    /// The estimated height of a picture while its file loads.
    static let estimatedHeight: CGFloat = 140

    /// Builds the layout: `lookup` is the cache's synchronous entry (it kicks off missing loads).
    /// `columnWidth` is the text width in points. `liveLine` is the caret's line, if markers show.
    static func build(images: [EmbeddedImage], liveLine: Int?, columnWidth: CGFloat,
                      noteDirectory: URL, vaultRoot: URL?,
                      lookup: (ImageCache.Request) -> ImageCache.Entry) -> ImageLayout {
        var placed: [PlacedImage] = []
        var spacing: [Int: CGFloat] = [:]
        for image in images {
            let live = image.line == liveLine
            // A remote picture is never fetched: the caption draws alone.
            let url = image.resolvedURL(noteDirectory: noteDirectory, vaultRoot: vaultRoot)
            let entry = url.map { lookup(ImageCache.Request(url: $0)) } ?? .broken
            var size = CGSize.zero
            if case .ready(_, let pixels) = entry, pixels.width > 0, pixels.height > 0 {
                size = displaySize(natural: pixels, columnWidth: columnWidth)
            }
            let room: CGFloat
            if live {
                room = 0
            } else if case .loading = entry {
                room = gap + estimatedHeight + captionGap + captionHeight + gap
            } else if size == .zero {
                room = gap + captionHeight + gap
            } else {
                room = gap + size.height + captionGap + captionHeight + gap
            }
            placed.append(PlacedImage(
                image: image, noteDirectory: noteDirectory, vaultRoot: vaultRoot,
                displaySize: size, room: room, entry: entry, live: live
            ))
            if !live {
                spacing[image.line, default: 0] += room
            }
        }
        return ImageLayout(placed: placed, spacing: spacing)
    }

    /// The size a picture draws at in a column: its natural size when it fits, shrunk to the column
    /// when it does not. Never upscaled past its natural size.
    static func displaySize(natural: CGSize, columnWidth: CGFloat) -> CGSize {
        guard natural.width > 0, natural.height > 0, columnWidth > 0 else {
            return .zero
        }
        guard natural.width > columnWidth else {
            return natural
        }
        return CGSize(width: columnWidth, height: columnWidth * natural.height / natural.width)
    }
}
