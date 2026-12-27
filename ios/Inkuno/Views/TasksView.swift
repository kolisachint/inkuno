import InkunoCore
import SwiftUI
import InkunoMarkdown

/// The Tasks screen: a filter field that takes the filter words, saved filters as chips, and the open tasks of the
/// vault grouped by the lists of the query. The Tasks tab's first page (Home's "Open Tasks" switches to it).
struct TasksView: View {
    @Environment(VaultStore.self) private var vault
    @Environment(Navigator.self) private var nav
    @Binding var path: [Route]

    static let defaultQuery = "today | overdue"

    @State private var query = TasksView.defaultQuery
    @State private var snapshots: [NoteSnapshot] = []
    /// The kept read the notes on screen came from (`TasksSnapshot.id`): a list is kept under it, and not under another.
    @State private var readID: UUID?
    @State private var saved: [String] = SavedTaskFilters.load()
    @State private var showHelp = false
    @State private var showAddTask = false
    @State private var notice: InkNotice?

    private var today: String { DayISO.of(.now) }
    private var presets: [FilterPreset] { filterPresets() }

    /// The lists of the current query over the notes read so far. They are worked out off the main thread when the
    /// notes are read or the query changes, never while SwiftUI draws, so typing and scrolling stay smooth.
    @State private var current = FilterResult(error: nil, groups: [])
    /// Every open task of the vault, for the hint's "n of m open tasks". Nil until the notes are read.
    @State private var totalOpen: Int?

    var body: some View {
        ScrollViewReader { proxy in
            content
                // A tap on Tasks in the tab bar while Tasks shows: back to the top.
                .onChange(of: nav.topRequest) { _, request in
                    guard request?.tab == .tasks else { return }
                    withAnimation { proxy.scrollTo(Self.topID, anchor: .top) }
                }
        }
        .background(InkColor.ground)
        // The big title is the serif one in the content, as on Home; the navigation bar keeps the small title.
        .navigationTitle("Tasks")
        .navigationBarTitleDisplayMode(.inline)
        // A tab root hides the system bar (the info button then sits in the title row); pushed Tasks keeps it.
        .toolbar(path.isEmpty ? .hidden : .automatic, for: .navigationBar)
        .toolbar {
            // The prototype has no bar title: a blank principal item hides the "Tasks" above, which stays for Back.
            ToolbarItem(placement: .principal) {
                Color.clear.frame(width: 1, height: 1)
            }
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    showAddTask = true
                } label: {
                    Image(systemName: "plus")
                }
                .accessibilityLabel("Add task")
                .accessibilityIdentifier("tasks.add")
            }
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    showHelp = true
                } label: {
                    Image(systemName: "info.circle")
                }
                .accessibilityLabel("Filter syntax")
            }
        }
        .refreshable { await reload(force: true) }
        // The kept tasks are shown at once; the vault is read again only when it changed or they are older than a minute.
        .onAppear { showCached() }
        .task { await refreshIfNeeded() }
        // Another device's change, or a file action elsewhere in the app: the tasks are read again.
        .onReceive(NotificationCenter.default.publisher(for: .inkunoVaultChanged)) { _ in
            Task { await reload(force: true) }
        }
        // The tab stack stays alive, so the tasks are checked when Tasks is shown again.
        .onChange(of: nav.tab) { _, tab in
            if tab == .tasks { Task { await refreshIfNeeded() } }
        }
        // A new query refilters the notes already read; typing on cancels the older run.
        .task(id: query) { await refilter() }
        .inkNotice($notice)
        .sheet(isPresented: $showHelp) {
            FilterHelpSheet()
        }
        // The add posts `inkunoVaultChanged`, so the tasks are read again.
        .sheet(isPresented: $showAddTask) {
            AddTaskSheet { notice = InkNotice("Added to today's note") }
        }
        .inkTabBar()
    }

    /// The scroll position of the top of Tasks, for a tap on Tasks in the tab bar.
    private static let topID = "tasks.top"

    private var content: some View {
        ScrollView {
            // The prototype's spacing: the title 16 pt above the field, the hint 8 pt under it and 12 pt above the
            // chips, the chips 16 pt above the lists, 28 pt between lists.
            VStack(alignment: .leading, spacing: 0) {
                title
                    .id(Self.topID)
                filterField
                hint(current)
                    .padding(.top, 8)
                    .padding(.bottom, 12)
                chips
                    .padding(.bottom, 16)
                results(current)
            }
            .padding(.top, InkMetrics.pageTopSpacing)
            .padding(.bottom, 32)
        }
    }

    // MARK: Parts

    /// The page's title, as the prototype's `.large`: the serif at 34 pt, -0.02 em, 20 pt in. At the tab root the
    /// add and info buttons sit at the right of the row (the system bar is hidden there); pushed, they stay in the bar.
    private var title: some View {
        HStack(spacing: 8) {
            Text("Tasks")
                .font(InkType.serif(34, style: .largeTitle))
                .tracking(-0.68)
                .foregroundStyle(InkColor.ink)
                .accessibilityAddTraits(.isHeader)
                .accessibilityIdentifier("tasks.title")
            if path.isEmpty {
                Spacer(minLength: 0)
                Button {
                    showAddTask = true
                } label: {
                    Image(systemName: "plus")
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Add task")
                .accessibilityIdentifier("tasks.add")
                Button {
                    showHelp = true
                } label: {
                    Image(systemName: "info.circle")
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Filter syntax")
            }
        }
        .padding(.horizontal, InkMetrics.listMarginH)
        .padding(.bottom, InkMetrics.headerContentSpacing)
    }

    /// The filter field, as the prototype's `.fbox`: 48 pt high, a 13 pt radius, a hairline border.
    private var filterField: some View {
        HStack(spacing: 9) {
            Image(systemName: "line.3.horizontal.decrease.circle")
                .font(InkType.scaled(18))
                .foregroundStyle(InkColor.soft)
            TextField(Self.defaultQuery, text: $query)
                .font(InkType.mono)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.done)
                .accessibilityIdentifier("tasks.filter")
            if !query.isEmpty {
                Button {
                    query = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .foregroundStyle(InkColor.faint)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Clear filter")
            }
        }
        .padding(.horizontal, 14)
        .frame(minHeight: 48)
        .background(InkColor.sheet, in: RoundedRectangle(cornerRadius: InkRadius.filter, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: InkRadius.filter, style: .continuous)
                .strokeBorder(InkColor.hairline, lineWidth: 1)
        )
        .padding(.horizontal, InkMetrics.listMarginH)
    }

    /// The count of open tasks the query finds, of every open task ("3 of 12 open tasks", prototype v6.2), or the parse
    /// error of the query in faint text.
    private func hint(_ result: FilterResult) -> some View {
        HStack(spacing: 8) {
            if let error = result.error {
                Text(error)
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.faint)
            } else {
                let count = result.groups.reduce(0) { $0 + $1.tasks.count }
                Text(Self.hintLine(count: count, total: totalOpen))
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.soft)
            }
            Spacer(minLength: 0)
            Button("Syntax") {
                showHelp = true
            }
            .font(InkType.caption.weight(.medium))
            .foregroundStyle(InkColor.accent)
            .frame(minHeight: 28)
        }
        .padding(.horizontal, 24)
    }

    private var chips: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(presets, id: \.name) { preset in
                    filterChip(preset.name, query: preset.query, removable: false)
                }
                ForEach(saved, id: \.self) { savedQuery in
                    filterChip(savedQuery, query: savedQuery, removable: true)
                }
                if canSave {
                    Button {
                        saved = SavedTaskFilters.adding(query, to: saved)
                        SavedTaskFilters.save(saved)
                    } label: {
                        Label("Save filter", systemImage: "plus")
                            .font(InkType.scaled(15, weight: .medium))
                            .foregroundStyle(InkColor.accent)
                            .padding(.horizontal, 15)
                            .frame(minHeight: 44)
                            .overlay(Capsule().strokeBorder(InkColor.accent.opacity(0.4), style: StrokeStyle(lineWidth: 1, dash: [4, 3])))
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("tasks.saveFilter")
                }
            }
            .padding(.horizontal, InkMetrics.listMarginH)
        }
    }

    /// The current query can be saved when it is not empty and not already a chip.
    private var canSave: Bool {
        let typed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        return !typed.isEmpty && !saved.contains(typed) && !presets.contains { $0.query == typed }
    }

    private func filterChip(_ title: String, query chipQuery: String, removable: Bool) -> some View {
        let selected = chipQuery == query
        return Button {
            query = chipQuery
        } label: {
            Text(title)
                .font(InkType.scaled(15, weight: .medium))
                .foregroundStyle(selected ? InkColor.onAccent : InkColor.ink)
                .padding(.horizontal, 15)
                .frame(minHeight: 44)
                .background(selected ? InkColor.accent : InkColor.sheet, in: Capsule())
                .overlay(Capsule().strokeBorder(selected ? InkColor.accent : InkColor.hairline, lineWidth: 1))
        }
        .buttonStyle(.plain)
        .contextMenu {
            if removable {
                Button("Remove filter", role: .destructive) {
                    saved.removeAll { $0 == chipQuery }
                    SavedTaskFilters.save(saved)
                }
            }
        }
    }

    @ViewBuilder
    private func results(_ result: FilterResult) -> some View {
        if result.error == nil {
            let groups = result.groups
            ForEach(groups.indices, id: \.self) { index in
                let group = groups[index]
                VStack(alignment: .leading, spacing: 0) {
                    // The prototype's `.gh`: the query as a code chip (13 pt mono on the chip ground, a 1 pt rim), its
                    // count beside it in soft text, 24 pt in and 8 pt above its list.
                    if groups.count > 1 {
                        HStack(spacing: 8) {
                            Text(group.label)
                                .font(InkType.scaled(13, role: .code))
                                .foregroundStyle(InkColor.ink)
                                .padding(.horizontal, 5)
                                .padding(.vertical, 1)
                                .background(InkColor.chip, in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                                .overlay(
                                    RoundedRectangle(cornerRadius: 5, style: .continuous)
                                        .strokeBorder(InkColor.chipLine, lineWidth: 1)
                                )
                            Text("\(group.tasks.count)")
                                .font(InkType.caption)
                                .monospacedDigit()
                                .foregroundStyle(InkColor.soft)
                        }
                        .padding(.horizontal, 24)
                        .padding(.top, 2)
                        .padding(.bottom, 8)
                    }
                    TaskList(
                        tasks: group.tasks,
                        today: today,
                        emptyText: "No tasks match.",
                        onToggle: toggle,
                        onOpen: open
                    )
                }
                .padding(.bottom, index < groups.count - 1 ? InkMetrics.listGap : 0)
            }
        }
    }

    /// The hint's count: "3 of 12 open tasks", or "3 open tasks" before the vault's open tasks are counted.
    static func hintLine(count: Int, total: Int?) -> String {
        guard let total else { return "\(count) open task\(count == 1 ? "" : "s")" }
        return "\(count) of \(total) open task\(total == 1 ? "" : "s")"
    }

    // MARK: Actions

    /// Shows the kept tasks, if there are any: the notes, the open count, and the list of the query when it was kept.
    private func showCached() {
        guard let cached = ViewCache.shared.tasks(in: vault) else { return }
        apply(cached.value)
    }

    /// Reads the tasks again unless the kept ones are fresh (`ViewCache.isFresh`). The cached snapshot of the
    /// last launch is decoded off the main thread first (its file holds every note's text) and shown when it
    /// lands, then the vault is read again: the cache seeds the list, it is never the truth.
    private func refreshIfNeeded() async {
        guard !ViewCache.shared.isFresh(ViewCache.shared.tasks(in: vault), in: vault) else { return }
        if let seeded = await ViewCache.shared.seedTasks(in: vault) { apply(seeded.value) }
        await reload()
    }

    /// Assigns the notes and the open count of `read` to the screen, each only where it differs, and takes its read as
    /// the one the lists belong to.
    private func apply(_ read: TasksSnapshot) {
        if snapshots != read.snapshots { snapshots = read.snapshots }
        if totalOpen != read.totalOpen { totalOpen = read.totalOpen }
        readID = read.id
    }

    /// Reads the notes through the shared vault walk (`ViewCache.walk`; `force` walks again even when it is fresh), counts
    /// the open tasks off the main thread, keeps the result in `ViewCache` and shows it, then filters it for the query.
    private func reload(force: Bool = false) async {
        let started = ViewCache.shared.readStamp(in: vault)
        guard let walk = try? await ViewCache.shared.walk(in: vault, force: force) else { return }
        let read = await TaskBook.shared.snapshots(in: vault, walk: walk)
        let totalOpen = await Task.detached(priority: .userInitiated) {
            read.reduce(0) { sum, note in sum + tasksInNote(text: note.text).filter { !$0.done }.count }
        }.value
        let snapshot = TasksSnapshot(snapshots: read, totalOpen: totalOpen)
        // The vault changed during the read: what it read may be older than what another read shows; read again.
        guard started.matches(vault) else { return await reload() }
        ViewCache.shared.setTasks(snapshot, started: started, in: vault)
        apply(snapshot)
        await refilter()
    }

    /// Filters the notes read for the query, in the background, or takes the list kept for it under this read. A list
    /// worked out here is kept under the read, and it is shown only if the query and the notes are still the ones it
    /// was worked out for.
    private func refilter() async {
        guard let read = readID else { return }
        let (query, snapshots, today) = (query, snapshots, today)
        let key = TasksSnapshot.FilterKey(query: query, today: today)
        let result: FilterResult
        if let kept = ViewCache.shared.taskFilter(key, read: read, in: vault) {
            result = kept
        } else {
            result = await Task.detached(priority: .userInitiated) {
                TaskBook.filter(query, over: snapshots, today: today)
            }.value
            ViewCache.shared.setTaskFilter(result, for: key, read: read, in: vault)
        }
        guard !Task.isCancelled, query == self.query, snapshots.count == self.snapshots.count else { return }
        current = result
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
}

/// The filter syntax table (`filterHelp()`), one line per syntax.
private struct FilterHelpSheet: View {
    @Environment(\.dismiss) private var dismiss
    private let lines = filterHelp()

    var body: some View {
        NavigationStack {
            List(lines, id: \.name) { line in
                VStack(alignment: .leading, spacing: 4) {
                    Text(line.name)
                        .font(InkType.mono)
                        .foregroundStyle(InkColor.ink)
                    Text(line.query)
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.soft)
                }
                .padding(.vertical, 2)
            }
            .navigationTitle("Filter syntax")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}
