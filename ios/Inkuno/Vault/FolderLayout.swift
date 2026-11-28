import Foundation
import InkunoCore

/// The layout every folder has, a vault or the scratch folder (desktop: `inkuno-logic` `trash.rs`,
/// `revision.rs`; the paths come from the core):
///
///     <folder>/.inkuno/trash/              trashed notes and folders
///     <folder>/.inkuno/trash/.revisions/   the histories of the trashed items
///     <folder>/.inkuno/revisions/          the histories of the notes
///
/// `migrate` moves what an older version left (`.trash`, a revision bin at `.inkuno/trash`, a scratch
/// `.revisions`) into place. `emptyTrash`, `purgeRevisions` and `versionCount` are the only deletions of the app's
/// files; their callers confirm first, naming the count.
enum FolderLayout {
    /// The set-aside name of an older revision bin while it moves (kept if the move is interrupted, finished next time).
    private static let moving = ".inkuno/trash-moving"

    static func trash(in root: URL) -> URL {
        root.appendingPathComponent(vaultTrashFolder(), isDirectory: true)
    }

    static func revisionBin(in root: URL) -> URL {
        root.appendingPathComponent(vaultRevisionBin(), isDirectory: true)
    }

    static func revisions(in root: URL) -> URL {
        root.appendingPathComponent(".inkuno/revisions", isDirectory: true)
    }

    /// Brings the folder's layout up to date, once: nothing is overwritten (a taken name gets a number), and a
    /// second call finds nothing to move. The marker of the new layout is the trash's own `.revisions` folder.
    /// `scratch` also moves the older scratch `.revisions` (its histories, and its `.trash` into the bin).
    static func migrate(_ root: URL, scratch: Bool = false) throws {
        let fm = FileManager.default
        let trash = Self.trash(in: root), bin = revisionBin(in: root)
        let aside = root.appendingPathComponent(moving, isDirectory: true)
        if !exists(aside), isDirectory(trash), !exists(bin) {
            try fm.moveItem(at: trash, to: aside)
        }
        if isDirectory(aside) {
            try fm.createDirectory(at: trash, withIntermediateDirectories: true)
            try fm.moveItem(at: aside, to: bin)
        }
        if scratch {
            let legacy = root.appendingPathComponent(legacyScratchRevisionFolder(), isDirectory: true)
            if isDirectory(legacy) {
                let legacyBin = legacy.appendingPathComponent(legacyTrashFolder(), isDirectory: true)
                if isDirectory(legacyBin) {
                    try moveEntries(of: legacyBin, into: bin)
                    try? fm.removeItem(at: legacyBin)
                }
                try moveEntries(of: legacy, into: revisions(in: root), skipping: legacyTrashFolder())
                try? fm.removeItem(at: legacy)
            }
        }
        let notes = root.appendingPathComponent(legacyTrashFolder(), isDirectory: true)
        if isDirectory(notes) {
            try moveEntries(of: notes, into: trash)
            try? fm.removeItem(at: notes)
        }
    }

    /// The trash is made with its revision bin, so the layout stays whole.
    static func makeTrash(in root: URL) throws {
        try FileManager.default.createDirectory(at: revisionBin(in: root), withIntermediateDirectories: true)
    }

    /// The items of the trash (not its revision bin).
    static func trashItems(in root: URL) -> [URL] {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: trash(in: root).path)) ?? []
        return names.filter { $0 != ".revisions" }.sorted().map { trash(in: root).appendingPathComponent($0) }
    }

    /// Empty Trash: deletes the trashed items for good, with their histories, pending lists and origin
    /// records. Returns how many items went. The trash and its revision bin stay.
    @discardableResult
    static func emptyTrash(in root: URL) throws -> Int {
        try migrate(root)
        let items = trashItems(in: root)
        for item in items {
            let name = item.lastPathComponent
            try remove(item)
            try remove(revisionBin(in: root).appendingPathComponent(name))
            if let slot = trashedSidecarPath(trashedName: name) {
                try remove(root.appendingPathComponent(slot))
            }
            if let record = trashOriginPath(trashedName: name) {
                try remove(root.appendingPathComponent(record))
            }
        }
        return items.count
    }

    /// How many saved versions the folder has, in its notes' histories and in the bin of the trashed ones.
    static func versionCount(in root: URL) -> Int {
        count(revisions(in: root)) + count(revisionBin(in: root))
    }

    /// Purge Revisions: deletes every saved version of the folder and the histories of its trashed notes.
    /// Returns how many versions went. The notes and the trash are untouched; the bin's folder stays, as it marks the layout.
    @discardableResult
    static func purgeRevisions(in root: URL) throws -> Int {
        let total = versionCount(in: root)
        try remove(revisions(in: root))
        let bin = revisionBin(in: root)
        for name in (try? FileManager.default.contentsOfDirectory(atPath: bin.path)) ?? [] {
            try remove(bin.appendingPathComponent(name))
        }
        return total
    }

    /// How many revision files are under `folder`, at any depth.
    static func count(_ folder: URL) -> Int {
        guard let names = try? FileManager.default.contentsOfDirectory(atPath: folder.path) else { return 0 }
        return names.reduce(0) { total, name in
            let url = folder.appendingPathComponent(name)
            return total + (isDirectory(url) ? count(url) : (revisionNumberOf(name: name) == nil ? 0 : 1))
        }
    }

    /// Deletes a file or folder (a link is removed, not followed); one that is not there is nothing.
    static func remove(_ url: URL) throws {
        guard (try? url.checkResourceIsReachable()) == true || isLink(url) else { return }
        try FileManager.default.removeItem(at: url)
    }

    // MARK: Helpers

    private static func exists(_ url: URL) -> Bool {
        (try? FileManager.default.attributesOfItem(atPath: url.path)) != nil
    }

    private static func isLink(_ url: URL) -> Bool {
        (try? url.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == true
    }

    private static func isDirectory(_ url: URL) -> Bool {
        var directory: ObjCBool = false
        return FileManager.default.fileExists(atPath: url.path, isDirectory: &directory) && directory.boolValue
    }

    /// Moves every entry of `source` into `target`, each under its name, numbered when taken (core `trashName`).
    private static func moveEntries(of source: URL, into target: URL, skipping skipped: String? = nil) throws {
        let fm = FileManager.default
        for name in try fm.contentsOfDirectory(atPath: source.path) where name != skipped {
            try fm.createDirectory(at: target, withIntermediateDirectories: true)
            let taken = (try? fm.contentsOfDirectory(atPath: target.path)) ?? []
            let free = target.appendingPathComponent(trashName(name: name, taken: taken))
            try fm.moveItem(at: source.appendingPathComponent(name), to: free)
        }
    }
}
