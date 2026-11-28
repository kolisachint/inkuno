import SwiftUI
import InkunoCore

/// The sync-conflict sheet (v4-ios row 8): two versions of one note.
///
/// The desktop writes a conflict copy next to the note (`Name (conflict DATE).md`) when both sides
/// changed the same lines, so a clean merge is impossible. The tree shows that copy with a warning
/// dot; this sheet compares the two versions and keeps one or both.
///
/// The sheet appears only when `merge_onto` (`InkunoCore.mergeOnto`) returns nil for the two texts.
/// Otherwise the caller applies the clean merge silently and never shows this sheet.
struct ConflictSheet: View {
    @Environment(VaultStore.self) private var vault
    @Environment(\.dismiss) private var dismiss

    /// The conflict copy (`Name (conflict DATE).md`): the Mac's version.
    let conflictURL: URL
    /// The navigation stack, to open the note once the choice is applied.
    @Binding var path: [Route]
    /// The notice the stack shows over its screens (Undo restores the copy and the text).
    @Binding var notice: InkNotice?

    /// Merge both, keep the iPhone's lines, or keep the Mac's lines.
    @State private var choice: ConflictChoice = .both
    @State private var ours = ""
    @State private var theirs = ""
    @State private var loaded = false
    @State private var error: String?
    /// Set once a clean merge applied silently: the sheet shows a spinner while it closes.
    @State private var mergedCleanly = false

    /// The note the copy belongs to (the copy's name without the conflict marker).
    private var targetURL: URL? {
        ConflictMerge.target(ofConflictCopy: conflictURL)
    }

    var body: some View {
        Group {
            if mergedCleanly {
                ProgressView()
            } else if !loaded {
                ProgressView()
                    .task { load() }
            } else if let error {
                Text(error)
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.red)
                    .padding()
            } else {
                conflictBody
            }
        }
        .background(InkColor.ground)
        .navigationTitle("Sync conflict")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Not now") { dismiss() }
            }
        }
    }

    private var targetName: String {
        targetURL?.deletingPathExtension().lastPathComponent ?? conflictURL.lastPathComponent
    }

    private var conflictBody: some View {
        List {
            Section {
                Text("Two versions of \(targetName)")
                    .font(InkType.heading(2))
                    .foregroundStyle(InkColor.ink)
                Text("Both devices changed the same lines, so the sync kept both files. Changed lines are marked.")
                    .font(InkType.body)
                    .foregroundStyle(InkColor.soft)
            }
            Section("This iPhone") {
                ConflictLines(text: ours, other: theirs)
            }
            Section("Mac") {
                ConflictLines(text: theirs, other: ours)
            }
            Section("Result") {
                Picker("Result", selection: $choice) {
                    ForEach(ConflictChoice.allCases) { option in
                        Text(option.title).tag(option)
                    }
                }
                .pickerStyle(.segmented)
                Text("Result in \(targetName)")
                    .font(InkType.sectionHeader)
                    .foregroundStyle(InkColor.soft)
                ConflictResultPreview(ours: ours, theirs: theirs, choice: choice)
                Text(choice.explanation)
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.soft)
            }
            Section {
                Button(choice.actionTitle) { apply() }
                    .font(InkType.rowTitle)
            }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
    }

    /// Reads both texts. When a saved version gives a base and the core merges cleanly onto it, the
    /// merge applies silently (a version is saved, the copy goes to the trash) and the sheet closes.
    /// Reads the note's text, tolerating only a really missing note (which reads as empty).
    private func missingNoteTolerating(_ read: () throws -> String) throws -> String {
        do {
            return try read()
        } catch {
            guard ConflictMerge.isMissingNote(error) else { throw error }
            return ""
        }
    }

    private func load() {
        guard let target = targetURL else {
            error = "This conflict copy names no note."
            return
        }
        do {
            // The iPhone's text is the note; the Mac's is the copy. Only a really missing note reads as
            // empty: a placeholder still in iCloud or any other failure shows an error and writes nothing.
            ours = try missingNoteTolerating { try vault.readNote(at: target) }
            theirs = try vault.readNote(at: conflictURL)
            if let base = try? cleanMergeBase(for: target),
               let edits = InkunoCore.mergeOnto(base: base, ours: ours, theirs: theirs) {
                applyCleanMerge(edits: edits, target: target, priorText: ours)
                return
            }
            loaded = true
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// The base a clean merge works from: the note's latest saved version. Nil when there is none.
    private func cleanMergeBase(for target: URL) throws -> String? {
        let headers = try vault.revisionHeaders(for: target).compactMap { try? $0.get() }
        guard let latest = headers.map(\.number).max() else { return nil }
        return try vault.readRevisionText(number: latest, for: target)
    }

    private func applyCleanMerge(edits: [MergeEdit], target: URL, priorText: String) {
        do {
            let merged = ConflictMerge.apply(edits: edits, to: ours)
            try vault.saveVersion(of: target)
            try vault.writeNote(merged, to: target)
            let trashed = try vault.trashItem(at: conflictURL)
            mergedCleanly = true
            dismiss()
            path.append(.note(target))
            notice = InkNotice("Merged both versions", duration: 4, actionTitle: "Undo") {
                try? vault.writeNote(priorText, to: target)
                try? vault.restoreFromTrash(at: trashed)
            }
        } catch {
            // A failed silent merge falls back to the sheet, so nothing is lost.
            loaded = true
            self.error = error.localizedDescription
        }
    }

    /// Writes the choice over the note, keeps a version first, moves the copy to the trash, opens
    /// the note, and offers Undo (which restores the text and the copy).
    private func apply() {
        guard let target = targetURL else { return }
        let priorText = ours
        let result = ConflictMerge.result(ours: ours, theirs: theirs, choice: choice)
        do {
            try vault.saveVersion(of: target)
            let targetExists = FileManager.default.fileExists(atPath: target.path)
            if result != priorText, targetExists {
                try vault.writeNote(result, to: target)
            } else if !targetExists {
                _ = try vault.createNote(at: target, text: result)
            }
            let trashed = try vault.trashItem(at: conflictURL)
            dismiss()
            path.append(.note(target))
            notice = InkNotice(choice.appliedMessage, duration: 4, actionTitle: "Undo") {
                do {
                    try vault.writeNote(priorText, to: target)
                    try vault.restoreFromTrash(at: trashed)
                } catch {
                    notice = InkNotice(error.localizedDescription)
                }
            }
        } catch {
            notice = InkNotice(error.localizedDescription)
        }
    }
}

/// Merge both, keep the iPhone's lines, or keep the Mac's lines.
enum ConflictChoice: CaseIterable, Identifiable {
    case both
    case iphone
    case mac

    var id: Self { self }

    var title: String {
        switch self {
        case .both: return "Merge both"
        case .iphone: return "Keep iPhone"
        case .mac: return "Keep Mac"
        }
    }

    var actionTitle: String { title }

    var explanation: String {
        switch self {
        case .both: return "Lines both sides changed appear twice, Mac first. Delete the one you do not want in the note."
        case .iphone: return "The Mac lines are replaced. The Mac text stays in Versions."
        case .mac: return "The iPhone lines are dropped. They stay in Versions."
        }
    }

    var appliedMessage: String {
        switch self {
        case .both: return "Merged. Lines both sides changed appear twice"
        case .iphone: return "Kept the iPhone version"
        case .mac: return "Kept the Mac version"
        }
    }
}

/// One side of the conflict: every line, with the lines the other side changed differently marked.
private struct ConflictLines: View {
    let text: String
    let other: String

    var body: some View {
        let mine = text.components(separatedBy: "\n")
        let theirs = other.components(separatedBy: "\n")
        ForEach(Array(mine.enumerated()), id: \.offset) { index, line in
            Text(line.isEmpty ? " " : line)
                .font(InkType.mono)
                .foregroundStyle(InkColor.ink)
                .frame(maxWidth: .infinity, alignment: .leading)
                .listRowBackground(index < theirs.count && theirs[index] != line ? InkColor.selection : Color.clear)
        }
    }
}

/// The "Result in <note>" preview: what applying the choice writes.
private struct ConflictResultPreview: View {
    let ours: String
    let theirs: String
    let choice: ConflictChoice

    var body: some View {
        let lines = ConflictMerge.result(ours: ours, theirs: theirs, choice: choice).components(separatedBy: "\n")
        ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
            Text(line.isEmpty ? " " : line)
                .font(InkType.mono)
                .foregroundStyle(InkColor.ink)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// The pure conflict logic, without file IO, so tests can reach it.
enum ConflictMerge {
    /// Whether `error` means the note is really gone (its text reads as empty) rather than unreadable:
    /// only a missing file counts as missing. A placeholder still in iCloud, a coordination failure, or
    /// any other error must surface instead, so the sheet writes nothing.
    static func isMissingNote(_ error: Error) -> Bool {
        let issue = error as NSError
        return issue.domain == NSCocoaErrorDomain && issue.code == NSFileReadNoSuchFileError
    }

    /// The note a conflict copy belongs to (see `VaultEntry.conflictTarget(ofConflictCopy:)`).
    static func target(ofConflictCopy url: URL) -> URL? {
        VaultEntry.conflictTarget(ofConflictCopy: url)
    }

    /// Whether `url` names a conflict copy (`Name (conflict DATE).ext`).
    static func isConflictCopy(_ url: URL) -> Bool {
        target(ofConflictCopy: url) != nil
    }

    /// What `choice` writes to the note. Merge both keeps both variants of each clashing line, Mac
    /// (theirs) first, then iPhone (ours); unchanged lines appear once. Lines are compared by index,
    /// as the prototype does; a longer side's extra lines are kept.
    static func result(ours: String, theirs: String, choice: ConflictChoice) -> String {
        switch choice {
        case .iphone: return ours
        case .mac: return theirs
        case .both: return mergeBoth(ours: ours, theirs: theirs)
        }
    }

    /// Both variants of each clashing line, Mac first. Line `i` clashes when both sides have it and
    /// differ; the Mac line then the iPhone line are kept. Anything else is kept once.
    static func mergeBoth(ours: String, theirs: String) -> String {
        let mine = ours.components(separatedBy: "\n")
        let mac = theirs.components(separatedBy: "\n")
        var out: [String] = []
        for index in 0..<max(mine.count, mac.count) {
            switch (index < mac.count, index < mine.count) {
            case (true, true) where mac[index] != mine[index]:
                out.append(mac[index])
                out.append(mine[index])
            case (true, true):
                out.append(mine[index])
            case (true, false):
                out.append(mac[index])
            case (false, true):
                out.append(mine[index])
            case (false, false):
                break
            }
        }
        return out.joined(separator: "\n")
    }

    /// Applies the core's merge edits (UTF-16 ranges in `ours` as it was) from the last to the first,
    /// as the editor does.
    static func apply(edits: [MergeEdit], to ours: String) -> String {
        var units = Array(ours.utf16)
        for edit in edits.reversed() {
            let replacement = Array(edit.replacement.utf16)
            units.replaceSubrange(Int(edit.startUtf16)..<Int(edit.endUtf16), with: replacement)
        }
        return String(decoding: units, as: UTF16.self)
    }
}
