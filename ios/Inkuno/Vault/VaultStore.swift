import Foundation
import InkunoCore
import Observation
import InkunoMarkdown

enum VaultError: LocalizedError {
    case noVault
    /// The note is in iCloud and not on disk yet; a download has been requested.
    case notDownloaded(URL)
    /// A file already exists at this URL, so a create is refused. Nothing is overwritten.
    case nameTaken(URL)
    case coordination(String)
    case bookmark(String)
    /// The note is not in the notes folder (a scratch note), so it has no `Attachments/` folder.
    case outsideVault
    /// A name holds `/`, `\` or `:`, or nothing is left of it once cleaned, so it cannot name a file or folder.
    case badName(String)
    /// A note that links here has a pending change on that link, so a rename would leave it behind.
    case linkPending

    var errorDescription: String? {
        switch self {
        case .noVault:
            return "No notes folder is chosen yet."
        case .notDownloaded(let url):
            return "\(url.lastPathComponent) is still in iCloud. The download has started; try again in a moment."
        case .nameTaken(let url):
            return "\(url.lastPathComponent) already exists."
        case .coordination(let reason):
            return "The file could not be accessed: \(reason)"
        case .bookmark(let reason):
            return "The notes folder could not be remembered: \(reason)"
        case .outsideVault:
            return "Pictures can be added to notes in your notes folder. Move this note there first."
        case .badName:
            return "A name cannot be empty or contain “/”, “\\” or “:”."
        case .linkPending:
            return "A note that links here has a pending change on that link: accept or reject it first."
        }
    }
}

/// The text of the note at `url`, read through file coordination. The coordinator can block until the read is
/// granted, so this runs off the main thread (`VaultStore.readNoteInBackground`). Nonisolated: no store state.
private func coordinatedNoteText(at url: URL) throws -> String {
    var coordinationError: NSError?
    var output: Result<String, Error>?
    NSFileCoordinator().coordinate(readingItemAt: url, options: [], error: &coordinationError) { coordinated in
        output = Result { try String(decoding: Data(contentsOf: coordinated), as: UTF8.self) }
    }
    if let coordinationError { throw VaultError.coordination(coordinationError.localizedDescription) }
    guard let output else { throw VaultError.coordination("no result") }
    return try output.get()
}

/// The first `limit` bytes of a note's text, coordinated like `coordinatedNoteText`. A multi-byte character cut by the
/// limit is left out. `complete` is false when the note is longer than the bytes read.
private func coordinatedNotePrefix(at url: URL, limit: Int) throws -> (text: String, complete: Bool) {
    var coordinationError: NSError?
    var output: Result<(text: String, complete: Bool), Error>?
    NSFileCoordinator().coordinate(readingItemAt: url, options: [], error: &coordinationError) { coordinated in
        output = Result {
            let handle = try FileHandle(forReadingFrom: coordinated)
            defer { try? handle.close() }
            let data = try handle.read(upToCount: limit) ?? Data()
            var text = String(decoding: data, as: UTF8.self)
            let complete = data.count < limit
            if !complete, text.last == "\u{FFFD}" {
                text.removeLast()
            }
            return (text, complete)
        }
    }
    if let coordinationError { throw VaultError.coordination(coordinationError.localizedDescription) }
    guard let output else { throw VaultError.coordination("no result") }
    return try output.get()
}

/// The texts of the notes read or written lately, least recently used dropped past `capacity`. An entry answers only
/// while its file still has the modification date and size it was read with. A value type: the store owns it, and
/// the tests use it alone.
struct NoteTextCache {
    /// A note's text and the file's modification date and size when it was read or written.
    struct Entry: Equatable {
        let text: String
        let modified: Date
        let size: Int
    }

    /// How many notes are kept.
    let capacity: Int
    private var entries: [URL: Entry] = [:]
    /// The keys, least recently used first.
    private var recency: [URL] = []

    init(capacity: Int = 32) {
        self.capacity = capacity
    }

    /// The text of `url` when its entry has this modification date and size; nil otherwise. A stale entry is dropped.
    /// A hit counts as a use.
    mutating func get(url: URL, modified: Date, size: Int) -> String? {
        guard let entry = entries[url] else { return nil }
        guard entry.modified == modified, entry.size == size else {
            remove(url)
            return nil
        }
        touch(url)
        return entry.text
    }

    /// Stores `text` for `url` under this modification date and size, as the most recently used. Past `capacity`, the
    /// least recently used entry goes.
    mutating func put(_ text: String, url: URL, modified: Date, size: Int) {
        entries[url] = Entry(text: text, modified: modified, size: size)
        touch(url)
        while recency.count > capacity, let oldest = recency.first {
            remove(oldest)
        }
    }

    private mutating func touch(_ url: URL) {
        recency.removeAll { $0 == url }
        recency.append(url)
    }

    private mutating func remove(_ url: URL) {
        entries[url] = nil
        recency.removeAll { $0 == url }
    }
}

/// Values filled from several threads at once, one slot each, behind a lock.
final class Slots<Value>: @unchecked Sendable {
    private var stored: [Value]
    private let lock = NSLock()

    init(count: Int, empty: Value) {
        stored = Array(repeating: empty, count: count)
    }

    func set(_ index: Int, _ value: Value) {
        lock.lock()
        stored[index] = value
        lock.unlock()
    }

    var values: [Value] {
        lock.lock()
        defer { lock.unlock() }
        return stored
    }
}

/// The user's notes folder: a folder in the Files app, kept with a security-scoped bookmark.
/// The folder is the same one the desktop app uses.
///
/// The desktop's rules (names, trash, versions, pending changes, search, recall) are the Rust core's,
/// through InkunoCore. File access stays here, with file coordination, on the main actor: fine for a few
/// hundred notes, not for large vaults.
@Observable
@MainActor
final class VaultStore {
    static let bookmarkKey = "inkuno.vaultBookmark"

    /// The chosen folder, or nil when onboarding has not finished.
    private(set) var vaultURL: URL?
    /// The last problem worth showing the user (for example a bookmark that no longer resolves).
    private(set) var lastError: String?
    /// The vault's notes as the core indexes them: names, links, tags and bodies. Backlinks, recall and
    /// the palette's search read it. Built by `rebuildIndex`, kept current by this store's writes.
    private(set) var index: VaultIndex?
    /// Bumped each time the index changes in place (a background refresh), so a view that searches it reads again.
    private(set) var indexVersion = 0
    /// The modification date each indexed note had when it was read, by vault-relative path: a refresh reads again
    /// only the notes whose date moved.
    private var indexedDates: [String: Date?] = [:]
    /// The bodies the built index was made from, by vault-relative path, when they are known in full: kept so the
    /// next build (or the next launch, through `IndexBodyStore`) reuses a body whose file still has its
    /// modification time instead of reading the note again. Nil until a build in this session made it whole.
    private var indexBodies: [String: NoteInput]?
    /// The background build or refresh under way, which every caller of `loadIndex` waits on instead of starting
    /// another.
    private var indexLoad: Task<VaultIndex, Error>?
    /// Notes written or removed while `indexLoad` reads the vault: applied once it lands, so none is lost.
    private var writesDuringLoad: [(path: String, body: String?)] = []
    /// True only between a bookmark restored at launch (`restoreBookmark`) and its first successful index
    /// load (or a vault the user chooses): `loadIndex` forgets the vault on a failed first load only then,
    /// never for a vault chosen this session or rebuilt after a folder move dropped the index.
    @ObservationIgnored private var restoredAtLaunch = false
    /// The texts of the notes lately read or written, for `cachedNoteText`. Not observed: it changes on every read.
    @ObservationIgnored private var noteTexts = NoteTextCache()
    /// How many changes the vault has had under this store (`markChanged`). A view cache answers only while the count is
    /// the one it was read at (`ViewCache`). Not observed: no view draws it.
    @ObservationIgnored private(set) var changeCount = 0
    /// The observers of the change notifications (`observeChanges`), kept for the life of the store.
    @ObservationIgnored private var changeObservers: [NSObjectProtocol] = []

    /// Where the store keeps its settings; also where the folder layout remembers a folder it has settled.
    let defaults: UserDefaults
    /// The folder whose security-scoped access this store started and must stop.
    private var scopedURL: URL?
    /// The new notes started here and not left yet (`startNote`, `dropLeftover`). What the next launch needs of it is
    /// kept as it changes.
    @ObservationIgnored private var started = StartedNotes() {
        didSet {
            let (before, now) = (oldValue.kept, started.kept)
            if before != now, let vaultURL { now.save(vaultRoot: vaultURL) }
        }
    }
    /// Folders outside the vault that links point into (Dropbox keeps `Cloud Documents` beside
    /// `Cloud Notes`), which the user let the app read. Each keeps its security scope open, like the vault.
    private(set) var linkedFolders: [URL] = []
    static let linkedFoldersKey = "inkuno.linkedFolderBookmarks"

    /// The app's store: restores the folder from the saved bookmark.
    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        observeChanges()
        #if DEBUG
        // Debug builds only: `-InkunoVaultPath <absolute path>` opens that folder, with no picker or bookmark.
        if let path = defaults.string(forKey: Self.debugVaultPathKey) {
            let root = URL(fileURLWithPath: path, isDirectory: true)
            vaultURL = root
            started = StartedNotes.load(vaultRoot: root)
            return
        }
        #endif
        restoreBookmark()
        if let vaultURL { started = StartedNotes.load(vaultRoot: vaultURL) }
        restoreLinkedFolders()
    }

    #if DEBUG
    static let debugVaultPathKey = "InkunoVaultPath"
    #endif

    /// A store on a known folder with no bookmark and no security scope. Used by tests; `restoredAtLaunch`
    /// stands in for a bookmark restored at launch, so a test can drive `loadIndex`'s forget gate.
    init(vaultURL: URL, defaults: UserDefaults = .standard, restoredAtLaunch: Bool = false) {
        self.defaults = defaults
        observeChanges()
        self.vaultURL = vaultURL
        self.restoredAtLaunch = restoredAtLaunch
        started = StartedNotes.load(vaultRoot: vaultURL)
    }

    var hasVault: Bool { vaultURL != nil }

    // MARK: Change count

    /// Records a change of the vault. Each write of this store calls it (`indexNote`, `indexRemoved`), as does a change
    /// another app or device made (see `observeChanges`) and a vault switch (`chooseVault`). A view cache reads again
    /// only when the count has moved.
    func markChanged() {
        changeCount += 1
    }

    /// Counts the change notifications: `inkunoVaultChanged` (posted after a file action or a conflict copy is written)
    /// and `inkunoAppBecameActive` (the app is back in front, and another device may have changed the folder). Observed
    /// once, here, so every view cache sees the same count. Delivered at once when posted on the main thread, so a view
    /// that reads the count right after the post sees the change.
    private func observeChanges() {
        for name in [Notification.Name.inkunoVaultChanged, .inkunoAppBecameActive] {
            let observer = NotificationCenter.default.addObserver(forName: name, object: nil, queue: nil) { [weak self] _ in
                if Thread.isMainThread {
                    MainActor.assumeIsolated { self?.markChanged() }
                } else {
                    Task { @MainActor [weak self] in self?.markChanged() }
                }
            }
            changeObservers.append(observer)
        }
        // A new note keeps being one under the name its title, or the name sheet, gives it. Posted on the main thread
        // by those who rename.
        let renames = NotificationCenter.default.addObserver(forName: .inkunoNoteRenamed, object: nil, queue: nil) { [weak self] note in
            guard Thread.isMainThread, let old = note.object as? URL, let new = note.userInfo?["to"] as? URL else { return }
            MainActor.assumeIsolated {
                guard let self, let from = self.relativePath(of: old), let to = self.relativePath(of: new) else { return }
                self.started.moved(from: from, to: to)
            }
        }
        changeObservers.append(renames)
    }

    /// The vault-relative path of a file inside the vault (`ideas/plan.md`); nil outside it.
    func relativePath(of url: URL) -> String? {
        guard let root = vaultURL else { return nil }
        let rootPath = Self.canonicalPath(root)
        let path = Self.canonicalPath(url)
        guard path.hasPrefix(rootPath + "/") else { return nil }
        return String(path.dropFirst(rootPath.count + 1))
    }

    /// The path with symlinks resolved, so a vault named through a link (`/tmp` is `/private/tmp`) and the
    /// same vault named by its real path compare equal. Both sides go through here.
    nonisolated static func canonicalPath(_ url: URL) -> String {
        // A file not written yet has no links to resolve: the folder it will be in does.
        var base = url.standardizedFileURL
        var rest: [String] = []
        while base.pathComponents.count > 1, !FileManager.default.fileExists(atPath: base.path) {
            rest.append(base.lastPathComponent)
            base = base.deletingLastPathComponent()
        }
        let path = base.resolvingSymlinksInPath().standardizedFileURL.path
        return rest.isEmpty ? path : ([path == "/" ? "" : path] + rest.reversed()).joined(separator: "/")
    }

    var displayName: String {
        vaultURL?.lastPathComponent ?? "Not chosen"
    }

    // MARK: Folder choice and bookmark

    /// Remembers a folder the user picked in the Files app. Replaces any earlier choice.
    func chooseVault(_ url: URL) throws {
        let previous = vaultURL
        stopScopedAccess()
        let granted = url.startAccessingSecurityScopedResource()
        do {
            let bookmark = try url.bookmarkData()
            defaults.set(bookmark, forKey: Self.bookmarkKey)
        } catch {
            if granted { url.stopAccessingSecurityScopedResource() }
            throw VaultError.bookmark(error.localizedDescription)
        }
        scopedURL = granted ? url : nil
        vaultURL = url
        restoredAtLaunch = false
        index = nil
        indexBodies = nil
        lastError = nil
        started = StartedNotes.load(vaultRoot: url)
        markChanged()
        // The cache files of the vault left behind go (they can hold every note's body), and the cache folders
        // are capped at the new vault and one previous one.
        if let previous, Self.canonicalPath(previous) != Self.canonicalPath(url) {
            removeCachedFiles(of: previous)
        }
        pruneCachedFiles(keeping: url)
    }

    /// The cache files of the vault at `root` go: nothing reads them again once that vault is left or forgotten.
    private func removeCachedFiles(of root: URL) {
        for directory in [VaultCacheFiles.cachesDirectory(), VaultCacheFiles.supportDirectory()] {
            VaultCacheFiles.remove(vaultRoot: root, directory: directory)
        }
    }

    /// Caps the cache folders at the vault at `root` and one previous vault (see `VaultCacheFiles.prune`).
    private func pruneCachedFiles(keeping root: URL?) {
        for directory in [VaultCacheFiles.cachesDirectory(), VaultCacheFiles.supportDirectory()] {
            VaultCacheFiles.prune(directory: directory, keeping: root)
        }
    }

    private func restoreBookmark() {
        guard let bookmark = defaults.data(forKey: Self.bookmarkKey) else { return }
        var stale = false
        do {
            let url = try URL(resolvingBookmarkData: bookmark, options: [], relativeTo: nil, bookmarkDataIsStale: &stale)
            let granted = url.startAccessingSecurityScopedResource()
            scopedURL = granted ? url : nil
            vaultURL = url
            restoredAtLaunch = true
            index = nil
            if stale {
                // The bookmark still resolves but is out of date: save a fresh one while access is granted.
                if let fresh = try? url.bookmarkData() {
                    defaults.set(fresh, forKey: Self.bookmarkKey)
                } else {
                    lastError = "The notes folder bookmark could not be refreshed. If notes are missing, choose the folder again in Settings."
                }
            }
        } catch {
            // Unresolvable (folder deleted, or the bookmark came from another device): forget it and ask again.
            defaults.removeObject(forKey: Self.bookmarkKey)
            if let lost = vaultURL { removeCachedFiles(of: lost) }
            vaultURL = nil
            pruneCachedFiles(keeping: nil)
            lastError = "The notes folder could not be opened. Choose it again."
        }
    }

    // MARK: Files that links name

    /// The file a link names, from the vault-relative path `resolveLinkFile` gives (`../Cloud Documents/CV.pdf`
    /// climbs out of the vault), with `..` resolved.
    func linkedFileURL(path: String) -> URL? {
        vaultURL?.appendingPathComponent(path).standardizedFileURL
    }

    /// Whether the app may read `url`: it is in the vault, or in a folder the user let it read.
    func canReach(_ url: URL) -> Bool {
        let path = Self.canonicalPath(url)
        return ([vaultURL].compactMap { $0 } + linkedFolders).contains { folder in
            let root = Self.canonicalPath(folder)
            return path == root || path.hasPrefix(root + "/")
        }
    }

    /// Lets the app read a folder outside the vault the user picked, from now on: its bookmark is kept and its
    /// security scope stays open. A folder already covered is not added twice.
    func addLinkedFolder(_ url: URL) throws {
        if canReach(url) { return }
        let granted = url.startAccessingSecurityScopedResource()
        do {
            let bookmark = try url.bookmarkData()
            var saved = defaults.array(forKey: Self.linkedFoldersKey) as? [Data] ?? []
            saved.append(bookmark)
            defaults.set(saved, forKey: Self.linkedFoldersKey)
        } catch {
            if granted { url.stopAccessingSecurityScopedResource() }
            throw VaultError.bookmark(error.localizedDescription)
        }
        linkedFolders.append(url)
    }

    private func restoreLinkedFolders() {
        let saved = defaults.array(forKey: Self.linkedFoldersKey) as? [Data] ?? []
        var kept: [Data] = []
        for bookmark in saved {
            var stale = false
            guard let url = try? URL(
                resolvingBookmarkData: bookmark, options: [], relativeTo: nil, bookmarkDataIsStale: &stale
            ) else { continue }
            _ = url.startAccessingSecurityScopedResource()
            linkedFolders.append(url)
            kept.append(stale ? ((try? url.bookmarkData()) ?? bookmark) : bookmark)
        }
        if kept != saved { defaults.set(kept, forKey: Self.linkedFoldersKey) }
    }

    private func stopScopedAccess() {
        scopedURL?.stopAccessingSecurityScopedResource()
        scopedURL = nil
    }

    // MARK: Listing

    /// Folders first, then notes, pages and images. Hidden entries (`.trash`, `.DS_Store`) are skipped; other files are ignored.
    func entries(in folder: URL) throws -> [VaultEntry] {
        try coordinateRead(folder) { try Self.scan($0) }
    }

    /// `entries(in:)` on the calling thread, for a view that reads a folder off the main thread (`TreeView.reload`):
    /// the coordinated read can wait on the file provider. Nonisolated: no store state.
    nonisolated static func entriesInBackground(_ folder: URL) throws -> [VaultEntry] {
        var coordinationError: NSError?
        var output: Result<[VaultEntry], Error>?
        NSFileCoordinator().coordinate(readingItemAt: folder, options: [], error: &coordinationError) { coordinated in
            output = Result { try scan(coordinated) }
        }
        if let coordinationError { throw VaultError.coordination(coordinationError.localizedDescription) }
        guard let output else { throw VaultError.coordination("no result") }
        return try output.get()
    }

    /// Every note under the vault, found recursively. Used by the palette and the recall cards.
    /// Only `.md` counts: HTML pages list through `entries(in:)` and `allPages()` instead, images through
    /// `allImages()`, so the search index never sees their markup or bytes. Placeholders keep their real
    /// kind, so a not-yet-downloaded note is listed (it reads as empty until its download finishes) while
    /// a placeholder image or page never reaches the note editor.
    func allNotes() throws -> [VaultEntry] {
        guard let root = vaultURL else { throw VaultError.noVault }
        var notes: [VaultEntry] = []
        var pending = [root]
        while let folder = pending.popLast() {
            for entry in try entries(in: folder) {
                switch entry.kind {
                case .folder: pending.append(entry.url)
                case .note: notes.append(entry)
                case .page, .image: break
                }
            }
        }
        return notes
    }

    /// Every HTML page under the vault, found recursively.
    func allPages() throws -> [VaultEntry] {
        guard let root = vaultURL else { throw VaultError.noVault }
        var pages: [VaultEntry] = []
        var pending = [root]
        while let folder = pending.popLast() {
            for entry in try entries(in: folder) {
                switch entry.kind {
                case .folder: pending.append(entry.url)
                case .page: pages.append(entry)
                case .note, .image: break
                }
            }
        }
        return pages
    }

    /// Every image under the vault, found recursively. Used by the tree, the viewer and the palette's
    /// quick-open; never indexed, so the search index never sees binary data.
    func allImages() throws -> [VaultEntry] {
        guard let root = vaultURL else { throw VaultError.noVault }
        var images: [VaultEntry] = []
        var pending = [root]
        while let folder = pending.popLast() {
            for entry in try entries(in: folder) {
                switch entry.kind {
                case .folder: pending.append(entry.url)
                case .image: images.append(entry)
                case .note, .page: break
                }
            }
        }
        return images
    }

    /// Every folder under the vault, found recursively. Used by the Home folders list.
    func folderEntries() throws -> [VaultEntry] {
        guard let root = vaultURL else { throw VaultError.noVault }
        var folders: [VaultEntry] = []
        var pending = [root]
        while let folder = pending.popLast() {
            for entry in try entries(in: folder) {
                switch entry.kind {
                case .folder:
                    folders.append(entry)
                    pending.append(entry.url)
                case .note, .page, .image: break
                }
            }
        }
        return folders
    }

    /// The first `limit` bytes of a page, for its `<title>` (app-ui §25: the first 16 KB of the file).
    func readPageHead(at url: URL, limit: Int) throws -> String {
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        let data = try handle.read(upToCount: limit) ?? Data()
        return String(decoding: data, as: UTF8.self)
    }

    // MARK: Index, recall and search

    /// The index of the vault, built on first use and then kept current by this store's writes. Builds on the main
    /// thread when nothing built it yet: prefer `loadIndex`, which reads the notes in the background.
    func searchIndex() throws -> VaultIndex {
        if let index { return index }
        return try rebuildIndex()
    }

    /// Reads every note of the vault and builds the index from them, on the calling (main) thread. A downloaded
    /// note that cannot be read is indexed with an empty body; a note still in iCloud is left out of the index
    /// (it stays listed).
    @discardableResult
    func rebuildIndex() throws -> VaultIndex {
        guard let root = vaultURL else { throw VaultError.noVault }
        let read = try Self.readIndex(root: root, notes: try Self.walk(from: root).notes, known: [:], cachedBodies: indexBodies ?? [:])
        let built = VaultIndex(notes: read.inputs)
        index = built
        indexedDates = read.dates
        indexVersion += 1
        // The bodies of this build are the cache the next launch builds from (written off the main thread:
        // this read already happened on it). No body is loaded from disk here, only reused in memory.
        let bodies = Dictionary(read.inputs.map { ($0.path, $0) }, uniquingKeysWith: { _, last in last })
        indexBodies = bodies
        Task.detached { IndexBodyStore.save(bodies, vaultRoot: root) }
        return built
    }

    /// The index, read in the background. The first call builds it from every note; with `refresh`, a built index
    /// reads again only the notes whose modification date moved, and drops the notes gone (a sync from another
    /// device). Concurrent calls share one read; the index already built answers searches meanwhile. When that
    /// first build fails for a vault restored at launch (the bookmark resolved but the vault cannot be read),
    /// the vault is forgotten and `lastError` set, as `restoreBookmark` does on failure, so the app returns to
    /// onboarding instead of showing an empty vault; a failed first load for a vault chosen this session, and
    /// a failed later refresh, leave the vault (and any index) alone.
    @discardableResult
    func loadIndex(refresh: Bool = false) async throws -> VaultIndex {
        if let index, !refresh { return index }
        if let indexLoad { return try await indexLoad.value }
        guard let root = vaultURL else { throw VaultError.noVault }
        let current = index
        let known = current == nil ? [:] : indexedDates
        writesDuringLoad = []
        let load = Task<VaultIndex, Error> {
            // The first build makes the index in the background too: only a refresh's few changed notes are put
            // into the live index here.
            let fresh = current == nil
            let (read, built) = try await Task.detached(priority: .userInitiated) {
                // A first build reuses the bodies the last launch cached, where each file still has the
                // modification time its body was read with; a refresh reads its changed notes as before.
                let cachedBodies = fresh ? IndexBodyStore.load(vaultRoot: root) : [:]
                let notes = try Self.walk(from: root).notes
                let read = try Self.readIndex(root: root, notes: notes, known: known, cachedBodies: cachedBodies)
                return (read, fresh ? VaultIndex(notes: read.inputs) : nil)
            }.value
            let target: VaultIndex
            if let built {
                target = built
            } else {
                target = current ?? VaultIndex(notes: [])
                for input in read.inputs { target.update(note: input) }
                for gone in Set(known.keys).subtracting(read.dates.keys) { target.remove(path: gone) }
            }
            // The bodies the cache is kept from, mirroring the index: a first build's are whole, a
            // refresh merges its changed notes into the whole set and drops the gone. When no whole set
            // is known the cache file is left alone rather than overwritten with a partial one.
            var bodies = fresh ? [String: NoteInput]() : (self.indexBodies ?? [:])
            let haveWholeBodies = fresh || self.indexBodies != nil
            let gone = Set(known.keys).subtracting(read.dates.keys)
            let wroteDuringLoad = !self.writesDuringLoad.isEmpty
            for input in read.inputs { bodies[input.path] = input }
            for gonePath in gone { bodies.removeValue(forKey: gonePath) }
            for write in self.writesDuringLoad {
                if let body = write.body {
                    let input = NoteInput(path: write.path, body: body, mtimeUnix: Self.nowUnix())
                    target.update(note: input)
                    bodies[input.path] = input
                } else {
                    target.remove(path: write.path)
                    bodies.removeValue(forKey: write.path)
                }
            }
            self.writesDuringLoad = []
            self.index = target
            self.indexedDates = read.dates
            self.indexVersion += 1
            self.restoredAtLaunch = false
            if haveWholeBodies {
                self.indexBodies = bodies
                // A refresh that read no new note, dropped none and took no write during the load changed
                // nothing the cache holds: the whole file (every note's body) is left as it is.
                if Self.indexCacheChanged(fresh: fresh, inputs: read.inputs, gone: gone.count, wroteDuringLoad: wroteDuringLoad) {
                    Task.detached { IndexBodyStore.save(bodies, vaultRoot: root) }
                }
            }
            return target
        }
        indexLoad = load
        defer { indexLoad = nil }
        do {
            return try await load.value
        } catch {
            // Only a launch-restored vault's initial build, and only while that vault is still the chosen
            // one (a vault chosen during the load is not this load's to forget) and no index landed meanwhile.
            if restoredAtLaunch, current == nil, index == nil, vaultURL == root, !(error is CancellationError) {
                defaults.removeObject(forKey: Self.bookmarkKey)
                stopScopedAccess()
                removeCachedFiles(of: root)
                vaultURL = nil
                pruneCachedFiles(keeping: nil)
                indexBodies = nil
                restoredAtLaunch = false
                lastError = "The notes folder could not be opened. Choose it again."
            }
            throw error
        }
    }

    /// Whether a load changed what the index body cache holds: a first build, a note read again, a note gone
    /// or a write that landed during the load. A refresh with none of them leaves the cache file alone.
    nonisolated static func indexCacheChanged(fresh: Bool, inputs: [NoteInput], gone: Int, wroteDuringLoad: Bool) -> Bool {
        fresh || !inputs.isEmpty || gone > 0 || wroteDuringLoad
    }

    /// The notes `notes` holds, read for the index: those whose date differs from `known` (all of them when
    /// `known` is empty), several at once since a coordinated read can wait on the file provider. Off the main
    /// thread. Returns the downloaded notes read and every downloaded note's date.
    nonisolated static func readIndex(
        root: URL, notes: [VaultEntry], known: [String: Date?], cachedBodies: [String: NoteInput] = [:]
    ) throws -> (inputs: [NoteInput], dates: [String: Date?]) {
        let rootPath = canonicalPath(root)
        var dates: [String: Date?] = [:]
        var inputs: [NoteInput] = []
        var stale: [(path: String, entry: VaultEntry)] = []
        for entry in notes {
            let path = canonicalPath(entry.url)
            guard path.hasPrefix(rootPath + "/") else { continue }
            let relative = String(path.dropFirst(rootPath.count + 1))
            // A note still in iCloud stays listed (the walk keeps it) but is not indexed: an empty body
            // is not its content, and its date is not recorded, so once it downloads it reads as new —
            // as the stamp cache refuses a text for a file it cannot stat. A downloaded note that becomes
            // a placeholder drops out of `dates`, so a refresh takes it out of the index instead of
            // indexing "" for it.
            if entry.notDownloaded { continue }
            dates[relative] = entry.modified
            // A first build (no known date) reuses the cached body when the file still has the modification
            // time it was read with; the body cache is the last launch's, and a moved time means a read.
            if known[relative] == nil,
               let modified = entry.modified,
               let cached = cachedBodies[relative],
               cached.mtimeUnix == Int64(modified.timeIntervalSince1970) {
                inputs.append(cached)
            } else if known[relative] == nil || known[relative]! != entry.modified {
                stale.append((relative, entry))
            }
        }
        let bodies = Slots<String>(count: stale.count, empty: "")
        DispatchQueue.concurrentPerform(iterations: stale.count) { i in
            let entry = stale[i].entry
            bodies.set(i, (try? coordinatedNoteText(at: entry.url)) ?? "")
        }
        let read = bodies.values
        inputs += stale.enumerated().map { i, note in
            NoteInput(
                path: note.path,
                body: read[i],
                mtimeUnix: Int64((note.entry.modified ?? .distantPast).timeIntervalSince1970)
            )
        }
        return (inputs, dates)
    }

    /// The URL of a vault-relative note path (`ideas/plan.md`).
    func noteURL(path: String) -> URL? {
        vaultURL?.appendingPathComponent(path)
    }

    /// Notes to reread today, at most three (core `recall`): the daily notes of a week, a month and a year
    /// ago, then an old note. `now` is the time of the day.
    func recalledNotes(now: Date = .now) throws -> [RecalledNote] {
        try searchIndex().recall(today: CoreDates.ymd(now), nowUnix: Int64(now.timeIntervalSince1970))
    }

    /// The notes that link to `note` by name (core `backlinks`), for the Backlinks panel.
    func backlinks(to note: URL) throws -> [(url: URL, title: String)] {
        guard let path = relativePath(of: note) else { return [] }
        return try searchIndex().backlinks(path: path).compactMap { ref in
            noteURL(path: ref.path).map { (url: $0, title: ref.name) }
        }
    }

    /// Keeps the index current after a note's text is written: the note is put in again under its path
    /// (core `update`). Nothing happens before the index is built.
    func indexNote(at url: URL, text: String) {
        // Every write path comes here after the file is written, so the text cache is current too, and so is the count.
        markChanged()
        rememberNoteText(text, at: url)
        guard let path = relativePath(of: url) else { return }
        if indexLoad != nil { writesDuringLoad.append((path, text)) }
        guard let index else { return }
        let input = NoteInput(path: path, body: text, mtimeUnix: Self.nowUnix())
        index.update(note: input)
        indexedDates[path] = Date()
        if indexBodies != nil { indexBodies?[path] = input }
    }

    /// Keeps the index current after `url` left its place: a note is taken out of the index; a folder's
    /// notes change paths, so the index is dropped and built again on its next use.
    func indexRemoved(at url: URL, isFolder: Bool) {
        markChanged()
        if !isFolder, indexLoad != nil, let path = relativePath(of: url) { writesDuringLoad.append((path, nil)) }
        guard index != nil else { return }
        if isFolder {
            index = nil
            indexedDates = [:]
            indexBodies = nil
        } else if let path = relativePath(of: url) {
            index?.remove(path: path)
            indexedDates[path] = nil
            if indexBodies != nil { indexBodies?[path] = nil }
        }
    }

    // MARK: Reading and writing

    /// Reads a note. A placeholder whose file is not on disk yet starts its iCloud download and throws `notDownloaded`.
    func readNote(at url: URL) throws -> String {
        if !FileManager.default.fileExists(atPath: url.path) {
            if FileManager.default.fileExists(atPath: Self.placeholderURL(for: url).path) {
                startDownload(of: url)
                throw VaultError.notDownloaded(url)
            }
        }
        let data = try coordinateRead(url) { try Data(contentsOf: $0) }
        return String(decoding: data, as: UTF8.self)
    }

    /// Reads a note's text off the main thread: the coordinated read can wait for iCloud, so the editor does not
    /// block on it. The same result and errors as `readNote`; a placeholder starts its download and throws.
    func readNoteInBackground(at url: URL) async throws -> String {
        if !FileManager.default.fileExists(atPath: url.path),
           FileManager.default.fileExists(atPath: Self.placeholderURL(for: url).path) {
            startDownload(of: url)
            throw VaultError.notDownloaded(url)
        }
        // The file is stat'd before it is read: a write landing in between leaves a stamp newer than the text, which
        // then never answers (`cachedNoteText`), never an old text under the new stamp.
        let read = try await Task.detached(priority: .userInitiated) {
            let stamp = VaultStore.fileStamp(at: url)
            return (text: try coordinatedNoteText(at: url), stamp: stamp)
        }.value
        if let stamp = read.stamp { remember(read.text, at: url, stamp: stamp) }
        return read.text
    }

    /// The modification date and size of the file at `url`; nil when it cannot be stat'd (missing, not downloaded).
    nonisolated private static func fileStamp(at url: URL) -> (modified: Date, size: Int)? {
        guard let attributes = try? FileManager.default.attributesOfItem(atPath: url.path),
              let modified = attributes[.modificationDate] as? Date,
              let size = attributes[.size] as? Int
        else { return nil }
        return (modified, size)
    }

    /// The text of the note at `url` as it was last read or written, when the file still has the modification date and
    /// size it had then; nil otherwise. One stat, on the main thread: no coordinated read. The editor still reads the
    /// file and corrects the text it shows (`NoteView.load`).
    func cachedNoteText(at url: URL) -> String? {
        guard let stamp = Self.fileStamp(at: url) else { return nil }
        return noteTexts.get(url: url.standardizedFileURL, modified: stamp.modified, size: stamp.size)
    }

    /// Remembers `text` as the text of the note at `url`, with the file's date and size now. Nothing when the file
    /// cannot be stat'd.
    func rememberNoteText(_ text: String, at url: URL) {
        guard let stamp = Self.fileStamp(at: url) else { return }
        remember(text, at: url, stamp: stamp)
    }

    /// Remembers `text` under `stamp` only when the file's size is the text's UTF-8 length: a text that is not the
    /// whole file (a failed read written as "", a stamp taken after another write) is never kept.
    private func remember(_ text: String, at url: URL, stamp: (modified: Date, size: Int)) {
        guard stamp.size == text.utf8.count else { return }
        noteTexts.put(text, url: url.standardizedFileURL, modified: stamp.modified, size: stamp.size)
    }

    /// The first `limit` bytes of a note's text, off the main thread (`coordinatedNotePrefix`). The same placeholder rule
    /// as `readNoteInBackground`.
    func readNotePrefixInBackground(at url: URL, limit: Int) async throws -> (text: String, complete: Bool) {
        if !FileManager.default.fileExists(atPath: url.path),
           FileManager.default.fileExists(atPath: Self.placeholderURL(for: url).path) {
            startDownload(of: url)
            throw VaultError.notDownloaded(url)
        }
        let read = try await Task.detached(priority: .userInitiated) {
            let stamp = VaultStore.fileStamp(at: url)
            return (head: try coordinatedNotePrefix(at: url, limit: limit), stamp: stamp)
        }.value
        // A short note read whole (a list's excerpt, an open-notes card): opening it then shows at once.
        if read.head.complete, let stamp = read.stamp { remember(read.head.text, at: url, stamp: stamp) }
        return read.head
    }

    /// Saves a note atomically (temporary file, then rename), through file coordination.
    func writeNote(_ text: String, to url: URL) throws {
        let data = Data(text.utf8)
        try coordinateWrite(url, options: .forReplacing) { try data.write(to: $0, options: .atomic) }
        noteWritten(text, at: url)
        indexNote(at: url, text: text)
    }

    /// How the editor's text meets the file on disk when it is saved (`reconcile`).
    enum Reconciled: Equatable {
        /// The file holds what the editor last read or wrote (or is gone): the editor's text is written as it is.
        case ours
        /// Another device changed other lines: both changes, merged by the core (`mergeTexts`), are written.
        case merged(String)
        /// Another device changed the same lines: the editor's text is written, and `theirs` goes next to the note
        /// as a conflict copy, as the desktop keeps the other version.
        case clash(theirs: String)
    }

    /// The editor's text `ours`, last read or written as `base`, against what the file holds now (`disk`, nil when
    /// it is gone). Pure, so tested alone.
    /// The rule is the core's (`reconcileSave`), the Mac's too.
    nonisolated static func reconcile(ours: String, base: String, disk: String?) -> Reconciled {
        switch reconcileSave(base: base, ours: ours, disk: disk) {
        case .ours: return .ours
        case .merged(let text): return .merged(text)
        case .clash(let theirs): return .clash(theirs: theirs)
        }
    }

    /// What `saveNote` wrote.
    enum SaveOutcome: Equatable {
        /// The editor's text, as it was.
        case written
        /// The editor's text merged with a change made on another device: the editor shows this text now.
        case merged(String)
        /// The editor's text; the other device's version of the same lines is kept at `conflictCopy`.
        case keptBoth(conflictCopy: URL)
    }

    /// Saves the editor's text without losing a change another device made to the file since the editor read it
    /// (`base`): Dropbox or iCloud may have replaced the file while the note was open or the app was away. The read
    /// and the write happen in one coordinated write of the note and its would-be conflict copy alike, so no other
    /// coordinated writer slips between them. On a clash the disk version goes to the conflict copy FIRST, inside
    /// that same coordinated write, before ours overwrites the file: if the copy cannot be written the save throws
    /// and the file is left exactly as it was, as the desktop's `take_outside` refuses to save then (`notes.rs`).
    func saveNote(_ text: String, to url: URL, base: String, now: Date = .now) throws -> SaveOutcome {
        // The conflict copy's free name, from the folder listing, before coordination: the accessor cannot
        // be asked for a name it does not yet know it needs, and on a non-clash nothing is written there.
        let folder = url.deletingLastPathComponent()
        // A daily note's folders are made with its first note, and made again when another device dropped the note
        // open here and them with it. Any other missing folder was moved or deleted by someone: the save fails.
        if relativePath(of: url).map({ dailyNoteKeepsName(path: $0) }) == true { try makeFolders(for: url) }
        let taken = (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []
        let day = Calendar.current.dateComponents([.year, .month, .day], from: now)
        let date = String(format: "%04d-%02d-%02d", day.year ?? 1970, day.month ?? 1, day.day ?? 1)
        let name = conflictCopyName(name: url.lastPathComponent, date: date)
        let copy = folder.appendingPathComponent(freeFileName(name: name, isDir: false, taken: taken))
        let written = try coordinateWrite(url, options: .forReplacing, copy, options: []) { coordinated, coordinatedCopy -> (result: Reconciled, conflictCopy: URL?, wasThere: Bool) in
            let disk = (try? Data(contentsOf: coordinated)).map { String(decoding: $0, as: UTF8.self) }
            let result = Self.reconcile(ours: text, base: base, disk: disk)
            switch result {
            case .ours:
                try Data(text.utf8).write(to: coordinated, options: .atomic)
                return (result, nil, disk != nil)
            case .merged(let merged):
                try Data(merged.utf8).write(to: coordinated, options: .atomic)
                return (result, nil, true)
            case .clash(let theirs):
                // Theirs first, coordinated beside the note; a failure here throws out of the coordinated
                // write before ours is written, so nothing is overwritten.
                try Data(theirs.utf8).write(to: coordinatedCopy, options: .withoutOverwriting)
                try Data(text.utf8).write(to: coordinated, options: .atomic)
                return (result, copy, true)
            }
        }
        // What another device wrote in the note, or a file it made for a new one, is not this app's to take away.
        let othersFile = written.wasThere && startedNote(at: url).map { $0.written == nil } == true
        if written.result == .ours, !othersFile { noteWritten(text, at: url) } else { settleNote(at: url) }
        switch written.result {
        case .ours:
            indexNote(at: url, text: text)
            return .written
        case .merged(let merged):
            indexNote(at: url, text: merged)
            return .merged(merged)
        case .clash(let theirs):
            guard let copy = written.conflictCopy else {
                throw VaultError.coordination("the conflict copy was not written")
            }
            indexNote(at: url, text: text)
            indexNote(at: copy, text: theirs)
            NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
            return .keptBoth(conflictCopy: copy)
        }
    }

    /// The vault-relative path a picture dropped or pasted on the note at `notePath` is first offered: in
    /// `Attachments/`, under the note's folders and named after it, then the file (`name`, or the date and time when
    /// it is nil or says nothing; core `attachmentPath`).
    private func attachmentPlace(name: String?, ext: String, notePath: String, now: Date) -> String {
        let parts = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute, .second], from: now)
        return InkunoCore.attachmentPath(
            notePath: notePath, fileName: name, ext: ext,
            year: Int32(parts.year ?? 1970), month: UInt32(parts.month ?? 1), day: UInt32(parts.day ?? 1),
            hour: UInt32(parts.hour ?? 0), minute: UInt32(parts.minute ?? 0), second: UInt32(parts.second ?? 0)
        )
    }

    /// The name a picture dropped on the note at `note` is offered under, without its extension, for the user to
    /// keep or change (`saveAttachment`'s `rename`). Nil for a note outside the vault.
    func attachmentOffer(name: String?, ext: String, forNote note: URL, now: Date = .now) -> String? {
        guard vaultURL != nil, let notePath = relativePath(of: note) else { return nil }
        return InkunoCore.attachmentLabel(path: attachmentPlace(name: name, ext: ext, notePath: notePath, now: now))
    }

    /// Keeps a picture dropped or pasted on the note at `note`: in the vault's `Attachments/` folder, under the
    /// note's folders and named after it, then the file (`name`, or the date and time when it is nil or says
    /// nothing; core `attachmentPath`). `rename`, the name the user typed for it, replaces that file name, the
    /// extension kept (core `attachmentRenamed`; blank keeps it). A name already taken by other bytes gets " 2",
    /// " 3"… before the extension; the same bytes are reused. Returns the saved file's name and its address from
    /// the note.
    func saveAttachment(_ data: Data, name: String?, ext: String, forNote note: URL, rename: String? = nil,
                        now: Date = .now) throws -> (name: String, link: String) {
        guard let root = vaultURL else { throw VaultError.noVault }
        guard let notePath = relativePath(of: note) else { throw VaultError.outsideVault }
        var wanted = attachmentPlace(name: name, ext: ext, notePath: notePath, now: now)
        if let rename {
            wanted = InkunoCore.attachmentRenamed(path: wanted, typed: rename)
        }
        let first = root.appendingPathComponent(wanted)
        let folder = first.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let stem = first.deletingPathExtension().lastPathComponent
        let dotExt = first.pathExtension.isEmpty ? "" : "." + first.pathExtension
        var n = 1
        while true {
            let fileName = n == 1 ? first.lastPathComponent : "\(stem) \(n)\(dotExt)"
            let url = folder.appendingPathComponent(fileName)
            let target = (wanted as NSString).deletingLastPathComponent + "/" + fileName
            if !FileManager.default.fileExists(atPath: url.path) {
                try coordinateWrite(url) { try data.write(to: $0, options: .withoutOverwriting) }
                markChanged()
                return (fileName, InkunoCore.attachmentLink(notePath: notePath, target: target))
            }
            if (try? Data(contentsOf: url)) == data {
                return (fileName, InkunoCore.attachmentLink(notePath: notePath, target: target))
            }
            n += 1
        }
    }

    /// Creates a note. Refuses when the name is taken, so nothing is overwritten.
    @discardableResult
    func createNote(at url: URL, text: String = "") throws -> URL {
        guard !FileManager.default.fileExists(atPath: url.path),
              !FileManager.default.fileExists(atPath: Self.placeholderURL(for: url).path)
        else { throw VaultError.nameTaken(url) }
        let data = Data(text.utf8)
        try coordinateWrite(url) { try data.write(to: $0, options: .withoutOverwriting) }
        indexNote(at: url, text: text)
        return url
    }

    /// Whether a file is at `url`, or its iCloud placeholder.
    static func isOnDisk(_ url: URL) -> Bool {
        FileManager.default.fileExists(atPath: url.path)
            || FileManager.default.fileExists(atPath: placeholderURL(for: url).path)
    }

    /// Starts a new note that will be at `url`, opening with `text`. Nothing is written: the file is made by the
    /// first save of something typed (`saveNote`), so a note left as it started leaves nothing behind, even when
    /// the app is closed on it. Refuses when the name is taken.
    @discardableResult
    func startNote(at url: URL, text: String = "") throws -> URL {
        guard !Self.isOnDisk(url) else { throw VaultError.nameTaken(url) }
        guard let path = relativePath(of: url) else { throw VaultError.outsideVault }
        started.notes[path] = StartedNotes.Note(draft: text)
        return url
    }

    /// The new note at `url`, from its start until it is left (`startNote`); nil for any other note.
    func startedNote(at url: URL) -> StartedNotes.Note? {
        guard !started.notes.isEmpty, let path = relativePath(of: url) else { return nil }
        return started.notes[path]
    }

    /// The text the new note at `url` starts with, while it has no file; nil for any other note.
    func draft(at url: URL) -> String? {
        guard let note = startedNote(at: url), note.written == nil, !Self.isOnDisk(url) else { return nil }
        return note.draft
    }

    /// This app wrote `text` in the note at `url`: for a new one, that is what its file must still say to be dropped.
    private func noteWritten(_ text: String, at url: URL) {
        guard startedNote(at: url) != nil, let path = relativePath(of: url) else { return }
        started.notes[path]?.written = text
    }

    /// An editor read `text` in the file of the note at `url`. A new note that says something else than this app wrote
    /// was written by someone else too: it stays, whatever becomes of its text.
    func noteRead(_ text: String, at url: URL) {
        if let note = startedNote(at: url), note.written != text { settleNote(at: url) }
    }

    /// The note at `url` is no new note any more: leaving it takes nothing away (`dropLeftover`). A folder settles
    /// what is in it.
    func settleNote(at url: URL) {
        guard !started.notes.isEmpty, let path = relativePath(of: url) else { return }
        started.settle(path)
    }

    /// Makes the missing folders the file at `url` goes in, inside the vault, and remembers them (`removeMadeFolders`).
    private func makeFolders(for url: URL) throws {
        guard let root = vaultURL, FileManager.default.fileExists(atPath: root.path) else { return }
        var missing: [URL] = []
        var folder = url.deletingLastPathComponent()
        while relativePath(of: folder) != nil, !FileManager.default.fileExists(atPath: folder.path) {
            missing.append(folder)
            folder = folder.deletingLastPathComponent()
        }
        for folder in missing.reversed() {
            try coordinateWrite(folder) {
                try FileManager.default.createDirectory(at: $0, withIntermediateDirectories: true)
            }
            if let path = relativePath(of: folder) { started.folders.insert(path) }
        }
    }

    /// Removes the folders made for the note at `url` that hold nothing now, the inner one first. Only an empty
    /// folder goes (`rmdir` refuses any other).
    private func removeMadeFolders(of url: URL) {
        var folder = url.deletingLastPathComponent()
        while let path = relativePath(of: folder), started.folders.contains(path) {
            let gone = (try? coordinateWrite(folder, options: .forDeleting) { rmdir($0.path) == 0 }) ?? false
            guard gone else { return }
            started.folders.remove(path)
            folder = folder.deletingLastPathComponent()
        }
    }

    /// The note at `url` is left: a new one (`startNote`) without anything written in it is dropped (core
    /// `noteLeftover`; desktop `drop_if_empty`). Answers what was done. One left blank, or as the app started it, is
    /// deleted; one with only a heading the user typed goes to the Trash, through `trash`. A file that says something
    /// else than this app last wrote stays: it is another device's too. Any other note is left alone, and so is this
    /// one from now on once it is left with something in it. `covered`: another page is over the note, which is not
    /// left yet, so nothing is trashed, and it is new still. Posts `inkunoVaultChanged`, so open lists recount.
    @discardableResult
    func dropLeftover(at url: URL, covered: Bool = false, trash: (URL) throws -> Void) -> NoteLeftover {
        guard let note = startedNote(at: url), let path = relativePath(of: url) else { return .keep }
        guard let written = note.written, Self.isOnDisk(url) else {
            if !covered { settleNote(at: url) }
            return .keep
        }
        let leftover = noteLeftover(text: written, draft: note.draft)
        if leftover == .keep || (leftover == .trash && covered) {
            if !covered { settleNote(at: url) }
            return .keep
        }
        // Not readable now (still in iCloud): asked again later (`sweepLeftovers`).
        guard let disk = try? readNote(at: url) else { return .keep }
        // Nor does a note with changes to review: someone proposed text for it.
        guard disk == written, pendingCount(for: url) == 0 else {
            settleNote(at: url)
            return .keep
        }
        do {
            if leftover == .delete {
                try coordinateWrite(url, options: .forDeleting) {
                    // Asked again with the file held: a sync may have written it since.
                    guard try Data(contentsOf: $0) == Data(written.utf8) else { throw VaultError.coordination("changed") }
                    try FileManager.default.removeItem(at: $0)
                }
                indexRemoved(at: url, isFolder: false)
                // The view under the other page shows it as it started.
                started.notes[path] = covered ? StartedNotes.Note(draft: note.draft) : nil
            } else {
                try trash(url)
                settleNote(at: url)
            }
        } catch {
            return .keep
        }
        removeMadeFolders(of: url)
        NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
        return leftover
    }

    /// Drops what is left of the new notes no page shows any more (`isOpen`): those the app was closed on, and those
    /// whose page went while another one covered it.
    func sweepLeftovers(isOpen: (URL) -> Bool, trash: (URL) throws -> Void) {
        for path in started.notes.keys.sorted() {
            guard let url = noteURL(path: path), !isOpen(url) else { continue }
            dropLeftover(at: url, trash: trash)
        }
    }

    /// `Untitled.md`, `Untitled 2.md`, … in `folder`: the first name not taken (core `untitledNoteName`; an
    /// iCloud placeholder takes its file's name). A new note without a file yet has its name too, and so has one its
    /// title renamed since, which its page still goes by.
    func newNoteURL(in folder: URL) -> URL {
        let taken = (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []
        let inside = (relativePath(of: folder).map { $0 + "/" }) ?? ""
        let named = (Array(started.notes.keys) + started.formerPaths)
            .filter { $0.hasPrefix(inside) }
            .map { String($0.dropFirst(inside.count)) }
        return folder.appendingPathComponent(untitledNoteName(taken: taken + named))
    }

    /// The daily note of `day`, when it is written (core `findDailyNote`): at its place in `Journal/`, elsewhere in
    /// that folder, or still under the name daily notes had before (`2026-11-24.md`).
    func dailyNote(of day: Ymd) -> URL? {
        guard let root = vaultURL else { return nil }
        // Where a daily note usually is, asked of the disk: the index may not be read yet, or not hold what a sync
        // just brought.
        var paths = listed(toward: dailyNotePath(day: day))
        // Anywhere else in `Journal/`, the index knows.
        if let indexed = findDailyNote(paths: Array(indexedDates.keys), day: day),
           Self.isOnDisk(root.appendingPathComponent(indexed)) {
            paths.append(indexed)
        }
        return findDailyNote(paths: paths, day: day).map { root.appendingPathComponent($0) }
    }

    /// What the folders on the way to the vault-relative `path` hold, from the top of the vault down, as
    /// vault-relative paths. A folder is found whatever its case (`journal`); an iCloud placeholder reads as its file.
    private func listed(toward path: String) -> [String] {
        guard let root = vaultURL else { return [] }
        var steps = path.split(separator: "/").dropLast().map(String.init)[...]
        var (found, folders): ([String], [String]) = ([], [""])
        while !folders.isEmpty {
            let step = steps.popFirst()
            var next: [String] = []
            for folder in folders {
                let names = (try? FileManager.default.contentsOfDirectory(atPath: root.appendingPathComponent(folder).path)) ?? []
                for name in names {
                    let item = folder + (icloudPlaceholderTarget(name: name) ?? name)
                    found.append(item)
                    if let step, name.caseInsensitiveCompare(step) == .orderedSame { next.append(item + "/") }
                }
            }
            folders = next
        }
        return found
    }

    /// Opens the daily note of the day `now` is in: the one already written, else a new one with its date as
    /// heading, which gets its file in `Journal/` once something is typed (`startNote`).
    func openToday(now: Date = .now, calendar: Calendar = .current) throws -> URL {
        try openDaily(CoreDates.ymd(now, calendar: calendar))
    }

    /// Opens the daily note of `day`, as `openToday` does today's.
    func openDaily(_ day: Ymd) throws -> URL {
        guard let root = vaultURL else { throw VaultError.noVault }
        if let written = dailyNote(of: day) { return written }
        return try startNote(at: root.appendingPathComponent(dailyNotePath(day: day)), text: dailyNoteDraft(day: day))
    }

    /// The iCloud placeholder that stands in for `url` while it is not downloaded: `folder/.Name.md.icloud`.
    static func placeholderURL(for url: URL) -> URL {
        url.deletingLastPathComponent().appendingPathComponent(icloudPlaceholderName(name: url.lastPathComponent))
    }

    /// Asks iCloud to download a placeholder's file. The caller retries reading afterwards.
    func startDownload(of url: URL) {
        do {
            // ponytail: the real file name is passed, not the placeholder; this matches what iCloud expects on iOS.
            try FileManager.default.startDownloadingUbiquitousItem(at: url)
        } catch {
            lastError = "The iCloud download could not start: \(error.localizedDescription)"
        }
    }

    // MARK: Coordination

    func coordinateRead<T>(_ url: URL, _ body: (URL) throws -> T) throws -> T {
        var coordinationError: NSError?
        var output: Result<T, Error>?
        NSFileCoordinator().coordinate(readingItemAt: url, options: [], error: &coordinationError) { coordinated in
            output = Result { try body(coordinated) }
        }
        if let coordinationError { throw VaultError.coordination(coordinationError.localizedDescription) }
        guard let output else { throw VaultError.coordination("no result") }
        return try output.get()
    }

    /// `.forReplacing` for a write that replaces the whole file (an atomic save), so the file provider (Dropbox,
    /// iCloud) treats it as a new version of the same item and uploads it.
    func coordinateWrite<T>(
        _ url: URL, options: NSFileCoordinator.WritingOptions = [], _ body: (URL) throws -> T
    ) throws -> T {
        var coordinationError: NSError?
        var output: Result<T, Error>?
        NSFileCoordinator().coordinate(writingItemAt: url, options: options, error: &coordinationError) { coordinated in
            output = Result { try body(coordinated) }
        }
        if let coordinationError { throw VaultError.coordination(coordinationError.localizedDescription) }
        guard let output else { throw VaultError.coordination("no result") }
        return try output.get()
    }

    /// `coordinateWrite` for two items written together (a note and its conflict copy): one coordination for
    /// both, so the pair is written with no other coordinated writer slipping between them. A failure inside
    /// the accessor throws out of it, as `coordinateWrite` does.
    func coordinateWrite<T>(
        _ first: URL, options firstOptions: NSFileCoordinator.WritingOptions = [],
        _ second: URL, options secondOptions: NSFileCoordinator.WritingOptions = [],
        _ body: (URL, URL) throws -> T
    ) throws -> T {
        var coordinationError: NSError?
        var output: Result<T, Error>?
        NSFileCoordinator().coordinate(
            writingItemAt: first, options: firstOptions, writingItemAt: second, options: secondOptions,
            error: &coordinationError
        ) { coordinatedFirst, coordinatedSecond in
            output = Result { try body(coordinatedFirst, coordinatedSecond) }
        }
        if let coordinationError { throw VaultError.coordination(coordinationError.localizedDescription) }
        guard let output else { throw VaultError.coordination("no result") }
        return try output.get()
    }

    // MARK: Background walk

    /// One walk of the vault's folders: every note, picture, HTML page and folder under it.
    struct VaultWalk: Sendable {
        var notes: [VaultEntry] = []
        var images: [VaultEntry] = []
        var pages: [VaultEntry] = []
        var folders: [VaultEntry] = []
    }

    /// Walks the vault once off the main thread (each folder read through file coordination, which can wait on the
    /// file provider): what Home, the palette and the task lists list, without holding up a tap or a back swipe.
    func walkInBackground() async throws -> VaultWalk {
        guard let root = vaultURL else { throw VaultError.noVault }
        return try await Task.detached(priority: .userInitiated) { try Self.walk(from: root) }.value
    }

    /// The texts of the notes at `urls`, in their order, several read at once through file coordination; nil for a
    /// note that cannot be read. Off the main thread.
    nonisolated static func readNotes(_ urls: [URL]) -> [String?] {
        let texts = Slots<String?>(count: urls.count, empty: nil)
        DispatchQueue.concurrentPerform(iterations: urls.count) { i in
            texts.set(i, try? coordinatedNoteText(at: urls[i]))
        }
        return texts.values
    }

    nonisolated static func walk(from root: URL) throws -> VaultWalk {
        var walk = VaultWalk()
        var pending = [root]
        while let folder = pending.popLast() {
            var coordinationError: NSError?
            var output: Result<[VaultEntry], Error>?
            NSFileCoordinator().coordinate(readingItemAt: folder, options: [], error: &coordinationError) { coordinated in
                output = Result { try scan(coordinated) }
            }
            if let coordinationError { throw VaultError.coordination(coordinationError.localizedDescription) }
            for entry in try output?.get() ?? [] {
                switch entry.kind {
                case .folder:
                    walk.folders.append(entry)
                    pending.append(entry.url)
                case .note: walk.notes.append(entry)
                case .image: walk.images.append(entry)
                case .page: walk.pages.append(entry)
                }
            }
        }
        return walk
    }

    // MARK: Scanning

    nonisolated private static let scanKeys: [URLResourceKey] = [
        .isDirectoryKey,
        .contentModificationDateKey,
        .isUbiquitousItemKey,
        .ubiquitousItemDownloadingStatusKey,
    ]

    /// The rows of `folder`: the core sorts them and decides what lists (`classifyAndSortEntries`: hidden items
    /// left out, iCloud placeholders read as their real file, folders first then natural order); only the
    /// attributes are read here.
    nonisolated private static func scan(_ folder: URL) throws -> [VaultEntry] {
        let items = try FileManager.default.contentsOfDirectory(
            at: folder, includingPropertiesForKeys: scanKeys, options: []
        )
        var urls: [String: URL] = [:]
        let raw = items.map { item -> RawDirItem in
            let name = item.lastPathComponent
            urls[name] = item
            let values = try? item.resourceValues(forKeys: Set(scanKeys))
            return RawDirItem(
                name: name,
                isDir: values?.isDirectory == true,
                notDownloaded: values?.isUbiquitousItem == true
                    && values?.ubiquitousItemDownloadingStatus == .notDownloaded,
                mtimeUnix: values?.contentModificationDate.map { Int64($0.timeIntervalSince1970) }
            )
        }
        return classifyAndSortEntries(items: raw).map { entry -> VaultEntry in
            // A listed item keeps the URL the folder gave it; a placeholder's row is its real file.
            let url = urls[entry.realName] ?? folder.appendingPathComponent(entry.realName)
            return VaultEntry(
                url: url,
                kind: VaultEntry.Kind(entry.kind),
                notDownloaded: entry.notDownloaded,
                modified: entry.mtimeUnix.map { Date(timeIntervalSince1970: TimeInterval($0)) },
                title: entry.title
            )
        }
    }
}
