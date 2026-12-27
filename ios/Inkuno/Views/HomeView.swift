import InkunoCore
import SwiftUI
import InkunoMarkdown

/// The Home tab's first page (prototype v6.2): the daily note with its task progress, today's and overdue tasks from
/// all notes, recent notes, and notes from a month ago. New note is in the toolbar; Search, Notes and Tasks are in the
/// tab bar at the bottom.
struct HomeView: View {
    @Environment(VaultStore.self) private var vault
    @Environment(Navigator.self) private var nav
    @Binding var path: [Route]
    /// Opens the command palette, remembering the note on top (if any) for its This-note commands.
    var openPalette: () -> Void

    @State private var today = DayISO.of(.now)
    @State private var daily: DailyNote?
    @State private var dueTasks: [FoundTask] = []
    @State private var recentNotes: [RecentNote] = []
    @State private var recall: [RecalledNote] = []
    @State private var notice: InkNotice?
    @State private var showAddTask = false
    @State private var error: String?
    /// The name sheet or move sheet a Recent row's long-press menu opened (`fileActions`).
    @State private var fileAction: FileAction?

    /// The daily note as Home shows it: its file, its tasks and the first line of its text.
    struct DailyNote: Sendable, Equatable {
        let url: URL
        let modified: Date?
        let tasks: [TaskItem]
        let excerpt: String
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
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    eyebrow
                        .id(Self.topID)
                    dailyCard
                    dueSection
                    recentSection
                    if !recall.isEmpty {
                        recallSection
                    }
                }
                .padding(.bottom, 16)
            }
            // A tap on Home in the tab bar while Home shows: back to the top.
            .onChange(of: nav.topRequest) { _, request in
                guard request?.tab == .home else { return }
                withAnimation { proxy.scrollTo(Self.topID, anchor: .top) }
            }
        }
        .background(InkColor.ground)
        // The big title is the serif one in the content, under the date eyebrow (the prototype's Home header); the
        // navigation bar keeps the small title.
        .navigationTitle("Home")
        .navigationBarTitleDisplayMode(.inline)
        .refreshable {
            // A pull settles the conflict copies a sync left, reads again the notes another device changed, in the
            // background, then opens search.
            if let line = VaultStore.settledNotice(await vault.settleConflictCopies()) {
                notice = InkNotice(line, duration: 4)
            }
            _ = try? await vault.loadIndex(refresh: true)
            await reload(force: true)
            openPalette()
        }
        // A tab root: no system bar above the big title; its compose button sits in the header row (`eyebrow`).
        // The "Home" title above stays for Back words and accessibility, unseen.
        .toolbar(.hidden, for: .navigationBar)
        .inkTabBar()
        .inkNotice($notice)
        .fileActions($fileAction, notice: $notice)
        // The add posts `inkunoVaultChanged`, so the lists are read again.
        .sheet(isPresented: $showAddTask) {
            AddTaskSheet { notice = InkNotice("Added to today's note") }
        }
        // The kept lists are shown at once; the vault is read again only when it changed or the lists are older than a minute.
        .onAppear { showCached() }
        .task { await refreshIfNeeded() }
        // A note left blank is dropped on leave, and a toggle or edit changes the lists, so they are checked when the
        // stack pops back to Home. A push does not check: it runs while the transition plays.
        .onChange(of: path.count) { old, new in
            if new < old { Task { await refreshIfNeeded() } }
        }
        .onReceive(NotificationCenter.default.publisher(for: .inkunoVaultChanged)) { _ in
            Task { await reload(force: true) }
        }
        // Home was left on another tab: its tab stack stays alive, so it is checked when it is shown again.
        .onChange(of: nav.tab) { _, tab in
            if tab == .home { Task { await refreshIfNeeded() } }
        }
        .alert("Inkuno", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(error ?? "")
        }
    }

    /// The scroll position of the top of Home, for a tap on Home in the tab bar.
    private static let topID = "home.top"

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

    /// The header: the date eyebrow in the accent colour, above a row with the big serif "Home" title and the compose
    /// and settings buttons at its right, centred on the title line. As the prototype's `.hhead` sets them (13 pt SemiBold
    /// eyebrow 2 pt above a 38 pt serif title at -0.02 em, 22 pt in). The tab root hides the system bar, so the buttons
    /// live here: compose writes a new note, and the gear opens the Settings screen the Notes tab's list used to link to.
    private var eyebrow: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(Self.weekdayLine(.now))
                .font(InkType.scaled(13, weight: .semibold))
                .foregroundStyle(InkColor.accent)
                .accessibilityIdentifier("home.eyebrow")
            HStack(spacing: 8) {
                Text("Home")
                    .font(InkType.serif(38, style: .largeTitle))
                    .tracking(-0.76)
                    .foregroundStyle(InkColor.ink)
                    .accessibilityAddTraits(.isHeader)
                    .accessibilityIdentifier("home.title")
                Spacer(minLength: 0)
                Button {
                    newNote()
                } label: {
                    Image(systemName: "square.and.pencil")
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("New note")
                .accessibilityIdentifier("home.newNote")
                Button {
                    path.append(.settings)
                } label: {
                    Image(systemName: "gearshape")
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Settings")
                .accessibilityIdentifier("home.settings")
            }
        }
        .padding(.horizontal, 22)
        .padding(.top, InkMetrics.pageTopSpacing)
        .padding(.bottom, InkMetrics.headerContentSpacing)
    }

    /// A section's heading, as the prototype's `.shead h2`: 20 pt SemiBold at -0.015 em, its count beside it in faint
    /// Medium, and an optional action at the right in the accent. 24 pt in, 8 pt above its list.
    private func sectionHead<Trailing: View>(
        _ title: String, count: Int? = nil, @ViewBuilder trailing: () -> Trailing
    ) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text(title)
                .font(InkType.scaled(20, weight: .semibold))
                .tracking(-0.3)
                .foregroundStyle(InkColor.ink)
                .lineLimit(1)
                .accessibilityAddTraits(.isHeader)
            if let count {
                Text("\(count)")
                    .font(InkType.scaled(20, weight: .medium))
                    .monospacedDigit()
                    .foregroundStyle(InkColor.faint)
            }
            Spacer(minLength: 8)
            trailing()
        }
        .frame(minHeight: 32)
        .padding(.horizontal, 24)
        .padding(.bottom, 8)
    }

    /// A section's heading with nothing at its right.
    private func sectionHead(_ title: String, count: Int? = nil) -> some View {
        sectionHead(title, count: count) { EmptyView() }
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
                // The start of the note under a hairline: 13 pt above the rule, 12 pt under it, 15 pt soft at 1.45.
                if let excerpt = daily?.excerpt, !excerpt.isEmpty {
                    Text(excerpt)
                        .font(InkType.scaled(15))
                        .lineSpacing(3)
                        .foregroundStyle(InkColor.soft)
                        .lineLimit(3)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.top, 12)
                        .overlay(alignment: .top) {
                            InkHairline()
                        }
                        .padding(.top, 13)
                }
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(InkColor.sheet, in: RoundedRectangle(cornerRadius: InkRadius.today, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: InkRadius.today, style: .continuous)
                    .strokeBorder(InkColor.hairline, lineWidth: 1)
            )
            // The prototype's `.today`: a white sheet with a hairline border, lifted by `--shadow-menu` (a 1 pt near edge
            // and a soft 28 pt fall).
            .shadow(color: .black.opacity(0.05), radius: 1, y: 1)
            .shadow(color: .black.opacity(0.08), radius: 14, y: 10)
        }
        .buttonStyle(.plain)
        .padding(.horizontal, InkMetrics.listMarginH)
        .padding(.bottom, InkMetrics.listGap)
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
                .stroke(InkColor.hairline, lineWidth: 4)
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
        VStack(alignment: .leading, spacing: 0) {
            sectionHead("Today and overdue", count: dueTasks.count) {
                // The Tasks tab (prototype v6.2 Home: "Open Tasks").
                Button("Open Tasks") {
                    nav.select(.tasks)
                }
                .font(InkType.scaled(15))
                .foregroundStyle(InkColor.accent)
                .frame(minHeight: 36)
                .accessibilityIdentifier("home.allTasks")
                Button {
                    showAddTask = true
                } label: {
                    Image(systemName: "plus")
                        .font(InkType.scaled(17))
                        .foregroundStyle(InkColor.accent)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                // The 44 pt target overlaps the heading's margins, so the heading keeps its size.
                .padding(.vertical, -4)
                .padding(.trailing, -12)
                .accessibilityLabel("Add task")
                .accessibilityIdentifier("home.addTask")
            }
            TaskList(
                tasks: dueTasks,
                today: today,
                emptyText: "Nothing due today.",
                onToggle: toggle,
                onOpen: open
            )
        }
        .padding(.bottom, InkMetrics.listGap)
    }

    /// The notes changed last and the pages opened last, as the prototype's `.nlist`: a card with a hairline border and
    /// a hairline between rows; each row has its name (16 pt SemiBold) and age, then its folder in the accent and the
    /// start of its text (or "HTML page") on one soft line. A page has a globe before its name. Long-press a note for
    /// its menu (`FileItemMenu`), as in the tree.
    private var recentSection: some View {
        let shape = RoundedRectangle(cornerRadius: InkRadius.list, style: .continuous)
        return VStack(alignment: .leading, spacing: 0) {
            sectionHead("Recent")
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(recentNotes.enumerated()), id: \.element.id) { index, note in
                    recentMenu(for: note, row: recentRow(note))
                        .overlay(alignment: .top) {
                            if index > 0 {
                                InkHairline()
                            }
                        }
                }
            }
            .background(InkColor.sheet, in: shape)
            .clipShape(shape)
            .overlay(shape.strokeBorder(InkColor.hairline, lineWidth: 1))
            .padding(.horizontal, InkMetrics.listMarginH)
        }
        .padding(.bottom, InkMetrics.listGap)
    }

    /// One Recent row: a note opens in the editor, a page in the page view.
    private func recentRow(_ note: RecentNote) -> some View {
        Button {
            path.append(note.isPage ? .page(note.url) : .note(note.url))
        } label: {
            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    if note.isPage {
                        Image(systemName: "globe")
                            .font(InkType.scaled(13))
                            .foregroundStyle(InkColor.faint)
                            .accessibilityHidden(true)
                    }
                    Text(note.name)
                        .font(InkType.scaled(16, weight: .semibold))
                        .foregroundStyle(InkColor.ink)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    Text(InkFormat.age(note.modified))
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.faint)
                }
                HStack(spacing: 0) {
                    Text(note.folder)
                        .font(InkType.scaled(14, weight: .medium))
                        .foregroundStyle(InkColor.accent)
                        .lineLimit(1)
                        .layoutPriority(1)
                    if !note.excerpt.isEmpty {
                        Text(" · \(note.excerpt)")
                            .font(InkType.scaled(14))
                            .foregroundStyle(InkColor.soft)
                            .lineLimit(1)
                    }
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    /// A Recent row with the note's long-press menu: Rename, Move…, Duplicate, Copy link, Move to Trash. An HTML page
    /// has none.
    @ViewBuilder
    private func recentMenu(for note: RecentNote, row: some View) -> some View {
        if note.isPage {
            row
        } else {
            row.contextMenu {
                FileItemMenu(isFolder: false) { perform($0, on: note.url) }
            }
        }
    }

    private var recallSection: some View {
        VStack(alignment: .leading, spacing: 0) {
            sectionHead("From a month ago")
            recallCards
        }
        .padding(.bottom, InkMetrics.listGap)
    }

    private var recallCards: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: InkMetrics.gridGap) {
                ForEach(recall, id: \.path) { note in
                    Button {
                        if let url = vault.noteURL(path: note.path) { path.append(.note(url)) }
                    } label: {
                        // The prototype's `.rc` card: 15 pt name, 13 pt soft date, a hairline border and no shadow.
                        VStack(alignment: .leading, spacing: 6) {
                            Text(note.name)
                                .font(InkType.scaled(15, weight: .semibold))
                                .foregroundStyle(InkColor.ink)
                                .lineLimit(2)
                            Spacer(minLength: 0)
                            Text(Self.recallDate(days: note.days))
                                .font(InkType.caption)
                                .foregroundStyle(InkColor.soft)
                        }
                        .padding(EdgeInsets(top: 14, leading: 16, bottom: 14, trailing: 16))
                        .frame(width: InkMetrics.recallWidth, height: 104, alignment: .topLeading)
                        .background(InkColor.sheet, in: RoundedRectangle(cornerRadius: InkRadius.card, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: InkRadius.card, style: .continuous)
                                .strokeBorder(InkColor.hairline, lineWidth: 1)
                        )
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, InkMetrics.listMarginH)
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
            path.append(.note(try FileOps.newNote(in: root, vault: vault)))
        }
    }

    /// Runs what a Recent row's long-press menu asked for on the note at `url`. The lists reload on the vault's change.
    private func perform(_ item: FileMenuItem, on url: URL) {
        switch item {
        case .rename:
            fileAction = .rename(url)
        case .move:
            fileAction = .move(url)
        case .duplicate:
            perform { try FileOps.duplicate(url, vault: vault) }
        case .copyLink:
            FileOps.copyLink(url, vault: vault, notice: $notice)
        case .trash:
            perform { try FileOps.trash(url, vault: vault, notice: $notice) }
        case .newNote, .newFolder:
            break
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

    /// Shows the kept lists of Home, if there are any. Only assignments that differ are made.
    private func showCached() {
        guard let cached = ViewCache.shared.home(in: vault) else { return }
        show(cached.value)
    }

    /// Reads Home again unless the kept lists are fresh (`ViewCache.isFresh`): when the vault changed, or they are older
    /// than a minute, the lists are read in the background and swapped in where they differ.
    private func refreshIfNeeded() async {
        let cached = ViewCache.shared.home(in: vault)
        // A new day changes the Today card and the due list, whatever the age of the kept read.
        guard !ViewCache.shared.isFresh(cached, in: vault) || cached?.value.today != DayISO.of(.now) else { return }
        await reload()
    }

    /// Reads the vault off the main thread and fills every list of Home from it: one walk of the folders (shared with
    /// Tasks and the Notes count, `ViewCache.walk`), the notes whose date moved (`TaskBook` keeps the others), the task
    /// filter and the index for recall, all in the background. The result is kept in `ViewCache` and shown. `force`
    /// walks the folders again even when the kept walk is fresh (a pull to refresh). Only the assignments run on the main
    /// thread, so a back swipe or a tap is never held up.
    private func reload(force: Bool = false) async {
        let started = ViewCache.shared.readStamp(in: vault)
        guard let walk = try? await ViewCache.shared.walk(in: vault, force: force) else { return }
        let snapshots = await TaskBook.shared.snapshots(in: vault, walk: walk)
        let todayISO = DayISO.of(.now)
        let day = CoreDates.ymd(.now)
        let query = TasksView.defaultQuery
        let lists = await Task.detached(priority: .userInitiated) {
            Self.lists(snapshots: snapshots, day: day, today: todayISO, query: query)
        }.value
        let recall = (try? await vault.loadIndex().recall(
            today: CoreDates.ymd(.now), nowUnix: Int64(Date.now.timeIntervalSince1970)
        )) ?? []
        let home = HomeSnapshot(
            today: todayISO, daily: lists.daily, dueTasks: lists.due, noteRows: lists.recent, recall: recall
        )
        // The vault changed during the read: what it read may be older than what another read shows; read again.
        guard started.matches(vault) else { return await reload() }
        ViewCache.shared.setHome(home, started: started, in: vault)
        show(home)
    }

    /// Assigns the lists of `home` to the screen, each one only where it differs from what is shown. The pages opened
    /// last are read now (opening a page does not change the vault), and merged with the notes of `home`.
    private func show(_ home: HomeSnapshot) {
        if today != home.today { today = home.today }
        if daily != home.daily { daily = home.daily }
        if dueTasks != home.dueTasks { dueTasks = home.dueTasks }
        let rows = recentRows(home)
        if recentNotes != rows { recentNotes = rows }
        if recall != home.recall { recall = home.recall }
    }

    /// The Recent rows of `home`: its notes merged with the HTML pages opened last that are still on disk.
    private func recentRows(_ home: HomeSnapshot) -> [RecentNote] {
        let pages = vault.vaultURL.map { Self.pageRows(RecentPages(vault: $0).visits(), root: $0) } ?? []
        return Self.mergedRecent(notes: home.noteRows, pages: pages)
    }

    /// What Home lists, worked out from the notes read: off the main thread.
    private struct Lists: Sendable {
        var daily: DailyNote?
        var due: [FoundTask]
        var recent: [RecentNote]
    }

    nonisolated private static func lists(
        snapshots: [NoteSnapshot], day: Ymd, today: String, query: String
    ) -> Lists {
        let dailyPath = findDailyNote(paths: snapshots.map(\.path), day: day)
        let daily = snapshots.first(where: { $0.path == dailyPath }).map { note in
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
            .filter { $0.path != dailyPath }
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
        return Lists(daily: daily, due: due, recent: Array(recent))
    }

    private func perform(_ work: () throws -> Void) {
        do {
            try work()
        } catch {
            self.error = error.localizedDescription
        }
    }
}
