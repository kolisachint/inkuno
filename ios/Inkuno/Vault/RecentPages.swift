import Foundation
import InkunoMarkdown

/// The HTML pages of the vault opened in the app, newest first, kept per vault so Home's Recent list can show
/// them beside the notes. A page is kept by its vault-relative path with the time it was last opened; a page
/// outside the vault is not kept. The list holds at most `limit` pages.
struct RecentPages {
    /// One opened page: where it is in the vault and when it was last opened.
    struct Visit: Equatable, Sendable {
        let path: String
        let opened: Date
    }

    /// The most pages the list keeps.
    static let limit = 20

    let defaults: UserDefaults
    /// The key of this vault's list: the vault's path keeps two vaults apart.
    let key: String

    init(vault: URL, defaults: UserDefaults = .standard) {
        self.defaults = defaults
        key = "inkuno.recentPages." + VaultStore.canonicalPath(vault)
    }

    /// The pages opened, newest first.
    func visits() -> [Visit] {
        guard let stored = defaults.array(forKey: key) as? [[String: Any]] else { return [] }
        return stored.compactMap { entry in
            guard let path = entry["path"] as? String, let time = entry["opened"] as? Double else { return nil }
            return Visit(path: path, opened: Date(timeIntervalSince1970: time))
        }
    }

    /// Puts the page at `path` at the head of the list, opened at `now`.
    func record(_ path: String, now: Date = .now) {
        let kept = Self.adding(path, at: now, to: visits())
        defaults.set(kept.map { ["path": $0.path, "opened": $0.opened.timeIntervalSince1970] }, forKey: key)
    }

    /// `visits` with the page at `path` moved (or added) to the head, opened at `now`, cut to `limit`.
    static func adding(_ path: String, at now: Date, to visits: [Visit]) -> [Visit] {
        let rest = visits.filter { $0.path != path }
        return Array(([Visit(path: path, opened: now)] + rest).prefix(limit))
    }

    /// Records the page at `url` in the vault's list, when it is an HTML page of the vault.
    @MainActor
    static func record(_ url: URL, in vault: VaultStore) {
        guard let root = vault.vaultURL,
              ["html", "htm"].contains(url.pathExtension.lowercased()),
              let path = vault.relativePath(of: url)
        else { return }
        RecentPages(vault: root).record(path)
    }
}
