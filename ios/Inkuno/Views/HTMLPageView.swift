import SwiftUI
import UIKit
import WebKit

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

    /// The compiled network-blocking rules, loaded once per page (see `PageContentRules`).
    @State private var contentRules: WKContentRuleList?

    var body: some View {
        PageWebView(url: currentURL, root: url.deletingLastPathComponent(), contentRules: contentRules, webView: $webView, onVaultFile: openVaultFile, onExternal: { pendingExternal = $0 })
            .background(Color.white)
            .navigationTitle(title.isEmpty ? currentURL.deletingPathExtension().lastPathComponent : title)
            .navigationBarTitleDisplayMode(.inline)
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
            .task(id: currentURL) { title = HTMLTitle.displayTitle(for: currentURL, vault: vault) }
            .task {
                // Compiled once: compiling the same identifier again returns the cached list.
                if contentRules == nil {
                    contentRules = await PageContentRules.compiled()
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

    /// A file link inside the page's own folder: another page moves this view, an image pushes, and only
    /// a `.md` file pushes a note — anything else has no viewer and stays unopened, never in the editor.
    private func openVaultFile(_ file: URL) {
        switch file.pathExtension.lowercased() {
        case "html", "htm":
            currentURL = file
        case let ext where VaultEntry.imageExtensions.contains(ext):
            path.append(.image(file))
        case "md":
            path.append(.note(file))
        default:
            break
        }
    }

    /// Notes whose Markdown links to this page's file name.
    private func loadBacklinks() {
        let name = currentURL.lastPathComponent
        guard let all = try? vault.allNotes() else {
            backlinks = []
            return
        }
        var found: [(url: URL, title: String)] = []
        for entry in all {
            guard let text = try? vault.readNote(at: entry.url), text.contains(name) else { continue }
            found.append((url: entry.url, title: entry.title))
        }
        backlinks = found.sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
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
    /// The store identifier: compiling twice returns the cached list.
    static let identifier = "inkuno.block-network"

    /// Blocks `http`/`https` loads of every subresource type (`document` and `popup` excluded).
    static let json = """
    [{"trigger": {"url-filter": "^https?://", "resource-type": ["image", "style-sheet", "script", "font", "raw", "svg-document", "media"]}, "action": {"type": "block"}}]
    """

    /// Compiles the rules, or nil when the store fails (the page still opens; its CSP and the
    /// navigation policy below keep the network closed).
    static func compiled() async -> WKContentRuleList? {
        await withCheckedContinuation { continuation in
            WKContentRuleListStore.default().compileContentRuleList(
                forIdentifier: identifier, encodedContentRuleList: json
            ) { list, _ in
                continuation.resume(returning: list)
            }
        }
    }
}

/// The shared file-viewer webview (HTML pages and SVG/WebP/GIF images): `loadFileURL` with read
/// access to the file's folder, so a file reaches its own folder and nothing else.
struct PageWebView: UIViewRepresentable {
    /// The file on screen.
    let url: URL
    /// The folder the page is served from (the file it opened with): links may not climb out of it.
    let root: URL
    /// The compiled network block, added once (see `PageContentRules`).
    let contentRules: WKContentRuleList?
    @Binding var webView: WKWebView?
    var onVaultFile: (URL) -> Void
    var onExternal: (URL) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(parent: self)
    }

    func makeUIView(context: Context) -> WKWebView {
        let view = WKWebView()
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
        // The network block lands after the first paint (it compiles off the main thread): adding
        // it then reloading once keeps every subresource closed from the start.
        if let contentRules, !context.coordinator.rulesApplied {
            context.coordinator.rulesApplied = true
            view.configuration.userContentController.add(contentRules)
            view.reload()
        }
        // Same-folder page links move within this view (no router change).
        if context.coordinator.loaded != url {
            context.coordinator.loaded = url
            view.loadFileURL(url, allowingReadAccessTo: root)
        }
    }

    final class Coordinator: NSObject, WKNavigationDelegate {
        let parent: PageWebView
        var loaded: URL?
        /// Whether the network block is in the page's content controller.
        var rulesApplied = false

        init(parent: PageWebView) {
            self.parent = parent
        }

        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
            guard let target = action.request.url else {
                decisionHandler(.cancel)
                return
            }
            if target.isFileURL {
                // Own-folder files load in-app; anything climbing out only asks before Safari.
                let folder = parent.root.standardizedFileURL.path
                let path = target.standardizedFileURL.path
                guard path == parent.root.standardizedFileURL.path || path.hasPrefix(folder + "/") else {
                    parent.onExternal(target)
                    decisionHandler(.cancel)
                    return
                }
                // A same-folder `.md` link opens its note instead of showing source.
                if target.pathExtension.lowercased() == "md" {
                    parent.onVaultFile(target)
                    decisionHandler(.cancel)
                    return
                }
                decisionHandler(.allow)
                return
            }
            if target.scheme?.lowercased() == "about" || target.scheme == nil {
                decisionHandler(.allow)
                return
            }
            // Outside links (`https:`, `mailto:`, …) ask before Safari: no script bridge to the app.
            parent.onExternal(target)
            decisionHandler(.cancel)
        }
    }
}

/// The title of an HTML page: its `<title>` from the first 16 KB, else its file name (app-ui §25).
/// Mirrors the core's `inkuno_logic::html::html_title`, so the tree matches the Mac tab.
enum HTMLTitle {
    /// The longest title kept, in characters.
    static let maxChars = 80
    /// How much of the head is read: the first 16 KB.
    static let headBytes = 16 * 1024

    /// What the tree and the page title show: the `<title>` when there is one, else the file name.
    @MainActor
    static func displayTitle(for url: URL, vault: VaultStore) -> String {
        let fallback = url.deletingPathExtension().lastPathComponent
        guard let head = try? vault.readPageHead(at: url, limit: headBytes) else { return fallback }
        return title(of: head) ?? fallback
    }

    /// The page's title from the text of its head: the first `<title>` outside comments and `script`,
    /// `style` and `svg` elements (any case, attributes allowed). Entities decoded, whitespace
    /// collapsed, cut to 80 characters. Nil when there is no closed, non-empty `<title>`.
    static func title(of head: String) -> String? {
        guard let (start, end) = titleSpan(in: head) else { return nil }
        let bytes = Array(head.utf8)
        guard start <= end, end <= bytes.count,
              let text = String(bytes: bytes[start..<end], encoding: .utf8) else { return nil }
        let collapsed = decode(text).split(whereSeparator: \.isWhitespace).joined(separator: " ")
        guard !collapsed.isEmpty else { return nil }
        return String(collapsed.prefix(maxChars))
    }

    /// The UTF-8 byte range of the first `<title>` element's text. Lowercased ASCII keeps every byte
    /// index, so positions found there cut the original — the same scan as the core.
    static func titleSpan(in head: String) -> (Int, Int)? {
        let bytes = Array(head.utf8.map { $0 >= 65 && $0 <= 90 ? $0 + 32 : $0 })
        var at = 0
        while at < bytes.count {
            guard let open = scanForLt(bytes, from: at) else { return nil }
            if hasPrefix(bytes, open, Array("<!--".utf8)) {
                guard let end = find(bytes, Array("-->".utf8), from: open + 4) else { return nil }
                at = end + 3
            } else if let after = skipElement(bytes, open: open, names: ["script", "style", "svg"]) {
                at = after
            } else if isTag(bytes, open: open, name: Array("title".utf8)) {
                guard let tagEnd = findByte(bytes, UInt8(ascii: ">"), from: open) else { return nil }
                let start = tagEnd + 1
                guard let close = find(bytes, Array("</title".utf8), from: start) else { return nil }
                return (start, close)
            } else {
                at = open + 1
            }
        }
        return nil
    }

    private static func scanForLt(_ bytes: [UInt8], from: Int) -> Int? {
        var i = from
        while i < bytes.count {
            if bytes[i] == UInt8(ascii: "<") { return i }
            i += 1
        }
        return nil
    }

    private static func findByte(_ bytes: [UInt8], _ byte: UInt8, from: Int) -> Int? {
        var i = from
        while i < bytes.count {
            if bytes[i] == byte { return i }
            i += 1
        }
        return nil
    }

    private static func find(_ bytes: [UInt8], _ needle: [UInt8], from: Int) -> Int? {
        guard !needle.isEmpty, from + needle.count <= bytes.count else { return nil }
        var i = from
        while i + needle.count <= bytes.count {
            if bytes[i..<(i + needle.count)].elementsEqual(needle) { return i }
            i += 1
        }
        return nil
    }

    private static func hasPrefix(_ bytes: [UInt8], _ at: Int, _ prefix: [UInt8]) -> Bool {
        at + prefix.count <= bytes.count && bytes[at..<(at + prefix.count)].elementsEqual(prefix)
    }

    /// Whether `open` starts the element `name`: the tag name ends where the name ends, so `<titles>`
    /// is another element.
    private static func isTag(_ bytes: [UInt8], open: Int, name: [UInt8]) -> Bool {
        guard bytes[open] == UInt8(ascii: "<"), hasPrefix(bytes, open + 1, name) else { return false }
        let next = open + 1 + name.count
        guard next < bytes.count else { return false }
        let c = bytes[next]
        return c == UInt8(ascii: " ") || c == UInt8(ascii: "\t") || c == UInt8(ascii: "\n") || c == UInt8(ascii: "\r") || c == UInt8(ascii: ">") || c == UInt8(ascii: "/")
    }

    /// The index after the element `names`'s whole text starting at `open`, or nil when `open` starts
    /// none of them. A self-closing element (`<svg/>`) has no text; anything else runs to its close.
    private static func skipElement(_ bytes: [UInt8], open: Int, names: [String]) -> Int? {
        for name in names {
            let tag = Array(name.utf8)
            guard isTag(bytes, open: open, name: tag) else { continue }
            guard let tagEnd = findByte(bytes, UInt8(ascii: ">"), from: open) else { return nil }
            if bytes[tagEnd - 1] == UInt8(ascii: "/") { return tagEnd + 1 }
            var closeName = Array("</".utf8)
            closeName += tag
            guard let close = find(bytes, closeName, from: tagEnd + 1),
                  let closeEnd = findByte(bytes, UInt8(ascii: ">"), from: close) else { return nil }
            return closeEnd + 1
        }
        return nil
    }

    /// Entity decoding in one pass, as the core does: `&amp;lt;` reads as the text `&lt;`.
    static func decode(_ text: String) -> String {
        var out = ""
        var rest = text[...]
        while let amp = rest.firstIndex(of: "&") {
            out += rest[..<amp]
            rest = rest[amp...]
            if let (ch, len) = entity(rest) {
                out.append(ch)
                rest = rest.dropFirst(len)
            } else {
                out += "&"
                rest = rest.dropFirst()
            }
        }
        out += rest
        return out
    }

    private static func entity(_ text: Substring) -> (Character, Int)? {
        guard let semi = text.firstIndex(of: ";"), text.distance(from: text.startIndex, to: semi) <= 10 else { return nil }
        let name = String(text[text.index(after: text.startIndex)..<semi])
        switch name {
        case "amp": return ("&", name.count + 2)
        case "lt": return ("<", name.count + 2)
        case "gt": return (">", name.count + 2)
        case "quot": return ("\"", name.count + 2)
        case "apos": return ("'", name.count + 2)
        case "nbsp": return (" ", name.count + 2)
        default:
            guard name.hasPrefix("#") else { return nil }
            let number = String(name.dropFirst())
            let code: UInt32?
            if number.hasPrefix("x") || number.hasPrefix("X") {
                code = UInt32(number.dropFirst(), radix: 16)
            } else {
                code = UInt32(number)
            }
            guard let code, let scalar = Unicode.Scalar(code) else { return nil }
            return (Character(scalar), name.count + 2)
        }
    }
}
