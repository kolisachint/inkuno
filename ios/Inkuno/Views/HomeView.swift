import InkunoCore
import SwiftUI

/// The stack root, titled Today: the daily note with its task progress, today's and overdue tasks from all notes,
/// folders, recent notes, and a bottom dock with Search and New note in thumb reach. No tab bar. The file tree and
/// the Tasks screen are push navigation.
struct HomeView: View {
    @Environment(VaultStore.self) private var vault
    @Binding var path: [Route]
    /// Opens the command palette, remembering the note on top (if any) for its This-note commands.
    var openPalette: () -> Void

    @State private var today = DayISO.of(.now)
    @State private var daily: DailyNote?
    @State private var dueTasks: [FoundTask] = []
    @State private var folders: [FolderRow] = []
    @State private var recentNotes: [RecentNote] = []
    @State private var noteCount = 0
    @State private var recall: [RecalledNote] = []
    @State private var notice: InkNotice?
    @State private var error: String?

    /// The daily note as Home shows it: its file, its tasks and the first line of its text.
    private struct DailyNote: Sendable {
        let url: URL
        let modified: Date?
        let tasks: [TaskItem]
        let excerpt: String
    }

    private struct FolderRow: Identifiable, Sendable {
        let url: URL
        let name: String
        let count: Int
        var id: String { url.path }
    }

    /// A row of Recent: a note (by when it was changed) or an HTML page opened in the app (by when it was opened).
    struct RecentNote: Identifiable, Sendable, Equatable {
        let url: URL
        let name: String
        let folder: String
        let modified: Date?
        let excerpt: String
        /// An HTML page: it opens in the page view, and its line reads "HTML page".
        var isPage = false
        var id: String { url.path }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                eyebrow
                dailyCard
                dueSection
                foldersSection
                recentSection
                if !recall.isEmpty {
                    recallSection
                }
                // The pull hint stays (prototype :644). The pull-down opens the palette on Home and in Notes only.
                Text("Pull down on Home or Notes to search and run commands")
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.soft)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: .infinity)
                    .padding(.horizontal, InkMetrics.cardMarginH + 8)
                    .padding(.top, 8)
                    .padding(.bottom, 8)
            }
            // Room under the content for the dock.
            .padding(.bottom, 104)
        }
        .background(InkColor.ground)
        // The big title is the serif one in the content, under the date eyebrow (the prototype's Home header); the
        // navigation bar keeps the small title.
        .navigationTitle("Today")
        .navigationBarTitleDisplayMode(.inline)
        .refreshable {
            // A pull reads again the notes another device changed, in the background, then opens search.
            _ = try? await vault.loadIndex(refresh: true)
            await reload()
            openPalette()
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    path.append(.tasks)
                } label: {
                    Image(systemName: "checklist")
                }
                .accessibilityLabel("Tasks")
                .accessibilityIdentifier("home.tasks")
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
        .overlay(alignment: .bottom) {
            dock
        }
        .inkNotice($notice)
        .task { await reload() }
        // A note left blank is dropped on leave, and a toggle or edit changes the lists, so they recount when the
        // stack pops back to Home. A push does not recount: it runs while the transition plays.
        .onChange(of: path.count) { old, new in
            if new < old { Task { await reload() } }
        }
        .onReceive(NotificationCenter.default.publisher(for: .inkunoVaultChanged)) { _ in
            Task { await reload() }
        }
        .alert("Inkuno", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(error ?? "")
        }
    }

    // MARK: Pure helpers (tested)

    /// The line above the title: the weekday and the day, as the prototype's eyebrow.
    static func weekdayLine(_ date: Date) -> String {
        date.formatted(.dateTime.weekday(.wide).day().month(.wide))
    }

    /// The name of a note's folder from its vault-relative path: "Projects/Inkuno" for `Projects/Inkuno/a.md`,
    /// "Notes" for a note at the top of the vault.
    nonisolated static func folderName(ofPath path: String) -> String {
        guard let slash = path.lastIndex(of: "/") else { return "Notes" }
        return String(path[..<slash])
    }

    /// Recent's rows: the notes changed last and the HTML pages opened last, newest first, `limit` of them.
    nonisolated static func mergedRecent(notes: [RecentNote], pages: [RecentNote], limit: Int = 5) -> [RecentNote] {
        let rows = notes + pages
        return Array(rows.sorted { ($0.modified ?? .distantPast) > ($1.modified ?? .distantPast) }.prefix(limit))
    }

    /// The Recent rows of the pages in `visits` (vault-relative paths under `root`) still on disk.
    nonisolated static func pageRows(_ visits: [RecentPages.Visit], root: URL) -> [RecentNote] {
        visits.compactMap { visit in
            let url = root.appendingPathComponent(visit.path)
            guard FileManager.default.fileExists(atPath: url.path) else { return nil }
            return RecentNote(
                url: url,
                name: url.deletingPathExtension().lastPathComponent,
                folder: folderName(ofPath: visit.path),
                modified: visit.opened,
                excerpt: "HTML page",
                isPage: true
            )
        }
    }

    /// The count line of the daily note: "2 of 5 tasks done", or "No tasks yet".
    static func dailySummary(done: Int, total: Int) -> String {
        total == 0 ? "No tasks yet" : "\(done) of \(total) tasks done"
    }

    /// A recall card shows the note's date as day and month, as the prototype does ("21 October").
    /// `days` counts back from `now`'s local day, to the note's date (core `day_month`).
    static func recallDate(days: Int64, now: Date = .now) -> String {
        let parts = Calendar.current.dateComponents([.year, .month, .day], from: now)
        let today = Ymd(year: Int32(parts.year ?? 1970), month: UInt32(parts.month ?? 1), day: UInt32(parts.day ?? 1))
        return dayMonth(today: today, daysBack: days)
    }

    // MARK: Parts

    /// The header: the date eyebrow in the accent colour, above the big serif "Today" title, as the prototype sets them.
    private var eyebrow: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(Self.weekdayLine(.now))
                .font(InkType.scaled(15, weight: .semibold))
                .foregroundStyle(InkColor.accent)
                .padding(.horizontal, InkMetrics.cardMarginH + 4)
                .padding(.top, 4)
                .accessibilityIdentifier("home.eyebrow")
            Text("Today")
                .font(InkType.serif(34, style: .largeTitle))
                .foregroundStyle(InkColor.ink)
                .padding(.horizontal, InkMetrics.cardMarginH + 4)
                .accessibilityAddTraits(.isHeader)
        }
    }

    private var dailyCard: some View {
        let total = daily?.tasks.count ?? 0
        let done = daily?.tasks.filter { $0.done }.count ?? 0
        return Button {
            openToday()
        } label: {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 13) {
                    progressRing(done: done, total: total)
                    VStack(alignment: .leading, spacing: 1) {
                        Text("Daily note")
                            .font(InkType.rowTitle.weight(.semibold))
                            .foregroundStyle(InkColor.ink)
                        Text(dailyLine(done: done, total: total))
                            .font(InkType.caption)
                            .foregroundStyle(InkColor.soft)
                    }
                    Spacer(minLength: 0)
                    Image(systemName: "chevron.right")
                        .font(InkType.scaled(12, weight: .semibold))
                        .foregroundStyle(InkColor.faint)
                }
                if let excerpt = daily?.excerpt, !excerpt.isEmpty {
                    Text(excerpt)
                        .font(InkType.body)
                        .foregroundStyle(InkColor.soft)
                        .lineLimit(3)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.top, 13)
                        .overlay(alignment: .top) {
                            Rectangle().fill(InkColor.line).frame(height: 1)
                        }
                        .padding(.top, 13)
                }
            }
            .padding(InkMetrics.cardPaddingH)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(InkColor.sheet, in: RoundedRectangle(cornerRadius: InkRadius.card, style: .continuous))
            // The prototype's daily card is a white sheet lifted by a soft shadow, with no border.
            .shadow(color: .black.opacity(0.08), radius: 10, y: 4)
        }
        .buttonStyle(.plain)
        .padding(.horizontal, InkMetrics.cardMarginH)
        .padding(.top, 8)
        .padding(.bottom, InkMetrics.cardMarginBottom + 4)
        .accessibilityIdentifier("home.today")
    }

    /// The daily note's line under its title: the task count, then when it was edited, or "Not written yet".
    private func dailyLine(done: Int, total: Int) -> String {
        guard let daily else { return "Not written yet" }
        let edited = InkFormat.age(daily.modified)
        let summary = Self.dailySummary(done: done, total: total)
        return edited.isEmpty ? summary : "\(summary) · edited \(edited)"
    }

    /// The progress ring: the share of the daily note's tasks that are done, with the count in its middle.
    private func progressRing(done: Int, total: Int) -> some View {
        let fraction = total == 0 ? 0 : Double(done) / Double(total)
        return ZStack {
            Circle()
                .stroke(InkColor.line, lineWidth: 4)
            Circle()
                .trim(from: 0, to: fraction)
                .stroke(InkColor.accent, style: StrokeStyle(lineWidth: 4, lineCap: .round))
                .rotationEffect(.degrees(-90))
            Text("\(done)/\(total)")
                .font(InkType.scaled(12, weight: .semibold))
                .monospacedDigit()
                .foregroundStyle(InkColor.ink)
        }
        .frame(width: 46, height: 46)
        .accessibilityHidden(true)
    }

    private var dueSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                InkSectionTitle("Today and overdue")
                Text("\(dueTasks.count)")
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.faint)
                Spacer(minLength: 0)
                Button("All tasks") {
                    path.append(.tasks)
                }
                .font(InkType.caption.weight(.medium))
                .foregroundStyle(InkColor.accent)
                .accessibilityIdentifier("home.allTasks")
            }
            .padding(.horizontal, InkMetrics.cardMarginH + 4)
            TaskList(
                tasks: dueTasks,
                today: today,
                emptyText: "Nothing due today.",
                onToggle: toggle,
                onOpen: open
            )
        }
        .padding(.bottom, 16)
    }

    private var foldersSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            InkSectionTitle("Folders")
                .padding(.horizontal, InkMetrics.cardMarginH + 4)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    if let root = vault.vaultURL {
                        folderChip("All notes", count: noteCount, systemImage: "doc.text") {
                            path.append(.tree(root))
                        }
                    }
                    ForEach(folders) { folder in
                        folderChip(folder.name, count: folder.count, systemImage: "folder") {
                            path.append(.tree(folder.url))
                        }
                    }
                }
                .padding(.horizontal, InkMetrics.cardMarginH)
            }
        }
        .padding(.bottom, 16)
    }

    private func folderChip(_ title: String, count: Int, systemImage: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: systemImage)
                    .font(InkType.scaled(17))
                    .foregroundStyle(InkColor.accent)
                Text(title)
                    .font(InkType.scaled(15, weight: .medium))
                    .foregroundStyle(InkColor.ink)
                Text("\(count)")
                    .font(InkType.scaled(15))
                    .foregroundStyle(InkColor.faint)
            }
            .padding(.horizontal, 15)
            .frame(minHeight: 44)
            .background(InkColor.sheet, in: Capsule())
            .overlay(Capsule().strokeBorder(InkColor.line, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }

    private var recentSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            InkSectionTitle("Recent")
                .padding(.horizontal, InkMetrics.cardMarginH + 4)
            VStack(alignment: .leading, spacing: 0) {
                ForEach(recentNotes) { note in
                    Button {
                        path.append(note.isPage ? .page(note.url) : .note(note.url))
                    } label: {
                        VStack(alignment: .leading, spacing: 3) {
                            HStack(spacing: 8) {
                                if note.isPage {
                                    Image(systemName: "globe")
                                        .font(InkType.caption)
                                        .foregroundStyle(InkColor.faint)
                                        .accessibilityLabel("HTML page")
                                }
                                Text(note.name)
                                    .font(InkType.rowTitle)
                                    .foregroundStyle(InkColor.ink)
                                    .lineLimit(1)
                                Spacer(minLength: 4)
                                Text(InkFormat.age(note.modified))
                                    .font(InkType.caption)
                                    .foregroundStyle(InkColor.faint)
                            }
                            Text(recentLine(note))
                                .font(InkType.caption)
                                .foregroundStyle(InkColor.soft)
                                .lineLimit(2)
                        }
                        .padding(.horizontal, InkMetrics.cardPaddingH)
                        .padding(.vertical, 12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            .background(InkColor.sheet, in: RoundedRectangle(cornerRadius: InkRadius.rowGroup, style: .continuous))
            .padding(.horizontal, InkMetrics.cardMarginH)
        }
        .padding(.bottom, 16)
    }

    /// "Projects · the first line of the note" for a recent note.
    private func recentLine(_ note: RecentNote) -> String {
        note.excerpt.isEmpty ? note.folder : "\(note.folder) · \(note.excerpt)"
    }

    private var recallSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            InkSectionTitle("From a month ago")
                .padding(.horizontal, InkMetrics.cardMarginH + 4)
            recallCards
        }
        .padding(.bottom, 16)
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

    /// The bottom dock: Search (opens the palette) and New note, in thumb reach.
    private var dock: some View {
        HStack(spacing: 10) {
            Button {
                openPalette()
            } label: {
                HStack(spacing: 9) {
                    Image(systemName: "magnifyingglass")
                        .font(InkType.scaled(18))
                    Text("Search notes")
                        .font(InkType.body)
                    Spacer(minLength: 0)
                }
                .foregroundStyle(InkColor.soft)
                .padding(.horizontal, 18)
                .frame(height: 50)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(InkColor.sheet, in: Capsule())
                .overlay(Capsule().strokeBorder(InkColor.line, lineWidth: 1))
                .shadow(color: .black.opacity(0.12), radius: 12, y: 6)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("home.dock.search")

            Button {
                newNote()
            } label: {
                Image(systemName: "square.and.pencil")
                    .font(InkType.scaled(22, weight: .medium))
                    .foregroundStyle(InkColor.onAccent)
                    .frame(width: 50, height: 50)
                    .background(InkColor.accent, in: Circle())
                    .shadow(color: .black.opacity(0.12), radius: 12, y: 6)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("New note")
            .accessibilityIdentifier("home.dock.newNote")
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 8)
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

    private func open(_ found: FoundTask) {
        guard let url = vault.noteURL(path: found.path) else { return }
        path.append(.linked(url, line: Int(found.task.line)))
    }

    private func toggle(_ found: FoundTask) {
        Task {
            await TaskTicks.tick(found, in: vault, notice: $notice) { await reload() }
        }
    }

    /// Reads the vault off the main thread and fills every list of Home from it: one walk of the folders, the notes
    /// whose date moved (`TaskBook` keeps the others), the task filter and the index for recall, all in the
    /// background. Only the assignments run on the main thread, so a back swipe or a tap is never held up.
    private func reload() async {
        guard let walk = try? await vault.walkInBackground() else { return }
        let snapshots = await TaskBook.shared.snapshots(in: vault, walk: walk)
        let todayISO = DayISO.of(.now)
        let dailyName = VaultStore.dailyNoteFileName(for: .now)
        let root = vault.vaultURL
        let query = TasksView.defaultQuery
        let lists = await Task.detached(priority: .userInitiated) {
            Self.lists(
                snapshots: snapshots, folders: walk.folders, root: root, dailyName: dailyName, today: todayISO, query: query
            )
        }.value
        today = todayISO
        daily = lists.daily
        dueTasks = lists.due
        let pages = root.map { Self.pageRows(RecentPages(vault: $0).visits(), root: $0) } ?? []
        recentNotes = Self.mergedRecent(notes: lists.recent, pages: pages)
        noteCount = snapshots.count
        folders = lists.folders
        recall = (try? await vault.loadIndex().recall(
            today: CoreDates.ymd(.now), nowUnix: Int64(Date.now.timeIntervalSince1970)
        )) ?? []
    }

    /// What Home lists, worked out from the notes read: off the main thread.
    private struct Lists: Sendable {
        var daily: DailyNote?
        var due: [FoundTask]
        var recent: [RecentNote]
        var folders: [FolderRow]
    }

    nonisolated private static func lists(
        snapshots: [NoteSnapshot], folders: [VaultEntry], root: URL?, dailyName: String, today: String, query: String
    ) -> Lists {
        let daily = snapshots.first(where: { $0.path == dailyName }).map { note in
            DailyNote(
                url: note.url,
                modified: note.modified,
                tasks: tasksInNote(text: note.text),
                excerpt: NoteExcerpt.of(note.text)
            )
        }
        let filtered = TaskBook.filter(query, over: snapshots, today: today)
        let due = filtered.error == nil ? (filtered.groups.first?.tasks ?? []) : []
        let recent = snapshots
            .filter { $0.path != dailyName }
            .sorted { ($0.modified ?? .distantPast) > ($1.modified ?? .distantPast) }
            .prefix(5)
            .map { note in
                RecentNote(
                    url: note.url,
                    name: note.url.deletingPathExtension().lastPathComponent,
                    folder: folderName(ofPath: note.path),
                    modified: note.modified,
                    excerpt: NoteExcerpt.of(note.text)
                )
            }
        // Each folder's count: the notes under it, counted from their paths in one pass.
        var counts: [String: Int] = [:]
        for note in snapshots {
            var parts = note.path.split(separator: "/").dropLast()
            while !parts.isEmpty {
                counts[parts.joined(separator: "/"), default: 0] += 1
                parts = parts.dropLast()
            }
        }
        let rootPath = root.map(VaultStore.canonicalPath)
        let rows = folders.compactMap { entry -> FolderRow? in
            guard let rootPath else { return nil }
            let path = VaultStore.canonicalPath(entry.url)
            guard path.hasPrefix(rootPath + "/") else { return nil }
            let relative = String(path.dropFirst(rootPath.count + 1))
            return FolderRow(url: entry.url, name: relative, count: counts[relative] ?? 0)
        }
        return Lists(daily: daily, due: due, recent: Array(recent), folders: rows.sorted { $0.name < $1.name })
    }

    private func perform(_ work: () throws -> Void) {
        do {
            try work()
        } catch {
            self.error = error.localizedDescription
        }
    }
}
