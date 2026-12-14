import SwiftUI
import UIKit
import WebKit
import InkunoCore
import InkunoMarkdown

/// A read-only HTML page of the vault (v4-ios row 9): the tree names it by its `<title>` (first
/// 16 KB), else by its file name, with a page icon and an HTML tag. The page loads from its own
/// folder (`loadFileURL` with read access to that folder, as the Mac tab serves only the page's
/// folder); the network stays closed by the page's CSP, and links out of the folder ask before
/// Safari. `•••` holds Reload, Share, Show in Files and Backlinks.
struct HTMLPageView: View {
    @Environment(VaultStore.self) private var vault

    /// The `.html` file this view opened.
    let url: URL
    /// The navigation stack, to open notes the page links to.
    @Binding var path: [Route]
    /// The notice the stack shows over its screens.
    @Binding var notice: InkNotice?

    /// The file on screen now: same-folder page links move within this view, so no router change.
    @State private var currentURL: URL
    @State private var title = ""
    @State private var webView: WKWebView?
    @State private var showBacklinks = false
    @State private var backlinks: [(url: URL, title: String)] = []
    @State private var pendingExternal: URL?
    @State private var showInFiles = false

    init(url: URL, path: Binding<[Route]>, notice: Binding<InkNotice?> = .constant(nil)) {
        self.url = url
        _path = path
        _notice = notice
        _currentURL = State(initialValue: url)
    }

    /// The compiled network-blocking rules, installed before the webview is created (see `PageContentRules`).
    @State private var contentRules: WKContentRuleList?
    /// The rules failed to compile: the page shows an error and nothing loads.
    @State private var rulesFailed = false

    var body: some View {
        Group {
            if let contentRules {
                PageWebView(url: currentURL, root: url.deletingLastPathComponent(), contentRules: contentRules, webView: $webView, onVaultFile: { path.append(.note($0)) }, onImage: { path.append(.image($0)) }, onExternal: { pendingExternal = $0 })
            } else if rulesFailed {
                ContentUnavailableView("This page cannot open safely", systemImage: "exclamationmark.shield", description: Text("The network block failed to compile, so nothing loads."))
            } else {
                ProgressView()
            }
        }
            .background(Color.white)
            .navigationTitle(title.isEmpty ? currentURL.deletingPathExtension().lastPathComponent : title)
            .navigationBarTitleDisplayMode(.inline)
            // The page is white in both modes: the see-through bar put the dark-mode title (white)
            // on the white page, invisible. The bar reads as light over it, so the title draws dark. The
            // scheme applies only to a bar whose background shows, and the status bar follows it: the bar's
            // light material shows, so the clock and the battery draw dark over the page too.
            .toolbarBackground(.visible, for: .navigationBar)
            .toolbarColorScheme(.light, for: .navigationBar)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Menu {
                        Button {
                            webView?.reload()
                        } label: {
                            Label("Reload", systemImage: "arrow.clockwise")
                        }
                        ShareLink(item: currentURL) {
                            Label("Share", systemImage: "square.and.arrow.up")
                        }
                        Button {
                            showInFiles = true
                        } label: {
                            Label("Show in Files", systemImage: "folder")
                        }
                        Button {
                            loadBacklinks()
                            showBacklinks = true
                        } label: {
                            Label("Backlinks", systemImage: "link")
                        }
                    } label: {
                        Image(systemName: "ellipsis.circle")
                    }
                    .accessibilityLabel("More")
                }
            }
            .task(id: currentURL) {
                title = HTMLTitle.displayTitle(for: currentURL, vault: vault)
                // A page opened in the app is listed in Home's Recent, beside the notes.
                RecentPages.record(currentURL, in: vault)
            }
            .task {
                // Compiled before the webview is created (cached by id): a failure shows an error and
                // nothing loads.
                if contentRules == nil, !rulesFailed {
                    if let list = await PageContentRules.compiled() {
                        contentRules = list
                    } else {
                        rulesFailed = true
                    }
                }
            }
            .sheet(isPresented: $showBacklinks) {
                backlinksSheet
                    .presentationDetents([.medium])
                    .presentationDragIndicator(.visible)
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
                // Pages in Inkuno cannot reach the network, so an outside link leaves the app.
                Text("Pages cannot reach the network.")
            }
    }

    private var backlinksSheet: some View {
        NavigationStack {
            List {
                if backlinks.isEmpty {
                    Text("No notes link here yet.")
                        .font(InkType.body)
                        .foregroundStyle(InkColor.faint)
                } else {
                    ForEach(backlinks, id: \.url) { link in
                        Button {
                            showBacklinks = false
                            path.append(.note(link.url))
                        } label: {
                            HStack(spacing: 12) {
                                Image(systemName: "doc.text")
                                    .frame(width: InkMetrics.markerIconSize)
                                    .foregroundStyle(InkColor.icon)
                                Text(link.title)
                                    .font(InkType.rowTitle)
                                    .foregroundStyle(InkColor.ink)
                                    .lineLimit(1)
                                Spacer(minLength: 8)
                            }
                            .frame(minHeight: InkMetrics.rowMinHeight)
                        }
                    }
                }
            }
            .navigationTitle("Backlinks")
            .navigationBarTitleDisplayMode(.inline)
        }
    }

    /// Notes whose links name this page's file (core `file_backlinks`, from the vault index).
    private func loadBacklinks() {
        guard let index = try? vault.searchIndex() else {
            backlinks = []
            return
        }
        backlinks = index.fileBacklinks(fileName: currentURL.lastPathComponent).compactMap { ref in
            vault.noteURL(path: ref.path).map { (url: $0, title: ref.name) }
        }
    }
}

/// The WKWebView that shows the page: `loadFileURL` with read access to the page's own folder, so
/// a page reaches its own files and nothing else. JavaScript runs (pages draw their own charts); the
/// network stays closed by the page's CSP, and the navigation policy below stops outside links.
/// The network block for vault pages: a content rule list stopping every `http`/`https`
/// subresource load (images, scripts, styles, fonts, media). The page itself is `file://`, so its
/// own loads never match; main-frame navigations are not a listed resource type, so an outside
/// link still reaches the navigation policy below and asks before Safari. Vault-relative files keep
/// loading, so a page's own images and scripts work with no network.
enum PageContentRules {
    /// The store identifier: the compiled list is looked up by this id and cached after compiling once.
    static let identifier = "inkuno.block-network"

    /// Blocks `http`/`https` loads of every subresource type (`document` and `popup` excluded).
    static let json = """
    [{"trigger": {"url-filter": "^https?://", "resource-type": ["image", "style-sheet", "script", "font", "raw", "svg-document", "media"]}, "action": {"type": "block"}}]
    """

    /// The compiled list, cached after the first compile, so every page and image webview shares one.
    private static var cached: WKContentRuleList?

    /// Looks the list up by id, compiling it once when it is not there yet. A compile failure is not
    /// cached: nil returns and the next page retries, while the failing page shows an error and loads nothing.
    static func compiled() async -> WKContentRuleList? {
        if let cached { return cached }
        guard let store = WKContentRuleListStore.default() else { return nil }
        if let found = await store.ruleList(forIdentifier: identifier) {
            cached = found
            return found
        }
        let list = await store.compileRuleList(identifier: identifier, json: json)
        cached = list
        return list
    }
}

extension WKContentRuleListStore {
    /// The compiled list for `identifier`, if the store has one.
    fileprivate func ruleList(forIdentifier identifier: String) async -> WKContentRuleList? {
        await withCheckedContinuation { continuation in
            lookUpContentRuleList(forIdentifier: identifier) { list, _ in
                continuation.resume(returning: list)
            }
        }
    }

    /// Compiles `json` under `identifier`.
    fileprivate func compileRuleList(identifier: String, json: String) async -> WKContentRuleList? {
        await withCheckedContinuation { continuation in
            compileContentRuleList(forIdentifier: identifier, encodedContentRuleList: json) { list, _ in
                continuation.resume(returning: list)
            }
        }
    }
}

/// The shared file-viewer webview (HTML pages and SVG/WebP/GIF images): `loadFileURL` with read
/// access to the file's folder, so a file reaches its own folder and nothing else. The compiled
/// network block is installed on the configuration before the webview is created, so no subresource
/// loads before it lands.
struct PageWebView: UIViewRepresentable {
    /// The file on screen.
    let url: URL
    /// The folder the page is served from (the file it opened with): links may not climb out of it.
    let root: URL
    /// The compiled network block, installed before the first load (see `PageContentRules`).
    let contentRules: WKContentRuleList
    /// Whether page scripts run. HTML pages draw their own charts; images never need scripts.
    var allowsJavaScript = true
    @Binding var webView: WKWebView?
    /// A `.md` file of the folder (core `page_route`): opened as its note. The image viewer also gets
    /// tapped images here when it gives no `onImage`.
    var onVaultFile: (URL) -> Void
    /// A tapped image of the folder: opened in the image viewer.
    var onImage: ((URL) -> Void)?
    var onExternal: (URL) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(parent: self)
    }

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.userContentController.add(contentRules)
        if !allowsJavaScript {
            let prefs = WKWebpagePreferences()
            prefs.allowsContentJavaScript = false
            config.defaultWebpagePreferences = prefs
        }
        let view = WKWebView(frame: .zero, configuration: config)
        view.navigationDelegate = context.coordinator
        view.allowsBackForwardNavigationGestures = false
        // Served only from its own folder: the same rule as the Mac tab (`html_page_root`).
        view.loadFileURL(url, allowingReadAccessTo: root)
        context.coordinator.loaded = url
        // The binding's setter is nonmutating, so the captured copy still reaches the view.
        let exposed = $webView
        DispatchQueue.main.async {
            exposed.wrappedValue = view
        }
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {
        // Same-folder page links move within this view (no router change).
        if context.coordinator.loaded != url {
            context.coordinator.loaded = url
            view.loadFileURL(url, allowingReadAccessTo: root)
        }
    }

    final class Coordinator: NSObject, WKNavigationDelegate {
        let parent: PageWebView
        var loaded: URL?

        init(parent: PageWebView) {
            self.parent = parent
        }

        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
            guard let target = action.request.url else {
                decisionHandler(.cancel)
                return
            }
            // Only a tapped main-frame link ever asks: a target of `_blank` has no frame yet and
            // counts as tapped.
            let isUserLink = action.navigationType == .linkActivated && (action.targetFrame?.isMainFrame ?? true)
            // Where it goes is the core's rule (`page_route`): in-folder files load (`.md` as its note,
            // a tapped image in the viewer), anything out of the folder or off the disk asks only for
            // a tapped main-frame link and otherwise stops silently.
            switch InkunoCore.pageRoute(url: target.absoluteString, root: parent.root.path, isUserLink: isUserLink) {
            case .allow:
                decisionHandler(.allow)
            case .vaultNote(let path):
                parent.onVaultFile(URL(fileURLWithPath: path))
                decisionHandler(.cancel)
            case .image(let path):
                let file = URL(fileURLWithPath: path)
                if let onImage = parent.onImage {
                    onImage(file)
                } else {
                    parent.onVaultFile(file)
                }
                decisionHandler(.cancel)
            case .ask:
                parent.onExternal(target)
                decisionHandler(.cancel)
            case .cancel:
                decisionHandler(.cancel)
            }
        }
    }
}

/// The title of an HTML page: its `<title>` from the first 16 KB (core `html_title`), else its file
/// name (app-ui §25), so the tree matches the Mac tab.
enum HTMLTitle {
    /// How much of the head is read: the first 16 KB.
    static let headBytes = 16 * 1024

    /// What the tree and the page title show: the `<title>` when there is one, else the file name (core
    /// `html_page_title`). An unreadable head counts as empty, so the file name stands.
    @MainActor
    static func displayTitle(for url: URL, vault: VaultStore) -> String {
        let head = (try? vault.readPageHead(at: url, limit: headBytes)) ?? ""
        return InkunoCore.htmlPageTitle(html: head, fileName: url.lastPathComponent)
    }
}
