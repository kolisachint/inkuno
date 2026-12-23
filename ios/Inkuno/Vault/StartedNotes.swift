import Foundation
import InkunoCore

/// The new notes started in the app and not left yet, by vault-relative path: what `VaultStore.dropLeftover` needs to
/// know to take away the ones left without being written in. `VaultStore.started` holds it for the open vault, and
/// keeps what a relaunch needs in Application Support, so a note the app was closed on is not left behind.
struct StartedNotes: Codable, Equatable {
    /// One new note.
    struct Note: Codable, Equatable {
        /// The text the app started it with: the heading of a daily note, or nothing.
        let draft: String
        /// The text this app last wrote in its file; nil while it has none. A file that says something else was
        /// written by someone else too, and stays.
        var written: String?
    }

    var notes: [String: Note] = [:]
    /// The folders a new note's first save made: they go with it when it is dropped, if nothing else is in them.
    var folders: Set<String> = []
    /// The paths new notes were started at before their title named them. A page may still go by one
    /// (`Navigator.renamed`), so another new note never gets it.
    var formerPaths: Set<String> = []

    /// The item at `old` is now at `new`: the notes at or under it follow.
    mutating func moved(from old: String, to new: String) {
        guard old != new else { return }
        for (path, note) in notes where path == old || path.hasPrefix(old + "/") {
            notes[path] = nil
            notes[new + path.dropFirst(old.count)] = note
            formerPaths.insert(path)
        }
    }

    /// The item at `path` is no new note any more (left with something in it, trashed by hand, written by another
    /// device), nor is any note under it.
    mutating func settle(_ path: String) {
        notes = notes.filter { $0.key != path && !$0.key.hasPrefix(path + "/") }
    }

    /// What a relaunch needs: the notes whose file says nothing yet, and their folders.
    var kept: StartedNotes {
        let left = notes.filter { _, note in
            note.written.map { noteLeftover(text: $0, draft: note.draft) != .keep } == true
        }
        return left.isEmpty ? StartedNotes() : StartedNotes(notes: left, folders: folders)
    }

    /// The file kind, in `VaultCacheFiles`.
    private static let kind = "started"

    private static func fileURL(vaultRoot root: URL) -> URL {
        VaultCacheFiles.fileURL(kind, vaultRoot: root, directory: VaultCacheFiles.supportDirectory())
    }

    /// What the last launch kept for the vault at `root`.
    static func load(vaultRoot root: URL) -> StartedNotes {
        VaultCacheFiles.load(StartedNotes.self, from: fileURL(vaultRoot: root)) ?? StartedNotes()
    }

    /// Keeps `self` (`kept`) for the next launch; nothing to keep leaves no file. Best effort, as every cache file.
    func save(vaultRoot root: URL) {
        let url = Self.fileURL(vaultRoot: root)
        if notes.isEmpty {
            try? FileManager.default.removeItem(at: url)
        } else {
            try? VaultCacheFiles.save(self, to: url)
        }
    }
}
