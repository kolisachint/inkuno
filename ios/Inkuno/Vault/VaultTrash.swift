import Foundation
import InkunoCore
import Observation
import InkunoMarkdown

/// What rename a relink plan was made for: the renamed note's vault-relative path now, its file name
/// before and after, and every note path the plan knew. `applyRelink` replans from this on fresh text
/// (the core `relinkPlan` needs the same arguments the plan was made with). See `relinkPlan`.
struct RelinkContext {
    let currentRel: String
    let oldFileName: String
    let newFileName: String
    let allNotePaths: [String]
}

/// A relink plan with the context it was planned under: `applyRelink` replans each rewrite from fresh
/// text using that context, so applying a plan never depends on whichever plan was made last.
struct PlannedRelink {
    let plan: RelinkPlan
    let context: RelinkContext
}

extension Notification.Name {
    /// Posted with no object after a note or folder moves to or from the vault's trash, so open folder lists reload.
    static let inkunoVaultChanged = Notification.Name("inkunoVaultChanged")
}

// MARK: - Vault operations: Trash, rename/move/duplicate, versions, pending review
//
// Mirrors the desktop's on-disk behavior (nothing is destroyed or overwritten). The paths, names,
// version files and pending lists are the Rust core's (InkunoCore); this extension does the file IO:
// - Trash is the vault's `.inkuno/trash` folder (the layout of every folder: `FolderLayout`), its history waits in
//   `.inkuno/trash/.revisions` and its pending lists in `.inkuno/pending-trash`, and the folder it came from is
//   kept in `.inkuno/trash-origin`, with the item's file number, so a record left for a gone item is not read
//   for a later one. An older `.trash` is moved into place when it is first needed (`FolderLayout.migrate`).
// - Empty Trash, Purge Revisions and Clear history are the only deletions, each confirmed by its caller.
// - A version lives in `.inkuno/revisions/<note-rel-path>/NNNN.md`.
// - Pending changes live in `.inkuno/pending/<note-rel-path>.json`.

extension VaultStore {
    // MARK: Layout

    /// The vault's trash folder (created on first use, with its revision bin).
    var trashDir: URL? {
        vaultURL.map { FolderLayout.trash(in: $0) }
    }

    /// Settles the vault's layout: what an older version left (`.trash`, the old revision bin) moves into place.
    /// Idempotent; called before anything reads or writes the trash.
    func migrateLayout() {
        guard let root = vaultURL else { return }
        try? FolderLayout.migrate(root, defaults: defaults)
    }

    /// The pending-changes list beside a note: `.inkuno/pending/<note path>.json` (core `sidecarPath`).
    func pendingFile(for note: URL) -> URL? {
        guard let root = vaultURL, let rel = relativePath(of: note), let path = sidecarPath(notePath: rel) else { return nil }
        return root.appendingPathComponent(path)
    }

    /// The folder of a note's versions: `.inkuno/revisions/<note path>` (core `revisionFolder`).
    func revisionDir(for note: URL) -> URL? {
        guard let root = vaultURL, let rel = relativePath(of: note), let path = revisionFolder(notePath: rel) else { return nil }
        return root.appendingPathComponent(path, isDirectory: true)
    }

    // MARK: Trash

    /// Contents of the vault's trash, most recently modified first
    /// (`platform/vault.rs` `trashed`).
    func trashedNotes() throws -> [VaultEntry] {
        guard let root = vaultURL, let bin = trashDir else { throw VaultError.noVault }
        migrateLayout()
        guard FileManager.default.fileExists(atPath: bin.path) else { return [] }
        let items = try coordinateRead(bin) {
            try FileManager.default.contentsOfDirectory(at: $0, includingPropertiesForKeys: [.contentModificationDateKey], options: [])
        }
        let notes = items.filter { $0.pathExtension.lowercased() == "md" }
        return notes.map { url in
            let modified = try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate
            return VaultEntry(url: url, kind: .note, modified: modified)
        }
        .sorted { ($0.modified ?? .distantPast) > ($1.modified ?? .distantPast) }
    }

    func trashCount() -> Int {
        (try? trashedNotes().count) ?? 0
    }

    /// How many items (notes and folders) the trash holds: what Empty Trash deletes.
    func trashItemCount() -> Int {
        guard let root = vaultURL else { return 0 }
        migrateLayout()
        return FolderLayout.trashItems(in: root).count
    }

    /// Every trashed item (notes and folders): what the Empty Trash confirmation lists. The caller
    /// snapshots this when the confirmation opens and passes it back to `emptyTrash(confirmed:)`.
    func trashItemURLs() -> [URL] {
        guard let root = vaultURL else { return [] }
        migrateLayout()
        return FolderLayout.trashItems(in: root)
    }

    /// Empty Trash: deletes the trashed items for good, with their histories and pending lists. The caller
    /// asks first, naming the confirmed count; only `confirmed` goes (`nil` deletes everything), so anything
    /// trashed after the confirmation opened stays. Returns how many items went.
    @discardableResult
    func emptyTrash(confirmed: [URL]? = nil) throws -> Int {
        guard let root = vaultURL else { throw VaultError.noVault }
        let count = try FolderLayout.emptyTrash(in: root, confirmed: confirmed)
        NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
        return count
    }

    /// How many saved versions the vault has (every note's, and the trashed notes'): what Purge Revisions deletes.
    func versionCount() -> Int {
        vaultURL.map { FolderLayout.versionCount(in: $0) } ?? 0
    }

    /// Purge Revisions: deletes every saved version of the vault. The notes stay. The caller asks first.
    @discardableResult
    func purgeRevisions() throws -> Int {
        guard let root = vaultURL else { throw VaultError.noVault }
        return try FolderLayout.purgeRevisions(in: root)
    }

    /// How many saved versions `note` has.
    func versionCount(of note: URL) -> Int {
        revisionDir(for: note).map { FolderLayout.count($0) } ?? 0
    }

    /// Clear history: deletes every saved version of one note. The note stays. The caller asks first.
    @discardableResult
    func clearHistory(of note: URL) throws -> Int {
        guard let dir = revisionDir(for: note) else { throw VaultError.noVault }
        let count = FolderLayout.count(dir)
        try FolderLayout.remove(dir)
        return count
    }

    /// The folder a trashed item shows under its title, from its origin record: the folder it came from, or
    /// "Notes" for the vault root, as the tree labels it (core `trashOriginShown`).
    func trashOrigin(of url: URL) -> String {
        let folder = vaultURL.map { originFolder(of: url, root: $0) } ?? ""
        return trashOriginShown(folder: folder)
    }

    /// The file number of the item at `url` (its inode on the device). A rename keeps it. Nil when it cannot be read.
    static func fileNumber(of url: URL) -> UInt64? {
        guard let attributes = try? FileManager.default.attributesOfItem(atPath: url.path) else { return nil }
        return (attributes[.systemFileNumber] as? NSNumber)?.uint64Value
    }

    /// The folder the trashed item at `url` goes back to, from its origin record and its file number now (core
    /// `trashOriginParse`): the vault root (`""`) when the record is missing, another item's or invalid.
    private func originFolder(of url: URL, root: URL) -> String {
        guard let record = originRecordText(trashedName: url.lastPathComponent, root: root),
              let number = Self.fileNumber(of: url) else { return "" }
        return trashOriginParse(recordText: record, fileNumber: number) ?? ""
    }

    /// The text of a trashed item's origin record (`.inkuno/trash-origin/<name>.txt`), nil when there is none.
    private func originRecordText(trashedName: String, root: URL) -> String? {
        guard let path = trashOriginPath(trashedName: trashedName),
              let data = try? Data(contentsOf: root.appendingPathComponent(path)) else { return nil }
        return String(decoding: data, as: UTF8.self)
    }

    /// Writes the origin record of a trashed item (core `trashOriginRender`): the folder it came from, then the
    /// item's file number. A record already under that name is stale: a new item got this trashed name, so it is
    /// replaced, not moved aside.
    private func writeOriginRecord(_ folder: String, fileNumber: UInt64, trashedName: String, root: URL) throws {
        guard let path = trashOriginPath(trashedName: trashedName) else { return }
        let file = root.appendingPathComponent(path)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let text = trashOriginRender(folder: folder, fileNumber: fileNumber)
        try coordinateWrite(file) { try Data(text.utf8).write(to: $0, options: .atomic) }
    }

    /// The folder a trashed item goes back to: its origin folder when the record names one that is not a file
    /// (created when it is gone, nothing is destroyed), else the vault root.
    private func restoreDestination(of url: URL, root: URL) -> URL {
        let origin = originFolder(of: url, root: root)
        guard !origin.isEmpty else { return root }
        let folder = root.appendingPathComponent(origin, isDirectory: true)
        var isDirectory: ObjCBool = false
        if FileManager.default.fileExists(atPath: folder.path, isDirectory: &isDirectory) {
            return isDirectory.boolValue ? folder : root
        }
        guard (try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)) != nil else {
            return root
        }
        return folder
    }

    /// Moves the note or folder to the vault's trash under a free name: `Name.md`, then
    /// `2 Name.md`, `3 Name.md`… (`platform/vault.rs` `trash`). Nothing is destroyed. The note's
    /// history and pending list move to their bins with it (`revisions.rs` `trash_along`,
    /// `sidecar.rs` `trash_along`), moved aside under a free name when a stale entry sits there.
    @discardableResult
    func trashItem(at url: URL) throws -> URL {
        guard let root = vaultURL, let bin = trashDir else { throw VaultError.noVault }
        try FolderLayout.migrate(root, defaults: defaults)
        try FolderLayout.makeTrash(in: root)
        let free = bin.appendingPathComponent(trashName(name: url.lastPathComponent, taken: Self.names(in: bin)))
        let isFolder = Self.isFolder(url)
        let origin = relativePath(of: url).map { trashOriginOfRelPath(relPath: $0) } ?? ""
        try coordinateMove(from: url, to: free)
        // Undo brings it back as any note: it does not go a second time when it is left.
        settleNote(at: url)
        moveAsideHistoryAndPending(from: url, trashedName: free.lastPathComponent, root: root)
        // The folder it came from is kept beside the trash, with the item's file number, so Restore can put it
        // back. Failing to write it only means the item restores to the root.
        if let number = Self.fileNumber(of: free) {
            try? writeOriginRecord(origin, fileNumber: number, trashedName: free.lastPathComponent, root: root)
        }
        indexRemoved(at: url, isFolder: isFolder)
        NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
        return free
    }

    /// Takes a trashed item back to the folder it came from (its origin record; the root when the record is
    /// missing or invalid), under its name, numbered when taken (`platform/vault.rs` `restore`): `Plan.md`, then
    /// `Plan 2.md`. Nothing is overwritten. Its history and pending list come back with it when no history of
    /// that name is there (`revisions.rs` `restore_along`, `sidecar.rs` `restore_along`). The origin record is
    /// removed once the item is back.
    @discardableResult
    func restoreFromTrash(at url: URL) throws -> URL {
        guard let root = vaultURL else { throw VaultError.noVault }
        try FolderLayout.migrate(root, defaults: defaults)
        let folder = restoreDestination(of: url, root: root)
        let isFolder = Self.isFolder(url)
        let free = Self.freeURL(for: url.lastPathComponent, isDir: isFolder, in: folder)
        try coordinateMove(from: url, to: free)
        restoreHistoryAndPending(trashedName: url.lastPathComponent, to: free, root: root)
        if let path = trashOriginPath(trashedName: url.lastPathComponent) {
            try? FileManager.default.removeItem(at: root.appendingPathComponent(path))
        }
        if isFolder {
            indexRemoved(at: url, isFolder: true)
        } else {
            indexNote(at: free, text: (try? readNote(at: free)) ?? "")
        }
        NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
        return free
    }

    // MARK: Rename / move / duplicate

    /// Renames a note or folder in place, under the name the core makes of `name` (`renameTargetName`: cleaned,
    /// `.md` added to a note's name without an extension). Refuses when the name is taken or nothing is left of
    /// it, so nothing is overwritten. The note's history and pending list follow the new name.
    @discardableResult
    func renameItem(at url: URL, to name: String) throws -> URL {
        guard vaultURL != nil else { throw VaultError.noVault }
        let isFolder = Self.isFolder(url)
        guard let file = renameTargetName(input: name, isDir: isFolder) else { throw VaultError.nameTaken(url) }
        let target = url.deletingLastPathComponent().appendingPathComponent(file, isDirectory: isFolder)
        // A change of case only (« plan.md » to « Plan.md ») finds the item itself on a case-insensitive disk:
        // that is not a taken name. It goes through a hidden temporary name, which every disk accepts.
        let caseOnly = file != url.lastPathComponent && file.lowercased() == url.lastPathComponent.lowercased()
        if caseOnly {
            let step = url.deletingLastPathComponent()
                .appendingPathComponent(".inkuno-rename-\(UUID().uuidString)", isDirectory: isFolder)
            try coordinateMove(from: url, to: step)
            try coordinateMove(from: step, to: target)
        } else {
            guard !FileManager.default.fileExists(atPath: target.path),
                  !FileManager.default.fileExists(atPath: Self.placeholderURL(for: target).path)
            else { throw VaultError.nameTaken(target) }
            try coordinateMove(from: url, to: target)
        }
        moveAlongHistoryAndPending(from: url, to: target)
        indexMoved(from: url, to: target, isFolder: isFolder)
        return target
    }

    /// Renames a note or folder from the name sheet. A note keeps `.md` (added when the name has none), and the links
    /// to it across the vault follow its new name (`relinkPlan`, `applyRelink`). Refuses a name with `/`, `\` or `:`
    /// or nothing left once cleaned (`badName`), a taken one (`nameTaken`), and a note whose link sits in a pending
    /// change of a linking note (`linkPending`), as the desktop does. Returns `url` itself when the name is unchanged.
    /// Posts `inkunoVaultChanged`.
    @discardableResult
    func renameRelinking(at url: URL, to name: String) throws -> URL {
        guard vaultURL != nil else { throw VaultError.noVault }
        guard !Self.hasBadNameCharacter(name) else { throw VaultError.badName(name) }
        let isFolder = Self.isFolder(url)
        let isNote = !isFolder && url.pathExtension.lowercased() == "md"
        let typed = (isNote && !name.lowercased().hasSuffix(".md")) ? name + ".md" : name
        guard let file = renameTargetName(input: typed, isDir: isFolder) else { throw VaultError.badName(name) }
        guard file != url.lastPathComponent else { return url }
        let target = url.deletingLastPathComponent().appendingPathComponent(file, isDirectory: isFolder)
        if isNote, relinkPlan(from: url, current: url, to: target)?.plan.refused == true { throw VaultError.linkPending }
        let renamed = try renameItem(at: url, to: typed)
        if isNote, let planned = relinkPlan(from: url, current: renamed, to: renamed) {
            applyRelink(planned)
        }
        NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
        return renamed
    }

    /// Whether `name` holds a character no file or folder name may have here: `/`, `\` or `:`.
    static func hasBadNameCharacter(_ name: String) -> Bool {
        name.contains { "/\\:".contains($0) }
    }

    /// The name of a new folder in `folder`: `New folder`, then `New folder 2`, `New folder 3`… (core `freeFileName`).
    func newFolderName(in folder: URL) -> String {
        freeFileName(name: "New folder", isDir: true, taken: Self.names(in: folder))
    }

    /// Creates the folder `name` in `folder`, cleaned as a rename cleans it (`renameTargetName`). Refuses a name with
    /// `/`, `\` or `:` or nothing left once cleaned (`badName`), and a taken one, case ignored (`nameTaken`): nothing
    /// is overwritten. Posts `inkunoVaultChanged`.
    @discardableResult
    func createFolder(named name: String, in folder: URL) throws -> URL {
        guard vaultURL != nil else { throw VaultError.noVault }
        guard !Self.hasBadNameCharacter(name), let clean = renameTargetName(input: name, isDir: true)
        else { throw VaultError.badName(name) }
        let target = folder.appendingPathComponent(clean, isDirectory: true)
        guard freeFileName(name: clean, isDir: true, taken: Self.names(in: folder)) == clean,
              !FileManager.default.fileExists(atPath: target.path)
        else { throw VaultError.nameTaken(target) }
        try coordinateWrite(target) { try FileManager.default.createDirectory(at: $0, withIntermediateDirectories: false) }
        NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
        return target
    }

    /// The links a note's rename rewrites across the vault (core `relinkPlan`, the desktop's `link_scan`): the
    /// `[[links]]` to its old name, and the relative addresses of its file. The note was called `old` (its file at
    /// `oldURL`), is now on disk at `current` and goes to `newURL`, all three in one folder (a title renames in
    /// place); the open note itself is left out (its editor holds its text). Nothing is written: `refused` when a
    /// link to rewrite sits in a pending change, as the desktop refuses the rename then. This reads the notes.
    /// Nil when the note is outside the vault or the vault cannot be listed: there is no plan to apply.
    func relinkPlan(from oldURL: URL, current: URL, to newURL: URL) -> PlannedRelink? {
        let none = RelinkPlan(rewrites: [], refused: false)
        guard let currentRel = relativePath(of: current), let notes = try? allNotes() else { return nil }
        let paths = notes.compactMap { relativePath(of: $0.url) }
        let context = RelinkContext(
            currentRel: currentRel, oldFileName: oldURL.lastPathComponent,
            newFileName: newURL.lastPathComponent, allNotePaths: paths
        )
        guard sibling(of: currentRel, named: oldURL.lastPathComponent) != sibling(of: currentRel, named: newURL.lastPathComponent)
        else { return PlannedRelink(plan: none, context: context) }
        let candidates: [RelinkCandidate] = notes.compactMap { note in
            guard !note.notDownloaded, let path = relativePath(of: note.url), path != currentRel,
                  let base = try? readNote(at: note.url) else { return nil }
            return RelinkCandidate(path: path, base: base, pending: pendingEntries(for: note.url))
        }
        let plan = InkunoCore.relinkPlan(
            currentRel: currentRel, oldFileName: oldURL.lastPathComponent, newFileName: newURL.lastPathComponent,
            allNotePaths: paths, candidates: candidates
        )
        return PlannedRelink(plan: plan, context: context)
    }

    /// Writes the rewrites of a plan, replanned from fresh text like the desktop's `apply_links`
    /// (`notes.rs`): the scan ran earlier, so a note edited since (an autosave, another device) must not
    /// lose that edit to the plan's stale text. Per note: re-read it now, re-run the core relink the plan
    /// used (`relinkPlan` on the one fresh candidate), skip it when nothing changes or the rewrite is
    /// refused, and save through `saveNote` with the fresh text as base, so a racing edit merges or is
    /// kept in a conflict copy instead of being clobbered. Their pending lists stay as they are: a
    /// rewrite never takes a change off its place (`relinkNote` refuses one that would). A note that
    /// cannot be read or written keeps its links. The renamed note itself is not a candidate (its
    /// editor holds its text), as the plan left it out.
    func applyRelink(_ planned: PlannedRelink) {
        applyRelinkReplanning(
            planned.plan, currentRel: planned.context.currentRel, oldFileName: planned.context.oldFileName,
            newFileName: planned.context.newFileName, knownPaths: planned.context.allNotePaths
        )
    }

    private func applyRelinkReplanning(
        _ plan: RelinkPlan, currentRel: String, oldFileName: String, newFileName: String, knownPaths: [String]
    ) {
        guard let root = vaultURL else { return }
        // The paths the core decides the `[[links]]` by, read now; the plan's own paths when the vault
        // cannot be listed (`knownPaths` is empty only when even those are unknown).
        let listed = (try? allNotes())?.compactMap { relativePath(of: $0.url) }
        let allNotePaths = listed.flatMap { $0.isEmpty ? nil : $0 } ?? knownPaths
        for rewrite in plan.rewrites {
            let url = root.appendingPathComponent(rewrite.path)
            guard let fresh = try? readNote(at: url) else { continue }
            let candidate = RelinkCandidate(path: rewrite.path, base: fresh, pending: pendingEntries(for: url))
            let replanned = InkunoCore.relinkPlan(
                currentRel: currentRel, oldFileName: oldFileName, newFileName: newFileName,
                allNotePaths: allNotePaths, candidates: [candidate]
            )
            guard !replanned.refused,
                  let rewritten = replanned.rewrites.first(where: { $0.path == rewrite.path })?.text,
                  rewritten != fresh
            else { continue }
            _ = try? saveNote(rewritten, to: url, base: fresh)
        }
    }

    /// The vault-relative path of a file named `name` in the folder of `path` (core `siblingPath`).
    private func sibling(of path: String, named name: String) -> String {
        siblingPath(relPath: path, name: name)
    }

    /// Moves a note or folder into another folder of the vault. Refuses when taken.
    @discardableResult
    func moveItem(at url: URL, toFolder folder: URL) throws -> URL {
        guard vaultURL != nil else { throw VaultError.noVault }
        let target = folder.appendingPathComponent(url.lastPathComponent)
        guard !FileManager.default.fileExists(atPath: target.path),
              !FileManager.default.fileExists(atPath: Self.placeholderURL(for: target).path)
        else { throw VaultError.nameTaken(target) }
        let isFolder = Self.isFolder(url)
        try coordinateMove(from: url, to: target)
        moveAlongHistoryAndPending(from: url, to: target)
        indexMoved(from: url, to: target, isFolder: isFolder)
        return target
    }

    /// `name` in `folder`, numbered `name 2`, `name 3`… when taken (core `freeFileName`, the desktop's `free_path`;
    /// a folder's name is never split at a dot, an iCloud placeholder takes its file's name).
    private static func freeURL(for name: String, isDir: Bool, in folder: URL) -> URL {
        let taken = (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []
        return folder.appendingPathComponent(freeFileName(name: name, isDir: isDir, taken: taken), isDirectory: isDir)
    }

    /// Duplicates a note next to itself: `Plan.md`, then `Plan 2.md`, `Plan 3.md`… (`freeURL`).
    /// Folders are not duplicated.
    @discardableResult
    func duplicateItem(at url: URL) throws -> URL {
        guard url.pathExtension.lowercased() == "md" else { throw VaultError.coordination("only notes can be duplicated") }
        let free = Self.freeURL(for: url.lastPathComponent, isDir: false, in: url.deletingLastPathComponent())
        let data = try coordinateRead(url) { try Data(contentsOf: $0) }
        try coordinateWrite(free) { try data.write(to: $0, options: .withoutOverwriting) }
        indexNote(at: free, text: String(decoding: data, as: UTF8.self))
        return free
    }

    /// `[Title](relative/path.md)`, from the vault's root (core `markdownLink`, the desktop picker's link: names
    /// percent-encoded, brackets of the title escaped), so it also works on GitHub and the desktop.
    func copyLink(for url: URL) -> String? {
        guard let rel = relativePath(of: url) else { return nil }
        return markdownLink(title: url.deletingPathExtension().lastPathComponent, fromFolderRel: "", targetRel: rel)
    }

    /// Every folder of the vault, for the Move picker.
    func allFolders() throws -> [URL] {
        guard let root = vaultURL else { throw VaultError.noVault }
        var folders = [root]
        var pending = [root]
        while let folder = pending.popLast() {
            for entry in try entries(in: folder) where entry.kind == .folder {
                folders.append(entry.url)
                pending.append(entry.url)
            }
        }
        return folders.sorted { $0.path < $1.path }
    }

    // MARK: Versions

    /// One unreadable revision file: its number and why (`platform/revisions.rs` `Listed`).
    struct UnreadableVersion: Error {
        var number: UInt32
        var underlying: Error
    }

    /// The headers of every saved version, oldest first (`platform/revisions.rs` `headers`).
    /// Each file is read on its own: an unreadable one keeps its number and the reason.
    func revisionHeaders(for note: URL) throws -> [Result<RevisionHeader, UnreadableVersion>] {
        guard let dir = revisionDir(for: note) else { return [] }
        guard FileManager.default.fileExists(atPath: dir.path) else { return [] }
        let names = try FileManager.default.contentsOfDirectory(atPath: dir.path)
        let numbers = names.compactMap { revisionNumberOf(name: $0) }.sorted()
        return numbers.map { number in
            let file = dir.appendingPathComponent(revisionFileName(number: number))
            do {
                let head = try readRevisionHeader(at: file)
                return .success(head)
            } catch {
                return .failure(UnreadableVersion(number: number, underlying: error))
            }
        }
    }

    /// Reads a header up to its closing `---` (core `revisionHeaderClosed`), without reading the text
    /// (`platform/revisions.rs` `read_header`, core `revisionHeaderLimit` cap).
    func readRevisionHeader(at file: URL) throws -> RevisionHeader {
        let handle = try FileHandle(forReadingFrom: file)
        defer { try? handle.close() }
        var head = Data()
        let limit = Int(revisionHeaderLimit())
        while head.count <= limit, !revisionHeaderClosed(bytes: head) {
            guard let chunk = try handle.read(upToCount: 1024), !chunk.isEmpty else { break }
            head.append(chunk)
        }
        // The read may stop inside a character of the text after the header: the header itself is whole.
        do {
            return try revisionParseHeader(file: String(decoding: head, as: UTF8.self))
        } catch {
            throw VaultError.coordination("unreadable version header")
        }
    }

    func readRevisionText(number: UInt32, for note: URL) throws -> String {
        guard let dir = revisionDir(for: note) else { throw VaultError.noVault }
        let file = dir.appendingPathComponent(revisionFileName(number: number))
        let data = try coordinateRead(file) { try Data(contentsOf: $0) }
        guard let text = String(data: data, encoding: .utf8) else {
            throw VaultError.coordination("unreadable version")
        }
        do {
            return try revisionParse(file: text).text
        } catch {
            throw VaultError.coordination("unreadable version")
        }
    }

    /// Saves the note's text as a new Checkpoint revision (`platform/revisions.rs` `save`).
    /// Refused (no file, nil) when the text is the latest revision's already.
    /// The author is the Settings name, cleaned; "unknown" when it is empty. Dates are UTC RFC 3339.
    @discardableResult
    func saveVersion(of note: URL, memo: String? = nil) throws -> UInt32? {
        try saveRevision(of: note, text: try readNote(at: note), kind: .checkpoint, memo: memo)
    }

    /// Restores a version: asks nothing itself (the caller confirms), saves the current text as a
    /// version first, then writes the version's text. The memos are the core's (`revisionRestoreMemos`,
    /// the desktop's `restore_version`): `before restoring version N`, `version N restored`.
    func restoreVersion(number: UInt32, for note: URL) throws {
        let target = try readRevisionText(number: number, for: note)
        let current = try readNote(at: note)
        guard current != target else {
            throw VaultError.coordination("The note is this version already.")
        }
        let memos = revisionRestoreMemos(number: number)
        try saveRevision(of: note, text: current, kind: .auto, memo: memos.before)
        try writeNote(target, to: note)
        try saveRevision(of: note, text: target, kind: .auto, memo: memos.after)
    }

    /// Saves `text` as a new revision of `note` (core `revisionPrepareSave`: numbered after the latest, nil
    /// when the latest has this text). Never overwrites: a racing save that takes the number makes this
    /// one prepare again, after it.
    @discardableResult
    func saveRevision(of note: URL, text: String, kind: RevisionKind, memo: String?) throws -> UInt32? {
        guard let dir = revisionDir(for: note) else { throw VaultError.noVault }
        // As the desktop's `SAVE_TRIES`: a number taken this many times in a row is an error.
        for _ in 0..<64 {
            let existing = (try? FileManager.default.contentsOfDirectory(atPath: dir.path)) ?? []
            let numbers = existing.compactMap { revisionNumberOf(name: $0) }
            let latest = numbers.max().flatMap { try? readRevisionText(number: $0, for: note) }
            guard let rev = revisionPrepareSave(
                savedNumbers: numbers, latestText: latest, author: AuthorName.resolved(),
                unixTime: Self.nowUnix(), kind: kind, memo: memo, text: text
            ) else { return nil }
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let file = dir.appendingPathComponent(rev.fileName)
            guard !FileManager.default.fileExists(atPath: file.path) else { continue }
            try coordinateWrite(file) { try Data(rev.rendered.utf8).write(to: $0, options: .withoutOverwriting) }
            return rev.number
        }
        throw VaultError.coordination("the revisions changed while saving, try again")
    }

    /// The current time in Unix seconds, for the core's date writer (`revision_date`).
    static func nowUnix() -> Int64 {
        Int64(Date().timeIntervalSince1970)
    }

    // MARK: Pending changes

    /// The pending changes beside the note (core `sidecarParse`). A missing or unreadable list is empty.
    func pendingEntries(for note: URL) -> [PendingEntry] {
        guard let file = pendingFile(for: note),
              let data = try? Data(contentsOf: file) else { return [] }
        return sidecarParse(json: String(decoding: data, as: UTF8.self))
    }

    func pendingCount(for note: URL) -> Int {
        pendingEntries(for: note).count
    }

    func writePendingEntries(_ entries: [PendingEntry], for note: URL) throws {
        guard let file = pendingFile(for: note) else { throw VaultError.noVault }
        if entries.isEmpty {
            if FileManager.default.fileExists(atPath: file.path) {
                try FileManager.default.removeItem(at: file)
            }
            return
        }
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let json = sidecarRender(entries: entries)
        try coordinateWrite(file) { try Data(json.utf8).write(to: $0, options: .atomic) }
    }

    /// Accepts one pending change into the note file (core `acceptPendingEntry`). Returns false when the
    /// change's text is gone from the note; the entry is kept then.
    @discardableResult
    func acceptPendingEntry(id: UInt32, for note: URL) throws -> Bool {
        let text = try readNote(at: note)
        guard let resolved = InkunoCore.acceptPendingEntry(base: text, entries: pendingEntries(for: note), id: id)
        else { return false }
        if resolved.text != text { try writeNote(resolved.text, to: note) }
        try writePendingEntries(resolved.entries, for: note)
        return true
    }

    /// Rejecting drops the entry (core `rejectPendingEntry`); the note file is untouched.
    func rejectPendingEntry(id: UInt32, for note: URL) throws {
        try writePendingEntries(InkunoCore.rejectPendingEntry(entries: pendingEntries(for: note), id: id), for: note)
    }

    /// Accept all / Reject all (core `resolveAllPending`). Accept writes every change whose text is still
    /// there and keeps the rest; reject drops them all.
    func resolveAllPending(for note: URL, accept: Bool) throws {
        let entries = pendingEntries(for: note)
        let text = accept ? try readNote(at: note) : ""
        let resolved = InkunoCore.resolveAllPending(base: text, entries: entries, accept: accept)
        if accept, resolved.text != text { try writeNote(resolved.text, to: note) }
        try writePendingEntries(resolved.entries, for: note)
    }

    // MARK: History follows the note

    /// Rename/move: the revision folder and the pending list move with the note
    /// (`revisions.rs` `move_along`, `sidecar.rs` `move_along`).
    private func moveAlongHistoryAndPending(from: URL, to: URL) {
        guard let root = vaultURL else { return }
        if let src = revisionDir(for: from),
           let dst = revisionDir(for: to),
           FileManager.default.fileExists(atPath: src.path), !FileManager.default.fileExists(atPath: dst.path) {
            try? FileManager.default.createDirectory(at: dst.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? FileManager.default.moveItem(at: src, to: dst)
        }
        if let src = pendingFile(for: from), let dst = pendingFile(for: to),
           FileManager.default.fileExists(atPath: src.path), !FileManager.default.fileExists(atPath: dst.path) {
            try? FileManager.default.createDirectory(at: dst.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? FileManager.default.moveItem(at: src, to: dst)
        }
    }

    /// Trash: history and pending lists wait in their bins under the trashed name (core
    /// `vaultRevisionBin`, `trashedSidecarPath`). A stale bin entry is moved aside, never deleted.
    private func moveAsideHistoryAndPending(from: URL, trashedName: String, root: URL) {
        if let src = revisionDir(for: from), FileManager.default.fileExists(atPath: src.path) {
            moveIntoBin(src, bin: root.appendingPathComponent(vaultRevisionBin(), isDirectory: true), name: trashedName)
        }
        if let src = pendingFile(for: from), FileManager.default.fileExists(atPath: src.path),
           let slot = trashedSidecarPath(trashedName: trashedName) {
            let target = root.appendingPathComponent(slot)
            moveIntoBin(src, bin: target.deletingLastPathComponent(), name: target.lastPathComponent)
        }
    }

    /// Restore: the bin entries of that exact name come back with the note
    /// (`revisions.rs` `restore_along`, `sidecar.rs` `restore_along`).
    private func restoreHistoryAndPending(trashedName: String, to: URL, root: URL) {
        let revSrc = root.appendingPathComponent(vaultRevisionBin(), isDirectory: true).appendingPathComponent(trashedName)
        if FileManager.default.fileExists(atPath: revSrc.path),
           let dst = revisionDir(for: to),
           !FileManager.default.fileExists(atPath: dst.path) {
            try? FileManager.default.createDirectory(at: dst.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? FileManager.default.moveItem(at: revSrc, to: dst)
        }
        if let slot = trashedSidecarPath(trashedName: trashedName) {
            let pendSrc = root.appendingPathComponent(slot)
            if FileManager.default.fileExists(atPath: pendSrc.path),
               let dst = pendingFile(for: to), !FileManager.default.fileExists(atPath: dst.path) {
                try? FileManager.default.createDirectory(at: dst.deletingLastPathComponent(), withIntermediateDirectories: true)
                try? FileManager.default.moveItem(at: pendSrc, to: dst)
            }
        }
    }

    /// Moves `src` into `bin` as `name`. An entry already there moves aside under a free name first, so
    /// nothing is replaced.
    private func moveIntoBin(_ src: URL, bin: URL, name: String) {
        try? FileManager.default.createDirectory(at: bin, withIntermediateDirectories: true)
        let slot = bin.appendingPathComponent(name)
        if FileManager.default.fileExists(atPath: slot.path) {
            let aside = bin.appendingPathComponent(trashName(name: name, taken: Self.names(in: bin)))
            try? FileManager.default.moveItem(at: slot, to: aside)
        }
        try? FileManager.default.moveItem(at: src, to: slot)
    }

    /// Whether `url` is a folder (the URL of a listed folder or a file that may have gone).
    static func isFolder(_ url: URL) -> Bool {
        url.hasDirectoryPath || (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true
    }

    /// Keeps the index current after `url` moved to `target` (a folder's notes are indexed again on use).
    func indexMoved(from url: URL, to target: URL, isFolder: Bool) {
        indexRemoved(at: url, isFolder: isFolder)
        if !isFolder { indexNote(at: target, text: (try? readNote(at: target)) ?? "") }
    }

    /// The names of the entries of a folder (empty when it cannot be read).
    static func names(in folder: URL) -> [String] {
        (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []
    }

    // MARK: Coordination helpers used by this extension

    private func coordinateMove(from: URL, to: URL) throws {
        var coordinationError: NSError?
        var moveError: Error?
        NSFileCoordinator().coordinate(writingItemAt: from, options: [], writingItemAt: to, options: [], error: &coordinationError) { readURL, writeURL in
            do {
                try FileManager.default.moveItem(at: readURL, to: writeURL)
            } catch {
                moveError = error
            }
        }
        if let coordinationError { throw VaultError.coordination(coordinationError.localizedDescription) }
        if let moveError { throw moveError }
    }
}
