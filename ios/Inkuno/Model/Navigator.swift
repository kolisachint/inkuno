import Foundation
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

    /// The note at `old` is now at `new` (renamed or moved): it keeps its place in the list.
    mutating func renamed(from old: URL, to new: URL) {
        let old = Self.key(old), new = Self.key(new)
        guard old != new, urls.contains(old) else { return }
        urls.removeAll { $0 == new }
        if let index = urls.firstIndex(of: old) {
            urls[index] = new
        }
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
        if VaultStore.canonicalPath(parent) == VaultStore.canonicalPath(root) {
            return isDailyName(note.deletingPathExtension().lastPathComponent) ? .daily : .folder(nil)
        }
        return .folder(parent)
    }

    /// A daily note's name, as the core writes it: `2026-12-18`.
    static func isDailyName(_ stem: String) -> Bool {
        let parts = stem.split(separator: "-", omittingEmptySubsequences: false)
        guard parts.count == 3, parts[0].count == 4, parts[1].count == 2, parts[2].count == 2 else { return false }
        return parts.allSatisfy { $0.allSatisfy(\.isASCII) && $0.allSatisfy(\.isNumber) }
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
    /// What a card of the open-notes list asked for, to be run once a sheet has gone. The overlay goes to its card at
    /// once and no longer sets this; `runQueuedOpen` is kept for the navigator's tests.
    var queuedOpen: QueuedOpen?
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

    /// What a card of the open-notes list opens.
    enum QueuedOpen: Equatable {
        case home
        case note(URL)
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

    /// Runs what a card of the open-notes list asked for, once a sheet has gone.
    func runQueuedOpen() {
        guard let open = queuedOpen else { return }
        queuedOpen = nil
        switch open {
        case .home: goHome()
        case .note(let url): goToNote(url)
        }
    }

    /// A note view opened the note at `url`: it moves to the front of the open notes, unless a swipe along the note
    /// bar brought it.
    func noteOpened(_ url: URL) {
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

    /// The note at `old` is now at `new`: the open notes and the palette follow it.
    func noteRenamed(from old: URL, to new: URL) {
        // Every URL a route may hold for the note now leads to `new`, so a chain of renames ends at the newest name.
        for (key, value) in renamed where value == old {
            renamed[key] = new
        }
        renamed[old] = new
        openNotes.renamed(from: old, to: new)
    }

    /// Another vault: every stack and the open notes start over.
    func reset() {
        tab = .home
        stacks = TabStacks()
        openNotes = OpenNotes()
        renamed = [:]
        swipedTo = nil
        queuedOpen = nil
        showOpenNotes = false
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
    /// The route with its note moved to the URL `renamed` gives it (`Navigator.renamed`); other routes unchanged.
    func following(_ renamed: [URL: URL]) -> Route {
        switch self {
        case .note(let url): return .note(renamed[url] ?? url)
        case .linked(let url, let line): return .linked(renamed[url] ?? url, line: line)
        default: return self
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
