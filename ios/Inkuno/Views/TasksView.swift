import InkunoCore
import SwiftUI

/// The Tasks screen: a filter field that takes the filter words, saved filters as chips, and the open tasks of the
/// vault grouped by the lists of the query. Pushed from Home (the checklist button and "All tasks").
struct TasksView: View {
    @Environment(VaultStore.self) private var vault
    @Binding var path: [Route]

    static let defaultQuery = "today | overdue"

    @State private var query = TasksView.defaultQuery
    @State private var snapshots: [NoteSnapshot] = []
    @State private var saved: [String] = SavedTaskFilters.load()
    @State private var showHelp = false
    @State private var notice: InkNotice?

    private var today: String { DayISO.of(.now) }
    private var presets: [FilterPreset] { filterPresets() }

    /// The lists of the current query over the notes read so far. They are worked out off the main thread when the
    /// notes are read or the query changes, never while SwiftUI draws, so typing and scrolling stay smooth.
    @State private var current = FilterResult(error: nil, groups: [])

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                filterField
                hint(current)
                chips
                results(current)
            }
            .padding(.top, 8)
            .padding(.bottom, 32)
        }
        .background(InkColor.ground)
        .navigationTitle("Tasks")
        .navigationBarTitleDisplayMode(.large)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    showHelp = true
                } label: {
                    Image(systemName: "info.circle")
                }
                .accessibilityLabel("Filter syntax")
            }
        }
        .refreshable { await reload() }
        .task { await reload() }
        // A new query refilters the notes already read; typing on cancels the older run.
        .task(id: query) { await refilter() }
        .inkNotice($notice)
        .sheet(isPresented: $showHelp) {
            FilterHelpSheet()
        }
    }

    // MARK: Parts

    private var filterField: some View {
        HStack(spacing: 9) {
            Image(systemName: "line.3.horizontal.decrease.circle")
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
        .background(InkColor.sheet, in: RoundedRectangle(cornerRadius: InkRadius.field, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: InkRadius.field, style: .continuous)
                .stroke(InkColor.line, lineWidth: 1)
        )
        .padding(.horizontal, InkMetrics.cardMarginH)
    }

    /// The count of open tasks, or the parse error of the query in faint text.
    private func hint(_ result: FilterResult) -> some View {
        HStack(spacing: 8) {
            if let error = result.error {
                Text(error)
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.faint)
            } else {
                let count = result.groups.reduce(0) { $0 + $1.tasks.count }
                Text("\(count) open task\(count == 1 ? "" : "s")")
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.soft)
            }
            Spacer(minLength: 0)
            Button("Syntax") {
                showHelp = true
            }
            .font(InkType.caption)
            .foregroundStyle(InkColor.accent)
        }
        .padding(.horizontal, InkMetrics.cardMarginH + 4)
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
                            .overlay(Capsule().strokeBorder(InkColor.accent, style: StrokeStyle(lineWidth: 1, dash: [4, 3])))
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("tasks.saveFilter")
                }
            }
            .padding(.horizontal, InkMetrics.cardMarginH)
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
                .overlay(Capsule().strokeBorder(InkColor.line, lineWidth: selected ? 0 : 1))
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
                VStack(alignment: .leading, spacing: 8) {
                    if groups.count > 1 {
                        HStack(spacing: 8) {
                            Text(group.label)
                                .font(InkType.scaled(13, role: .code))
                                .foregroundStyle(InkColor.soft)
                            Text("\(group.tasks.count)")
                                .font(InkType.caption)
                                .foregroundStyle(InkColor.faint)
                        }
                        .padding(.horizontal, InkMetrics.cardMarginH + 8)
                    }
                    TaskList(
                        tasks: group.tasks,
                        today: today,
                        emptyText: "No tasks match.",
                        onToggle: toggle,
                        onOpen: open
                    )
                }
            }
        }
    }

    // MARK: Actions

    private func reload() async {
        snapshots = await TaskBook.shared.snapshots(in: vault)
        await refilter()
    }

    /// Filters the notes read for the query in the background, and keeps the result only if the query and the notes
    /// are still the ones it was worked out for.
    private func refilter() async {
        let (query, snapshots, today) = (query, snapshots, today)
        let result = await Task.detached(priority: .userInitiated) {
            TaskBook.filter(query, over: snapshots, today: today)
        }.value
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
