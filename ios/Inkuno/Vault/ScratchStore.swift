import Foundation
import InkunoCore
import InkunoMarkdown

/// Scratch notes: raw thoughts kept apart from the notes. Mirrors the desktop (`platform/scratch.rs`): named by
/// the moment they were made (`scratchName`), listed newest first, titled by their first line (`scratchTitle`), a
/// blank one is dropped when it is left, and a trashed one goes to `.inkuno/trash` inside the folder (the layout of
/// a vault, `FolderLayout`), never destroyed.
/// A note is written to the vault only when the person keeps it there (not in v1).
///
/// The folder follows the open vault (`folder(forVault:)`): `<vault>/.inkuno/scratch/` (hidden from the tree and
/// the search, which skip dot-names), or `Application Support/Scratch` when no vault is open. The vault URL is the
/// one `VaultStore` holds under its security scope; this never starts its own access.
///
/// The folder is always passed in, so the tests use a temporary one.
enum ScratchStore {
    /// The scratch folder for the open vault: `<vault>/.inkuno/scratch`, or with no vault the app's
    /// `Application Support/Scratch`. Pure: nothing is created here (callers create it on write).
    ///
    /// ponytail: no automatic move. Notes left in `Application Support/Scratch` by an earlier build are listed only
    /// when no vault is open; with a vault open they stay where they are, out of sight, until moved by hand.
    static func folder(forVault vault: URL?) -> URL {
        if let vault {
            return vault.appendingPathComponent(".inkuno/scratch", isDirectory: true)
        }
        let support = (try? FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
        )) ?? FileManager.default.temporaryDirectory
        return support.appendingPathComponent("Scratch", isDirectory: true)
    }

    /// Whether `url` is a scratch note of `folder`.
    static func holds(_ url: URL, in folder: URL) -> Bool {
        url.deletingLastPathComponent().standardizedFileURL == folder.standardizedFileURL
    }

    /// A new scratch note, created empty, named after `now`. Taken names get a number (`stem 2`), so
    /// nothing is overwritten. The folder and its missing parents (`.inkuno/`) are created first.
    static func create(in folder: URL, now: Date = .now, calendar: Calendar = .current) throws -> URL {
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
    static func list(in folder: URL) -> [URL] {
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
    static func cleanBlank(in folder: URL) {
        for url in list(in: folder) {
            discardIfBlank(url)
        }
    }

    /// Moves a scratch note into `folder/.inkuno/trash` under its name, numbered when taken (core `trashName`).
    /// Returns the new URL.
    @discardableResult
    static func trash(_ url: URL, in folder: URL) throws -> URL {
        try FolderLayout.migrate(folder, scratch: true)
        try FolderLayout.makeTrash(in: folder)
        let bin = folder.appendingPathComponent(scratchTrashFolder(), isDirectory: true)
        let taken = (try? FileManager.default.contentsOfDirectory(atPath: bin.path)) ?? []
        let free = bin.appendingPathComponent(trashName(name: url.lastPathComponent, taken: taken))
        try FileManager.default.moveItem(at: url, to: free)
        return free
    }
}
