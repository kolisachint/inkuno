import Foundation
import InkunoCore
import Observation
import SwiftUI

/// The three places of the tab bar that keep a stack of their own (prototype v6.2 `TABS`). Search is the bar's fourth
/// button, but it opens the palette, so it is no place.
enum AppTab: String, CaseIterable, Hashable {
    case home, notes, tasks
}

/// The navigation stack of each tab: switching to Tasks and back to Notes returns to the same folder.
struct TabStacks: Equatable {
    private var stacks: [AppTab: [Route]] = [:]

    subscript(tab: AppTab) -> [Route] {
        get { stacks[tab] ?? [] }
        set { stacks[tab] = newValue }
    }
}

/// A URL after the item at `from` became `to`: the item itself, or anything inside it, rebased onto `to`.
/// Compared by path components, so `/a/foo` never matches `/a/foobar`. Two spellings are tried: the standardized
/// path (a case-only rename keeps its components there) and the canonical path (`VaultStore.canonicalPath`,
/// symlinks resolved, so a vault named through a link still matches).
enum PathRebase {
    /// `url` rebased from `from` onto `to`, or nil when `url` is neither `from` nor inside it.
    static func rebased(_ url: URL, from: URL, to: URL) -> URL? {
        rebased(url, from: from, to: to, components: standardizedComponents)
            ?? rebased(url, from: from, to: to, components: canonicalComponents)
    }

    /// Whether `url` is `base` itself or inside it.
    static func isAtOrUnder(_ url: URL, _ base: URL) -> Bool {
        isAtOrUnder(url, base, components: standardizedComponents) || isAtOrUnder(url, base, components: canonicalComponents)
    }

    private static func rebased(_ url: URL, from: URL, to: URL, components: (URL) -> [String]) -> URL? {
        let base = components(from)
        guard base != components(to) else { return nil }
        let own = components(url)
        guard own.count >= base.count, Array(own.prefix(base.count)) == base else { return nil }
        var result = to.standardizedFileURL
        for part in own.dropFirst(base.count) {
            result = result.appendingPathComponent(part)
        }
        return result
    }

    private static func isAtOrUnder(_ url: URL, _ base: URL, components: (URL) -> [String]) -> Bool {
        let base = components(base)
        let own = components(url)
        return own.count >= base.count && Array(own.prefix(base.count)) == base
    }

    private static func standardizedComponents(_ url: URL) -> [String] {
        url.standardizedFileURL.pathComponents.filter { $0 != "/" }
    }

    private static func canonicalComponents(_ url: URL) -> [String] {
        VaultStore.canonicalPath(url).split(separator: "/").map(String.init)
    }
}

extension Notification.Name {
    /// Posted when an item (a note or a folder) went to the Trash. The object is the item's URL before the move.
    static let inkunoItemTrashed = Notification.Name("inkunoItemTrashed")
}

/// The notes opened lately, most recent first, each once, at most `limit` (prototype v6.2 `noteOpened`). Home is not
/// in the list: the open-notes overlay always shows it first.
struct OpenNotes: Equatable {
    static let limit = 12

    private(set) var urls: [URL] = []

    var count: Int { urls.count }

    /// `url` was opened: it moves to the front, and the oldest falls off past `limit`.
    mutating func opened(_ url: URL) {
        let url = Self.key(url)
        urls.removeAll { $0 == url }
        urls.insert(url, at: 0)
        if urls.count > Self.limit {
            urls.removeLast(urls.count - Self.limit)
        }
    }

    /// `url` leaves the list (its card's ×, or the note went to the Trash).
    mutating func close(_ url: URL) {
        let url = Self.key(url)
        urls.removeAll { $0 == url }
    }

    /// The item at `old` is now at `new` (a note renamed or moved, a folder renamed or moved): every note at or
    /// under it is rebased onto `new`, keeping its place in the list.
    mutating func renamed(from old: URL, to new: URL) {
        guard Self.key(old) != Self.key(new) else { return }
        var seen: Set<URL> = []
        urls = urls.compactMap { url in
            let rebased = PathRebase.rebased(url, from: old, to: new) ?? url
            guard seen.insert(rebased).inserted else { return nil }
            return rebased
        }
    }

    /// Every note at or under `url` leaves the list (a folder went to the Trash).
    mutating func closeUnder(_ url: URL) {
        urls.removeAll { PathRebase.isAtOrUnder($0, url) }
    }

    /// Whether `url` is in the list.
    func contains(_ url: URL) -> Bool {
        urls.contains(Self.key(url))
    }

    /// The note that follows `url` in the list (`older`) or comes before it, for a swipe along the note bar. Nil at
    /// either end, or when `url` is not in the list.
    func neighbour(of url: URL, older: Bool) -> URL? {
        guard let index = urls.firstIndex(of: Self.key(url)) else { return nil }
        let next = older ? index + 1 : index - 1
        return urls.indices.contains(next) ? urls[next] : nil
    }

    /// Replaces the list with `urls` (a navigation remembered across a relaunch), capped at `limit`, each
    /// note once, most recent first as given.
    mutating func restore(_ urls: [URL]) {
        var seen: Set<URL> = []
        self.urls = urls.compactMap { url in
            let url = Self.key(url)
            return seen.insert(url).inserted ? url : nil
        }
        if self.urls.count > Self.limit {
            self.urls.removeLast(self.urls.count - Self.limit)
        }
    }

    /// One spelling per file, so the same note opened from two places is listed once.
    private static func key(_ url: URL) -> URL {
        url.standardizedFileURL
    }
}

/// The folders of a path menu (prototype v6.2 `locMenu`): from the top of the vault down to a folder.
enum FolderPath {
    /// The folders from the vault root (left out) down to `folder` (included), each spelled as a folder URL under
    /// `root`. Empty for the root itself and for a folder outside the vault.
    static func chain(to folder: URL, root: URL) -> [URL] {
        let rootPath = VaultStore.canonicalPath(root)
        let path = VaultStore.canonicalPath(folder)
        guard path.hasPrefix(rootPath + "/") else { return [] }
        let parts = path.dropFirst(rootPath.count + 1).split(separator: "/").map(String.init)
        var url = root
        return parts.map { part in
            url = url.appendingPathComponent(part, isDirectory: true)
            return url
        }
    }
}

/// Where a note sits, as the note bar names it (prototype v6.2 `locOfId`): the daily note reads "Daily", a scratch note
/// "Scratch", any other note its folder's name, or "Notes" at the top of the vault.
enum NoteLocation: Equatable {
    case daily
    case scratch
    /// A folder of the vault, or nil for its root.
    case folder(URL?)

    /// Where the note at `note` sits, in the vault at `root` whose scratch notes are in `scratchFolder`.
    static func of(_ note: URL, root: URL?, scratchFolder: URL) -> NoteLocation {
        if ScratchStore.holds(note, in: scratchFolder) {
            return .scratch
        }
        guard let root else { return .folder(nil) }
        let parent = note.deletingLastPathComponent()
        let (top, folder) = (VaultStore.canonicalPath(root), VaultStore.canonicalPath(parent))
        if folder == top || folder.hasPrefix(top + "/") {
            let path = String((folder + "/" + note.lastPathComponent).dropFirst(top.count + 1))
            if dailyNoteDay(path: path) != nil { return .daily }
        }
        return .folder(folder == top ? nil : parent)
    }

    /// What the note bar shows.
    var label: String {
        switch self {
        case .daily: return "Daily"
        case .scratch: return "Scratch"
        case .folder(let url): return url?.lastPathComponent ?? "Notes"
        }
    }
}

/// The app's places: which tab is on screen, the stack of each tab, the open notes, and the requests the tab bar and
/// the open-notes overlay send to the root view (search, a scroll to the top). One per app, in the environment.
@Observable
@MainActor
final class Navigator {
    /// The tab on screen.
    var tab: AppTab = .home
    /// The stack of each tab.
    var stacks = TabStacks()
    /// The notes opened lately, for the open-notes button and overlay.
    var openNotes = OpenNotes()
    /// The open-notes overlay is up.
    var showOpenNotes = false
    /// Set by the Search button of the tab bar: the root view opens the palette with its field focused.
    private(set) var searchRequest = 0
    /// Set when the tab on screen is tapped while it shows its first page: that page scrolls to its top.
    private(set) var topRequest: TopRequest?
    /// The notes renamed on save to follow their title, by the URL their route still holds. The route is kept, so the
    /// open editor keeps its caret and undo; the palette and the open-notes overlay act on the new URL.
    private(set) var renamed: [URL: URL] = [:]
    /// The note a swipe along the note bar moved to: its opening does not move it to the front of the open notes, so
    /// the next swipe goes on in the same order.
    private var swipedTo: URL?

    /// A scroll to the top of a tab's first page. The id tells two taps apart.
    struct TopRequest: Equatable {
        let tab: AppTab
        let id = UUID()
    }

    /// The stack of the tab on screen.
    var path: [Route] {
        get { stacks[tab] }
        set { stacks[tab] = newValue }
    }

    /// The note on top of the tab on screen, if any, by where it is now.
    var currentNote: URL? {
        switch path.last {
        case .note(let url), .linked(let url, _): return renamed[url] ?? url
        default: return nil
        }
    }

    /// A tap on a tab: another tab shows with the stack it had; the tab on screen goes back to its first page, or
    /// scrolls that page to its top when it is there already.
    func select(_ tab: AppTab) {
        if tab == self.tab {
            if stacks[tab].isEmpty {
                topRequest = TopRequest(tab: tab)
            } else {
                stacks[tab] = []
            }
        } else {
            // A note renamed since its route was pushed is followed to its new file, so the tab comes back on it.
            stacks[tab] = Self.reachable(stacks[tab].map { $0.following(renamed) })
            self.tab = tab
        }
    }

    /// The Search button of the tab bar.
    func requestSearch() {
        searchRequest += 1
    }

    /// Pushes `route` on the tab on screen.
    func push(_ route: Route) {
        stacks[tab].append(route)
    }

    /// Shows `folder` (nil: the top of the vault) in the Notes tab, with the folders above it under Back.
    func showFolder(_ folder: URL?, root: URL) {
        stacks[.notes] = (folder.map { FolderPath.chain(to: $0, root: root) } ?? []).map(Route.tree)
        tab = .notes
    }

    /// Goes to the note at `url` (prototype v6.2 `tabGo`): it takes the place of the note on top, with no slide, or is
    /// pushed over the page on top.
    func goToNote(_ url: URL) {
        switch path.last {
        case .note, .linked:
            withoutAnimation {
                stacks[tab][stacks[tab].count - 1] = .note(url)
            }
        default:
            push(.note(url))
        }
    }

    /// A swipe along the note bar: the next older (or newer) open note takes the place of the one on top, with no
    /// slide, without changing the order of the open notes. False when there is none that way.
    func swipeNote(from url: URL, older: Bool) -> Bool {
        let current = renamed[url] ?? url
        guard let next = openNotes.neighbour(of: current, older: older),
              FileManager.default.fileExists(atPath: next.path) else { return false }
        swipedTo = next.standardizedFileURL
        goToNote(next)
        return true
    }

    /// Goes Home, at the first page of its stack.
    func goHome() {
        stacks[.home] = []
        tab = .home
    }

    /// A note view opened the note at `url`: it moves to the front of the open notes, unless a swipe along the note
    /// bar brought it.
    func noteOpened(_ url: URL) {
        forgetFormerNote(at: url, pages: 1)
        if swipedTo == url.standardizedFileURL {
            swipedTo = nil
            return
        }
        openNotes.opened(url)
    }

    /// The note at `url` leaves the open notes.
    func closeOpenNote(_ url: URL) {
        openNotes.close(url)
    }

    /// The item at `url` went to the Trash: every open note at or under it leaves the list, and no route still
    /// follows a name under it. The stacks keep their routes, which `reachable` trims on the next tab switch.
    func itemTrashed(_ url: URL) {
        openNotes.closeUnder(url)
        renamed = renamed.filter { !PathRebase.isAtOrUnder($0.key, url) && !PathRebase.isAtOrUnder($0.value, url) }
    }

    /// The item at `old` is now at `new` (a note renamed or moved, a folder renamed or moved): the open notes and
    /// the palette follow it, every child rebased onto `new`.
    func noteRenamed(from old: URL, to new: URL) {
        forgetFormerNote(at: new, pages: 0)
        // Every URL a route may hold for the item now leads to its new place, so a chain of renames ends at the
        // newest name, and a note inside a renamed folder follows the folder.
        for (key, value) in renamed where PathRebase.isAtOrUnder(value, old) {
            renamed[key] = PathRebase.rebased(value, from: old, to: new) ?? value
        }
        var candidates = openNotes.urls
        candidates += renamed.keys
        candidates += renamed.values
        for tab in AppTab.allCases {
            for route in stacks[tab] {
                if let url = route.fileURL { candidates.append(url) }
            }
        }
        for candidate in candidates {
            guard PathRebase.isAtOrUnder(candidate, old) else { continue }
            let current = renamed[candidate] ?? candidate
            renamed[candidate] = PathRebase.rebased(current, from: old, to: new) ?? current
        }
        if renamed[old] == nil { renamed[old] = new }
        openNotes.renamed(from: old, to: new)
    }

    /// The navigation as it should be remembered across a relaunch: the tab on screen, each tab's stack with
    /// every rename followed to the file's new name, and the open notes. `NavigatorPersistence` keeps it.
    func remembered() -> (tab: AppTab, stacks: [AppTab: [Route]], openNotes: [URL]) {
        var stacks: [AppTab: [Route]] = [:]
        for tab in AppTab.allCases {
            stacks[tab] = self.stacks[tab].map { $0.following(renamed) }
        }
        return (tab, stacks, openNotes.urls)
    }

    /// Replaces the tab, stacks and open notes with a remembered navigation (`remembered()`), already trimmed
    /// to files that still exist. The transient requests (search, scroll-to-top, the overlay) stay as they are.
    func restoreRemembered(tab: AppTab, stacks: [AppTab: [Route]], openNotes: [URL]) {
        self.tab = tab
        var restored = TabStacks()
        for tab in AppTab.allCases {
            restored[tab] = stacks[tab] ?? []
        }
        self.stacks = restored
        self.openNotes.restore(openNotes)
        renamed = [:]
        swipedTo = nil
        showOpenNotes = false
    }

    /// Another vault: every stack and the open notes start over.
    func reset() {
        tab = .home
        stacks = TabStacks()
        openNotes = OpenNotes()
        renamed = [:]
        swipedTo = nil
        showOpenNotes = false
    }

    /// A note is at `url` now where another one was before its rename: `url` means the new one, and no longer leads to
    /// the other's new name. Unless pages other than its own (`pages`) still go by that URL.
    private func forgetFormerNote(at url: URL, pages: Int) {
        guard renamed[url] != nil else { return }
        let going = AppTab.allCases.reduce(0) { $0 + stacks[$1].filter { $0.fileURL == url }.count }
        if going <= pages { renamed[url] = nil }
    }

    /// Whether a stack still holds the note at `url`, by the URL its route has or the one it was renamed to: another
    /// page covers it, and Back returns to it.
    func holds(_ url: URL) -> Bool {
        let path = VaultStore.canonicalPath(url)
        return AppTab.allCases.contains { tab in
            stacks[tab].contains { route in
                [route, route.following(renamed)].contains { $0.fileURL.map(VaultStore.canonicalPath) == path }
            }
        }
    }

    /// Runs `change` with no animation, so the navigation stack applies it at once.
    private func withoutAnimation(_ change: () -> Void) {
        var transaction = Transaction()
        transaction.disablesAnimations = true
        withTransaction(transaction, change)
    }

    /// The routes of a stack up to the first one whose file is gone (a blank new note dropped on leave, a note moved
    /// to the Trash from another tab): a tab comes back on a page that still exists.
    static func reachable(_ routes: [Route]) -> [Route] {
        var kept: [Route] = []
        for route in routes {
            guard let url = route.fileURL else {
                kept.append(route)
                continue
            }
            guard FileManager.default.fileExists(atPath: url.path) else { break }
            kept.append(route)
        }
        return kept
    }
}

extension Route {
    /// The route with its file moved to the URL `renamed` gives it (`Navigator.renamed`); other routes unchanged.
    func following(_ renamed: [URL: URL]) -> Route {
        switch self {
        case .tree(let url): return .tree(renamed[url] ?? url)
        case .note(let url): return .note(renamed[url] ?? url)
        case .image(let url): return .image(renamed[url] ?? url)
        case .linked(let url, let line): return .linked(renamed[url] ?? url, line: line)
        case .page(let url): return .page(renamed[url] ?? url)
        case .conflict(let url): return .conflict(renamed[url] ?? url)
        case .tasks, .settings, .trash: return self
        }
    }

    /// The file or folder the route shows, if any.
    var fileURL: URL? {
        switch self {
        case .tree(let url), .note(let url), .image(let url), .page(let url), .conflict(let url): return url
        case .linked(let url, _): return url
        case .tasks, .settings, .trash: return nil
        }
    }
}
