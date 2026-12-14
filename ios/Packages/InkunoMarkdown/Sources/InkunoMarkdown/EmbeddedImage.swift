import Foundation
import InkunoCore

// The provider's report of one `![alt](src)` run of a line, from the core (`lineImages`).
public struct ImageRun: Equatable {
    public var startUTF16: Int
    public var lenUTF16: Int
    public var alt: String
    public var src: String
}

/// An embedded picture of the note (`![alt](src)`, `![[src]]`, `<img src>`), found by the core
/// (`notePictures`). Off the live line the source hides and the picture draws fitted as desktop does (natural
/// size below half the text width, the full width from half on), centred, with its caption dimmed and centred below; on the live
/// line the source shows. Relative paths resolve against the note's folder, a leading `/` against the
/// vault root; remote URLs are never fetched, and show the caption only.
public struct EmbeddedImage: Hashable {
    /// The 0-based line holding the markup.
    public let line: Int
    /// The whole markup run in the text.
    public let range: NSRange
    /// The alternative text, as written.
    public let alt: String
    /// The source: a path (percent-decoded) or a URL.
    public let src: String
    /// Whether `src` names a remote file (any scheme: `https:`, `data:`), never fetched.
    public let isRemote: Bool
    /// The caption under the picture: the alt text, or the file name when it is blank.
    public let caption: String
    /// The vault-relative path of the file, resolved for the note at `notePath`; nil when remote or
    /// above the vault root.
    public let vaultPath: String?
    /// The vault-relative path of the note `vaultPath` was resolved for.
    public let notePath: String

    /// The note's pictures, in text order. `notePath` is the note's vault-relative path.
    public static func detect(text: String, notePath: String) -> [EmbeddedImage] {
        InkunoCore.notePictures(text: text, notePath: notePath).map { picture in
            EmbeddedImage(
                line: Int(picture.line),
                range: NSRange(location: Int(picture.startUtf16), length: Int(picture.lenUtf16)),
                alt: picture.alt, src: picture.src, isRemote: picture.remote,
                caption: picture.caption, vaultPath: picture.vaultPath, notePath: notePath
            )
        }
    }

    /// `detect(text:notePath:)` for a caller that does not know the note's path: the paths resolve as for a
    /// note at the vault root, and `resolvedURL` resolves them again for the real note. `layouts`, `figures`
    /// and `lineImages` are not read (the core reads the lines itself).
    public static func detect(layouts: [LineLayout], text: String, figures: [FigureBlock],
                       lineImages: (String) -> [ImageRun]) -> [EmbeddedImage] {
        detect(text: text, notePath: "")
    }

    /// The file the picture loads from, in `vaultRoot`, for the note at `notePath`. Nil for a remote URL or
    /// a path above the vault root.
    public func resolvedURL(notePath: String, vaultRoot: URL) -> URL? {
        let path = notePath == self.notePath
            ? vaultPath
            : InkunoCore.pictureVaultPath(src: src, notePath: notePath)
        return path.map { vaultRoot.appendingPathComponent($0) }
    }

    /// The file the picture loads from, for a note in `noteDirectory`. Outside a vault, the note's folder
    /// stands for the vault root.
    public func resolvedURL(noteDirectory: URL, vaultRoot: URL?) -> URL? {
        let located = Self.notePath(noteDirectory: noteDirectory, vaultRoot: vaultRoot)
        return resolvedURL(notePath: located.notePath, vaultRoot: located.root)
    }

    /// The vault-relative path of a note in `noteDirectory` (its file name does not matter), and the root it
    /// is relative to: `vaultRoot` when the folder is in it, else the folder itself.
    public static func notePath(noteDirectory: URL, vaultRoot: URL?) -> (notePath: String, root: URL) {
        let folder = noteDirectory.resolvingSymlinksInPath().standardizedFileURL.path
        if let vaultRoot {
            let root = vaultRoot.resolvingSymlinksInPath().standardizedFileURL.path
            if folder == root {
                return ("note.md", vaultRoot)
            }
            if folder.hasPrefix(root + "/") {
                return (String(folder.dropFirst(root.count + 1)) + "/note.md", vaultRoot)
            }
        }
        return ("note.md", noteDirectory)
    }
}

/// Where the editor draws one picture: its fitted display size and its caption, or the caption alone
/// while the picture loads, fails or is remote.
public struct PlacedImage: Equatable {
    public let image: EmbeddedImage
    /// The note's folder the path resolves against, and the vault root for a leading `/`.
    public let noteDirectory: URL
    public let vaultRoot: URL?
    /// The picture's display size in points, zero when only the caption draws.
    public let displaySize: CGSize
    /// The room the line reserves below itself: the picture, the caption and the gaps around them.
    public let room: CGFloat
    /// The render this size draws: ready, loading, or broken (missing file, remote, undecodable).
    public let entry: ImageCache.Entry
    /// The caret is on the picture's line: the source shows, and nothing else draws.
    public let live: Bool

    /// The caption under the picture: the alt text, or the file name when it is blank.
    public var caption: String {
        image.caption
    }

    /// Whether the picture draws: ready with a size, and off the live line.
    public var drawsImage: Bool {
        !live && displaySize.width > 0 && displaySize.height > 0
    }
}

/// The layout of a note's embedded pictures: what the styler hides and reserves, and what the views
/// draw. Built on every styling pass from the cache's synchronous lookups; a load that lands rebuilds it.
public struct ImageLayout: Equatable {
    /// The pictures to draw, in text order.
    public let placed: [PlacedImage]
    /// The room reserved below each picture's line, keyed by the line.
    public let spacing: [Int: CGFloat]

    /// The gap above a picture and below its caption, in points.
    public static let gap: CGFloat = 8
    /// The gap between a picture and its caption.
    public static let captionGap: CGFloat = 4
    /// The height of the caption line.
    public static let captionHeight: CGFloat = 18
    /// The estimated height of a picture while its file loads.
    public static let estimatedHeight: CGFloat = 140

    /// Builds the layout: `lookup` is the cache's synchronous entry (it kicks off missing loads).
    /// `columnWidth` is the text width in points. `liveLine` is the caret's line, if markers show.
    public static func build(images: [EmbeddedImage], liveLine: Int?, columnWidth: CGFloat,
                      noteDirectory: URL, vaultRoot: URL?,
                      lookup: (ImageCache.Request) -> ImageCache.Entry) -> ImageLayout {
        var placed: [PlacedImage] = []
        var spacing: [Int: CGFloat] = [:]
        let located = EmbeddedImage.notePath(noteDirectory: noteDirectory, vaultRoot: vaultRoot)
        for image in images {
            let live = image.line == liveLine
            // A remote picture is never fetched: the caption draws alone.
            let url = image.resolvedURL(notePath: located.notePath, vaultRoot: located.root)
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

    /// The size a picture draws at in a column, as desktop draws it (core `image_display_size`): a picture
    /// narrower than half the column keeps its natural size, and one at or above half fills the column.
    public static func displaySize(natural: CGSize, columnWidth: CGFloat) -> CGSize {
        let size = InkunoCore.imageDisplaySize(
            naturalW: Double(natural.width), naturalH: Double(natural.height), textWidth: Double(columnWidth)
        )
        return CGSize(width: size.w, height: size.h)
    }

    /// Public, since the memberwise init of a package type is internal.
    public init(placed: [PlacedImage], spacing: [Int: CGFloat]) {
        self.placed = placed
        self.spacing = spacing
    }
}
