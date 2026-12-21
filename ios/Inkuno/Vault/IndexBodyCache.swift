import Foundation
import InkunoCore

/// The last note bodies the index was built from, in Caches, one file per vault: the note list a
/// `VaultIndex` is built from (path, body, modification time), with no file read at all. A cold launch
/// builds its first index from these bodies where the file on disk still has the modification time the
/// body was read with, and reads only the notes that moved (see `VaultStore.readIndex`, whose `known`
/// dates still decide what counts as moved). A body whose modification time no longer matches is never
/// reused, so this file can lag the vault — edits made since the last index load — without lying about it.
struct IndexBodyCache: Codable {
    /// One indexed note as the cache holds it.
    struct Entry: Codable {
        let path: String
        let body: String
        let mtimeUnix: Int64
    }

    /// The most body text a cache may hold. Past it nothing is written (a first build then reads every
    /// note, as it did before the cache existed).
    static let maxBodyBytes = 20_000_000

    let entries: [Entry]

    init(inputs: [NoteInput]) {
        entries = inputs.map { Entry(path: $0.path, body: $0.body, mtimeUnix: $0.mtimeUnix) }
    }

    /// The inputs the cache holds, by path.
    var inputs: [String: NoteInput] {
        Dictionary(entries.map { ($0.path, NoteInput(path: $0.path, body: $0.body, mtimeUnix: $0.mtimeUnix)) },
                   uniquingKeysWith: { _, last in last })
    }

    /// The size of the bodies, for the cap.
    var bodyBytes: Int {
        entries.reduce(0) { $0 + $1.body.utf8.count }
    }
}

/// Reads and writes the `IndexBodyCache` file of a vault in Caches. Off the main thread only: the load is
/// part of the detached index build, the write follows it. Best effort, versioned like every cache file.
enum IndexBodyStore {
    static func fileURL(vaultRoot root: URL, directory: URL? = nil) -> URL {
        VaultCacheFiles.fileURL("index", vaultRoot: root, directory: directory ?? VaultCacheFiles.cachesDirectory())
    }

    /// The cached bodies of the vault at `root`; empty when there is no file or its version differs.
    nonisolated static func load(vaultRoot root: URL, directory: URL? = nil) -> [String: NoteInput] {
        VaultCacheFiles.load(
            IndexBodyCache.self, from: fileURL(vaultRoot: root, directory: directory)
        )?.inputs ?? [:]
    }

    /// Writes `inputs` as the vault's cache, unless their bodies total past `IndexBodyCache.maxBodyBytes`,
    /// in which case nothing is written (any older file is left; it can only be reused where a file's
    /// modification time still matches it).
    nonisolated static func save(_ inputs: [String: NoteInput], vaultRoot root: URL, directory: URL? = nil) {
        let cache = IndexBodyCache(inputs: Array(inputs.values))
        guard cache.bodyBytes <= IndexBodyCache.maxBodyBytes else { return }
        try? VaultCacheFiles.save(cache, to: fileURL(vaultRoot: root, directory: directory))
    }
}
