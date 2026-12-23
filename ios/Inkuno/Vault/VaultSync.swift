import Foundation
import InkunoCore

/// Conflict copies: the file Dropbox (`Plan (iPhone's conflicted copy).md`), Syncthing or Inkuno itself
/// leaves beside a note changed on two devices at once. The core decides what each one becomes
/// (`settleConflictCopy`, the Mac's rules too); this side reads, writes and trashes the files. Nothing is
/// lost: a copy goes to the Trash only once its text is in the note, merged or waiting as pending changes,
/// and a merge keeps the note's old text in its Versions.
extension VaultStore {
    /// The author of the changes a settle leaves to review, and of the version it saves.
    static let syncConflictAuthor = "Sync conflict"

    /// What settling one copy did.
    enum SettleOutcome: Equatable {
        /// The note held the copy's text already.
        case same
        /// The note now holds both versions.
        case merged
        /// The copy's differences wait on the note as this many pending changes.
        case review(Int)
    }

    struct SettledCopyReport: Equatable {
        let note: URL
        let outcome: SettleOutcome
    }

    /// Settles every conflict copy in the vault (walked off the main thread). Copies not downloaded yet, or
    /// that cannot be settled (pending changes already waiting), are left for later.
    @discardableResult
    func settleConflictCopies() async -> [SettledCopyReport] {
        guard let walk = try? await walkInBackground() else { return [] }
        return walk.notes
            .filter { !$0.notDownloaded && $0.isConflictCopy }
            .compactMap { try? settleConflictCopy(at: $0.url) }
    }

    /// Settles the conflict copy at `copy`: nil when it is no copy, its note is gone, or both files stay.
    func settleConflictCopy(at copy: URL, now: Date = .now) throws -> SettledCopyReport? {
        guard let note = VaultEntry.conflictTarget(ofConflictCopy: copy), note != copy,
              FileManager.default.fileExists(atPath: note.path) else { return nil }
        let ours = try readNote(at: note)
        let theirs = try readNote(at: copy)
        let lists = !pendingEntries(for: note).isEmpty || !pendingEntries(for: copy).isEmpty
        // Another device wrote in the note too: it is not this one's to take away when it is left (`dropLeftover`).
        settleNote(at: note)
        let outcome: SettleOutcome
        switch InkunoCore.settleConflictCopy(
            note: ours, copy: theirs, lists: lists, author: Self.syncConflictAuthor,
            unixMillis: UInt64(max(0, now.timeIntervalSince1970 * 1000))
        ) {
        case .keep:
            return nil
        case .same:
            outcome = .same
        case .merged(let text):
            try saveRevision(of: note, text: ours, kind: .auto, memo: "Before merging a sync conflict")
            try writeNote(text, to: note)
            outcome = .merged
        case .review(let entries):
            try writePendingEntries(entries, for: note)
            outcome = .review(entries.count)
        }
        try trashItem(at: copy)
        return SettledCopyReport(note: note, outcome: outcome)
    }

    /// The line the app shows once copies are settled, nil when none was.
    static func settledNotice(_ settled: [SettledCopyReport]) -> String? {
        guard let first = settled.first else { return nil }
        guard settled.count == 1 else {
            return "\(settled.count) sync conflicts settled: merged, or waiting as changes to review"
        }
        let title = entryTitle(fileName: first.note.lastPathComponent, isFolder: false)
        switch first.outcome {
        case .same: return "A sync conflict copy of “\(title)” held nothing new: moved to Trash"
        case .merged: return "Both versions of a sync conflict merged into “\(title)”"
        case .review(let count):
            return "“\(title)” changed on two devices: \(count) \(count == 1 ? "change" : "changes") to review"
        }
    }
}
