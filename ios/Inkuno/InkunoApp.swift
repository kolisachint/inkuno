import SwiftUI
import UIKit
import InkunoMarkdown

@main
struct InkunoApp: App {
    @State private var vault = VaultStore()
    @AppStorage(AppearanceKey.theme) private var theme: ThemePreference = .system

    init() {
        // Before any render: the core builds its font database once, and the simulator has no
        // readable system fonts, so diagrams would render blank labels without the bundled faces.
        FigureFonts.registerOnce()
        // The math face the Settings chose (or the core's default), before the first note is drawn.
        FontSettings.applyMath()
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(vault)
                .preferredColorScheme(theme.colorScheme)
                // The accent, which reads on the page in Light and Dark: the bar buttons (Settings, Tasks, Back), the
                // switches and the editor's caret and selection take it. `InkColor.tint` is the accent's pale wash,
                // made for a filled row, and drew those buttons and the selection almost the colour of the page.
                .tint(InkColor.accent)
                // Blank scratch notes left by a crash go, as the desktop does at start (`clean_blank`).
                // Keyed on the vault, so a vault chosen later is cleaned too.
                .task(id: vault.vaultURL) { ScratchStore.cleanBlank(in: ScratchStore.folder(forVault: vault.vaultURL)) }
        }
    }
}

/// Everything the navigation stack can push.
enum Route: Hashable {
    case tree(URL)
    case note(URL)
    /// An image of the vault, shown read-only and fitted.
    case image(URL)
    /// A note a link in another note opened: its line is scrolled to once it loads.
    case linked(URL, line: Int?)
    /// An HTML page a link in a note opened: shown in the app's own page view, not another app.
    case page(URL)
    /// The Tasks screen: the open tasks of the vault, filtered by a query.
    case tasks
    case settings
    case trash
}

/// Onboarding until a folder is chosen; then Home as the stack root, with push routes.
struct RootView: View {
    @Environment(VaultStore.self) private var vault
    @Environment(\.scenePhase) private var scenePhase
    @State private var path: [Route] = []
    @State private var showPalette = false
    /// The note the palette was opened from, captured when it opens: the sheet reads this instead of
    /// the live stack, so a sheet built from a stale pass after going back cannot leak note commands.
    @State private var paletteNote: URL?
    /// The panel segment the palette asked for on the note, sent to that note once the palette has closed.
    @State private var panelRequest: PanelRequest?
    @State private var queuedPanel: PanelRequest?
    /// The formatting the palette asked for on the note, sent to that note once the palette has closed.
    @State private var formatRequest: FormatRequest?
    /// The formatting command the palette queued, sent to `formatRequest` once the palette has closed.
    @State private var queuedFormat: FormatRequest?
    /// A screen a palette command opens, pushed once the palette has gone: a push while the sheet is
    /// still dismissing can be dropped by the navigation stack.
    @State private var queuedRoute: Route?
    /// The notice over the stack (Restored, Moved to Trash with Undo, Saved). It outlives the screen that
    /// raised it, so an Undo still shows after the note that was trashed has closed.
    @State private var notice: InkNotice?
    /// The notes renamed on save to follow their title, by the URL their route still holds. The route is kept, so the
    /// open editor keeps its caret and undo; the palette acts on the new URL (`currentNote`).
    @State private var renamed: [URL: URL] = [:]

    /// Opens the palette, remembering the note on top (if any) for its This-note commands.
    /// Read here, in the tap, not when the sheet builds: the build can lag behind the stack.
    private func openPalette() {
        paletteNote = currentNote
        showPalette = true
    }

    /// The note on top of the stack, if any: the palette's This-note commands act on it.
    private var currentNote: URL? {
        switch path.last {
        case .note(let url), .linked(let url, _): return renamed[url] ?? url
        default: return nil
        }
    }

    var body: some View {
        if vault.hasVault {
            NavigationStack(path: $path) {
                HomeView(path: $path, openPalette: openPalette)
                    .navigationDestination(for: Route.self) { route in
                        destination(for: route)
                    }
            }
            .inkNotice($notice)
            // Another device (the Mac, through Dropbox or iCloud) may have changed the vault while the app was away:
            // the lists and the open note read it again on return; on leaving, the open note saves at once.
            .onChange(of: scenePhase) { old, phase in
                switch phase {
                case .active where old != .active:
                    NotificationCenter.default.post(name: .inkunoAppBecameActive, object: nil)
                    NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
                    // Conflict copies a sync left while the app was away are settled (merged, or waiting as
                    // changes to review), as the Mac does.
                    Task {
                        if let line = VaultStore.settledNotice(await vault.settleConflictCopies()) {
                            notice = InkNotice(line, duration: 4)
                        }
                    }
                case .background:
                    let task = UIApplication.shared.beginBackgroundTask(withName: "inkuno.save")
                    NotificationCenter.default.post(name: .inkunoAppWentBackground, object: nil)
                    UIApplication.shared.endBackgroundTask(task)
                default:
                    break
                }
            }
            .onReceive(NotificationCenter.default.publisher(for: .inkunoNoteRenamed)) { note in
                guard let old = note.object as? URL, let new = note.userInfo?["to"] as? URL else { return }
                // A chain of renames keeps the route's first URL as the key.
                let routeURL = renamed.first { $0.value == old }?.key ?? old
                renamed[routeURL] = new
            }
            .sheet(isPresented: $showPalette, onDismiss: sendQueued) {
                PaletteSheet(
                    onOpen: { route in
                        queuedRoute = route
                        showPalette = false
                    },
                    currentNote: paletteNote,
                    onPanelTab: { tab in
                        guard let url = currentNote else { return }
                        queuedPanel = PanelRequest(url: url, tab: tab)
                    },
                    onFormat: { format in
                        guard let url = currentNote else { return }
                        queuedFormat = FormatRequest(url: url, format: format)
                    }
                )
            }
        } else {
            OnboardingView()
        }
    }

    @ViewBuilder
    private func destination(for route: Route) -> some View {
        switch route {
        case .tree(let folder):
            TreeView(folder: folder, path: $path, openPalette: openPalette, notice: $notice)
        case .note(let url):
            NoteView(url: url, panelRequest: $panelRequest, formatRequest: $formatRequest, notice: $notice, openLinked: openLinkedNote, openPage: openLinkedPage)
        case .image(let url):
            ImageFileView(url: url, path: $path, notice: $notice)
        case .linked(let url, let line):
            NoteView(url: url, panelRequest: $panelRequest, formatRequest: $formatRequest, startLine: line, notice: $notice, openLinked: openLinkedNote, openPage: openLinkedPage)
        case .page(let url):
            HTMLPageView(url: url, path: $path, notice: $notice)
        case .tasks:
            TasksView(path: $path)
        case .settings:
            SettingsView()
        case .trash:
            TrashView(notice: $notice) { note in
                showPalette = false
                path.append(.note(note))
            }
        }
    }

    /// A link in a note opened another note: it is pushed, so Back returns to the note the link was tapped in.
    private func openLinkedNote(_ url: URL, _ line: Int?) {
        path.append(.linked(url, line: line))
    }

    /// A link in a note opened an HTML page: it is pushed in the app's page view, so Back returns to the note.
    private func openLinkedPage(_ url: URL) {
        path.append(.page(url))
    }

    /// Runs when the palette has closed: a panel command opens its segment on the note.
    /// What the palette asked for, once it has gone: a screen to push, or a panel tab to show.
    private func sendQueued() {
        if let route = queuedRoute {
            queuedRoute = nil
            path.append(route)
        }
        if let request = queuedPanel {
            queuedPanel = nil
            panelRequest = request
        }
        if let request = queuedFormat {
            queuedFormat = nil
            formatRequest = request
        }
    }
}
