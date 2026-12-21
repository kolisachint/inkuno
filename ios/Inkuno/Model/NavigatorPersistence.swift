import Foundation

/// The navigation remembered across a relaunch, as a cache file holds it: the tab on screen, each tab's
/// stack, and the open notes. Routes are held by what they are safe to rebuild after the app has died: a
/// note, folder, image, page or conflict copy by its vault-relative path (a scratch note by its path in the
/// scratch folder). A note a link opened is remembered as the plain note: the line it scrolled to when it
/// was opened is not worth returning to on a relaunch. The routes that name no file (Tasks, Settings,
/// Trash) are transient and are not kept: a stack holding one ends there, as if the app had been left
/// before pushing it.
struct PersistedNavigation: Codable, Equatable {
    /// The route kind, as `Route` names it.
    enum Kind: String, Codable {
        case tree, note, image, page, conflict
    }

    /// One remembered route: its kind and its file as a `CachedPath`.
    struct Route: Codable, Equatable {
        let kind: Kind
        let file: CachedPath
    }

    /// The tab on screen (`AppTab.rawValue`).
    let tab: String
    /// Each tab's remembered stack, by tab raw value; a tab with no stack is absent.
    let stacks: [String: [Route]]
    /// The open notes, most recent first.
    let openNotes: [CachedPath]
}

/// Keeps `Navigator`'s tab, stacks and open notes in Application Support, one file per vault, so the app
/// reopens where it was left instead of at Home. Saved (debounced by the root view) on every navigation
/// change and at once when the app goes to the background; restored before the first frame. A remembered
/// route whose file is gone ends its stack there (the note was moved or trashed while the app was away),
/// and an open note whose file is gone leaves the list.
@MainActor
enum NavigatorPersistence {
    /// The file kind, in `VaultCacheFiles`.
    static let kind = "navigation"

    /// The navigation file of the vault at `root` in `directory` (Application Support by default).
    static func fileURL(vaultRoot root: URL, directory: URL? = nil) -> URL {
        VaultCacheFiles.fileURL(kind, vaultRoot: root, directory: directory ?? VaultCacheFiles.supportDirectory())
    }

    /// The remembered navigation of `nav` for the vault at `root`. Transient routes are dropped (a stack
    /// ends at the first one); a file outside the vault and its scratch folder is held by its absolute path.
    static func state(of nav: Navigator, vaultRoot root: URL) -> PersistedNavigation {
        let remembered = nav.remembered()
        let scratchFolder = ScratchStore.folder(forVault: root)
        var stacks: [String: [PersistedNavigation.Route]] = [:]
        for tab in AppTab.allCases {
            var kept: [PersistedNavigation.Route] = []
            for route in remembered.stacks[tab] ?? [] {
                guard let persisted = persisted(route, vaultRoot: root, scratchFolder: scratchFolder) else { break }
                kept.append(persisted)
            }
            if !kept.isEmpty {
                stacks[tab.rawValue] = kept
            }
        }
        return PersistedNavigation(
            tab: remembered.tab.rawValue,
            stacks: stacks,
            openNotes: remembered.openNotes.map { CachedPath(url: $0, root: root, scratchFolder: scratchFolder) }
        )
    }

    /// Writes the remembered navigation of `nav` for the vault at `root`. Best effort: a failed write
    /// leaves the previous file, and the next change (or backgrounding) tries again.
    static func save(_ nav: Navigator, vaultRoot root: URL, directory: URL? = nil) {
        try? VaultCacheFiles.save(state(of: nav, vaultRoot: root), to: fileURL(vaultRoot: root, directory: directory))
    }

    /// The remembered navigation of the vault at `root`; nil when there is none, or its format version is
    /// not the current one.
    static func load(vaultRoot root: URL, directory: URL? = nil) -> PersistedNavigation? {
        VaultCacheFiles.load(PersistedNavigation.self, from: fileURL(vaultRoot: root, directory: directory))
    }

    /// Restores the remembered navigation of the vault at `root` into `nav`, dropping what no longer
    /// exists: a stack ends at its first missing file, a missing open note leaves the list. True when a
    /// remembered navigation was restored.
    @discardableResult
    static func restore(into nav: Navigator, vaultRoot root: URL, directory: URL? = nil) -> Bool {
        guard let saved = load(vaultRoot: root, directory: directory) else { return false }
        let scratchFolder = ScratchStore.folder(forVault: root)
        var stacks: [AppTab: [Route]] = [:]
        for tab in AppTab.allCases {
            var kept: [Route] = []
            for persisted in saved.stacks[tab.rawValue] ?? [] {
                guard persisted.file.exists(root: root, scratchFolder: scratchFolder) else { break }
                kept.append(route(persisted, vaultRoot: root, scratchFolder: scratchFolder))
            }
            stacks[tab] = kept
        }
        let openNotes = saved.openNotes
            .map { $0.url(root: root, scratchFolder: scratchFolder) }
            .filter { path in
                // The same cheap existence check as the stacks: FileManager only, no coordinated read.
                FileManager.default.fileExists(atPath: path.path)
                    || FileManager.default.fileExists(atPath: VaultStore.placeholderURL(for: path).path)
            }
        nav.restoreRemembered(
            tab: AppTab(rawValue: saved.tab) ?? .home,
            stacks: stacks,
            openNotes: openNotes
        )
        return true
    }

    /// `route` as it is remembered, or nil when it names no file to remember (Tasks, Settings, Trash). A
    /// linked note is remembered as the plain note it opened: the line is where the link pointed, not where
    /// the note should come back to after a relaunch.
    private static func persisted(
        _ route: Route, vaultRoot root: URL, scratchFolder: URL
    ) -> PersistedNavigation.Route? {
        func file(_ url: URL) -> CachedPath { CachedPath(url: url, root: root, scratchFolder: scratchFolder) }
        switch route {
        case .tree(let url):
            return PersistedNavigation.Route(kind: .tree, file: file(url))
        case .note(let url):
            return PersistedNavigation.Route(kind: .note, file: file(url))
        case .image(let url):
            return PersistedNavigation.Route(kind: .image, file: file(url))
        case .linked(let url, _):
            return PersistedNavigation.Route(kind: .note, file: file(url))
        case .page(let url):
            return PersistedNavigation.Route(kind: .page, file: file(url))
        case .conflict(let url):
            return PersistedNavigation.Route(kind: .conflict, file: file(url))
        case .tasks, .settings, .trash:
            return nil
        }
    }

    /// The route `persisted` names under the vault at `root`.
    private static func route(_ persisted: PersistedNavigation.Route, vaultRoot root: URL, scratchFolder: URL) -> Route {
        let url = persisted.file.url(root: root, scratchFolder: scratchFolder)
        switch persisted.kind {
        case .tree: return .tree(url)
        case .note: return .note(url)
        case .image: return .image(url)
        case .page: return .page(url)
        case .conflict: return .conflict(url)
        }
    }
}
