import Foundation
import InkunoCore

/// A note of the vault as the task lists and Home read it: its vault-relative path, its modification date and its text.
struct NoteSnapshot {
    let path: String
    let url: URL
    let modified: Date?
    let text: String
}

enum TaskBookError: LocalizedError {
    /// The task is no longer on the line the list showed it on: the note changed outside the list.
    case moved

    var errorDescription: String? {
        "The task has changed since it was listed. Try again."
    }
}

/// Reads the notes of the vault for the task lists and Home, keeping each note's text until its modification date
/// changes, and flips the box of a task in its note. The file reads run off the main thread (`readNoteInBackground`).
@MainActor
final class TaskBook {
    static let shared = TaskBook()

    private struct Cached {
        let modified: Date?
        let text: String
    }

    /// The vault the cache belongs to. Another vault starts from an empty cache.
    private var root: URL?
    /// The text of each note by vault-relative path.
    private var cache: [String: Cached] = [:]

    /// Every readable note of the vault, sorted by path. A note still in iCloud is left out.
    func snapshots(in vault: VaultStore) async -> [NoteSnapshot] {
        if vault.vaultURL != root {
            root = vault.vaultURL
            cache = [:]
        }
        let entries = (try? vault.allNotes()) ?? []
        var result: [NoteSnapshot] = []
        var seen = Set<String>()
        for entry in entries where !entry.notDownloaded {
            guard let path = vault.relativePath(of: entry.url) else { continue }
            seen.insert(path)
            if let hit = cache[path], hit.modified == entry.modified {
                result.append(NoteSnapshot(path: path, url: entry.url, modified: entry.modified, text: hit.text))
            } else if let text = try? await vault.readNoteInBackground(at: entry.url) {
                cache[path] = Cached(modified: entry.modified, text: text)
                result.append(NoteSnapshot(path: path, url: entry.url, modified: entry.modified, text: text))
            }
        }
        cache = cache.filter { seen.contains($0.key) }
        return result.sorted { $0.path < $1.path }
    }

    /// The tasks of `snapshots` that `query` picks, one group per list of the query. A query error comes back in
    /// `FilterResult.error`, with no groups.
    static func filter(_ query: String, over snapshots: [NoteSnapshot], today: String) -> FilterResult {
        let notes = snapshots.map { NoteTasksInput(path: $0.path, text: $0.text) }
        return filterTasks(query: query, notes: notes, todayIso: today)
    }

    /// Flips the box of the task on `line` of the note at `path`, reading the note afresh so no edit is lost. When
    /// `expecting` is given, the line must still hold a task with that text, or nothing is written. Returns whether
    /// the task is done after the flip.
    @discardableResult
    func flip(path: String, line: UInt32, expecting: String?, in vault: VaultStore) async throws -> Bool {
        guard let url = vault.noteURL(path: path) else { throw VaultError.noVault }
        let text = try await vault.readNoteInBackground(at: url)
        guard let task = tasksInNote(text: text).first(where: { $0.line == line }),
              expecting == nil || task.text == expecting,
              let flipped = toggleTaskLine(text: text, line: line)
        else { throw TaskBookError.moved }
        try vault.writeNote(flipped, to: url)
        cache[path] = Cached(modified: Self.modified(of: url), text: flipped)
        return !task.done
    }

    private static func modified(of url: URL) -> Date? {
        (try? url.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
    }
}
