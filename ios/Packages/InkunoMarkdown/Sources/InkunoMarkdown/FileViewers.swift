import InkunoCore
import SwiftUI
import UIKit
import WebKit

// The file viewers Inkuno and hoomate share on the iPhone: the read-only web view for HTML pages and
// SVG/WebP/GIF images with its network block, and the zoomable picture with its caption. Each app
// keeps its own screen around them (title, menu, file actions).

/// The network block for vault pages: a content rule list stopping every `http`/`https`
/// subresource load (images, scripts, styles, fonts, media). The page itself is `file://`, so its
/// own loads never match; main-frame navigations are not a listed resource type, so an outside
/// link still reaches the navigation policy below and asks before Safari. Vault-relative files keep
/// loading, so a page's own images and scripts work with no network.
public enum PageContentRules {
    /// The store identifier: the compiled list is looked up by this id and cached after compiling once.
    public static let identifier = "inkuno.block-network"

    /// Blocks `http`/`https` loads of every subresource type (`document` and `popup` excluded).
    public static let json = """
    [{"trigger": {"url-filter": "^https?://", "resource-type": ["image", "style-sheet", "script", "font", "raw", "svg-document", "media"]}, "action": {"type": "block"}}]
    """

    /// The compiled list, cached after the first compile, so every page and image webview shares one.
    private static var cached: WKContentRuleList?

    /// Looks the list up by id, compiling it once when it is not there yet. A compile failure is not
    /// cached: nil returns and the next page retries, while the failing page shows an error and loads nothing.
    public static func compiled() async -> WKContentRuleList? {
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
public struct PageWebView: UIViewRepresentable {
    /// The file on screen.
    public let url: URL
    /// The folder the page is served from (the file it opened with): links may not climb out of it.
    public let root: URL
    /// The compiled network block, installed before the first load (see `PageContentRules`).
    public let contentRules: WKContentRuleList
    /// Whether page scripts run. HTML pages draw their own charts; images never need scripts.
    public var allowsJavaScript = true
    @Binding public var webView: WKWebView?
    /// A `.md` file of the folder (core `page_route`): opened as its note. The image viewer also gets
    /// tapped images here when it gives no `onImage`.
    public var onVaultFile: (URL) -> Void
    /// A tapped image of the folder: opened in the image viewer.
    public var onImage: ((URL) -> Void)?
    /// A link out of the folder that the person tapped: the app asks before Safari.
    public var onExternal: (URL) -> Void

    public init(
        url: URL, root: URL, contentRules: WKContentRuleList, allowsJavaScript: Bool = true,
        webView: Binding<WKWebView?>, onVaultFile: @escaping (URL) -> Void,
        onImage: ((URL) -> Void)? = nil, onExternal: @escaping (URL) -> Void
    ) {
        self.url = url
        self.root = root
        self.contentRules = contentRules
        self.allowsJavaScript = allowsJavaScript
        _webView = webView
        self.onVaultFile = onVaultFile
        self.onImage = onImage
        self.onExternal = onExternal
    }

    public func makeCoordinator() -> Coordinator {
        Coordinator(parent: self)
    }

    public func makeUIView(context: Context) -> WKWebView {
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

    public func updateUIView(_ view: WKWebView, context: Context) {
        context.coordinator.parent = self
        // Same-folder page links move within this view (no router change).
        if context.coordinator.loaded != url {
            context.coordinator.loaded = url
            view.loadFileURL(url, allowingReadAccessTo: root)
        }
    }

    public final class Coordinator: NSObject, WKNavigationDelegate {
        /// The view as last drawn: callbacks and the folder follow the newest one.
        var parent: PageWebView
        var loaded: URL?

        init(parent: PageWebView) {
            self.parent = parent
        }

        public func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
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

/// What a picture file shows as: a decoded raster image, the web view (vectors and animation stay
/// correct there), or nothing, for bytes that decode to no image.
public enum PictureKind {
    case raster(UIImage)
    case web
    case broken
}

/// The pure picture logic, without file IO, so tests can reach it.
public enum ImageSource {
    /// Picks the renderer for a picture file: SVG, GIF and WebP render in the web view; raster formats
    /// decode to an image; anything else is broken.
    public static func kind(forExtension ext: String, data: Data) -> PictureKind {
        switch ext.lowercased() {
        case "svg", "gif", "webp":
            return .web
        default:
            if let image = UIImage(data: data) {
                return .raster(image)
            }
            return .broken
        }
    }

    /// The natural pixel size of a raster image.
    public static func pixelSize(of image: UIImage) -> CGSize {
        CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
    }

    /// The dimmed caption: the file name and the pixel size.
    public static func caption(name: String, image: UIImage) -> String {
        let pixels = pixelSize(of: image)
        return "\(name) · \(Int(pixels.width.rounded()))×\(Int(pixels.height.rounded()))"
    }
}

/// Aspect-fit math that never upscales past the natural size.
public enum ImageFit {
    /// The size a `natural`-pixel image draws at in `bounds` (points): aspect-fit, capped at natural
    /// size so a small image shows 1:1 instead of stretched. Zero when either size is empty.
    public static func fitted(natural: CGSize, in bounds: CGSize) -> CGSize {
        guard natural.width > 0, natural.height > 0, bounds.width > 0, bounds.height > 0 else {
            return .zero
        }
        let scale = min(1, min(bounds.width / natural.width, bounds.height / natural.height))
        return CGSize(width: natural.width * scale, height: natural.height * scale)
    }
}

/// A raster picture fitted (never upscaled past its natural size) and centered, with a dimmed
/// caption of its name and pixel size. Pinch zooms from 1 to 4×; double-tap toggles between fitted
/// and 2.5×. A new picture (`id`) starts fitted again.
public struct PictureViewer: View {
    /// The decoded picture.
    public let image: UIImage
    /// The name in the caption, most often the file name.
    public let name: String

    /// The pinch zoom, 1 and up; double-tap toggles between 1 and `zoomedScale`.
    @State private var zoom = 1.0
    /// The zoom the last pinch ended at: the next pinch multiplies from here.
    @State private var settledZoom = 1.0

    /// Double-tap zoom.
    public static let zoomedScale = 2.5
    /// Pinch zoom stays between fitted and four times.
    public static let maxZoom = 4.0

    public init(image: UIImage, name: String) {
        self.image = image
        self.name = name
    }

    public var body: some View {
        GeometryReader { geo in
            let fitted = ImageFit.fitted(
                natural: ImageSource.pixelSize(of: image),
                in: CGSize(width: geo.size.width, height: geo.size.height - 32)
            )
            ScrollView([.horizontal, .vertical]) {
                VStack(spacing: 8) {
                    Image(uiImage: image)
                        .resizable()
                        .aspectRatio(contentMode: .fit)
                        .frame(width: fitted.width * zoom, height: fitted.height * zoom)
                        .accessibilityLabel(name)
                    Text(ImageSource.caption(name: name, image: image))
                        .font(InkType.caption)
                        .foregroundStyle(InkColor.faint)
                }
                .frame(minWidth: geo.size.width, minHeight: geo.size.height)
            }
            .gesture(
                MagnifyGesture()
                    .onChanged { zoom = min(Self.maxZoom, max(1, settledZoom * $0.magnification)) }
                    .onEnded { _ in settledZoom = zoom }
            )
            .onTapGesture(count: 2) {
                zoom = zoom == 1 ? Self.zoomedScale : 1
                settledZoom = zoom
            }
        }
    }
}
