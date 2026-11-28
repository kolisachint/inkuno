import InkunoCore
import SwiftUI

/// The stack root: Today, New note, Search and Notes, then recall cards from a month ago.
/// No tab bar. The file tree is push navigation.
struct HomeView: View {
    @Environment(VaultStore.self) private var vault
    @Binding var path: [Route]
    /// Opens the command palette, remembering the note on top (if any) for its This-note commands.
    var openPalette: () -> Void

    @State private var recall: [RecalledNote] = []
    @State private var todaySubtitle = Self.notWrittenYet
    @State private var noteCount = 0
    @State private var error: String?

    private let columns = [
        GridItem(.flexible(), spacing: InkMetrics.gridGap),
        GridItem(.flexible(), spacing: InkMetrics.gridGap),
    ]

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                writeCard
                tiles
                if !recall.isEmpty {
                    InkSectionTitle("From a month ago")
                        .padding(.horizontal, InkMetrics.cardMarginH + 4)
                        .padding(.top, 8)
                        .padding(.bottom, 8)
                    recallCards
                }
                // The pull hint stays even when there is nothing to reread (prototype :644). The pull-down
                // opens the palette on Home and in Notes only.
                Text("Pull down on Home or Notes to search and run commands")
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.soft)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: .infinity)
                    .padding(.horizontal, InkMetrics.cardMarginH + 8)
                    .padding(.top, recall.isEmpty ? 8 : 12)
                    .padding(.bottom, 8)
            }
            .padding(.bottom, 24)
        }
        .background(InkColor.ground)
        .navigationTitle("Inkuno")
        .navigationBarTitleDisplayMode(.large)
        .refreshable {
            try? vault.rebuildIndex()
            reloadRecall()
            openPalette()
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    openPalette()
                } label: {
                    Image(systemName: "magnifyingglass")
                }
                .accessibilityLabel("Search")
            }
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    path.append(.settings)
                } label: {
                    Image(systemName: "gearshape")
                }
                .accessibilityLabel("Settings")
            }
        }
        .onAppear(perform: reloadRecall)
        // A note left blank is dropped on leave, and a pushed note changes the count while it is
        // open: the tiles recount on every navigation, not just on first appear. The vault posts
        // after a drop too, so a recount that ran before the leave's discard runs again after it.
        .onChange(of: path) { _, _ in reloadRecall() }
        .onReceive(NotificationCenter.default.publisher(for: .inkunoVaultChanged)) { _ in reloadRecall() }
        .alert("Inkuno", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(error ?? "")
        }
    }

    /// The Today tile's subtitle: the daily note's title, or "Not written yet" (prototype :636).
    static func todaySubtitle(todayTitle: String?) -> String {
        todayTitle ?? notWrittenYet
    }

    private static let notWrittenYet = "Not written yet"

    /// The date a recall card shows, as the prototype does: day and month, no weekday ("21 October"). `days`
    /// counts back from `now`, to the note's date.
    static func recallDate(days: Int64, now: Date = .now) -> String {
        let date = Calendar.current.date(byAdding: .day, value: -Int(days), to: now) ?? now
        return recallDay.string(from: date)
    }

    /// English month names whatever the device language, as the app's interface is English for now.
    private static let recallDay: DateFormatter = {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.dateFormat = "d MMMM"
        return formatter
    }()

    /// The Notes tile's subtitle: "N notes" (prototype :639).
    static func notesSubtitle(count: Int) -> String {
        "\(count) notes"
    }

    private var writeCard: some View {
        Button {
            openToday()
        } label: {
            HStack(spacing: 10) {
                Image(systemName: "square.and.pencil")
                    .font(.system(size: 20))
                    .foregroundStyle(InkColor.soft)
                Text("Write here…")
                    .font(InkType.rowTitle)
                    .foregroundStyle(InkColor.soft)
                Spacer()
            }
            .padding(.horizontal, InkMetrics.cardPaddingH)
            .padding(.vertical, InkMetrics.cardPaddingV)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(InkColor.sheet, in: RoundedRectangle(cornerRadius: InkRadius.card, style: .continuous))
        }
        .buttonStyle(.plain)
        .padding(.horizontal, InkMetrics.cardMarginH)
        .padding(.top, 8)
        .padding(.bottom, InkMetrics.cardMarginBottom)
        .accessibilityIdentifier("home.write")
    }

    private var tiles: some View {
        LazyVGrid(columns: columns, spacing: InkMetrics.gridGap) {
            tile("Today", subtitle: todaySubtitle, systemImage: "calendar", id: "today") { openToday() }
            tile("New note", subtitle: "In Notes", systemImage: "square.and.pencil", id: "newNote") { newNote() }
            tile("Search", subtitle: "Or pull down", systemImage: "magnifyingglass", id: "search") { openPalette() }
            tile("Notes", subtitle: Self.notesSubtitle(count: noteCount), systemImage: "folder", id: "notes") { openNotes() }
        }
        .padding(.horizontal, InkMetrics.cardMarginH)
        .padding(.bottom, InkMetrics.cardMarginBottom)
    }

    private func tile(_ title: String, subtitle: String, systemImage: String, id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 4) {
                Image(systemName: systemImage)
                    .font(.system(size: 20, weight: .medium))
                    .foregroundStyle(InkColor.accent)
                Spacer(minLength: 0)
                Text(title)
                    .font(InkType.rowTitle)
                    .fontWeight(.semibold)
                    .foregroundStyle(InkColor.ink)
                Text(subtitle)
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.soft)
                    .lineLimit(1)
            }
            .padding(InkMetrics.cardPaddingH)
            // Spec: tile min height 112pt, radius 16 (radius is `InkRadius.card`).
            .frame(maxWidth: .infinity, minHeight: 112, alignment: .leading)
            .background(InkColor.sheet, in: RoundedRectangle(cornerRadius: InkRadius.card, style: .continuous))
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("home.tile.\(id)")
    }

    private var recallCards: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: InkMetrics.gridGap) {
                ForEach(recall, id: \.path) { note in
                    Button {
                        if let url = vault.noteURL(path: note.path) { path.append(.note(url)) }
                    } label: {
                        VStack(alignment: .leading, spacing: 6) {
                            Text(note.name)
                                .font(InkType.rowTitle)
                                .foregroundStyle(InkColor.ink)
                                .lineLimit(2)
                            Spacer(minLength: 0)
                            Text(Self.recallDate(days: note.days))
                                .font(InkType.caption)
                                .foregroundStyle(InkColor.faint)
                        }
                        .padding(InkMetrics.cardPaddingH)
                        .frame(width: InkMetrics.recallWidth, height: 104, alignment: .topLeading)
                        .background(InkColor.sheet, in: RoundedRectangle(cornerRadius: InkRadius.card, style: .continuous))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, InkMetrics.cardMarginH)
        }
    }

    // MARK: Actions

    private func openToday() {
        perform {
            path.append(.note(try vault.openToday()))
        }
    }

    private func newNote() {
        perform {
            guard let root = vault.vaultURL else { throw VaultError.noVault }
            let url = try vault.createNote(at: vault.newNoteURL(in: root))
            path.append(.note(url))
        }
    }

    private func openNotes() {
        guard let root = vault.vaultURL else { return }
        path.append(.tree(root))
    }

    /// The daily note's title when it is on disk already; nil when it is not written yet.
    private func todayTitle() -> String? {
        guard let root = vault.vaultURL else { return nil }
        let url = root.appendingPathComponent(VaultStore.dailyNoteFileName(for: .now))
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        return url.deletingPathExtension().lastPathComponent
    }

    private func reloadRecall() {
        recall = (try? vault.recalledNotes()) ?? []
        noteCount = (try? vault.allNotes().count) ?? 0
        todaySubtitle = Self.todaySubtitle(todayTitle: todayTitle())
    }

    private func perform(_ work: () throws -> Void) {
        do {
            try work()
        } catch {
            self.error = error.localizedDescription
        }
    }
}
