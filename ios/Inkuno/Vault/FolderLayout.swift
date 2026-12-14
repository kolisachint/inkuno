import Foundation
import InkunoCore
import InkunoMarkdown

/// The layout every folder has, a vault or the scratch folder (desktop: `inkuno-logic` `trash.rs`,
/// `revision.rs`; the paths come from the core):
///
///     <folder>/.inkuno/trash/              trashed notes and folders
///     <folder>/.inkuno/trash/.revisions/   the histories of the trashed items
///     <folder>/.inkuno/revisions/          the histories of the notes
///     <folder>/.inkuno/layout              the marker of the new layout, holding "2\n"
///
/// `migrate` moves what an older version left (`.trash`, a revision bin at `.inkuno/trash`, a scratch
/// `.revisions`) into place. `emptyTrash` and `purgeRevisions` are the only deletions of the app's files;
/// their callers confirm first, naming the count (`versionCount`). What moves and what goes is the core's
/// (`migrationPlan`, `emptyTrashTargets`, `purgeRevisionsPlan`, the desktop's rules): this runs it on the disk.
enum FolderLayout {
    static func trash(in root: URL) -> URL {
        root.appendingPathComponent(vaultTrashFolder(), isDirectory: true)
    }

    static func revisionBin(in root: URL) -> URL {
        root.appendingPathComponent(vaultRevisionBin(), isDirectory: true)
    }

    static func revisions(in root: URL) -> URL {
        root.appendingPathComponent(revisionsFolder(), isDirectory: true)
    }

    /// The marker of the new layout (core `layoutMarkerName`).
    static func layoutMarker(in root: URL) -> URL {
        root.appendingPathComponent(layoutMarkerName())
    }

    /// Writes the layout marker (core `layoutMarkerText`), so later opens never migrate again. Written
    /// whenever the new layout is created (`makeTrash`) or migrated to.
    static func writeMarker(in root: URL) throws {
        let marker = layoutMarker(in: root)
        try FileManager.default.createDirectory(at: marker.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(layoutMarkerText().utf8).write(to: marker, options: .atomic)
    }

    /// Brings the folder's layout up to date, once (see `migrateInside`), through file coordination,
    /// like the trash and rename writes: a Files-app change mid-move cannot interleave.
    static func migrate(_ root: URL, scratch: Bool = false, defaults: UserDefaults = .standard) throws {
        try coordinate(root) { try migrateInside($0, scratch: scratch, defaults: defaults) }
    }

    /// The defaults key that records, on this device, that the folder at `root` had nothing to move: it counts as
    /// marked from then on (as the marker file would make it), without the app folder being made to say so.
    static func settledKey(for root: URL) -> String {
        "inkuno.layoutSettled." + VaultStore.canonicalPath(root)
    }

    /// Runs the core's migration (`migrationPlan`, the desktop's `migrate_folder`) on what the disk
    /// holds: nothing is overwritten (a taken name gets a number), a marked folder never migrates, and
    /// the marker is written last, so a second call finds nothing to move.
    private static func migrateInside(_ root: URL, scratch: Bool = false, defaults: UserDefaults = .standard) throws {
        let fm = FileManager.default
        let url = { (rel: String) in root.appendingPathComponent(rel) }
        let settled = defaults.bool(forKey: settledKey(for: root))
        let plan = migrationPlan(snapshot: snapshot(of: root, scratch: scratch, settled: settled))
        // Nothing to move: the marker alone would make the app's folder (`.inkuno`) just to say so. On a Dropbox
        // folder seen through the Files app that hidden folder can arrive as "Unknown file.inkuno" at the top of
        // Dropbox, so a plain folder is left as it is until it has something to settle (`skipsMarkerOnly`).
        // The folder still migrates only once: this device remembers it was settled, so a `.trash` another app makes
        // later is left where it is, as the marker would leave it.
        if Self.skipsMarkerOnly(plan, appFolderExists: isDirectory(appFolder(in: root))) {
            defaults.set(true, forKey: settledKey(for: root))
            return
        }
        for step in plan {
            switch step {
            case .createDir(let path):
                try fm.createDirectory(at: url(path), withIntermediateDirectories: true)
            case .move(let from, let to):
                try fm.moveItem(at: url(from), to: url(to))
            case .moveEntries(let from, let to, let skip):
                try moveEntries(of: url(from), into: url(to), skipping: skip)
            case .removeEmptyDir(let path):
                // `removeItem` would take the contents too: only an empty folder goes.
                if (try? fm.contentsOfDirectory(atPath: url(path).path))?.isEmpty == true {
                    try? fm.removeItem(at: url(path))
                }
            case .writeMarker:
                try writeMarker(in: root)
            }
        }
    }

    /// The app's own folder in `root` (`.inkuno`), the parent of the marker.
    static func appFolder(in root: URL) -> URL {
        layoutMarker(in: root).deletingLastPathComponent()
    }

    /// Whether a migration plan is only the marker for a folder that has no app folder yet: nothing would
    /// move, and writing it would create the app folder in the person's vault for no reason. The marker is
    /// written later, with the first trash (`makeTrash`) or the first real move.
    static func skipsMarkerOnly(_ plan: [MigrationStep], appFolderExists: Bool) -> Bool {
        guard !appFolderExists else { return false }
        return plan.allSatisfy { if case .writeMarker = $0 { return true } else { return false } }
    }

    /// What the core's migration needs to know of the folder (core `LayoutSnapshot`). Names are matched
    /// exactly, case included.
    private static func snapshot(of root: URL, scratch: Bool, settled: Bool = false) -> LayoutSnapshot {
        let fm = FileManager.default
        let trash = Self.trash(in: root)
        let legacy = root.appendingPathComponent(legacyScratchRevisionFolder(), isDirectory: true)
        let entries: [TrashEntry]? = isDirectory(trash) ? names(in: trash).map { name in
            let children = isRealDirectory(trash.appendingPathComponent(name))
                ? try? fm.contentsOfDirectory(atPath: trash.appendingPathComponent(name).path) : nil
            return TrashEntry(name: name, dir: children != nil, children: children ?? [])
        } : nil
        return LayoutSnapshot(
            marked: settled || exists(layoutMarker(in: root)),
            moving: isDirectory(root.appendingPathComponent(trashMovingFolder(), isDirectory: true)),
            bin: exists(revisionBin(in: root)),
            trash: entries,
            scratch: scratch,
            legacyRevisions: isDirectory(legacy),
            legacyRevisionsTrash: names(in: legacy).contains(legacyTrashFolder()),
            legacyTrash: names(in: root).contains(legacyTrashFolder())
        )
    }

    /// The trash is made with its revision bin, so the layout stays whole. A made trash is the new
    /// layout, so the marker is written too.
    static func makeTrash(in root: URL) throws {
        try FileManager.default.createDirectory(at: revisionBin(in: root), withIntermediateDirectories: true)
        try writeMarker(in: root)
    }

    /// The items of the trash (not its revision bin), by name (core `emptyTrashTargets`).
    static func trashItems(in root: URL) -> [URL] {
        emptyTrashTargets(trashNames: names(in: trash(in: root)), confirmed: nil)
            .map { trash(in: root).appendingPathComponent($0) }
    }

    /// Empty Trash: deletes the trashed items for good, with their histories, pending lists and origin
    /// records. Returns how many items went. The trash and its revision bin stay.
    /// Only `confirmed` goes: `nil` deletes everything, otherwise only the items the confirmation named
    /// (matched by name, core `emptyTrashTargets`), so anything trashed after the confirmation opened stays.
    /// Empties the trash (see `emptyTrashInside`), through file coordination.
    @discardableResult
    static func emptyTrash(in root: URL, confirmed: [URL]? = nil) throws -> Int {
        try coordinate(root) { try emptyTrashInside(in: $0, confirmed: confirmed) }
    }

    private static func emptyTrashInside(in root: URL, confirmed: [URL]? = nil) throws -> Int {
        try migrateInside(root)
        let targets = emptyTrashTargets(
            trashNames: names(in: trash(in: root)), confirmed: confirmed?.map(\.lastPathComponent)
        )
        for name in targets {
            try removeOne(trash(in: root).appendingPathComponent(name))
            try removeOne(revisionBin(in: root).appendingPathComponent(name))
            if let slot = trashedSidecarPath(trashedName: name) {
                try removeOne(root.appendingPathComponent(slot))
            }
            if let record = trashOriginPath(trashedName: name) {
                try removeOne(root.appendingPathComponent(record))
            }
        }
        return targets.count
    }

    /// How many saved versions the folder has, in its notes' histories and in the bin of the trashed ones:
    /// what Purge Revisions deletes (core `purgeRevisionsPlan`).
    static func versionCount(in root: URL) -> Int {
        Int(purgePlan(in: root).versionCount)
    }

    /// Purge Revisions: deletes every saved version of the folder and the histories of its trashed notes.
    /// Returns how many versions went. What goes is the core's (`purgeRevisionsPlan`, the desktop's
    /// `purge`): what holds revision files, then the revisions folder when nothing else is in it; stray
    /// files stay, the notes and the trash are untouched, and the bin's folder stays.
    /// Purges the revisions (see `purgeRevisionsInside`), through file coordination.
    @discardableResult
    static func purgeRevisions(in root: URL) throws -> Int {
        try coordinate(root) { try purgeRevisionsInside(in: $0) }
    }

    private static func purgeRevisionsInside(in root: URL) throws -> Int {
        let plan = purgePlan(in: root)
        for rel in plan.deleteRelPaths {
            try removeOne(root.appendingPathComponent(rel))
        }
        return Int(plan.versionCount)
    }

    /// The core's purge of the folder, from every entry under its revisions folder and its revision bin.
    private static func purgePlan(in root: URL) -> PurgePlan {
        var entries: [RevisionTreeEntry] = []
        for rel in [revisionsFolder(), vaultRevisionBin()] {
            listTree(root: root, rel: rel, into: &entries)
        }
        return purgeRevisionsPlan(entries: entries)
    }

    /// Every entry under `root/rel`, at any depth, vault-relative. A link is not followed.
    private static func listTree(root: URL, rel: String, into entries: inout [RevisionTreeEntry]) {
        for name in names(in: root.appendingPathComponent(rel)) {
            let path = rel + "/" + name
            let dir = isRealDirectory(root.appendingPathComponent(path))
            entries.append(RevisionTreeEntry(relPath: path, dir: dir))
            if dir { listTree(root: root, rel: path, into: &entries) }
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

    /// Whether `url` is a folder itself, not a link to one.
    private static func isRealDirectory(_ url: URL) -> Bool {
        let type = (try? FileManager.default.attributesOfItem(atPath: url.path))?[.type] as? FileAttributeType
        return type == .typeDirectory
    }

    /// The names of the entries of a folder (none when it cannot be read).
    private static func names(in folder: URL) -> [String] {
        (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []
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
