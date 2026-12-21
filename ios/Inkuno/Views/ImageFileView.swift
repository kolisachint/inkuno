import InkunoCore
import SwiftUI
import UIKit
import WebKit
import InkunoMarkdown

/// A read-only image of the vault, drawn by the shared `PictureViewer`: fitted (never upscaled past
/// its natural size), centered, with a dimmed caption of the file name and pixel size. Pinch zooms,
/// double-tap toggles, and `•••` holds Share, Copy image, Show in Files, Rename and Move to Trash.
/// SVG, GIF and WebP render in the shared `PageWebView` (vectors and animation stay correct);
/// anything that decodes to no image shows an error box instead. Each file type opens in its own
/// screen: Markdown in the note editor, HTML in `HTMLPageView`, images here.
struct ImageFileView: View {
    @Environment(VaultStore.self) private var vault
    @Environment(\.dismiss) private var dismiss

    /// The image file.
    let url: URL
    /// The navigation stack, to open notes an SVG links to.
    @Binding var path: [Route]
    /// The notice the stack shows over its screens.
    @Binding var notice: InkNotice?

    /// The file on screen now: a rename moves it.
    @State private var currentURL: URL
    @State private var state: LoadState = .loading
    @State private var showInFiles = false
    @State private var renaming = false
    @State private var renameText = ""
    @State private var pendingExternal: URL?
    /// The shared network rules for the SVG/WebP/GIF webview, compiled before it is created.
    @State private var imageRules: WKContentRuleList?
    /// The rules failed to compile: the image shows an error and nothing loads.
    @State private var rulesFailed = false

    init(url: URL, path: Binding<[Route]>, notice: Binding<InkNotice?> = .constant(nil)) {
        self.url = url
        _path = path
        _notice = notice
        _currentURL = State(initialValue: url)
    }

    var body: some View {
        Group {
            switch state {
            case .loading:
                ProgressView()
            case .raster(let image):
                PictureViewer(image: image, name: currentURL.lastPathComponent)
                    .id(currentURL)
            case .web:
                if let imageRules {
                    // The same rule list as pages, with scripts off: images never need JavaScript.
                    PageWebView(
                        url: currentURL, root: currentURL.deletingLastPathComponent(),
                        contentRules: imageRules, allowsJavaScript: false, webView: .constant(nil),
                        onVaultFile: openVaultFile, onExternal: { pendingExternal = $0 }
                    )
                    .background(Color.white)
                } else if rulesFailed {
                    errorBox(message: "This image cannot open safely.")
                } else {
                    ProgressView()
                        .task {
                            if imageRules == nil, !rulesFailed {
                                if let list = await PageContentRules.compiled() {
                                    imageRules = list
                                } else {
                                    rulesFailed = true
                                }
                            }
                        }
                }
            case .broken:
                errorBox(message: "Couldn't open this image.")
            case .missing(let message):
                VStack(spacing: 12) {
                    errorBox(message: message)
                    Button("Try again", action: load)
                }
                .padding()
            }
        }
        .background(InkColor.ground)
        .navigationTitle(currentURL.lastPathComponent)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Menu {
                    ShareLink(item: currentURL) {
                        Label("Share", systemImage: "square.and.arrow.up")
                    }
                    if case .raster(let image) = state {
                        Button {
                            UIPasteboard.general.image = image
                            notice = InkNotice("Copied image")
                        } label: {
                            Label("Copy image", systemImage: "doc.on.doc")
                        }
                    }
                    Button {
                        showInFiles = true
                    } label: {
                        Label("Show in Files", systemImage: "folder")
                    }
                    Button {
                        renameText = currentURL.deletingPathExtension().lastPathComponent
                        renaming = true
                    } label: {
                        Label("Rename", systemImage: "pencil")
                    }
                    Divider()
                    Button(role: .destructive) {
                        moveToTrash()
                    } label: {
                        Label("Move to Trash", systemImage: "trash")
                    }
                } label: {
                    Image(systemName: "ellipsis.circle")
                }
                .accessibilityLabel("More")
            }
        }
        .task(id: currentURL) { load() }
        .alert("Rename", isPresented: $renaming) {
            TextField("Name", text: $renameText)
            Button("Cancel", role: .cancel) {}
            Button("Rename") { rename() }
        } message: {
            Text("A name cannot contain \"/\" or \":\". Taken names are refused.")
        }
        .sheet(isPresented: $showInFiles) {
            NavigationStack {
                List {
                    Section("Location") {
                        Text(currentURL.path)
                            .font(InkType.caption)
                            .foregroundStyle(InkColor.soft)
                            .textSelection(.enabled)
                    }
                    Section {
                        ShareLink(item: currentURL) {
                            Label("Share", systemImage: "square.and.arrow.up")
                        }
                    }
                }
                .navigationTitle("Show in Files")
                .navigationBarTitleDisplayMode(.inline)
            }
            .presentationDetents([.medium])
            .presentationDragIndicator(.visible)
        }
        .alert("Open in Safari?", isPresented: Binding(get: { pendingExternal != nil }, set: { if !$0 { pendingExternal = nil } })) {
            Button("Cancel", role: .cancel) {}
            Button("Open") {
                if let external = pendingExternal {
                    UIApplication.shared.open(external)
                }
                pendingExternal = nil
            }
        } message: {
            Text("Pages cannot reach the network.")
        }
    }

    /// The red-tinted box for a file that is no image.
    private func errorBox(message: String) -> some View {
        VStack(spacing: 8) {
            Image(systemName: "exclamationmark.triangle")
                .font(InkType.rowTitle)
                .foregroundStyle(InkColor.red)
            Text(message)
                .font(InkType.body)
                .foregroundStyle(InkColor.ink)
            Text(currentURL.lastPathComponent)
                .font(InkType.caption)
                .foregroundStyle(InkColor.faint)
        }
        .frame(maxWidth: .infinity)
        .padding(24)
        .background(InkColor.red.opacity(0.08))
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .padding()
    }

    /// Reads the file and picks the renderer: vectors and animated formats go to the webview, raster
    /// formats decode to an image, anything else is broken. A missing file whose iCloud placeholder
    /// is still downloading asks for a retry once the download starts.
    private func load() {
        state = .loading
        do {
            if !FileManager.default.fileExists(atPath: currentURL.path) {
                if FileManager.default.fileExists(atPath: VaultStore.placeholderURL(for: currentURL).path) {
                    vault.startDownload(of: currentURL)
                }
                throw VaultError.notDownloaded(currentURL)
            }
            let data = try vault.coordinateRead(currentURL) { try Data(contentsOf: $0) }
            state = ImageSource.state(forExtension: currentURL.pathExtension, data: data)
        } catch {
            state = .missing(error.localizedDescription)
        }
    }

    /// A file link out of an SVG: another image pushes as an image, and only a `.md` file as a note —
    /// anything else has no viewer and stays unopened, never in the editor.
    private func openVaultFile(_ file: URL) {
        if VaultEntry.isImageFile(file) {
            path.append(.image(file))
        } else if file.pathExtension.lowercased() == "md" {
            path.append(.note(file))
        }
    }

    /// Renames in place, keeping the extension when the typed name has none (`renameItem` would
    /// otherwise add `.md`). Refuses nothing itself: a taken name throws and shows its message.
    private func rename() {
        renaming = false
        let target = renameKeepingExt(typed: renameText, ext: currentURL.pathExtension)
        guard !target.isEmpty else { return }
        do {
            let renamed = try vault.renameItem(at: currentURL, to: target)
            NotificationCenter.default.post(name: .inkunoNoteRenamed, object: currentURL, userInfo: ["to": renamed])
            currentURL = renamed
            notice = InkNotice("Renamed to “\(renamed.lastPathComponent)”")
        } catch {
            notice = InkNotice(error.localizedDescription)
        }
    }


    /// Moves the image to the vault's trash and closes. Undo restores it to the folder it came from.
    private func moveToTrash() {
        let title = currentURL.lastPathComponent
        do {
            let trashedURL = try vault.trashItem(at: currentURL)
            NotificationCenter.default.post(name: .inkunoItemTrashed, object: currentURL)
            notice = InkNotice("Moved “\(title)” to Trash", duration: 4, actionTitle: "Undo") {
                do {
                    try vault.restoreFromTrash(at: trashedURL)
                } catch {
                    notice = InkNotice(error.localizedDescription)
                }
            }
            dismiss()
        } catch {
            notice = InkNotice(error.localizedDescription)
        }
    }

    /// What the viewer shows: still loading, a raster image, the web fallback, a broken file, or a
    /// missing one with its reason and a retry.
    enum LoadState {
        case loading
        case raster(UIImage)
        case web
        case broken
        case missing(String)
    }
}

/// The viewer's state for a picture's bytes, from the shared renderer choice.
extension ImageSource {
    static func state(forExtension ext: String, data: Data) -> ImageFileView.LoadState {
        switch kind(forExtension: ext, data: data) {
        case .raster(let image): return .raster(image)
        case .web: return .web
        case .broken: return .broken
        }
    }
}
