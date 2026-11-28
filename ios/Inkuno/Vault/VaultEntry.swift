import Foundation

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

    /// The image file extensions, lowercase and without the dot.
    static let imageExtensions: Set<String> = [
        "png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "bmp", "tif", "tiff", "svg",
    ]

    /// Whether `url` names an image file.
    static func isImageFile(_ url: URL) -> Bool {
        imageExtensions.contains(url.pathExtension.lowercased())
    }

    /// The real URL: the folder itself, or the `.md` / `.html` file (even for a placeholder).
    let url: URL
    let kind: Kind
    /// An iCloud placeholder (`.Name.md.icloud`) stands in for this entry, or the file is ubiquitous
    /// and not yet downloaded: the file is not on disk until its download finishes. The kind stays real
    /// (a placeholder image is `.image`), so every entry routes by its extension.
    let notDownloaded: Bool
    let modified: Date?

    var id: URL { url }

    init(url: URL, kind: Kind, notDownloaded: Bool = false, modified: Date?) {
        self.url = url
        self.kind = kind
        self.notDownloaded = notDownloaded
        self.modified = modified
    }

    /// Folder name, or the note name without its extension (an HTML page shows its `<title>`).
    var title: String {
        kind == .folder ? url.lastPathComponent : url.deletingPathExtension().lastPathComponent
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
    /// numbered form (`Name (conflict DATE) 2.md`) mapping back too. Nil when the name is no copy.
    /// Mirrors the desktop's `conflict_path` / `free_conflict_path` (`shell/notes.rs`).
    static func conflictTarget(ofConflictCopy url: URL) -> URL? {
        let ext = url.pathExtension
        let stem = url.deletingPathExtension().lastPathComponent
        guard let open = stem.range(of: " (conflict ") else { return nil }
        guard let close = stem.range(of: ")", range: open.upperBound..<stem.endIndex),
              close.lowerBound > open.upperBound
        else { return nil }
        let base = String(stem[..<open.lowerBound]).trimmingCharacters(in: .whitespaces)
        guard !base.isEmpty else { return nil }
        // A numbered copy (`Name (conflict DATE) 2.md`) maps back like the unnumbered one; anything
        // else after the marker is a plain note that happens to share the shape.
        let after = String(stem[close.upperBound...]).trimmingCharacters(in: .whitespaces)
        guard after.isEmpty || Int(after) != nil else { return nil }
        var target = url.deletingLastPathComponent().appendingPathComponent(base)
        if !ext.isEmpty { target = target.appendingPathExtension(ext) }
        return target
    }
}
