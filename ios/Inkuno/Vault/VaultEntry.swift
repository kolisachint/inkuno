import Foundation
import InkunoCore
import InkunoMarkdown

/// One row of the notes folder: a subfolder, a note, an HTML page, an image, or a file that iCloud
/// has not downloaded yet.
struct VaultEntry: Identifiable, Hashable, Sendable {
    enum Kind: Sendable {
        case folder
        case note
        /// An HTML page of the vault (`.html`): read-only, shown in a webview.
        case page
        /// An image of the vault (png, jpg, gif, webp, heic, bmp, tiff, svg): read-only, shown fitted.
        case image
    }

    /// The image file extensions, lowercase and without the dot (core `imageFileExtensions`).
    static let imageExtensions: Set<String> = Set(imageFileExtensions())

    /// Whether `url` names an image file (core `isImageFileName`).
    static func isImageFile(_ url: URL) -> Bool {
        isImageFileName(name: url.lastPathComponent)
    }

    /// The real URL: the folder itself, or the `.md` / `.html` file (even for a placeholder).
    let url: URL
    let kind: Kind
    /// An iCloud placeholder (`.Name.md.icloud`) stands in for this entry, or the file is ubiquitous
    /// and not yet downloaded: the file is not on disk until its download finishes. The kind stays real
    /// (a placeholder image is `.image`), so every entry routes by its extension.
    let notDownloaded: Bool
    let modified: Date?
    /// Folder name, or the note name without its extension (core `entryTitle`; an HTML page shows its
    /// `<title>`).
    let title: String

    var id: URL { url }

    init(url: URL, kind: Kind, notDownloaded: Bool = false, modified: Date?, title: String? = nil) {
        self.url = url
        self.kind = kind
        self.notDownloaded = notDownloaded
        self.modified = modified
        self.title = title ?? entryTitle(fileName: url.lastPathComponent, isFolder: kind == .folder)
    }

    var isNote: Bool { kind != .folder }

    /// Whether this row is a sync-conflict copy (`Name (conflict DATE).md`, numbered when taken).
    var isConflictCopy: Bool {
        Self.conflictTarget(ofConflictCopy: url) != nil
    }

    /// The note the conflict copy belongs to, in the same folder. Nil when this is no copy.
    var conflictSourceURL: URL? {
        Self.conflictTarget(ofConflictCopy: url)
    }

    /// The note a conflict copy belongs to: `Dir/Name (conflict DATE).md` → `Dir/Name.md`, with the
    /// numbered form (`Name (conflict DATE) 2.md`) mapping back too. Nil when the name is no copy
    /// (core `conflictTarget`, the desktop's conflict names).
    static func conflictTarget(ofConflictCopy url: URL) -> URL? {
        InkunoCore.conflictTarget(fileName: url.lastPathComponent).map {
            url.deletingLastPathComponent().appendingPathComponent($0)
        }
    }
}

extension VaultEntry.Kind {
    /// The kind of a row the core listed (`EntryKind`).
    init(_ kind: EntryKind) {
        switch kind {
        case .folder: self = .folder
        case .note: self = .note
        case .page: self = .page
        case .image: self = .image
        }
    }
}
