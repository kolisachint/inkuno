import InkunoCore
import SwiftUI
import InkunoMarkdown

/// One file the backlink picker offers: a note, an HTML page or a picture of the vault, by its vault-relative path.
struct BacklinkChoice: Identifiable, Hashable {
    /// What the file is: the order of the list, its row's symbol and the link it gets.
    enum Kind: Int, Hashable {
        case note, page, image
    }

    /// The file itself.
    let url: URL
    /// What the file is.
    let kind: Kind
    /// The file's path from the vault's root, `/` separated (`ideas/plan.md`).
    let relativePath: String

    var id: String { relativePath }

    /// What the row shows and the search matches: a note by its name, a page or a picture by its file name, so that
    /// `plan.png` and the note `plan` read apart.
    var name: String {
        let file = (relativePath as NSString).lastPathComponent
        return kind == .note ? (file as NSString).deletingPathExtension : file
    }

    /// The folder the file is in, vault-relative; empty at the vault's root.
    var folder: String {
        Self.folder(of: relativePath)
    }

    /// The SF Symbol of the row.
    var symbol: String {
        switch kind {
        case .note: return "doc.text"
        case .page: return "globe"
        case .image: return "photo"
        }
    }

    /// The folder part of a vault-relative path: `ideas/a/plan.md` is `ideas/a`; a file at the root gives "".
    static func folder(of relativePath: String) -> String {
        guard let slash = relativePath.lastIndex(of: "/") else { return "" }
        return String(relativePath[..<slash])
    }

    /// The Markdown written in the note at `noteRelativePath` (nil for a note outside the vault: from the vault's
    /// root): `[name](path)` for a note or a page, `![name](path)` for a picture, the path relative to the note's
    /// folder and percent-encoded, as the desktop's picker writes it (core `backlinkMarkdown`).
    func markdown(fromNote noteRelativePath: String?) -> String {
        backlinkMarkdown(
            fromFolderRel: noteRelativePath.map(Self.folder(of:)) ?? "",
            targetRel: relativePath
        )
    }

    /// The choices whose name matches `query`, best first (core `rankNames`: a substring, then a subsequence;
    /// accents and case aside); at equal score, in the given order. An empty query keeps them all.
    static func matching(_ choices: [BacklinkChoice], query: String) -> [BacklinkChoice] {
        let needle = query.trimmingCharacters(in: .whitespaces)
        guard !needle.isEmpty else { return choices }
        return rankNames(query: needle, names: choices.map(\.name)).map { choices[Int($0)] }
    }

    /// The order of the list: the notes, then the pages, then the pictures, each by name, then by path.
    static func ordered(_ choices: [BacklinkChoice]) -> [BacklinkChoice] {
        choices.sorted { a, b in
            if a.kind != b.kind { return a.kind.rawValue < b.kind.rawValue }
            let order = a.name.localizedStandardCompare(b.name)
            if order != .orderedSame { return order == .orderedAscending }
            return a.relativePath < b.relativePath
        }
    }
}

/// The backlink picker the slash sheet's Backlink opens: the vault's notes, HTML pages and pictures, filtered as the
/// search field is typed in. Picking one hands its Markdown link, relative to the note, to `onPick`.
struct BacklinkPicker: View {
    @Environment(VaultStore.self) private var vault
    @Environment(\.dismiss) private var dismiss

    /// The note the link is written in: the link is relative to its folder, and the note itself is not offered.
    let noteURL: URL
    /// Called with the Markdown of the picked file; the presenter closes the sheet and writes it at the caret.
    let onPick: (String) -> Void

    @State private var query = ""
    @State private var choices: [BacklinkChoice] = []
    /// The vault is being listed: "No matches" waits for it.
    @State private var loading = true
    @State private var error: String?

    /// The rows the search shows.
    private var shown: [BacklinkChoice] {
        BacklinkChoice.matching(choices, query: query)
    }

    var body: some View {
        NavigationStack {
            List {
                if let error {
                    Section {
                        Text(error)
                            .font(InkType.caption)
                            .foregroundStyle(InkColor.red)
                    }
                }
                Section {
                    ForEach(shown) { choice in
                        Button {
                            onPick(choice.markdown(fromNote: vault.relativePath(of: noteURL)))
                        } label: {
                            row(choice)
                        }
                    }
                } footer: {
                    if !loading, shown.isEmpty {
                        Text("No matches")
                    }
                }
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .background(InkColor.ground)
            .searchable(
                text: $query,
                placement: .navigationBarDrawer(displayMode: .always),
                prompt: "Search notes, pages and pictures"
            )
            .navigationTitle("Backlink")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
            }
            .task { await reload() }
        }
    }

    /// A file's row: its kind's symbol, its name, and the folder it is in when it is not at the vault's root.
    private func row(_ choice: BacklinkChoice) -> some View {
        HStack(spacing: 12) {
            Image(systemName: choice.symbol)
                .frame(width: InkMetrics.markerIconSize)
                .foregroundStyle(InkColor.icon)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(choice.name)
                    .font(InkType.rowTitle)
                    .foregroundStyle(InkColor.ink)
                    .lineLimit(1)
                if !choice.folder.isEmpty {
                    Text(choice.folder)
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.faint)
                        .lineLimit(1)
                }
            }
        }
        .frame(minHeight: InkMetrics.rowMinHeight)
        .accessibilityElement(children: .combine)
    }

    /// Lists the vault's notes, pages and pictures off the main thread (`walkInBackground`), the open note left out.
    private func reload() async {
        do {
            let walk = try await vault.walkInBackground()
            let notePath = vault.relativePath(of: noteURL)
            let groups: [([VaultEntry], BacklinkChoice.Kind)] = [
                (walk.notes, .note),
                (walk.pages, .page),
                (walk.images, .image),
            ]
            var found: [BacklinkChoice] = []
            for (entries, kind) in groups {
                for entry in entries {
                    guard let rel = vault.relativePath(of: entry.url), rel != notePath else { continue }
                    found.append(BacklinkChoice(url: entry.url, kind: kind, relativePath: rel))
                }
            }
            choices = BacklinkChoice.ordered(found)
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
        loading = false
    }
}
