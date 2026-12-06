import InkunoCore
import SwiftUI
import UniformTypeIdentifiers

/// Settings, as a Form: notes folder, appearance, editor, about.
/// Files: the trash, and Purge saved versions (confirmed, naming how many go).
struct SettingsView: View {
    @Environment(VaultStore.self) private var vault
    @AppStorage(AppearanceKey.theme) private var theme: ThemePreference = .system
    @AppStorage(AppearanceKey.noteTextSize) private var textSize: NoteTextSize = .standard
    @AppStorage(AppearanceKey.pageWidth) private var pageWidth: PageWidth = .normal
    @AppStorage(AppearanceKey.showMarkdownOnLiveLine) private var showMarkdownOnLiveLine = true
    @AppStorage(AppearanceKey.authorName) private var authorName = ""

    @State private var showFolderImporter = false
    @State private var error: String?
    @State private var trashCount = 0
    @State private var confirmPurge = false
    /// The version count the purge dialog was confirmed with, read off the main thread when asked.
    @State private var purgeCount: Int?
    @State private var notice: String?

    var body: some View {
        Form {
            Section {
                LabeledContent("Folder", value: vault.displayName)
                Button("Change folder…") {
                    showFolderImporter = true
                }
            } header: {
                Text("Notes folder")
            } footer: {
                Text("The same folder as on your Mac. Changes sync through iCloud Drive.")
            }

            Section("Appearance") {
                Picker("Theme", selection: $theme) {
                    ForEach(ThemePreference.allCases) { option in
                        Text(option.title).tag(option)
                    }
                }
                .pickerStyle(.segmented)

                Picker("Text size", selection: $textSize) {
                    ForEach(NoteTextSize.allCases) { option in
                        Text(option.title).tag(option)
                    }
                }
                .pickerStyle(.segmented)

                Picker("Page width", selection: $pageWidth) {
                    ForEach(PageWidth.allCases) { option in
                        Text(option.title).tag(option)
                    }
                }
                .pickerStyle(.segmented)
            }

            Section("Editor") {
                TextField("Your name", text: $authorName)
                    .textInputAutocapitalization(.words)
                    .autocorrectionDisabled()
                Toggle("Show Markdown on the live line", isOn: $showMarkdownOnLiveLine)
            }

            Section("Files") {
                NavigationLink(value: Route.trash) {
                    Label {
                        HStack {
                            Text("Trash")
                            Spacer(minLength: 8)
                            Text("\(trashCount)")
                                .foregroundStyle(InkColor.faint)
                        }
                    } icon: {
                        Image(systemName: "trash")
                    }
                }
                if purgeCount ?? 1 > 0 {
                    Button("Purge saved versions…", role: .destructive) { purgeTapped() }
                        .accessibilityIdentifier("revisions-purge")
                }
                if let notice {
                    Text(notice)
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.faint)
                }
            }

            if let error {
                Section {
                    Text(error)
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.red)
                }
            }

            Section("About") {
                LabeledContent("Version", value: Self.versionText)
            }
        }
        .navigationTitle("Settings")
        .navigationBarTitleDisplayMode(.large)
        .task { trashCount = vault.trashCount() }
        .confirmationDialog(
            "Delete \(countLabel(n: UInt64(clamping: purgeCount ?? 0), one: "saved version", many: "saved versions")) for good?",
            isPresented: $confirmPurge,
            titleVisibility: .visible
        ) {
            Button("Delete \(countLabel(n: UInt64(clamping: purgeCount ?? 0), one: "version", many: "versions")) for good", role: .destructive) {
                purge()
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Every note keeps its text. Only the saved versions of all notes, trashed ones included, are deleted. This cannot be undone.")
        }
        .fileImporter(isPresented: $showFolderImporter, allowedContentTypes: [.folder]) { result in
            switch result {
            case .success(let url):
                do {
                    try vault.chooseVault(url)
                    error = nil
                } catch {
                    self.error = error.localizedDescription
                }
            case .failure(let failure):
                error = failure.localizedDescription
            }
        }
    }

    /// Reads the saved-version count off the main thread, then asks: the walk can be slow on a big
    /// vault, and the dialog names the count it was confirmed with. A zero count hides the button.
    private func purgeTapped() {
        guard let root = vault.vaultURL else { return }
        Task {
            let count = await Task.detached(priority: .userInitiated) { FolderLayout.versionCount(in: root) }.value
            purgeCount = count
            if count > 0 {
                confirmPurge = true
            } else {
                notice = "No saved versions."
            }
        }
    }

    private func purge() {
        do {
            let count = try vault.purgeRevisions()
            purgeCount = 0
            notice = "Deleted \(countLabel(n: UInt64(clamping: count), one: "version", many: "versions"))"
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    private static var versionText: String {
        let info = Bundle.main.infoDictionary
        let version = info?["CFBundleShortVersionString"] as? String ?? "?"
        let build = info?["CFBundleVersion"] as? String ?? "?"
        return "\(version) (\(build))"
    }
}
