import Foundation
import InkunoCore
import InkunoMarkdown

/// A note of the vault as the task lists and Home read it: its vault-relative path, its modification date and its text.
struct NoteSnapshot: Sendable, Equatable {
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
/// changes, flips the box of a task in its note, and adds a task to today's note. The file reads run off the main
/// thread (`readNoteInBackground`).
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

    /// Every readable note of the vault, sorted by path. A note still in iCloud is left out. The folders are walked
    /// off the main thread (or `walk` is used, when the caller already has one), and the notes whose date moved are
    /// read in the background, several at once; the others come from the cache.
    func snapshots(in vault: VaultStore, walk: VaultStore.VaultWalk? = nil) async -> [NoteSnapshot] {
        if vault.vaultURL != root {
            root = vault.vaultURL
            cache = [:]
        }
        let entries: [VaultEntry]
        if let walk {
            entries = walk.notes
        } else {
            entries = (try? await vault.walkInBackground().notes) ?? []
        }
        var notes: [(path: String, entry: VaultEntry)] = []
        var misses: [(path: String, entry: VaultEntry)] = []
        for entry in entries where !entry.notDownloaded {
            guard let path = vault.relativePath(of: entry.url) else { continue }
            notes.append((path, entry))
            if cache[path]?.modified != entry.modified || cache[path] == nil {
                misses.append((path, entry))
            }
        }
        if !misses.isEmpty {
            let urls = misses.map(\.entry.url)
            let texts = await Task.detached(priority: .userInitiated) { VaultStore.readNotes(urls) }.value
            for (i, miss) in misses.enumerated() {
                if let text = texts[i] {
                    cache[miss.path] = Cached(modified: miss.entry.modified, text: text)
                }
            }
        }
        let seen = Set(notes.map(\.path))
        cache = cache.filter { seen.contains($0.key) }
        return notes.compactMap { note in
            cache[note.path].map { NoteSnapshot(path: note.path, url: note.entry.url, modified: note.entry.modified, text: $0.text) }
        }
        .sorted { $0.path < $1.path }
    }

    /// The tasks of `snapshots` that `query` picks, one group per list of the query. A query error comes back in
    /// `FilterResult.error`, with no groups.
    nonisolated static func filter(_ query: String, over snapshots: [NoteSnapshot], today: String) -> FilterResult {
        let notes = snapshots.map { NoteTasksInput(path: $0.path, text: $0.text) }
        return filterTasks(query: query, notes: notes, todayIso: today)
    }

    /// What a tick did: whether the task is done after it, and for a repeating task that moved to its next day, the
    /// line as it was and as it is now (what an Undo puts back).
    struct Tick {
        let done: Bool
        let lineBefore: String?
        let lineAfter: String?
        /// Whether the tick moved a repeating task to its next day instead of checking it.
        var rolled: Bool { lineBefore != nil }
    }

    /// Flips the box of the task on `line` of the note at `path`, reading the note afresh so no edit is lost. When
    /// `expecting` is given, the line must still hold a task with that text, or nothing is written. An open repeating
    /// task (`every Friday`) is not checked: its due date moves to the next day of its repeat, as Todoist does.
    /// The write goes through the conflict-aware `saveNote` with the fresh text as base: an edit landing after
    /// the read above merges, or is kept in a conflict copy, instead of being overwritten by the flip. `afterRead`,
    /// when given, runs after that read and before the save: the seam a test uses to land an external edit in
    /// exactly the race window the conflict-aware save exists for. Production callers pass nothing.
    @discardableResult
    func flip(path: String, line: UInt32, expecting: String?, today: String = DayISO.of(.now),
              in vault: VaultStore, afterRead: (() -> Void)? = nil) async throws -> Tick {
        guard let url = vault.noteURL(path: path) else { throw VaultError.noVault }
        let text = try await vault.readNoteInBackground(at: url)
        guard let task = tasksInNote(text: text).first(where: { $0.line == line }),
              expecting == nil || task.text == expecting,
              let flipped = completeTaskLine(text: text, line: line, todayIso: today)
        else { throw TaskBookError.moved }
        afterRead?()
        let outcome = try vault.saveNote(flipped, to: url, base: text)
        let written: String
        if case .merged(let merged) = outcome { written = merged } else { written = flipped }
        cache[path] = Cached(modified: Self.modified(of: url), text: written)
        let rolled = !task.done && task.repeats != nil
        return Tick(
            done: !task.done && !rolled,
            lineBefore: rolled ? Self.line(Int(line), of: text) : nil,
            lineAfter: rolled ? Self.line(Int(line), of: written) : nil
        )
    }

    /// Puts back the line of a repeating task a tick moved on, only while the line is still the one the tick wrote:
    /// an edit since then is left alone. The write goes through the conflict-aware `saveNote` with the fresh
    /// text as base, as `flip` does, so an edit landing after the read is merged or kept, not overwritten.
    /// `afterRead` is `flip`'s seam: it runs after the fresh read, before the save. Production passes nothing.
    func undoRoll(path: String, line: UInt32, tick: Tick, in vault: VaultStore,
                  afterRead: (() -> Void)? = nil) async throws {
        guard let before = tick.lineBefore, let after = tick.lineAfter else { return }
        guard let url = vault.noteURL(path: path) else { throw VaultError.noVault }
        let text = try await vault.readNoteInBackground(at: url)
        var lines = text.components(separatedBy: "\n")
        guard Int(line) < lines.count, lines[Int(line)] == after else { throw TaskBookError.moved }
        lines[Int(line)] = before
        let restored = lines.joined(separator: "\n")
        afterRead?()
        let outcome = try vault.saveNote(restored, to: url, base: text)
        if case .merged(let merged) = outcome {
            cache[path] = Cached(modified: Self.modified(of: url), text: merged)
        } else {
            cache[path] = Cached(modified: Self.modified(of: url), text: restored)
        }
    }

    /// Adds the task `entry` names at the end of today's daily note (core `addTaskToNote`), starting the note when
    /// it is not written yet. False when the entry names no task: nothing is written. A note still in iCloud throws
    /// `VaultError.notDownloaded` from the read, so it is never written over. The write goes through the
    /// conflict-aware `saveNote`, as `flip` does, with the text read (or the new note's draft) as base: a file
    /// another device changed or made meanwhile merges, or is kept in a conflict copy. An editor holding the note
    /// sees the write through its file presenter and its own `saveNote`. Posts `inkunoVaultChanged`, so Home and
    /// the task lists read again. `afterRead` is `flip`'s seam. Production passes nothing.
    func addToday(_ entry: String, now: Date = .now, in vault: VaultStore,
                  afterRead: (() -> Void)? = nil) async throws -> Bool {
        let day = CoreDates.ymd(now)
        let existing = vault.dailyNote(of: day)
        guard let url = existing ?? vault.noteURL(path: dailyNotePath(day: day)) else { throw VaultError.noVault }
        let text: String
        if existing == nil {
            text = dailyNoteDraft(day: day)
        } else {
            text = try await vault.readNoteInBackground(at: url)
        }
        guard let added = addTaskToNote(text: text, entry: entry, todayIso: DayISO.of(now)) else { return false }
        afterRead?()
        let outcome = try vault.saveNote(added, to: url, base: text, now: now)
        // A daily note opened and not typed in yet is a new note no more: leaving its page takes nothing away.
        vault.settleNote(at: url)
        let written: String
        if case .merged(let merged) = outcome { written = merged } else { written = added }
        if let path = vault.relativePath(of: url) {
            cache[path] = Cached(modified: Self.modified(of: url), text: written)
        }
        // `saveNote` posts it itself when it made a conflict copy.
        if case .keptBoth = outcome { return true }
        NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
        return true
    }

    private static func line(_ n: Int, of text: String) -> String? {
        let lines = text.components(separatedBy: "\n")
        return n < lines.count ? lines[n] : nil
    }

    private static func modified(of url: URL) -> Date? {
        (try? url.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
    }
}
