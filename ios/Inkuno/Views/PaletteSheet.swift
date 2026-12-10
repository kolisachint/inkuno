import InkunoCore
import SwiftUI

/// Note search and `>` commands, as a full sheet. An empty query shows the six most recent notes
/// (by mtime). A query is searched in the vault index (core `search`: names, then text, then `#tags`);
/// ">" switches to commands. `currentNote` (with `onPanelTab`) enables the This-note commands when a
/// note is open; without it those commands are hidden.
struct PaletteSheet: View {
    @Environment(VaultStore.self) private var vault
    @Environment(\.dismiss) private var dismiss

    /// Called with the route to push; the presenter dismisses the sheet.
    let onOpen: (Route) -> Void
    var currentNote: URL? = nil
    var onPanelTab: ((PanelTab) -> Void)? = nil
    /// Applies a formatting command to the open note (Bold, Italic, Heading). Without it those commands are hidden.
    var onFormat: ((EditorFormat) -> Void)? = nil
    /// The query the search field starts with, such as `#tag` from a tapped tag.
    var initialQuery = ""

    @State private var query = ""
    @State private var notes: [VaultEntry] = []
    /// The vault's images, for quick-open by name (never indexed, so never in text matches).
    @State private var media: [VaultEntry] = []
    /// The listed notes by their vault-relative path, to pair a search hit with its row.
    @State private var entriesByPath: [String: VaultEntry] = [:]
    @State private var error: String?
    /// The pending changes of `currentNote`, read on load: the Accept/Reject all commands show only when it is not 0.
    @State private var pendingCount = 0

    /// The query's mode and text (core `palette_query_mode`): commands after a leading ">", the `@` day
    /// form, or a note search.
    private var parsed: InkunoCore.PaletteQuery {
        InkunoCore.paletteQueryMode(query: query)
    }

    private var isCommandMode: Bool {
        parsed.mode == "commands"
    }

    /// The query's text without the ">" prefix, trimmed.
    private var needle: String {
        parsed.text
    }

    private var recent: [VaultEntry] {
        let mtimes = notes.map { $0.modified.map { Int64($0.timeIntervalSince1970) } }
        return recentOrder(mtimesUnix: mtimes, limit: 6).map { notes[Int($0)] }
    }

    /// A note found by its text, with the line that holds the word.
    private struct TextHit: Identifiable {
        var entry: VaultEntry
        var snippet: String?
        var id: URL { entry.url }
    }

    /// The index's matches for the query, in its order (names and tags first, then text).
    private var matches: [(entry: VaultEntry, kind: SearchKind, snippet: String?)] {
        guard let index = vault.index, !needle.isEmpty else { return [] }
        return index.search(query: needle, limit: UInt32(notes.count + 8)).compactMap { hit in
            entriesByPath[hit.path].map { (entry: $0, kind: hit.kind, snippet: hit.snippet?.text) }
        }
    }

    private var nameHits: [VaultEntry] {
        matches.filter { $0.kind != .byText }.map(\.entry)
    }

    private var contentHits: [TextHit] {
        matches.filter { $0.kind == .byText }.map { TextHit(entry: $0.entry, snippet: $0.snippet) }
    }

    private var showCreateRow: Bool {
        offersCreate(query: needle, names: notes.map(\.title))
    }

    /// Images whose file name matches the query (core `rank_names`), best first, for quick-open.
    private var mediaHits: [VaultEntry] {
        guard !isCommandMode, !needle.isEmpty else { return [] }
        return rankNames(query: needle, names: media.map(\.title)).map { media[Int($0)] }
    }

    private var commands: [PaletteCommand] {
        PaletteCommand.all(
            for: currentNote,
            hasPanelHost: onPanelTab != nil,
            hasPending: pendingCount > 0,
            hasFormatHost: onFormat != nil
        )
            .filter { needle.isEmpty || commandMatches(query: needle, label: $0.title) }
    }

    var body: some View {
        NavigationStack {
            List {
                if isCommandMode {
                    commandSection
                } else if needle.isEmpty {
                    Section {
                        ForEach(recent) { entry in
                            noteButton(entry)
                        }
                    } header: {
                        InkSectionTitle("Recent")
                    }
                } else if parsed.mode == "date" {
                    Section {
                        Button("Today's note") { openToday() }
                        ForEach(contentHits) { hit in
                            noteButton(hit.entry, snippet: hit.snippet)
                        }
                    } header: {
                        InkSectionTitle("Names")
                    } footer: {
                        if nameHits.isEmpty, contentHits.isEmpty {
                            Text("No matches")
                        }
                    }
                } else {
                    if !nameHits.isEmpty || !mediaHits.isEmpty || showCreateRow {
                        Section {
                            ForEach(nameHits) { entry in
                                noteButton(entry)
                            }
                            ForEach(mediaHits) { entry in
                                mediaButton(entry)
                            }
                            if showCreateRow {
                                Button("Create «\(needle)»") { create() }
                            }
                        } header: {
                            InkSectionTitle("Names")
                        } footer: {
                            if nameHits.isEmpty, contentHits.isEmpty, mediaHits.isEmpty {
                                Text("No matches")
                            }
                        }
                    }
                    if !contentHits.isEmpty {
                        Section {
                            ForEach(contentHits) { hit in
                                noteButton(hit.entry, snippet: hit.snippet)
                            }
                        } header: {
                            InkSectionTitle("Content")
                        }
                    }
                    if nameHits.isEmpty, contentHits.isEmpty, mediaHits.isEmpty, !showCreateRow {
                        Section {
                            Text("No matches")
                                .font(InkType.body)
                                .foregroundStyle(InkColor.faint)
                        }
                    }
                }

                if let error {
                    Section {
                        Text(error)
                            .font(InkType.caption)
                            .foregroundStyle(InkColor.red)
                    }
                }
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .background(InkColor.ground)
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search notes, or type > for commands")
            .navigationTitle("Search")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .task {
                query = initialQuery
                reload()
            }
        }
    }

    // MARK: Commands

    @ViewBuilder
    private var commandSection: some View {
        // The core lists the commands section by section: consecutive rows share a group.
        let groups = commands.reduce(into: [(title: String, rows: [PaletteCommand])]()) { groups, command in
            if groups.last?.title == command.group {
                groups[groups.count - 1].rows.append(command)
            } else {
                groups.append((title: command.group, rows: [command]))
            }
        }
        ForEach(groups, id: \.title) { group in
            Section {
                ForEach(group.rows) { command in
                    Button { run(command) } label: {
                        // A command is not a link: ink text, with its symbol in the icon colour, as the note rows.
                        HStack(spacing: 12) {
                            Image(systemName: command.symbol)
                                .frame(width: InkMetrics.markerIconSize)
                                .foregroundStyle(InkColor.icon)
                                .accessibilityHidden(true)
                            Text(command.title)
                                .font(InkType.rowTitle)
                                .foregroundStyle(InkColor.ink)
                        }
                        .frame(minHeight: InkMetrics.rowMinHeight)
                    }
                }
            } header: {
                InkSectionTitle(group.title)
            }
        }
        if commands.isEmpty {
            Section {
                Text("No matches")
                    .font(InkType.body)
                    .foregroundStyle(InkColor.faint)
            }
        }
    }

    private func noteButton(_ entry: VaultEntry, snippet: String? = nil) -> some View {
        Button {
            onOpen(.note(entry.url))
        } label: {
            NoteRow(entry: entry, snippet: snippet)
        }
    }

    /// Quick-open for an image: each file type opens in its own screen.
    private func mediaButton(_ entry: VaultEntry) -> some View {
        Button {
            onOpen(.image(entry.url))
        } label: {
            HStack(spacing: 12) {
                Image(systemName: "photo")
                    .frame(width: InkMetrics.markerIconSize)
                    .foregroundStyle(InkColor.icon)
                Text(entry.title)
                    .font(InkType.rowTitle)
                    .foregroundStyle(InkColor.ink)
                    .lineLimit(1)
                Spacer(minLength: 8)
                Text(InkFormat.age(entry.modified))
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.faint)
            }
            .frame(minHeight: InkMetrics.rowMinHeight)
        }
    }

    // MARK: Data

    private func reload() {
        pendingCount = currentNote.map { vault.pendingCount(for: $0) } ?? 0
        do {
            notes = try vault.allNotes()
            media = try vault.allImages()
            entriesByPath = Dictionary(uniqueKeysWithValues: notes.compactMap { entry in
                vault.relativePath(of: entry.url).map { ($0, entry) }
            })
            try vault.rebuildIndex()
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func run(_ command: PaletteCommand) {
        do {
            switch command.action {
            case .today:
                onOpen(.note(try vault.openToday()))
            case .newNote:
                guard let root = vault.vaultURL else { throw VaultError.noVault }
                onOpen(.note(try vault.createNote(at: vault.newNoteURL(in: root))))
            case .settings:
                onOpen(.settings)
            case .trash:
                onOpen(.trash)
            case .saveVersion:
                guard let note = currentNote else { throw VaultError.noVault }
                if try vault.saveVersion(of: note) == nil {
                    error = "Already saved: nothing changed."
                }
            case .showPanel(let tab):
                onPanelTab?(tab)
                dismiss()
            case .format(let format):
                onFormat?(format)
                dismiss()
            case .resolveAll(let accept):
                // The same call as the review sheet's Accept all / Reject all (PendingSheet.resolveAll).
                guard let note = currentNote else { throw VaultError.noVault }
                try vault.resolveAllPending(for: note, accept: accept)
                NotificationCenter.default.post(name: .inkunoNoteChanged, object: note)
                dismiss()
            }
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func openToday() {
        do {
            onOpen(.note(try vault.openToday()))
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func create() {
        do {
            guard let root = vault.vaultURL else { throw VaultError.noVault }
            // Without the characters a file name refuses (core `note_file_stem`).
            guard let name = noteFileStem(typed: needle) else {
                error = "“\(needle)” cannot be a note name."
                return
            }
            let url = try vault.createNote(at: root.appendingPathComponent(name).appendingPathExtension("md"))
            onOpen(.note(url))
        } catch {
            self.error = error.localizedDescription
        }
    }
}

/// One `>` command of the palette: the core's row (`palette_commands`: id, section, title), with the
/// action and SF Symbol its id stands for here.
struct PaletteCommand: Identifiable {
    enum Action {
        case today, newNote, settings, trash
        case saveVersion
        case showPanel(PanelTab)
        /// Accept (true) or reject (false) every pending change of the current note.
        case resolveAll(accept: Bool)
        /// Bold, Italic or Heading of the current note, applied by the host (`onFormat`).
        case format(EditorFormat)
    }

    var id: String
    /// The title of the command's section.
    var group: String
    var title: String
    var action: Action

    /// The command for a core row; nil for an id this app does not know.
    init?(_ info: PaletteCommandInfo) {
        guard let action = Self.action(for: info.id) else { return nil }
        id = info.id
        group = info.group
        title = info.title
        self.action = action
    }

    /// The action a core command id names.
    static func action(for id: String) -> Action? {
        switch id {
        case "today": return .today
        case "new-note": return .newNote
        case "settings": return .settings
        case "trash": return .trash
        case "save-version": return .saveVersion
        case "accept-all": return .resolveAll(accept: true)
        case "reject-all": return .resolveAll(accept: false)
        case "bold": return .format(.bold)
        case "italic": return .format(.italic)
        case "heading": return .format(.heading)
        case "show-outline": return .showPanel(.outline)
        case "show-comments": return .showPanel(.comments)
        case "show-versions": return .showPanel(.versions)
        case "show-backlinks": return .showPanel(.backlinks)
        default: return nil
        }
    }

    /// The SF Symbol of the row.
    var symbol: String {
        switch action {
        case .today: return "calendar"
        case .newNote: return "square.and.pencil"
        case .settings: return "gearshape"
        case .trash: return "arrow.uturn.backward"
        case .saveVersion: return "clock.arrow.circlepath"
        case .resolveAll(let accept): return accept ? "checkmark" : "xmark"
        case .format(let format):
            switch format {
            case .bold: return "bold"
            case .italic: return "italic"
            case .heading: return "number"
            }
        case .showPanel(let tab):
            switch tab {
            case .outline: return "list.bullet.indent"
            case .comments: return "text.bubble"
            case .versions: return "clock.arrow.circlepath"
            case .backlinks: return "link"
            }
        }
    }

    /// The commands the core lists for what is open (`palette_commands`): the open note's need
    /// `currentNote`, Accept/Reject all `hasPending`, Bold/Italic/Heading `hasFormatHost`, the panel
    /// tabs `hasPanelHost`.
    static func all(for currentNote: URL?, hasPanelHost: Bool, hasPending: Bool = false, hasFormatHost: Bool = false) -> [PaletteCommand] {
        paletteCommands(
            hasNote: currentNote != nil,
            hasPending: hasPending,
            hasFormatHost: hasFormatHost,
            hasPanelHost: hasPanelHost
        ).compactMap(PaletteCommand.init)
    }
}
