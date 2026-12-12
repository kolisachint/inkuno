import InkunoCore
import SwiftUI

extension FoundTask {
    /// A key that tells the tasks of a list apart: the note's path and the task's line.
    var key: String { "\(path)#\(task.line)" }

    /// The note's name without its folder or `.md`, as the list shows it under the task.
    var noteName: String {
        URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    }
}

/// The box of a task: a ring coloured by priority (p1 red, p2 amber, p3 blue, none faint), filled with a check when done.
struct TaskBoxMark: View {
    let priority: Int
    let done: Bool

    var body: some View {
        ZStack {
            if done {
                Circle().fill(InkColor.accent)
                Image(systemName: "checkmark")
                    .font(InkType.scaled(11, weight: .bold))
                    .foregroundStyle(InkColor.onAccent)
            } else {
                Circle().strokeBorder(ringColor, lineWidth: priority < 4 ? 1.5 : 1)
            }
        }
        .frame(width: 22, height: 22)
        .accessibilityHidden(true)
    }

    private var ringColor: Color {
        switch priority {
        case 1: return InkColor.alertCaution
        case 2: return InkColor.alertWarning
        case 3: return InkColor.alertNote
        default: return InkColor.faint
        }
    }
}

/// One task: its box ticks it; its text opens the note at the task's line. Shared by Home and the Tasks screen.
struct TaskRow: View {
    let found: FoundTask
    /// The day the due chip is read against (`DayISO.of`).
    let today: String
    let onToggle: () -> Void
    let onOpen: () -> Void

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Button(action: onToggle) {
                TaskBoxMark(priority: Int(found.task.priority), done: found.task.done)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(found.task.done ? "Done. Reopen" : "Mark done")
            .accessibilityIdentifier("task.box")

            Button(action: onOpen) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(found.task.title.isEmpty ? found.task.text : found.task.title)
                        .font(InkType.rowTitle)
                        .foregroundStyle(InkColor.ink)
                        .multilineTextAlignment(.leading)
                    HStack(spacing: 6) {
                        if let due = found.task.due {
                            dueChip(due)
                        }
                        if let repeats = found.task.repeats {
                            TaskPill(text: repeats, symbol: "repeat", ink: InkColor.soft, wash: InkColor.chip)
                        }
                        if found.task.priority < 4 {
                            let ink = TaskPill.priorityInk(Int(found.task.priority))
                            TaskPill(text: "P\(found.task.priority)", symbol: "flag.fill", ink: ink, wash: ink.opacity(0.12))
                        }
                        ForEach(found.task.tags, id: \.self) { tag in
                            TaskPill(text: "#\(tag)", symbol: nil, ink: InkColor.accent, wash: InkColor.accent.opacity(0.10))
                        }
                    }
                    Text(found.noteName)
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.soft)
                        .lineLimit(1)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("task.open")

            Image(systemName: "chevron.right")
                .font(InkType.scaled(12, weight: .semibold))
                .foregroundStyle(InkColor.faint)
                .padding(.top, 14)
                .accessibilityHidden(true)
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 6)
    }

    /// The due date as a chip: red when overdue, accent when today, plain otherwise.
    private func dueChip(_ iso: String) -> some View {
        let overdue = DueLabel.isOverdue(iso, today: today)
        let isToday = iso == today
        let ink: Color = overdue ? InkColor.red : (isToday ? InkColor.accent : InkColor.soft)
        let wash: Color = overdue ? InkColor.red.opacity(0.12) : (isToday ? InkColor.accent.opacity(0.12) : InkColor.chip)
        return TaskPill(text: DueLabel.text(for: iso, today: today), symbol: "calendar", ink: ink, wash: wash)
    }
}

/// A chip under a task's title, as the prototype draws them: a small icon, the text, a soft wash of its colour.
struct TaskPill: View {
    let text: String
    let symbol: String?
    let ink: Color
    let wash: Color

    var body: some View {
        HStack(spacing: 3) {
            if let symbol {
                Image(systemName: symbol)
                    .font(InkType.scaled(9, weight: .semibold))
            }
            Text(text)
                .font(InkType.caption.weight(.medium))
        }
        .foregroundStyle(ink)
        .padding(.horizontal, 6)
        .padding(.vertical, 1)
        .background(wash, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
        .lineLimit(1)
    }

    /// p1 red, p2 amber, p3 blue: the colours of the box ring.
    static func priorityInk(_ priority: Int) -> Color {
        switch priority {
        case 1: return InkColor.alertCaution
        case 2: return InkColor.alertWarning
        default: return InkColor.alertNote
        }
    }
}

/// A card of task rows. Empty text shows when the list has none.
struct TaskList: View {
    let tasks: [FoundTask]
    let today: String
    let emptyText: String
    let onToggle: (FoundTask) -> Void
    let onOpen: (FoundTask) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if tasks.isEmpty {
                Text(emptyText)
                    .font(InkType.caption)
                    .foregroundStyle(InkColor.faint)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(InkMetrics.cardPaddingH)
            } else {
                ForEach(tasks, id: \.key) { found in
                    TaskRow(
                        found: found,
                        today: today,
                        onToggle: { onToggle(found) },
                        onOpen: { onOpen(found) }
                    )
                }
            }
        }
        .padding(.vertical, 4)
        .background(InkColor.sheet, in: RoundedRectangle(cornerRadius: InkRadius.rowGroup, style: .continuous))
        .padding(.horizontal, InkMetrics.cardMarginH)
    }
}

/// Ticks a task from a list. The box is written, then a toast offers Undo, which flips the same line back.
@MainActor
enum TaskTicks {
    /// The keys of the tasks whose box is being written: a tap on one of them meanwhile is ignored.
    private static var inFlight: Set<String> = []

    /// Writes the box of `found` once, checking its text when `expecting` is given. Nil when a flip of the same task is
    /// already in flight, so a second tap changes nothing.
    private static func flipOnce(_ found: FoundTask, expecting: String?, in vault: VaultStore) async throws -> TaskBook.Tick? {
        guard inFlight.insert(found.key).inserted else { return nil }
        defer { inFlight.remove(found.key) }
        return try await TaskBook.shared.flip(path: found.path, line: found.task.line, expecting: expecting, in: vault)
    }

    /// Flips the box of `found` (refused when its line no longer holds that task), shows the toast, then runs `reload`.
    /// A repeating task moves to its next day instead, and its Undo puts the date back.
    static func tick(
        _ found: FoundTask,
        in vault: VaultStore,
        notice: Binding<InkNotice?>,
        reload: @escaping () async -> Void
    ) async {
        do {
            guard let tick = try await flipOnce(found, expecting: found.task.text, in: vault) else { return }
            let message = tick.rolled ? "Done. Moved to its next day" : (tick.done ? "Task done" : "Task reopened")
            notice.wrappedValue = InkNotice(message, duration: 4, actionTitle: "Undo") {
                Task { @MainActor in
                    if tick.rolled {
                        await undoRoll(found, tick: tick, in: vault, notice: notice, reload: reload)
                    } else {
                        await undo(found, in: vault, notice: notice, reload: reload)
                    }
                }
            }
            await reload()
        } catch {
            notice.wrappedValue = InkNotice(error.localizedDescription)
        }
    }

    /// Puts back the due date of a repeating task that a tick moved on.
    static func undoRoll(
        _ found: FoundTask,
        tick: TaskBook.Tick,
        in vault: VaultStore,
        notice: Binding<InkNotice?>,
        reload: @escaping () async -> Void
    ) async {
        do {
            try await TaskBook.shared.undoRoll(path: found.path, line: found.task.line, tick: tick, in: vault)
            await reload()
        } catch {
            notice.wrappedValue = InkNotice(error.localizedDescription)
        }
    }

    /// Flips the same line back, and only if its text is still the task's: a note edited since the tick is left alone,
    /// so the undo never flips a different task.
    static func undo(
        _ found: FoundTask,
        in vault: VaultStore,
        notice: Binding<InkNotice?>,
        reload: @escaping () async -> Void
    ) async {
        do {
            let flipped = try await flipOnce(found, expecting: found.task.text, in: vault)
            guard flipped != nil else { return }
            await reload()
        } catch {
            notice.wrappedValue = InkNotice(error.localizedDescription)
        }
    }
}
