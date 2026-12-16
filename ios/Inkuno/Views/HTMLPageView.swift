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
