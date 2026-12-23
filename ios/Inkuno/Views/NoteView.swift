import SwiftUI
import UIKit
import QuickLook
import UniformTypeIdentifiers
import InkunoCore
import InkunoMarkdown

/// A request from the palette's `>` commands to open a segment of the panel for a note. `id` makes each
/// request distinct, so the same command twice still opens the panel.
struct PanelRequest: Equatable {
    let url: URL
    let tab: PanelTab
    var id = UUID()
}

/// A formatting command the palette asked for on the note at `url`, applied by that note's editor once the palette
/// has closed. `id` makes each request distinct, so the same command twice still applies.
struct FormatRequest: Equatable {
    /// The note the command applies to.
    let url: URL
    /// The formatting command to apply.
    let format: EditorFormat
    /// Makes this request distinct from an earlier one for the same command.
    var id = UUID()
}

extension Notification.Name {
    /// Posted after a note was renamed on save to follow its title. The object is the old URL, `userInfo["to"]` the new one.
    static let inkunoNoteRenamed = Notification.Name("inkunoNoteRenamed")
}

/// The note editor: the live Markdown text view, loaded and saved through VaultStore.
/// Autosave waits one second after the last change, and saves again when the view goes away.
/// No top bar (prototype v6.2): the note bar at the bottom holds Back, the folder (its path menu), the note options
/// (the panel, Focus, versions, Markdown, file actions) and the open notes. The bar hides while the note scrolls down
/// and while the keyboard is up. The pending pill shows above it while the note has pending changes. Reviewing them
/// reloads the text.
struct NoteView: View {
    @Environment(VaultStore.self) private var vault
    @Environment(Navigator.self) private var nav
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @AppStorage(AppearanceKey.noteTextSize) private var textSize: NoteTextSize = NoteTextSize.defaultValue
    @AppStorage(AppearanceKey.pageWidth) private var pageWidth: PageWidth = .normal
    @AppStorage(AppearanceKey.showMarkdownOnLiveLine) private var showMarkdownOnLiveLine = true

    let url: URL
    /// The palette's request to open a panel segment (see `RootView`). Taken here when it is for this note.
    @Binding var panelRequest: PanelRequest?
    /// The palette's formatting command for this note (see `RootView`). Taken here when it is for this note.
    @Binding var formatRequest: FormatRequest?
    /// The notice the stack shows over its screens (see `RootView`); Undo after a move to the Trash is one.
    @Binding var notice: InkNotice?
    /// Pushes a note a tapped link opens, with the 0-based line of the link's heading or block (see `RootView`).
    let openLinked: (URL, Int?) -> Void
    /// Pushes an HTML page a tapped link opens, in the app's own page view (see `RootView`).
    let openPage: (URL) -> Void

    /// Where the note is now: `url` until the note is renamed on save to follow its title.
    @State private var file: URL
    /// The note's file name follows its title (desktop `Pane.synced`): a save renames the file to the title.
    @State private var followsTitle = false
    /// The `#` title the note loaded with (desktop `Pane.h1`); a new or changed one makes the file follow it.
    @State private var loadedH1: String?
    /// The file the vault's links name the note by (desktop `Pane.origin`): its file when it opened. Leaving after
    /// its title renamed it, the links follow to its new name (`relinkFollowingTitle`), once, not at every save.
    @State private var linkOrigin: URL?
    @State private var text = ""
    /// The text last read from or written to disk. Saves only when the text differs from it.
    @State private var savedText = ""
    @State private var loaded = false
    @State private var error: String?
    /// The text already rescued into a new scratch note after a failed save on leave, so leaving again does not
    /// rescue the same text twice.
    @State private var rescuedText: String?
    @State private var saveTask: Task<Void, Never>?
    /// Watches the file for another device's version (Dropbox, iCloud), made on first appearance.
    @State private var presenter: NoteFilePresenter?
    @State private var showSlash = false
    /// The slash sheet's Backlink was picked: the backlink picker opens once that sheet has gone.
    @State private var wantsBacklink = false
    /// The backlink picker is up (`BacklinkPicker`).
    @State private var showBacklink = false
    @State private var panelTab: PanelTab?
    @State private var showPending = false
    @State private var commentDraft: CommentDraft?
    /// Set once the note is in the trash: nothing must write the file back to where it was.
    @State private var trashed = false
    @State private var editor = MarkdownEditorController(provider: CoreMarkdownProvider())
    /// The palette a tapped tag or an unwritten day opens, with `linkQuery` as its search. The note it picks
    /// opens once the palette has gone (`pickedNote`).
    @State private var showLinkPalette = false
    /// The search the link palette opens with: the tag or the name that no note answers.
    @State private var linkQuery = ""
    /// The note the link palette picked, opened once the palette has gone.
    @State private var pickedNote: URL?
    /// The line this note opens at, from the link that opened it; taken on the first load.
    @State private var pendingLine: Int?
    /// The comment whose passage was tapped; its popover shows while it is set.
    @State private var openedComment: NoteComment?
    /// The caret is in a figure's lines: a Done button shows at the top right.
    @State private var figureEditing = false
    /// The figure the magnifier opened: its fullscreen viewer shows while it is set.
    @State private var viewerItem: ViewerItem?
    /// A file a link names that is not a note (a PDF, a picture, a document): Quick Look shows it while set.
    @State private var previewURL: URL?
    /// A file a link names outside the vault and every folder the app may read: the alert offers to let the app
    /// read its folder.
    @State private var unreachableLink: URL?
    /// The folder picker for `unreachableLink` is up.
    @State private var showLinkedFolderImporter = false
    /// The name sheet or move sheet the options menu opened on this note (`fileActions`).
    @State private var fileAction: FileAction?
    /// The editor has the keyboard: the note bar and the pending pill step aside.
    @State private var editing = false
    /// The note scrolled down: the note bar is away until it scrolls up (`barScroll`).
    @State private var barHidden = false
    /// Follows the scroll for `barHidden`; a class, so a scroll step that changes nothing redraws nothing.
    @State private var barScroll = NoteBarScroll()
    /// Focus: only the text. The bars hide; a tap at the top edge shows Exit focus.
    @State private var focus = false
    /// Exit focus shows at the top, for a few seconds after a tap at the top edge.
    @State private var showExitFocus = false
    /// Bumped by each tap at the top edge in focus, which restarts the time Exit focus stays.
    @State private var exitFocusTap = 0
    /// Up to six other notes where this note is (its folder, Daily or Scratch), for the folder button's menu.
    @State private var siblings: [Sibling] = []

    init(url: URL, panelRequest: Binding<PanelRequest?> = .constant(nil), formatRequest: Binding<FormatRequest?> = .constant(nil), startLine: Int? = nil, notice: Binding<InkNotice?> = .constant(nil), openLinked: @escaping (URL, Int?) -> Void = { _, _ in }, openPage: @escaping (URL) -> Void = { _ in }) {
        self.url = url
        _file = State(initialValue: url)
        _panelRequest = panelRequest
        _formatRequest = formatRequest
        _pendingLine = State(initialValue: startLine)
        _notice = notice
        self.openLinked = openLinked
        self.openPage = openPage
    }

    /// A scratch note lives outside the vault (`ScratchStore`): no versions, pending list or vault trash.
    private var isScratch: Bool {
        ScratchStore.holds(file, in: ScratchStore.folder(forVault: vault.vaultURL))
    }

    /// Where the note sits, for the note bar: Daily, Scratch, or its folder.
    private var location: NoteLocation {
        NoteLocation.of(file, root: vault.vaultURL, scratchFolder: ScratchStore.folder(forVault: vault.vaultURL))
    }

    /// The note bar shows: not while typing, in focus, or after a scroll down.
    private var showsBar: Bool {
        !editing && !focus && !barHidden
    }

    /// Another note where this note is, for the folder button's menu.
    private struct Sibling: Hashable, Sendable {
        let url: URL
        let title: String
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let error {
                Text(error)
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.red)
                    .padding(.horizontal, pageWidth.gutter)
                    .padding(.top, 8)
                if !loaded {
                    Button("Try again") { Task { await load() } }
                        .padding(.horizontal, pageWidth.gutter)
                }
            }
            LiveMarkdownEditor(
                text: $text,
                controller: editor,
                textSize: textSize.points,
                showMarkers: showMarkdownOnLiveLine,
                isEditable: loaded,
                gutter: pageWidth.gutter,
                onSlash: { showSlash = true },
                onComment: { line, passage in
                    commentDraft = CommentDraft(line: line, passage: passage)
                },
                onViewFigure: { placed, image in
                    viewerItem = ViewerItem(placed: placed, image: image)
                },
                onFigureEditing: { figureEditing = $0 },
                onFlash: { flash($0) }
            )
            // No horizontal padding: the gutter lives in the text view's side insets, so the text column
            // keeps its place and the scroll indicator reaches the screen edge.
        }
        .background(InkColor.sheet)
        .navigationTitle(file.deletingPathExtension().lastPathComponent)
        .navigationBarTitleDisplayMode(.inline)
        // No top bar (prototype v6.2 row 7): the note bar at the bottom holds Back. The edge swipe still goes back
        // (`InteractivePop.swift`).
        .toolbar(.hidden, for: .navigationBar)
        .statusBarHidden(focus)
        .overlay(alignment: .bottom) {
            VStack(spacing: 10) {
                if !isScratch, !editing, !focus {
                    PendingPill(noteURL: file) {
                        flush()
                        showPending = true
                    }
                }
                if showsBar {
                    noteBar
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            .padding(.bottom, 4)
            .animation(InkMotion.resolved(.easeOut(duration: 0.25), reduceMotion: reduceMotion), value: showsBar)
        }
        .overlay(alignment: .top) {
            if focus {
                focusEdge
            }
        }
        .overlay(alignment: .topTrailing) {
            // A tap on a figure shows its source with the keyboard; Done leaves, as the prototype.
            if figureEditing {
                Button("Done") {
                    editor.endFigureEditing()
                }
                .font(InkType.scaled(15, weight: .semibold))
                .foregroundStyle(InkColor.accent)
                .padding(.horizontal, 14)
                .frame(minHeight: 36)
                .background(FloatingBarBackground(shape: Capsule()))
                .padding(.trailing, 12)
                .padding(.top, 4)
                .accessibilityIdentifier("figure.done")
            }
        }
        .overlay {
            ZStack {
                if showLinkPalette {
                    PaletteSheet(
                        onOpen: { route in
                            if case .note(let picked) = route {
                                pickedNote = picked
                            }
                            showLinkPalette = false
                        },
                        initialQuery: linkQuery,
                        focusSearch: true,
                        onClose: { showLinkPalette = false }
                    )
                    .transition(.opacity)
                }
            }
            .animation(InkMotion.resolved(.easeOut(duration: 0.15), reduceMotion: reduceMotion), value: showLinkPalette)
        }
        .task(id: exitFocusTap) {
            guard exitFocusTap > 0 else { return }
            try? await Task.sleep(for: .seconds(3.5))
            guard !Task.isCancelled else { return }
            showExitFocus = false
        }
        .task(id: file) { await loadSiblings() }
        .onChange(of: text) { _, _ in scheduleSave() }
        .onChange(of: panelRequest) { _, request in openRequested(request) }
        .onChange(of: formatRequest) { _, request in applyRequested(request) }
        .onAppear {
            openRequested(panelRequest)
            applyRequested(formatRequest)
            wireEditor()
            // The text on the first frame, when the note was read or written lately: `load()` reads the file again and
            // corrects it. A new note has no file: it shows as it starts.
            if !loaded, !showDraft(), let cached = vault.cachedNoteText(at: file) {
                show(cached, reveal: false)
            }
            nav.noteOpened(file)
            if presenter == nil { presenter = NoteFilePresenter { checkDisk() } }
            presenter?.watch(file)
        }
        .onChange(of: file) { _, renamed in
            presenter?.watch(renamed)
            // Relative picture paths resolve against the folder the note is in now.
            editor.noteDirectory = renamed.deletingLastPathComponent()
        }
        .onReceive(NotificationCenter.default.publisher(for: .inkunoNoteChanged)) { note in
            guard (note.object as? URL) == file else { return }
            reloadFromDisk()
        }
        .onReceive(NotificationCenter.default.publisher(for: .inkunoNoteRenamed)) { note in
            // A folder holding this note was renamed or moved (from another tab, say): the editor goes on at the
            // note's new file, keeping its text, caret and undo, as it does for its own rename (`followFileAction`).
            guard let old = note.object as? URL, let new = note.userInfo?["to"] as? URL,
                  let rebased = PathRebase.rebased(file, from: old, to: new) else { return }
            file = rebased
            if let origin = linkOrigin, let rebasedOrigin = PathRebase.rebased(origin, from: old, to: new) {
                linkOrigin = rebasedOrigin
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .inkunoAppBecameActive)) { _ in checkDisk() }
        .onReceive(NotificationCenter.default.publisher(for: .inkunoAppWentBackground)) { _ in flush() }
        .onDisappear {
            presenter?.watch(nil)
            leave()
        }
        .task { await load() }
        .sheet(isPresented: $showSlash, onDismiss: openBacklinkPicker) {
            SlashSheet { item in
                showSlash = false
                if item.opensBacklinkPicker {
                    wantsBacklink = true
                } else {
                    editor.insertBlock(item)
                }
            }
            .presentationDetents([.medium])
            .presentationDragIndicator(.visible)
        }
        .sheet(isPresented: $showBacklink) {
            BacklinkPicker(noteURL: file) { markdown in
                showBacklink = false
                editor.insertLink(markdown)
            }
        }
        .sheet(item: $panelTab) { tab in
            PanelSheet(noteURL: file, text: text, initialTab: tab, onSelectLine: { editor.reveal(line: $0) })
        }
        .sheet(isPresented: $showPending) {
            PendingSheet(noteURL: file, notice: $notice)
        }
        .sheet(item: $commentDraft) { draft in
            CommentComposer(draft: draft) { said in
                _ = editor.commentLine(draft.line, said: said)
            }
        }
        // The link palette is an overlay: it covers the note, its bar and the editor with the same short fade as the
        // other overlays. Its field takes the keyboard from the editor, and the note it picks opens once it has gone.
        .onChange(of: showLinkPalette) { _, shown in
            if !shown { openPickedNote() }
        }
        .sheet(item: $openedComment) { comment in
            CommentPopover(
                comment: comment,
                onReply: { reply(to: comment, said: $0) },
                onResolve: { resolve(comment) }
            )
            .presentationDetents([.medium, .large])
            .presentationDragIndicator(.visible)
        }
        .fileActions($fileAction, notice: $notice, onDone: followFileAction)
        .quickLookPreview($previewURL)
        .alert(
            "Open “\(unreachableLink?.lastPathComponent ?? "")”?",
            isPresented: Binding(
                get: { unreachableLink != nil && !showLinkedFolderImporter },
                set: { if !$0 && !showLinkedFolderImporter { unreachableLink = nil } }
            )
        ) {
            Button("Choose Folder…") { showLinkedFolderImporter = true }
            Button("Cancel", role: .cancel) { unreachableLink = nil }
        } message: {
            Text(
                "It is in “\(unreachableLink?.deletingLastPathComponent().lastPathComponent ?? "")”, outside your notes folder. "
                    + "Choose that folder, or one that holds it, once, and links into it open from then on."
            )
        }
        .fileImporter(isPresented: $showLinkedFolderImporter, allowedContentTypes: [.folder]) { result in
            let wanted = unreachableLink
            unreachableLink = nil
            switch result {
            case .success(let folder):
                do {
                    try vault.addLinkedFolder(folder)
                    if let wanted { openFile(wanted) }
                } catch {
                    flash(error.localizedDescription)
                }
            case .failure(let error):
                flash(error.localizedDescription)
            }
        }
        .fullScreenCover(item: $viewerItem) { item in
            FigureViewer(
                kind: item.placed.figure.kind,
                source: item.placed.figure.source,
                image: item.image,
                cache: editor.figureCache,
                largeRequest: item.placed.largeRequest,
                onDone: { viewerItem = nil },
                onFlash: { flash($0) }
            )
        }
    }

    /// The bar at the bottom (prototype v6.2 row 8): Back, the folder and its path menu, the options, the open notes.
    private var noteBar: some View {
        NoteBar(
            location: location.label,
            loaded: loaded,
            onBack: goBack,
            onSwipe: swipe(older:),
            places: { placesMenu },
            options: { optionsMenu }
        )
    }

    /// The folder button's menu: Notes and each folder down to the note's, then up to six other notes there.
    @ViewBuilder private var placesMenu: some View {
        switch location {
        case .daily, .scratch:
            FolderPathItems(folder: nil)
        case .folder(let folder):
            FolderPathItems(folder: folder)
        }
        if !siblings.isEmpty {
            Section(siblingsHeading) {
                ForEach(siblings, id: \.self) { sibling in
                    Button {
                        flush()
                        nav.goToNote(sibling.url)
                    } label: {
                        Label(sibling.title, systemImage: "doc.text")
                    }
                }
            }
        }
    }

    /// The heading over the other notes in the folder button's menu.
    private var siblingsHeading: String {
        switch location {
        case .daily: return "Daily notes"
        case .scratch: return "Scratch notes"
        case .folder(let folder): return "In \(folder?.lastPathComponent ?? "Notes")"
        }
    }

    /// The note options (prototype v6.2 row 12): the panel, Focus, versions, Markdown, file actions.
    @ViewBuilder private var optionsMenu: some View {
        Button {
            flush()
            panelTab = .outline
        } label: {
            Label("Outline, comments, versions", systemImage: "sidebar.trailing")
        }
        Button(action: enterFocus) {
            Label("Focus: hide everything", systemImage: "arrow.up.left.and.arrow.down.right")
        }
        Divider()
        if !isScratch {
            Button(action: saveVersion) {
                Label("Save version", systemImage: "clock.arrow.circlepath")
            }
        }
        Toggle(isOn: $showMarkdownOnLiveLine) {
            Label("Show Markdown", systemImage: "chevron.left.forwardslash.chevron.right")
        }
        Button(action: copyMarkdown) {
            Label("Copy Markdown", systemImage: "doc.on.doc")
        }
        if !isScratch {
            Button {
                startFileAction { .rename($0) }
            } label: {
                Label("Rename", systemImage: "pencil")
            }
            Button {
                startFileAction { .move($0) }
            } label: {
                Label("Move…", systemImage: "folder")
            }
        }
        Divider()
        Button(role: .destructive, action: moveToTrash) {
            Label("Move to Trash", systemImage: "trash")
        }
    }

    /// In focus, the top edge: a tap shows Exit focus for a few seconds. VoiceOver finds the edge as an Exit focus
    /// button, so focus never traps it.
    private var focusEdge: some View {
        ZStack(alignment: .top) {
            Color.clear
                .frame(maxWidth: .infinity)
                .frame(height: 32)
                .contentShape(Rectangle())
                .onTapGesture {
                    showExitFocus = true
                    exitFocusTap += 1
                }
                .accessibilityElement()
                .accessibilityLabel("Exit focus")
                .accessibilityAddTraits(.isButton)
                .accessibilityAction { leaveFocus() }
                .accessibilityIdentifier("focus.edge")
            if showExitFocus {
                Button(action: leaveFocus) {
                    Label("Exit focus", systemImage: "arrow.down.right.and.arrow.up.left")
                        .font(InkType.scaled(14, weight: .semibold))
                        .foregroundStyle(InkColor.ink)
                        .padding(.horizontal, 14)
                        .frame(minHeight: 36)
                        .background(FloatingBarBackground(shape: Capsule()))
                }
                .buttonStyle(.plain)
                .padding(.top, 4)
                .accessibilityIdentifier("focus.exit")
                .transition(.opacity)
            }
        }
        .animation(InkMotion.resolved(.easeOut(duration: 0.2), reduceMotion: reduceMotion), value: showExitFocus)
    }

    /// Back: the note is saved, and the page under it shows. A save that fails keeps the note open with the error
    /// showing, unless its text was rescued into a scratch note (`rescueUnsavedText`).
    private func goBack() {
        if !flush(), !rescueUnsavedText() { return }
        dismiss()
    }

    /// A swipe along the note bar: the next older or newer open note takes this one's place.
    private func swipe(older: Bool) {
        flush()
        if !nav.swipeNote(from: file, older: older) {
            flash(older ? "No older open note." : "No newer open note.")
        }
    }

    /// Focus: only the text shows. A tap at the top edge offers the way out.
    private func enterFocus() {
        focus = true
        showExitFocus = false
        flash("Focus. Tap the top edge to leave.")
    }

    private func leaveFocus() {
        focus = false
        showExitFocus = false
    }

    /// Reads the other notes where this note is, for the folder button's menu: up to six, newest first. The folder
    /// is walked off the main thread (its coordinated reads can wait on iCloud), and the scratch notes with it.
    private func loadSiblings() async {
        let here = file.standardizedFileURL
        let location = self.location
        let vaultURL = vault.vaultURL
        switch location {
        case .scratch:
            let folder = ScratchStore.folder(forVault: vaultURL)
            let found = await Task.detached(priority: .userInitiated) {
                ScratchStore.list(in: folder)
                    .filter { $0.standardizedFileURL != here }
                    .prefix(6)
                    .map { Sibling(url: $0, title: ScratchStore.title(of: $0)) }
            }.value
            guard !Task.isCancelled, here == file.standardizedFileURL else { return }
            siblings = found
        case .daily, .folder:
            let folder: URL?
            if case .folder(let url) = location { folder = url ?? vaultURL } else { folder = vaultURL }
            guard let folder, let vaultURL, let walk = try? await vault.walkInBackground() else {
                guard !Task.isCancelled, here == file.standardizedFileURL else { return }
                siblings = []
                return
            }
            let daily = location == .daily
            let parent = VaultStore.canonicalPath(folder)
            let scratch = ScratchStore.folder(forVault: vaultURL)
            let found = walk.notes
                .filter {
                    // The daily notes are together whatever folder they are in (`Journal/2026`, `Journal/2027`).
                    daily
                        ? NoteLocation.of($0.url, root: vaultURL, scratchFolder: scratch) == .daily
                        : VaultStore.canonicalPath($0.url.deletingLastPathComponent()) == parent
                }
                .filter { $0.url.standardizedFileURL != here }
                .sorted { ($0.modified ?? .distantPast) > ($1.modified ?? .distantPast) }
                .prefix(6)
                .map { Sibling(url: $0.url, title: $0.title) }
            guard !Task.isCancelled, here == file.standardizedFileURL else { return }
            siblings = found
        }
    }

    /// Opens the backlink picker once the slash sheet that asked for it has gone: one sheet at a time.
    private func openBacklinkPicker() {
        guard wantsBacklink else { return }
        wantsBacklink = false
        showBacklink = true
    }

    /// A figure the magnifier opened: its placed layout and its note-size render.
    private struct ViewerItem: Identifiable {
        let id = UUID()
        let placed: PlacedFigure
        let image: UIImage
    }

    /// Reads the note off the main thread, then shows it: the editor stays empty and read-only until the text lands
    /// (the coordinated read can wait on iCloud, so it must not block the push animation). A text already shown from
    /// the cache (`onAppear`) is checked against the file instead.
    private func load() async {
        error = nil
        do {
            if vault.draft(at: file) != nil {
                if !loaded { showDraft() }
                return
            }
            // A save during the read moves `savedText` on: a read begun before it may hold the file from before the
            // save, which must not replace what was typed and saved.
            let base = savedText
            let content = try await vault.readNoteInBackground(at: file)
            if savedText == base { vault.noteRead(content, at: file) }
            if loaded {
                // As `checkDisk`: a file that differs from the cached text is adopted when nothing is typed; with typing,
                // a save merges both.
                if !trashed, content != savedText, savedText == base {
                    if editor.isComposing {
                        checkDiskLater()
                    } else if text == savedText {
                        adoptTitle(of: content)
                        savedText = content
                        text = content
                        editor.merge(text: content)
                    } else {
                        flush()
                    }
                }
                // The line a link opened at is revealed now: the text view has laid out the text shown on appear.
                revealPendingLine()
                return
            }
            show(content)
        } catch {
            self.error = error.localizedDescription
            // A text shown from the cache whose file cannot be read now (moved, deleted, not downloaded) goes back to
            // read-only: a save would otherwise write the cached text over a file this view never read.
            loaded = false
        }
    }

    /// Shows a new note that has no file yet as it starts (`VaultStore.startNote`). False for any other note.
    @discardableResult
    private func showDraft() -> Bool {
        guard !isScratch, let start = vault.draft(at: file) else { return false }
        show(start)
        return true
    }

    /// The text the app started this note with, for one started here and not left since; blank for any other.
    private var startText: String {
        isScratch ? "" : vault.startedNote(at: file)?.draft ?? ""
    }

    /// Whether the new note holds nothing but what the app started it with, and has no file: nothing to write.
    private var isUntouchedDraft: Bool {
        guard !isScratch, let draft = vault.draft(at: file) else { return false }
        return noteLeftover(text: text, draft: draft) == .delete
    }

    /// Writes a new note that has no file yet, for an action that needs one (a rename, a move, a version).
    private func writeDraft() {
        guard loaded, vault.draft(at: file) != nil else { return }
        do {
            _ = try vault.saveNote(text, to: file, base: savedText)
            savedText = text
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// The text has landed: the title, the editor and the line a link opened at, then the editor takes input. Shown
    /// from the cache on appear, the line waits for `load()` (`reveal` false): the text view is not laid out yet.
    private func show(_ content: String, reveal: Bool = true) {
        adoptTitle(of: content)
        if linkOrigin == nil { linkOrigin = file }
        savedText = content
        text = content
        editor.update(text: content)
        let opensAtLine = pendingLine != nil
        if reveal { revealPendingLine() }
        loaded = true
        // A note with nothing written in it (new, scratch, today) opens ready to write at its end, not as a
        // read page a tap cannot enter, unless a link opened it at a line. Next turn, once laid out.
        if !opensAtLine {
            let (editor, draft) = (self.editor, startText)
            DispatchQueue.main.async { editor.beginEditingIfBlank(draft: draft) }
        }
    }

    /// Scrolls to the line a link opened the note at, once: to the top of the screen, reading first,
    /// with no caret placed and no keyboard.
    private func revealPendingLine() {
        if let line = pendingLine {
            // The text view lays out the new text after this turn, so a scroll now would find no layout.
            // It runs on the next main-queue turn instead.
            let reveal = editor
            DispatchQueue.main.async { reveal.scrollLineToTop(line: line) }
            pendingLine = nil
        }
    }

    /// Debounced save: one second after the last change. While the keyboard composes, it waits another second.
    private func scheduleSave() {
        guard loaded, text != savedText else { return }
        saveTask?.cancel()
        saveTask = Task {
            try? await Task.sleep(for: .seconds(1))
            guard !Task.isCancelled else { return }
            if editor.isComposing {
                scheduleSave()
                return
            }
            save()
        }
    }

    @discardableResult
    private func flush() -> Bool {
        saveTask?.cancel()
        return save()
    }

    /// Writes the text, folding in a change another device made to the file since it was read (`saveNote`): the
    /// Mac's edit synced by Dropbox is merged, never overwritten. The same lines changed on both sides keep this
    /// text in the note and the other version next to it, as the desktop does.
    @discardableResult
    private func save() -> Bool {
        guard loaded, !trashed, text != savedText, !isUntouchedDraft else { return true }
        followTitle()
        do {
            switch try vault.saveNote(text, to: file, base: savedText) {
            case .written:
                savedText = text
            case .merged(let merged):
                savedText = merged
                text = merged
                editor.merge(text: merged)
                flash("Merged a change made on another device.")
            case .keptBoth(let copy):
                savedText = text
                // The other device's version is settled at once: its lines wait on this note as changes to review.
                if let settled = try? vault.settleConflictCopy(at: copy),
                   let line = VaultStore.settledNotice([settled]) {
                    flash(line)
                } else {
                    flash("This note also changed on another device. That version is kept as \(copy.deletingPathExtension().lastPathComponent).")
                }
            }
            error = nil
            return true
        } catch {
            self.error = error.localizedDescription
            return false
        }
    }

    /// The last resort of a note being left after its final save failed: the text goes to a new scratch note, so it
    /// is not lost. Nothing is rescued when the text is unchanged or blank. False when the rescue also failed: the
    /// caller keeps the note open with the error showing.
    private func rescueUnsavedText() -> Bool {
        guard loaded, !trashed, text != savedText, noteLeftover(text: text, draft: startText) != .delete
        else { return true }
        guard rescuedText != text else { return true }
        do {
            let rescued = try ScratchStore.create(in: ScratchStore.folder(forVault: vault.vaultURL))
            do {
                try Data(text.utf8).write(to: rescued, options: .atomic)
            } catch {
                try? FileManager.default.removeItem(at: rescued)
                throw error
            }
            rescuedText = text
            savedText = text // Written to Scratch now: leaving must not save or rescue it again.
            error = nil
            NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
            flash("Could not save this note. Its text is in Scratch.")
            return true
        } catch {
            self.error = "Could not save this note, and its text could not be kept in Scratch. \(error.localizedDescription)"
            return false
        }
    }

    /// The file may hold another device's version: Dropbox or iCloud replaced it while the note was open or the app
    /// was away. Read off the main thread; a file that still holds what the editor last read or wrote changes
    /// nothing (the app's own saves land here too). With no unsaved typing the new version is shown; with typing, a
    /// save merges both (`save`).
    private func checkDisk() {
        guard loaded, !trashed else { return }
        let url = file
        // As in `load`: a save during the read moves `savedText` on, and the text read may be from before it. Shown,
        // it would take back what was just typed.
        let base = savedText
        Task {
            guard let disk = try? await vault.readNoteInBackground(at: url) else { return }
            guard loaded, !trashed, url == file, savedText == base, disk != savedText else { return }
            if editor.isComposing {
                checkDiskLater()
            } else if text == savedText {
                vault.noteRead(disk, at: file)
                adoptTitle(of: disk)
                savedText = disk
                text = disk
                editor.merge(text: disk)
            } else {
                flush()
            }
        }
    }

    /// The keyboard composes: another device's change waits a second, as a save does, so it does not break the word.
    private func checkDiskLater() {
        Task {
            try? await Task.sleep(for: .seconds(1))
            checkDisk()
        }
    }

    /// Sets whether the file follows its title, from the text just read (desktop `load_note`: the file bears its
    /// title, or the note is new). A scratch note keeps its moment as its name.
    private func adoptTitle(of content: String) {
        loadedH1 = h1Of(content: content)
        followsTitle = !isScratch && NoteName.followsAtLoad(
            stem: file.deletingPathExtension().lastPathComponent, text: content,
            created: vault.startedNote(at: file) != nil
        )
    }

    /// Renames the file to the note's title before it is written, as the desktop's `vault::save` does. A new or
    /// changed `#` title makes the file follow its title. A name already taken keeps the file where it is: nothing
    /// is overwritten (the rename refuses), and the text is saved under the current name.
    private func followTitle() {
        guard !isScratch, vault.hasVault else { return }
        // A daily note keeps the name of its day, whatever its heading becomes, so that Today finds it.
        guard vault.relativePath(of: file).map({ dailyNoteKeepsName(path: $0) }) != true else { return }
        followsTitle = NoteName.follows(followsTitle, loadedH1: loadedH1, text: text)
        guard followsTitle else { return }
        let stem = NoteName.wantedStem(text: text)
        guard stem != file.deletingPathExtension().lastPathComponent else { return }
        let target = file.deletingLastPathComponent().appendingPathComponent(stem + ".md")
        guard !VaultStore.isOnDisk(target) else { return }
        // A new note without a file yet has nothing to rename: it is written under its title.
        if vault.draft(at: file) != nil {
            let old = file
            linkOrigin = target
            file = target
            NotificationCenter.default.post(name: .inkunoNoteRenamed, object: old, userInfo: ["to": target])
            return
        }
        // As the desktop's save: no rename while a link to the note sits in a pending change of a linking note.
        // The text is saved under the current name.
        guard vault.relinkPlan(from: linkOrigin ?? file, current: file, to: target)?.plan.refused != true else {
            flash("A note that links here has a pending change on that link: accept or reject it first.")
            return
        }
        guard let renamed = try? vault.renameItem(at: file, to: stem + ".md") else { return }
        let old = file
        file = renamed
        NotificationCenter.default.post(name: .inkunoNoteRenamed, object: old, userInfo: ["to": renamed])
    }

    /// Leaving the note: the text is saved, and a scratch note left blank is dropped (`clean_blank`), as is a
    /// vault note started here and left without being written in (`dropLeftover`). One with only a heading goes to
    /// the Trash, with an Undo, and only when it is closed: a page over it is not leaving it.
    private func leave() {
        guard !trashed else { return }
        let before = savedText
        // The final save failed as the note goes (the edge swipe pops without `goBack`): rescue the text into
        // Scratch. When that fails too the screen is already going, so the error rides in the stack's notice.
        let saved = flush()
        if !saved, !rescueUnsavedText() {
            flash(error ?? "Could not save this note.")
        }
        relinkFollowingTitle()
        // The lists keep what they showed (`ViewCache`) and checked it as the stack popped, before this runs: a save
        // or a dropped scratch note here tells them to read again.
        var changed = savedText != before
        if isScratch {
            if ScratchStore.discardIfBlank(file) { changed = true }
        } else {
            // The file says less than what was typed: it stays.
            if !saved { vault.settleNote(at: file) }
            let covered = nav.holds(file)
            vault.dropLeftover(at: file, covered: covered) {
                try FileOps.trash($0, vault: vault, notice: $notice)
            }
            // A new note that left no file is no open note.
            if !covered, !VaultStore.isOnDisk(file) { nav.closeOpenNote(file) }
        }
        if changed { NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil) }
    }

    /// The links to the note follow the name its title gave it since it opened (desktop `follow_title`): the
    /// `[[links]]` to its old name and the relative addresses of its file are rewritten across the vault. A note
    /// whose link sits in a pending change keeps it, as the desktop's `apply_links` keeps it.
    private func relinkFollowingTitle() {
        guard !isScratch, let origin = linkOrigin, origin != file else { return }
        if let planned = vault.relinkPlan(from: origin, current: file, to: file) {
            vault.applyRelink(planned)
        }
        linkOrigin = file
    }

    /// Opens the name sheet or the move sheet on this note, once its text is saved and the links to it follow the name
    /// its title gave it (`relinkFollowingTitle`), so the rename rewrites the links that name its file now.
    private func startFileAction(_ make: (URL) -> FileAction) {
        flush()
        writeDraft()
        relinkFollowingTitle()
        fileAction = make(file)
    }

    /// The note was renamed or moved from the more menu, or moved back by the notice's Undo: the editor goes on with
    /// its new file, keeping its text, caret and undo. The name chosen by hand stays until the `#` title changes.
    /// (The live `inkunoNoteRenamed` follow may already have moved `file`; that counts as followed.)
    private func followFileAction(_ result: FileActionResult) {
        switch result {
        case .renamed(let from, let to), .moved(let from, let to):
            guard !trashed, from == file || to == file else { return }
            file = to
            linkOrigin = to
            followsTitle = false
            loadedH1 = h1Of(content: text)
            // No `inkunoNoteRenamed` post here: `FileActions` already posted it for this from→to (its rename,
            // its move, and the move Undo alike) before handing the result to `onDone`, so a second post
            // would rename the routes twice.
        case .createdFolder:
            break
        }
    }

    /// Copies the whole file's text, as it is on screen, to the pasteboard.
    private func copyMarkdown() {
        UIPasteboard.general.string = text
        flash("Markdown copied.")
    }

    /// The file changed on disk under the editor: after accept or reject, or a comment resolved from the
    /// panel. The caller has saved its own text first, so the disk holds the newest.
    private func reloadFromDisk() {
        guard loaded, !trashed else { return }
        do {
            let content = try vault.readNote(at: file)
            guard content != text else { return }
            vault.noteRead(content, at: file)
            adoptTitle(of: content)
            savedText = content
            text = content
            // In place: the page and the caret stay where they are.
            editor.merge(text: content)
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// Opens the panel segment a palette command asked for. The palette has closed by now (RootView sends the
    /// request from the palette's dismissal), so the panel can present.
    private func openRequested(_ request: PanelRequest?) {
        guard let request, request.url == file else { return }
        panelRequest = nil
        flush()
        panelTab = request.tab
    }

    /// Applies the formatting the palette asked for, in the editor, as an ordinary edit: it can be undone.
    private func applyRequested(_ request: FormatRequest?) {
        guard let request, request.url == file, loaded else { return }
        formatRequest = nil
        editor.apply(request.format)
    }

    /// Hands the editor what a tap on a link, a tag or a day opens.
    private func wireEditor() {
        // The note opens to read: a tap opens what it hits, and a long press starts editing.
        editor.readsFirst = true
        // Relative picture paths resolve against the note's folder (the vault root for a leading `/`).
        editor.noteDirectory = file.deletingLastPathComponent()
        editor.vaultRoot = vault.vaultURL
        editor.onOpenLink = { openLink($0, markup: $1) }
        editor.onOpenDate = { openDay($0) }
        editor.onOpenComment = { openedComment = $0 }
        editor.onFigureEditing = { figureEditing = $0 }
        editor.onFlash = { flash($0) }
        editor.onEditingChanged = { typing in
            editing = typing
            if !typing {
                // The keyboard went down: the bar comes back, measured from where the note is now.
                barScroll.reset()
                barHidden = false
            }
        }
        editor.onScroll = { y in
            guard !editing, let hidden = barScroll.update(y: y) else { return }
            barHidden = hidden
        }
        editor.onAttach = { picture, named in
            try vault.saveAttachment(picture.data, name: picture.name, ext: picture.ext, forNote: file, rename: named)
        }
        editor.onOfferName = { picture in
            vault.attachmentOffer(name: picture.name, ext: picture.ext, forNote: file)
        }
        editor.onViewFigure = { placed, image in
            viewerItem = ViewerItem(placed: placed, image: image)
        }
    }

    /// Adds a reply to `comment` and writes the note, as the panel does; true when it was written. The popover
    /// then shows the comment with the reply.
    private func reply(to comment: NoteComment, said: String) -> Bool {
        flush()
        do {
            let updated = try CommentFormat.reply(in: text, comment: comment, said: said)
            try vault.writeNote(updated, to: file)
            NotificationCenter.default.post(name: .inkunoNoteChanged, object: file)
            openedComment = CommentFormat.parse(updated).first { $0.startUtf16 == comment.startUtf16 }
            return true
        } catch {
            self.error = error.localizedDescription
            return false
        }
    }

    /// Resolves `comment` (its markup goes, the passage stays) and writes the note; the popover closes.
    private func resolve(_ comment: NoteComment) {
        flush()
        do {
            let updated = try CommentFormat.resolve(in: text, comment: comment)
            try vault.writeNote(updated, to: file)
            NotificationCenter.default.post(name: .inkunoNoteChanged, object: file)
            openedComment = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// Opens the note a link names: a wiki link by its name and heading (`markup` is `[[Note#Heading]]`), a Markdown
    /// link by its path (relative to this note's folder, or to the vault for a leading "/"), and a tag as the
    /// palette's `#tag` search.
    private func openLink(_ link: InkunoCore.LinkInfo, markup: String) {
        switch link.kind {
        case .wiki:
            let inner = String(markup.dropFirst(2).dropLast(2))
            guard let target = InkunoCore.linkTarget(inner: inner) else {
                showPalette(query: link.target)
                return
            }
            // The index is read in the background if nothing built it yet, so the tap never stalls the editor.
            Task {
                guard let found = try? await vault.loadIndex().resolve(name: target.note),
                      let noteURL = vault.noteURL(path: found.path)
                else {
                    if let day = dayLinked(target: target.note) { return openDaily(day) }
                    showPalette(query: link.target)
                    return
                }
                showNote(noteURL, anchor: target.anchor)
            }
        case .note:
            // The core resolves the path from this note's folder, or the vault for a leading "/"
            // (`resolve_note_link`): `.md` is added when missing.
            let anchor = link.anchor.map { InkunoCore.LinkAnchor.heading(title: $0) } ?? .whole
            // A note outside the vault (a scratch note) links from the vault's root, as the desktop's unsaved note.
            let from = vault.relativePath(of: file) ?? "New.md"
            if let found = InkunoCore.resolveNoteLink(notePath: from, target: link.target),
               let noteURL = vault.noteURL(path: found),
               FileManager.default.fileExists(atPath: noteURL.path) {
                showNote(noteURL, anchor: anchor)
                return
            }
            // The day of an `@` date whose note is not written yet.
            if let found = InkunoCore.resolveNoteLink(notePath: from, target: link.target),
               !VaultStore.isOnDisk(vault.noteURL(path: found) ?? file), let day = dailyNoteDay(path: found) {
                openDaily(day)
                return
            }
            // No note there: the file as written (a PDF, a picture, a note or document beside the vault, such as
            // `../../Cloud Documents/CV.pdf` when the vault is `Cloud Notes`).
            guard let path = InkunoCore.resolveLinkFile(notePath: from, target: link.target),
                  let fileURL = vault.linkedFileURL(path: path)
            else {
                flash("No note at “\(link.target)”.")
                return
            }
            openFile(fileURL, anchor: anchor)
        case .tag:
            showPalette(query: "#" + link.target)
        case .url, .heading, .footnote:
            break
        }
    }

    /// Opens the daily note of the day `word` names (`CoreMarkdownProvider.day(named:)`). A word that names no day
    /// opens the palette with it.
    private func openDay(_ word: String) {
        guard let day = CoreMarkdownProvider.day(named: word) else {
            showPalette(query: word)
            return
        }
        openDaily(day.date)
    }

    /// Opens the daily note of `day`, a new one when it is not written yet (`VaultStore.openDaily`).
    private func openDaily(_ day: Ymd) {
        do {
            showNote(try vault.openDaily(day), anchor: .whole)
        } catch {
            flash(error.localizedDescription)
        }
    }

    /// Opens the note at `noteURL` on the stack above this one, scrolled to the line of `anchor` (its heading or
    /// block). Back returns here. The note is read off the main thread; when it cannot be read the link opens it at
    /// the top.
    private func showNote(_ noteURL: URL, anchor: InkunoCore.LinkAnchor) {
        if vault.draft(at: noteURL) != nil {
            openLinked(noteURL, nil)
            return
        }
        guard FileManager.default.fileExists(atPath: noteURL.path) else {
            flash("No note at “\(noteURL.lastPathComponent)”.")
            return
        }
        Task {
            let text = try? await vault.readNoteInBackground(at: noteURL)
            let line = text.flatMap { InkunoCore.linkLine(text: $0, anchor: anchor) }
            openLinked(noteURL, line.map { Int($0) })
        }
    }

    /// Opens the file a link names that is no note of the vault: a Markdown file opens as a note, an HTML page in the
    /// app's own page view, anything else in Quick Look. Outside every folder the app may read, the alert offers to let it read that folder.
    private func openFile(_ fileURL: URL, anchor: InkunoCore.LinkAnchor = .whole) {
        guard vault.canReach(fileURL) else {
            unreachableLink = fileURL
            return
        }
        guard FileManager.default.fileExists(atPath: fileURL.path) else {
            flash("No file at “\(fileURL.lastPathComponent)”.")
            return
        }
        var isFolder: ObjCBool = false
        FileManager.default.fileExists(atPath: fileURL.path, isDirectory: &isFolder)
        if isFolder.boolValue {
            flash("“\(fileURL.lastPathComponent)” is a folder. Open it from the Files app.")
        } else if fileURL.pathExtension.lowercased() == "md" {
            showNote(fileURL, anchor: anchor)
        } else if Self.opensInApp(fileURL) {
            openPage(fileURL)
        } else {
            previewURL = fileURL
        }
    }

    /// An HTML page opens in the app's page view (as from the file tree), not in Quick Look or another app.
    static func opensInApp(_ fileURL: URL) -> Bool {
        ["html", "htm"].contains(fileURL.pathExtension.lowercased())
    }

    /// Opens the palette with `query`, for a tag or a name that no note answers.
    private func showPalette(query: String) {
        linkQuery = query
        showLinkPalette = true
    }

    /// Runs once the palette has gone: a note it picked opens over this one.
    private func openPickedNote() {
        guard let picked = pickedNote else { return }
        pickedNote = nil
        showNote(picked, anchor: .whole)
    }

    private func saveVersion() {
        flush()
        writeDraft()
        do {
            if try vault.saveVersion(of: file) == nil {
                flash("Already saved: nothing changed.")
            } else {
                flash("Version saved.")
            }
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// Moves the note to the Trash and closes it. A vault note's notice offers Undo, which restores it to the
    /// folder it came from. The notice belongs to the stack, so it stays once this screen has closed.
    private func moveToTrash() {
        // Nothing was written: there is nothing to keep in the Trash.
        if isUntouchedDraft {
            dismiss()
            return
        }
        flush()
        let title = file.deletingPathExtension().lastPathComponent
        do {
            if isScratch {
                try ScratchStore.trash(file, in: ScratchStore.folder(forVault: vault.vaultURL))
                // Not a store write: the lists hear of it, so the root's scratch list drops the note.
                NotificationCenter.default.post(name: .inkunoVaultChanged, object: nil)
                notice = InkNotice("Moved “\(title)” to Trash", duration: 4)
            } else {
                let trashedURL = try vault.trashItem(at: file)
                notice = InkNotice("Moved “\(title)” to Trash", duration: 4, actionTitle: "Undo") {
                    do {
                        try vault.restoreFromTrash(at: trashedURL)
                    } catch {
                        notice = InkNotice(error.localizedDescription)
                    }
                }
            }
            trashed = true
            nav.itemTrashed(file)
            dismiss()
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func flash(_ message: String) {
        notice = InkNotice(message, duration: 2.2)
    }
}
