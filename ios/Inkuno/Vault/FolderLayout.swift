import Foundation
import InkunoCore

/// The layout every folder has, a vault or the scratch folder (desktop: `inkuno-logic` `trash.rs`,
/// `revision.rs`; the paths come from the core):
///
///     <folder>/.inkuno/trash/              trashed notes and folders
///     <folder>/.inkuno/trash/.revisions/   the histories of the trashed items
///     <folder>/.inkuno/revisions/          the histories of the notes
///     <folder>/.inkuno/layout              the marker of the new layout, holding "2\n"
///
/// `migrate` moves what an older version left (`.trash`, a revision bin at `.inkuno/trash`, a scratch
/// `.revisions`) into place. `emptyTrash`, `purgeRevisions` and `versionCount` are the only deletions of the app's
/// files; their callers confirm first, naming the count.
enum FolderLayout {
    /// The set-aside name of an older revision bin while it moves (kept if the move is interrupted, finished next time).
    private static let moving = ".inkuno/trash-moving"
    /// The version the layout marker holds: `<folder>/.inkuno/layout` contains exactly this (same rule as the desktop).
    static let layoutVersion = "2\n"

    static func trash(in root: URL) -> URL {
        root.appendingPathComponent(vaultTrashFolder(), isDirectory: true)
    }

    static func revisionBin(in root: URL) -> URL {
        root.appendingPathComponent(vaultRevisionBin(), isDirectory: true)
    }

    static func revisions(in root: URL) -> URL {
        root.appendingPathComponent(".inkuno/revisions", isDirectory: true)
    }

    /// The marker of the new layout: `<folder>/.inkuno/layout`.
    static func layoutMarker(in root: URL) -> URL {
        root.appendingPathComponent(".inkuno/layout")
    }

    /// Whether the folder already has the new layout: the marker is present with its version.
    /// Marked folders never migrate.
    static func isMarked(_ root: URL) -> Bool {
        (try? Data(contentsOf: layoutMarker(in: root))) == Data(layoutVersion.utf8)
    }

    /// Writes the layout marker, so later opens never migrate again. Written whenever the new
    /// layout is created (`makeTrash`) or migrated to.
    static func writeMarker(in root: URL) throws {
        let marker = layoutMarker(in: root)
        try FileManager.default.createDirectory(at: marker.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(layoutVersion.utf8).write(to: marker, options: .atomic)
    }

    /// Whether `.inkuno/trash` is the revision bin of an older version: it exists, holds no `.revisions`
    /// bin of its own, and every entry is a directory holding nothing but revision files (`0001.md`).
    /// A `.md` file of its own is a trashed note of the new layout — then this is the trash, not a
    /// legacy bin, and nothing moves into the bin. Never true for an empty folder.
    static func isLegacyRevisionBin(_ bin: URL) -> Bool {
        guard isDirectory(bin),
              !isDirectory(bin.appendingPathComponent(".revisions")) else { return false }
        guard let entries = try? FileManager.default.contentsOfDirectory(atPath: bin.path),
              !entries.isEmpty else { return false }
        return entries.allSatisfy { name in
            let url = bin.appendingPathComponent(name)
            guard isDirectory(url),
                  let files = try? FileManager.default.contentsOfDirectory(atPath: url.path),
                  !files.isEmpty else { return false }
            return files.allSatisfy { revisionNumberOf(name: $0) != nil }
        }
    }

    /// Brings the folder's layout up to date, once: nothing is overwritten (a taken name gets a number).
    /// A marked folder never migrates; otherwise an older revision bin at `.inkuno/trash` moves into the
    /// trash's own bin, an older `.trash` moves its notes into the trash, and the marker is written, so a
    /// second call finds nothing to move. `scratch` also moves the older scratch `.revisions` (its histories,
    /// and its `.trash` into the bin). Loose `.md` files never move into the bin: they are trashed notes.
    /// Brings the folder's layout up to date, once (see `migrateInside`), through file coordination,
    /// like the trash and rename writes: a Files-app change mid-move cannot interleave.
    static func migrate(_ root: URL, scratch: Bool = false) throws {
        try coordinate(root) { try migrateInside($0, scratch: scratch) }
    }

    private static func migrateInside(_ root: URL, scratch: Bool = false) throws {
        guard !isMarked(root) else { return }
        let fm = FileManager.default
        let trash = Self.trash(in: root), bin = revisionBin(in: root)
        let aside = root.appendingPathComponent(moving, isDirectory: true)
        if isDirectory(aside), isLegacyRevisionBin(aside) {
            // An interrupted move of a real revision bin finishes: the trash is made, the bin moves into it.
            try fm.createDirectory(at: trash, withIntermediateDirectories: true)
            try fm.moveItem(at: aside, to: bin)
        } else if isLegacyRevisionBin(trash) {
            // A set-aside folder only survives an interrupted move; an empty one goes, anything
            // else stops the migration loudly instead of risking its contents.
            if isDirectory(aside) {
                guard (try? fm.contentsOfDirectory(atPath: aside.path))?.isEmpty == true else {
                    throw VaultError.coordination("the earlier move was interrupted")
                }
                try fm.removeItem(at: aside)
            }
            try fm.moveItem(at: trash, to: aside)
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
        try writeMarker(in: root)
    }

    /// The trash is made with its revision bin, so the layout stays whole. A made trash is the new
    /// layout, so the marker is written too.
    static func makeTrash(in root: URL) throws {
        try FileManager.default.createDirectory(at: revisionBin(in: root), withIntermediateDirectories: true)
        try writeMarker(in: root)
    }

    /// The items of the trash (not its revision bin).
    static func trashItems(in root: URL) -> [URL] {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: trash(in: root).path)) ?? []
        return names.filter { $0 != ".revisions" }.sorted().map { trash(in: root).appendingPathComponent($0) }
    }

    /// Empty Trash: deletes the trashed items for good, with their histories, pending lists and origin
    /// records. Returns how many items went. The trash and its revision bin stay.
    /// Only `confirmed` goes: `nil` deletes everything, otherwise only the items the confirmation named
    /// (matched by name), so anything trashed after the confirmation opened stays.
    /// Empties the trash (see `emptyTrashInside`), through file coordination.
    @discardableResult
    static func emptyTrash(in root: URL, confirmed: [URL]? = nil) throws -> Int {
        try coordinate(root) { try emptyTrashInside(in: $0, confirmed: confirmed) }
    }

    private static func emptyTrashInside(in root: URL, confirmed: [URL]? = nil) throws -> Int {
        try migrateInside(root)
        let items: [URL]
        if let confirmed {
            let names = Set(confirmed.map(\.lastPathComponent))
            items = trashItems(in: root).filter { names.contains($0.lastPathComponent) }
        } else {
            items = trashItems(in: root)
        }
        for item in items {
            let name = item.lastPathComponent
            try removeOne(item)
            try removeOne(revisionBin(in: root).appendingPathComponent(name))
            if let slot = trashedSidecarPath(trashedName: name) {
                try removeOne(root.appendingPathComponent(slot))
            }
            if let record = trashOriginPath(trashedName: name) {
                try removeOne(root.appendingPathComponent(record))
            }
        }
        return items.count
    }

    /// How many saved versions the folder has, in its notes' histories and in the bin of the trashed ones.
    static func versionCount(in root: URL) -> Int {
        count(revisions(in: root)) + count(revisionBin(in: root))
    }

    /// Purge Revisions: deletes every saved version of the folder and the histories of its trashed notes.
    /// Returns how many versions went. Only folders holding revision files go: stray files stay, the notes
    /// and the trash are untouched, and the bin's and revisions folders stay.
    /// Purges the revisions (see `purgeRevisionsInside`), through file coordination.
    @discardableResult
    static func purgeRevisions(in root: URL) throws -> Int {
        try coordinate(root) { try purgeRevisionsInside(in: $0) }
    }

    private static func purgeRevisionsInside(in root: URL) throws -> Int {
        let total = versionCount(in: root)
        try removeRevisionFolders(under: revisions(in: root))
        try removeRevisionFolders(under: revisionBin(in: root))
        return total
    }

    /// Deletes every folder directly under `folder` that holds revision files, at any depth. Files and
    /// folders without revision files stay.
    static func removeRevisionFolders(under folder: URL) throws {
        for name in (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? [] {
            let url = folder.appendingPathComponent(name)
            if isDirectory(url), count(url) > 0 {
                try removeOne(url)
            }
        }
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
    /// Through file coordination, like the trash and rename writes.
    static func remove(_ url: URL) throws {
        guard (try? url.checkResourceIsReachable()) == true || isLink(url) else { return }
        try coordinate(url) { try FileManager.default.removeItem(at: $0) }
    }

    /// The uncoordinated delete, for the coordinated batches above (coordinating twice can deadlock).
    private static func removeOne(_ url: URL) throws {
        guard (try? url.checkResourceIsReachable()) == true || isLink(url) else { return }
        try FileManager.default.removeItem(at: url)
    }

    // MARK: Helpers

    /// Runs `body` with a writing claim on `url`, like the store's coordinated writes.
    private static func coordinate<T>(_ url: URL, _ body: (URL) throws -> T) throws -> T {
        var coordinationError: NSError?
        var output: Result<T, Error>?
        NSFileCoordinator().coordinate(writingItemAt: url, options: [], error: &coordinationError) { coordinated in
            output = Result { try body(coordinated) }
        }
        if let coordinationError { throw VaultError.coordination(coordinationError.localizedDescription) }
        guard let output else { throw VaultError.coordination("no result") }
        return try output.get()
    }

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
