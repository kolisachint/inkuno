import SwiftUI
import UIKit
import InkunoMarkdown

@main
struct InkunoApp: App {
    @State private var vault = VaultStore()
    /// The tabs, their stacks and the open notes (`Navigator`).
    @State private var navigator = Navigator()
    @AppStorage(AppearanceKey.theme) private var theme: ThemePreference = .system

    init() {
        // Before any render: the core builds its font database once, and the simulator has no
        // readable system fonts, so diagrams would render blank labels without the bundled faces.
        FigureFonts.registerOnce()
        // The math face the Settings chose (or the core's default), before the first note is drawn.
        FontSettings.applyMath()
        // What the lists last showed, before the first frame, seeded from the cache (marked stale, so each
        // tab re-reads in the background instead of waiting on a walk before anything shows). The remembered
        // tab, stacks and open notes are restored here as a best-effort early seed and again by `RootView`
        // on its first appearance: the `@State` instances an `App`'s `init` touches are not the ones the
        // mounted scene publishes, so a restore done only here never reaches the screen.
        if let root = vault.vaultURL {
            NavigatorPersistence.restore(into: navigator, vaultRoot: root)
            ViewCache.shared.seedIfNeeded(in: vault)
        }
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(vault)
                .environment(navigator)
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
    /// A sync-conflict copy of a note, opened from the tree: its sheet merges it or keeps both.
    case conflict(URL)
    /// The Tasks screen: the open tasks of the vault, filtered by a query.
    case tasks
    case settings
    case trash
}

/// Onboarding until a folder is chosen; then the three tabs (Home, Notes, Tasks), each a stack of its own with push
/// routes (prototype v6.2). The tab bar and the open-notes button float at the bottom of each tab's pages
/// (`inkTabBar`); a note has its own bar (`NoteView`).
struct RootView: View {
    @Environment(VaultStore.self) private var vault
    @Environment(Navigator.self) private var nav
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var showPalette = false
    /// The palette was opened by the tab bar's Search: its field takes the keyboard at once.
    @State private var paletteFocus = false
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
    /// The debounced navigation save under way: each change cancels the last, so a burst of pushes writes once.
    @State private var navSaveTask: Task<Void, Never>?
    /// Whether this root view has restored the remembered navigation yet. `InkunoApp` restores it in its
    /// `init` too (before the first frame), but a `@State` mutated there is not reliably the instance the
    /// mounted view reads: the walk's relaunch came back at Home with the file found and read. So the root
    /// view restores once on its first appearance, into the `Navigator` it actually publishes, and the
    /// `init` restore is the best-effort early seed only.
    @State private var restoredNavigation = false

    /// Saves the navigation (debounced) after a change: a burst of pushes and tab switches writes the
    /// file once, half a second after the last change. Going to the background saves at once instead
    /// (see the `scenePhase` handler).
    private func scheduleNavigationSave() {
        navSaveTask?.cancel()
        navSaveTask = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(500))
            guard !Task.isCancelled, let root = vault.vaultURL else { return }
            NavigatorPersistence.save(nav, vaultRoot: root)
        }
    }

    /// Opens the palette, remembering the note on top (if any) for its This-note commands.
    /// Read here, in the tap, not when the sheet builds: the build can lag behind the stack.
    private func openPalette() {
        paletteNote = nav.currentNote
        paletteFocus = false
        showPalette = true
    }

    /// The tab bar's Search: the palette with its field focused and the keyboard up.
    private func openSearch() {
        paletteNote = nav.currentNote
        paletteFocus = true
        showPalette = true
    }

    /// The stack of `tab`, for its NavigationStack. The tab is captured, so a stack being replaced by another tab's
    /// never writes into the new one.
    private func path(for tab: AppTab) -> Binding<[Route]> {
        Binding(get: { nav.stacks[tab] }, set: { nav.stacks[tab] = $0 })
    }

    var body: some View {
        if vault.hasVault, let root = vault.vaultURL {
            // One stack per tab inside a TabView: a tab switch only brings its stack forward, so Home, the tree
            // and Tasks keep their lists, scroll position and loads instead of being built again (the single
            // stack with `.id(tab)` rebuilt everything per switch). Each tab's routes live in `Navigator.stacks`;
            // the TabView keeps the tab off screen out of touches and VoiceOver, which a ZStack of stacks did not.
            // The system bar is hidden: the pages carry the floating pill themselves (`inkTabBar`).
            TabView(selection: Binding(get: { nav.tab }, set: { nav.select($0) })) {
                ForEach(AppTab.allCases, id: \.self) { tab in
                    NavigationStack(path: path(for: tab)) {
                        // The system tab bar stays hidden on every page of the tab (root and pushed alike):
                        // hiding it on the TabView itself does nothing, the pages carry the pill (`inkTabBar`).
                        tabRoot(tab, root: root, path: path(for: tab))
                            .toolbar(.hidden, for: .tabBar)
                            .navigationDestination(for: Route.self) { route in
                                destination(for: route, path: path(for: tab))
                                    .toolbar(.hidden, for: .tabBar)
                            }
                    }
                    .tag(tab)
                    .tabItem { Text(tab.rawValue.capitalized) }
                }
            }
            .toolbar(.hidden, for: .tabBar)
            .onAppear {
                guard !restoredNavigation, let root = vault.vaultURL else { return }
                restoredNavigation = true
                NavigatorPersistence.restore(into: nav, vaultRoot: root)
            }
            // The editor's first use builds TextKit and the fonts: done a moment after launch, not while the first note opens.
            .task {
                guard (try? await Task.sleep(for: .milliseconds(600))) != nil else { return }
                MarkdownEditorController.warmUp()
            }
            // New notes left without being written in go as their page goes (`NoteView.leave`). What that missed (the app
            // was closed on one, or its page went while another covered it) goes a moment after the pages settled.
            .task(id: nav.stacks) {
                guard (try? await Task.sleep(for: .milliseconds(1500))) != nil else { return }
                vault.sweepLeftovers(isOpen: { nav.holds($0) }) { try FileOps.trash($0, vault: vault, notice: $notice) }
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
                    // The navigation is saved at once, not debounced: the app may be killed from here.
                    navSaveTask?.cancel()
                    NavigatorPersistence.save(nav, vaultRoot: root)
                    // The cached snapshots wait for their debounce: they are written now too, for the same reason.
                    ViewCache.shared.flushPendingWrites()
                    NotificationCenter.default.post(name: .inkunoAppWentBackground, object: nil)
                    UIApplication.shared.endBackgroundTask(task)
                default:
                    break
                }
            }
            .onChange(of: nav.searchRequest) { _, _ in openSearch() }
            // Another vault: the stacks of the old one name files that are not there.
            // Another vault: the stacks of the old one name files that are not there. The new vault's
            // remembered navigation (if it has one) takes their place, and the old vault's is saved under
            // that vault first, so switching back reopens where it was left.
            .onChange(of: vault.vaultURL) { old, newRoot in
                navSaveTask?.cancel()
                if let old { NavigatorPersistence.save(nav, vaultRoot: old) }
                if let newRoot {
                    if !NavigatorPersistence.restore(into: nav, vaultRoot: newRoot) {
                        nav.reset()
                    }
                } else {
                    nav.reset()
                }
            }
            // Every navigation change is remembered (debounced): the tab, each stack, the open notes.
            .onChange(of: nav.tab) { scheduleNavigationSave() }
            .onChange(of: nav.stacks) { scheduleNavigationSave() }
            .onChange(of: nav.openNotes) { scheduleNavigationSave() }
            .onReceive(NotificationCenter.default.publisher(for: .inkunoNoteRenamed)) { note in
                guard let old = note.object as? URL, let new = note.userInfo?["to"] as? URL else { return }
                nav.noteRenamed(from: old, to: new)
            }
            .onReceive(NotificationCenter.default.publisher(for: .inkunoItemTrashed)) { item in
                guard let old = item.object as? URL else { return }
                nav.itemTrashed(old)
            }
            // The palette hides at once (no sheet to dismiss), so what it queued is sent now, and the keyboard goes with it.
            .onChange(of: showPalette) { _, shown in
                guard !shown else { return }
                UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
                sendQueued()
            }
            // The open-notes overlay sits over the tab bar and the pages, with a short fade; no sheet to slide up.
            // The pages under the overlay leave VoiceOver while it is up, and while the palette is up.
            .accessibilityHidden(nav.showOpenNotes || showPalette)
            .overlay {
                // The fade is scoped to the overlay: the page swap a card makes under it stays instant.
                ZStack {
                    if nav.showOpenNotes {
                        OpenNotesOverlay()
                            .transition(.opacity)
                    }
                }
                .animation(InkMotion.resolved(.easeOut(duration: 0.15), reduceMotion: reduceMotion), value: nav.showOpenNotes)
            }
            // The palette is an overlay above the open-notes one, with the same short fade, and it is up at once.
            .overlay {
                ZStack {
                    if showPalette {
                        PaletteSheet(
                            onOpen: { route in
                                queuedRoute = route
                                showPalette = false
                            },
                            currentNote: paletteNote,
                            onPanelTab: { tab in
                                guard let url = nav.currentNote else { return }
                                queuedPanel = PanelRequest(url: url, tab: tab)
                            },
                            onFormat: { format in
                                guard let url = nav.currentNote else { return }
                                queuedFormat = FormatRequest(url: url, format: format)
                            },
                            focusSearch: paletteFocus,
                            onClose: { showPalette = false }
                        )
                        .transition(.opacity)
                    }
                }
                .animation(InkMotion.resolved(.easeOut(duration: 0.15), reduceMotion: reduceMotion), value: showPalette)
            }
        } else {
            OnboardingView()
        }
    }

    /// The first page of a tab: Home, the top of the vault, or Tasks.
    @ViewBuilder
    private func tabRoot(_ tab: AppTab, root: URL, path: Binding<[Route]>) -> some View {
        switch tab {
        case .home:
            HomeView(path: path, openPalette: openPalette)
        case .notes:
            TreeView(folder: root, path: path, openPalette: openPalette, notice: $notice)
        case .tasks:
            TasksView(path: path)
        }
    }

    @ViewBuilder
    private func destination(for route: Route, path: Binding<[Route]>) -> some View {
        switch route {
        case .tree(let folder):
            TreeView(folder: folder, path: path, openPalette: openPalette, notice: $notice)
        case .note(let url):
            // A note that takes another's place on the stack (the open-notes overlay, a swipe along the note bar, a
            // sibling) is a new route: the editor starts over for the note the route names. A rename leaves the
            // route as it was, so the editor stays on its file, caret and undo.
            NoteView(url: url, panelRequest: $panelRequest, formatRequest: $formatRequest, notice: $notice, openLinked: openLinkedNote, openPage: openLinkedPage)
                .id(route)
        case .image(let url):
            ImageFileView(url: url, path: path, notice: $notice)
        case .linked(let url, let line):
            NoteView(url: url, panelRequest: $panelRequest, formatRequest: $formatRequest, startLine: line, notice: $notice, openLinked: openLinkedNote, openPage: openLinkedPage)
                .id(route)
        case .page(let url):
            HTMLPageView(url: url, path: path, notice: $notice)
        case .conflict(let url):
            ConflictSheet(conflictURL: url, path: path, notice: $notice)
        case .tasks:
            TasksView(path: path)
        case .settings:
            SettingsView()
        case .trash:
            TrashView(notice: $notice) { note in
                showPalette = false
                nav.push(.note(note))
            }
        }
    }

    /// A link in a note opened another note: it is pushed, so Back returns to the note the link was tapped in.
    private func openLinkedNote(_ url: URL, _ line: Int?) {
        nav.push(.linked(url, line: line))
    }

    /// A link in a note opened an HTML page: it is pushed in the app's page view, so Back returns to the note.
    private func openLinkedPage(_ url: URL) {
        nav.push(.page(url))
    }

    /// What the palette asked for, once it has gone: a screen to push, or a panel tab to show.
    private func sendQueued() {
        if let route = queuedRoute {
            queuedRoute = nil
            nav.push(route)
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
