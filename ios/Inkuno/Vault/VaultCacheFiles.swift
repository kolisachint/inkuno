import Foundation

/// Where the app's own per-vault cache files live, and how they are keyed. Navigation state goes to
/// Application Support (it should survive a system purge of Caches); the view snapshots and index bodies go to
/// Caches (they are a cache: the system may drop them, and the app reads the vault again). Every file is
/// keyed by a stable hash of the vault's canonical path, so two vaults never share a file, and a vault moved
/// to a new path simply starts with no cache. The hash is FNV-1a, not `Hasher`: the file name must be the
/// same on every launch.
enum VaultCacheFiles {
    /// The version of every cache file written now. A file whose version differs is ignored (read as absent),
    /// so a format change never has to migrate old files.
    static let version = 2

    /// The folder of the cache files under Caches, created on first write.
    static func cachesDirectory() -> URL {
        directory(.cachesDirectory)
    }

    /// The folder of the navigation file under Application Support, created on first write.
    static func supportDirectory() -> URL {
        directory(.applicationSupportDirectory)
    }

    private static func directory(_ searchPath: FileManager.SearchPathDirectory) -> URL {
        let base = (try? FileManager.default.url(
            for: searchPath, in: .userDomainMask, appropriateFor: nil, create: true
        )) ?? FileManager.default.temporaryDirectory
        return base.appendingPathComponent("Inkuno", isDirectory: true)
    }

    /// The file of `kind` for the vault at `root` in `directory`: `<kind>-<hash>.json`.
    static func fileURL(_ kind: String, vaultRoot root: URL, directory: URL) -> URL {
        directory.appendingPathComponent("\(kind)-\(key(for: root)).json")
    }

    /// A stable hex key for the vault at `root`: FNV-1a over its canonical path (symlinks resolved, so the
    /// same vault reached through a link keeps one cache).
    static func key(for root: URL) -> String {
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        for byte in VaultStore.canonicalPath(root).utf8 {
            hash ^= UInt64(byte)
            hash &*= 0x0000_0100_0000_01b3
        }
        return String(hash, radix: 16)
    }

    /// Writes `payload` as a versioned JSON envelope to `url`, creating its folder first. Best effort for the
    /// caller: a failure (full disk, purged folder) must never reach the user, so callers ignore the error.
    static func save<Payload: Codable>(_ payload: Payload, to url: URL) throws {
        let envelope = CacheEnvelope(version: version, savedAt: Date.now, payload: payload)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        let data = try encoder.encode(envelope)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try data.write(to: url, options: .atomic)
    }

    /// Removes the cache files of the vault at `root` in `directory` (`<kind>-<key>.json`): called when a
    /// vault is left or forgotten, since nothing reads its files again and they can hold every note's body.
    static func remove(vaultRoot root: URL, directory: URL) {
        let key = key(for: root)
        for file in files(in: directory) where file.lastPathComponent.hasSuffix("-\(key).json") {
            try? FileManager.default.removeItem(at: file)
        }
    }

    /// Caps `directory` at the vault at `root` (all its files) and `previous` other vaults (the ones whose
    /// files are newest), deleting the files of every other vault: a long-lived install that saw many vaults
    /// must not keep a cache for each of them.
    static func prune(directory: URL, keeping root: URL?, previous: Int = 1) {
        let current = root.map { key(for: $0) }
        var byKey: [String: (files: [URL], newest: Date)] = [:]
        for file in files(in: directory) {
            guard let key = vaultKey(of: file) else { continue }
            let modified = (try? file.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
            var entry = byKey[key] ?? (files: [], newest: .distantPast)
            entry.files.append(file)
            entry.newest = max(entry.newest, modified ?? .distantPast)
            byKey[key] = entry
        }
        let others = byKey.keys
            .filter { $0 != current }
            .sorted { (byKey[$0]?.newest ?? .distantPast) > (byKey[$1]?.newest ?? .distantPast) }
        for key in others.dropFirst(max(previous, 0)) {
            for file in byKey[key]?.files ?? [] {
                try? FileManager.default.removeItem(at: file)
            }
        }
    }

    /// The files of `directory`; none when it does not exist yet.
    private static func files(in directory: URL) -> [URL] {
        (try? FileManager.default.contentsOfDirectory(
            at: directory, includingPropertiesForKeys: [.contentModificationDateKey]
        )) ?? []
    }

    /// The vault key of a cache file's name (`<kind>-<key>.json`), or nil for a file that is not one.
    private static func vaultKey(of file: URL) -> String? {
        let name = file.lastPathComponent
        guard name.hasSuffix(".json") else { return nil }
        let stem = name.dropLast(".json".count)
        guard let dash = stem.lastIndex(of: "-") else { return nil }
        let key = String(stem[stem.index(after: dash)...])
        return key.isEmpty ? nil : key
    }

    /// The payload of the versioned envelope at `url`; nil when there is no file, it cannot be read, or its
    /// version is not `version` (a format from another build is ignored, never migrated).
    static func load<Payload: Codable>(_ type: Payload.Type, from url: URL) -> Payload? {
        guard let data = try? Data(contentsOf: url),
              let envelope = try? JSONDecoder().decode(CacheEnvelope<Payload>.self, from: data),
              envelope.version == version
        else { return nil }
        return envelope.payload
    }
}

/// A cache file's contents: the format version, when it was written, and the payload.
struct CacheEnvelope<Payload: Codable>: Codable {
    let version: Int
    let savedAt: Date
    let payload: Payload
}

/// A file or folder of the vault as a path a cache file can hold across launches: relative to the vault when
/// the file is inside the vault, relative to the scratch folder when it is in the app's own scratch folder
/// (which sits in the app container, a path that changes with every update), and absolute otherwise.
/// Rebuilt against the vault the cache was read for.
struct CachedPath: Codable, Equatable {
    /// What `path` is relative to.
    enum Base: String, Codable {
        /// The vault's folder.
        case vault
        /// The scratch folder (`ScratchStore.folder(forVault:)`).
        case scratch
        /// Nothing: `path` is an absolute path.
        case absolute
    }

    /// The path relative to `base`.
    let path: String
    /// What `path` is relative to.
    let base: Base

    /// `url` as a cached path against the vault at `root`, whose scratch folder is `scratchFolder` (the
    /// vault's own by default).
    init(url: URL, root: URL, scratchFolder: URL? = nil) {
        let rootPath = VaultStore.canonicalPath(root)
        let path = VaultStore.canonicalPath(url)
        if path == rootPath {
            self.path = ""
            base = .vault
        } else if path.hasPrefix(rootPath + "/") {
            self.path = String(path.dropFirst(rootPath.count + 1))
            base = .vault
        } else if let scratchFolder {
            let scratchPath = VaultStore.canonicalPath(scratchFolder)
            if path == scratchPath {
                self.path = ""
                base = .scratch
            } else if path.hasPrefix(scratchPath + "/") {
                self.path = String(path.dropFirst(scratchPath.count + 1))
                base = .scratch
            } else {
                self.path = path
                base = .absolute
            }
        } else {
            self.path = path
            base = .absolute
        }
    }

    init(path: String, base: Base) {
        self.path = path
        self.base = base
    }

    /// The URL this path names under the vault at `root`, whose scratch folder is `scratchFolder` (the app's
    /// own scratch folder when no vault is open).
    func url(root: URL, scratchFolder: URL? = nil) -> URL {
        switch base {
        case .absolute:
            return URL(fileURLWithPath: path)
        case .vault:
            return path.isEmpty ? root : root.appendingPathComponent(path)
        case .scratch:
            let folder = scratchFolder ?? ScratchStore.folder(forVault: nil)
            return path.isEmpty ? folder : folder.appendingPathComponent(path)
        }
    }

    /// Whether the file or folder exists as itself (a note still in iCloud has its placeholder file instead).
    @MainActor func exists(root: URL, scratchFolder: URL? = nil) -> Bool {
        let url = url(root: root, scratchFolder: scratchFolder)
        return FileManager.default.fileExists(atPath: url.path)
            || FileManager.default.fileExists(atPath: VaultStore.placeholderURL(for: url).path)
    }
}
