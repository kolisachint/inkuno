import Foundation
import InkunoCore

/// Scratch notes: raw thoughts kept outside the vault, in `Application Support/Scratch` of the app
/// container. Mirrors the desktop (`platform/scratch.rs`): named by the moment they were made
/// (`scratchName`), listed newest first, titled by their first line (`scratchTitle`), a blank one is
/// dropped when it is left, and a trashed one goes to `.inkuno/trash` inside the folder (the layout of a vault,
/// `FolderLayout`), never destroyed.
/// A note is written to the vault only when the person keeps it there (not in v1).
///
/// The folder is a parameter so the tests use a temporary one. The app uses `ScratchStore.directory`.
enum ScratchStore {
    /// The scratch folder of the app: `Application Support/Scratch`, created on first use.
    static var directory: URL {
        let support = (try? FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
        )) ?? FileManager.default.temporaryDirectory
        return support.appendingPathComponent("Scratch", isDirectory: true)
    }

    /// Whether `url` is a scratch note of `folder`.
    static func holds(_ url: URL, in folder: URL = directory) -> Bool {
        url.deletingLastPathComponent().standardizedFileURL == folder.standardizedFileURL
    }

    /// A new scratch note, created empty, named after `now`. Taken names get a number (`stem 2`), so
    /// nothing is overwritten.
    static func create(in folder: URL = directory, now: Date = .now, calendar: Calendar = .current) throws -> URL {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let stem = scratchName(
            today: CoreDates.ymd(now, calendar: calendar),
            now: CoreDates.hms(now, calendar: calendar)
        )
        let taken = (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []
        let url = folder.appendingPathComponent(freeFileName(name: stem + ".md", isDir: false, taken: taken))
        try Data().write(to: url, options: .withoutOverwriting)
        return url
    }

    /// The scratch notes of `folder`, newest first: its visible `.md` files (core `scratchNoteNames`).
    static func list(in folder: URL = directory) -> [URL] {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []
        return scratchNoteNames(names: names).map { folder.appendingPathComponent($0) }
    }

    /// The title of a scratch note: its first non-blank line (`scratchTitle`), or "New note" when blank or
    /// unreadable.
    static func title(of url: URL) -> String {
        let text = (try? String(contentsOf: url, encoding: .utf8)) ?? ""
        return scratchTitle(text: text)
    }

    /// Removes the scratch note when its text is blank. Returns whether it was removed. Anything written
    /// is kept: only a blank file goes.
    @discardableResult
    static func discardIfBlank(_ url: URL) -> Bool {
        guard let text = try? String(contentsOf: url, encoding: .utf8), scratchIsBlank(text: text) else {
            return false
        }
        return (try? FileManager.default.removeItem(at: url)) != nil
    }

    /// Removes the blank scratch notes left by a crash before they were left (`clean_blank`).
    static func cleanBlank(in folder: URL = directory) {
        for url in list(in: folder) {
            discardIfBlank(url)
        }
    }

    /// Moves a scratch note into `folder/.inkuno/trash` under its name, numbered when taken (core `trashName`).
    /// Returns the new URL.
    @discardableResult
    static func trash(_ url: URL, in folder: URL = directory) throws -> URL {
        try FolderLayout.migrate(folder, scratch: true)
        try FolderLayout.makeTrash(in: folder)
        let bin = folder.appendingPathComponent(scratchTrashFolder(), isDirectory: true)
        let taken = (try? FileManager.default.contentsOfDirectory(atPath: bin.path)) ?? []
        let free = bin.appendingPathComponent(trashName(name: url.lastPathComponent, taken: taken))
        try FileManager.default.moveItem(at: url, to: free)
        return free
    }
}
