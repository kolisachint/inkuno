import SwiftUI
import InkunoMarkdown

/// The quick entry for a task: one field, Cancel and Add. The task goes to the end of today's daily note
/// (`TaskBook.addToday`), so it shows in the task lists by itself. An error keeps the sheet and what was typed.
struct AddTaskSheet: View {
    /// Runs once the task is written, before the sheet goes.
    var onAdded: () -> Void

    @Environment(VaultStore.self) private var vault
    @Environment(\.dismiss) private var dismiss
    @State private var entry = ""
    @State private var error: String?
    /// The write is running (or done, and the sheet going): a second submit is ignored.
    @State private var adding = false
    @FocusState private var focused: Bool

    private var canAdd: Bool {
        !adding && !entry.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 12) {
                TextField("Task", text: $entry)
                    .font(InkType.body)
                    .focused($focused)
                    .submitLabel(.done)
                    .onSubmit(submit)
                    .padding(12)
                    .background(InkColor.ground, in: RoundedRectangle(cornerRadius: InkRadius.field, style: .continuous))
                    .accessibilityIdentifier("addTask.field")
                if let error {
                    Text(error)
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.red)
                } else {
                    Text("Goes to today's note. Try due:tomorrow, p1, #tag")
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.faint)
                }
                Spacer(minLength: 0)
            }
            .padding(InkMetrics.cardMarginH)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(InkColor.sheet)
            .navigationTitle("Add a task")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                        .disabled(adding)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Add", action: submit)
                        .disabled(!canAdd)
                        .accessibilityIdentifier("addTask.confirm")
                }
            }
            .onChange(of: entry) { _, _ in error = nil }
            .onAppear { focused = true }
        }
        .presentationDetents([.height(220), .medium])
        .presentationDragIndicator(.visible)
        .interactiveDismissDisabled(adding)
    }

    private func submit() {
        // Return takes the focus from the field: it stays while the sheet does.
        focused = true
        guard canAdd else { return }
        adding = true
        Task {
            do {
                if try await TaskBook.shared.addToday(entry, in: vault) {
                    onAdded()
                    dismiss()
                    return
                }
                error = "Say what the task is, not only its date, priority or tags."
            } catch {
                self.error = error.localizedDescription
            }
            adding = false
        }
    }
}
