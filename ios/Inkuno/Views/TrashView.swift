import InkunoCore
import SwiftUI
import InkunoMarkdown

/// The vault's Trash: trashed notes with Restore buttons. Restoring brings a note back to the folder it
/// came from, numbered when taken (`platform/vault.rs` `restore`), then shows a "Restored" notice. Empty Trash
/// deletes everything in it for good, after a confirmation that names how many items go.
struct TrashView: View {
    /// The notice the stack shows over its screens (see `RootView`).
    @Binding var notice: InkNotice?
    var onOpen: (URL) -> Void = { _ in }

    @Environment(VaultStore.self) private var vault
    @State private var trashed: [VaultEntry] = []
    @State private var error: String?
    @State private var itemCount = 0
    @State private var confirmEmpty = false
    /// The trash as it was when the confirmation opened: only these go, even if more arrives after.
    @State private var confirmedItems: [URL] = []

    var body: some View {
        List {
            if trashed.isEmpty, error == nil {
                Section {
                    Text("Trash is empty.")
                        .font(InkType.body)
                        .foregroundStyle(InkColor.faint)
                        .frame(maxWidth: .infinity)
                }
            } else {
                Section {
                    ForEach(trashed) { entry in
                        HStack(spacing: 12) {
                            Image(systemName: "doc.text")
                                .frame(width: InkMetrics.markerIconSize)
                                .foregroundStyle(InkColor.icon)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(entry.title)
                                    .font(InkType.rowTitle)
                                    .foregroundStyle(InkColor.ink)
                                    .lineLimit(1)
                                Text(vault.trashOrigin(of: entry.url))
                                    .font(InkType.caption)
                                    .foregroundStyle(InkColor.faint)
                            }
                            Spacer(minLength: 8)
                            Button("Restore") { restore(entry) }
                                .font(InkType.scaled(15, weight: .semibold))
                                .foregroundStyle(InkColor.onAccent)
                                .padding(.horizontal, 14)
                                .frame(minHeight: 36)
                                .background(InkColor.accent, in: RoundedRectangle(cornerRadius: InkRadius.ctaSmall, style: .continuous))
                                .buttonStyle(.plain)
                        }
                        .frame(minHeight: InkMetrics.rowMinHeight)
                        .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                            Button("Restore") { restore(entry) }
                                .tint(InkColor.accent)
                        }
                    }
                } footer: {
                    Text("Restore brings a note back to the folder it came from.")
                }
            }
            if itemCount > 0 {
                Section {
                    Button("Empty Trash…", role: .destructive) {
                        confirmedItems = vault.trashItemURLs()
                        confirmEmpty = true
                    }
                    .accessibilityIdentifier("trash-empty")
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
        .inkTabBar()
        .navigationTitle("Trash")
        .navigationBarTitleDisplayMode(.large)
        .task { reload() }
        .refreshable { reload() }
        .confirmationDialog(
            "Delete \(countLabel(n: UInt64(clamping: confirmedItems.count), one: "item", many: "items")) for good?",
            isPresented: $confirmEmpty,
            titleVisibility: .visible
        ) {
            Button("Delete \(countLabel(n: UInt64(clamping: confirmedItems.count), one: "item", many: "items")) for good", role: .destructive) { emptyTrash() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("The notes and their saved versions leave the trash. This cannot be undone.")
        }
    }

    private func reload() {
        do {
            trashed = try vault.trashedNotes()
            itemCount = vault.trashItemCount()
            error = nil
        } catch {
            trashed = []
            self.error = error.localizedDescription
        }
    }

    private func emptyTrash() {
        do {
            let count = try vault.emptyTrash(confirmed: confirmedItems)
            reload()
            notice = InkNotice("Deleted \(countLabel(n: UInt64(clamping: count), one: "item", many: "items"))")
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func restore(_ entry: VaultEntry) {
        do {
            let restored = try vault.restoreFromTrash(at: entry.url)
            reload()
            notice = InkNotice("Restored")
            onOpen(restored)
        } catch {
            self.error = error.localizedDescription
        }
    }
}
