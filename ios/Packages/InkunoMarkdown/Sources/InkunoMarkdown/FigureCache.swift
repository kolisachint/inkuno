import InkunoCore
import UIKit

/// Renders Mermaid diagrams and math off the main thread and caches the images by their source hash.
/// The desktop draws figures from the same engine (`inkuno-figures`); the editor asks the cache for each
/// figure after styling and draws what is ready, refreshing when a render lands.
public final class FigureCache {
    /// Public, since the default init of a package type is internal.
    public init() {}

    /// What to render: everything the core's `renderMermaid` and `renderMath` take.
    public struct Request: Equatable {
        public var kind: FigureKind
        public var source: String
        /// Dark appearance (the theme's colours), for Mermaid.
        public var dark: Bool
        /// The column width in pixels (points times screen scale), for Mermaid. Bucketed to whole pixels.
        public var widthPx: Int
        /// Display (`$$`) or inline (`$…$`) math.
        public var display: Bool
        /// The text ink, for math.
        public var ink: Ink
        /// The body size in points, for math.
        public var sizePt: Double

        /// Public, since the memberwise init of a package type is internal.
        public init(kind: FigureKind, source: String, dark: Bool, widthPx: Int, display: Bool, ink: Ink, sizePt: Double) {
            self.kind = kind
            self.source = source
            self.dark = dark
            self.widthPx = widthPx
            self.display = display
            self.ink = ink
            self.sizePt = sizePt
        }
    }

    /// The cache key: the source by its hash, so a repeated diagram renders once.
    public struct Key: Hashable {
        public let kind: FigureKind
        public let sourceHash: UInt64
        public let dark: Bool
        public let widthPx: Int
        public let display: Bool
        public let ink: Ink
        public let sizePt: Double
    }

    /// One RGB colour, hashable for the cache key.
    public struct Ink: Hashable {
        public let red: UInt8
        public let green: UInt8
        public let blue: UInt8

        public var core: FigureInk {
            FigureInk(red: red, green: green, blue: blue)
        }

        /// Public, since the memberwise init of a package type is internal.
        public init(red: UInt8, green: UInt8, blue: UInt8) {
            self.red = red
            self.green = green
            self.blue = blue
        }
    }

    /// The state of one figure: loading, ready with its image and pixel size, or failed to render.
    public enum Entry: Equatable {
        case loading
        case ready(image: UIImage, pixels: CGSize)
        case failed

        public static func == (lhs: Entry, rhs: Entry) -> Bool {
            switch (lhs, rhs) {
            case (.loading, .loading), (.failed, .failed): return true
            case (.ready(_, let a), .ready(_, let b)): return a == b
            default: return false
            }
        }
    }

    /// The most renders kept: one image per figure, theme and width.
    public static let capacity = 64
    /// How many renders the note on screen needs. The cache keeps at least this many, over `capacity` when the note
    /// has more: dropping one it still shows would render it again, drop another, and never come to rest.
    public var needed = 0
    /// FNV-1a 64: the stable hash of a source, the same on every launch.
    public static func hash(_ source: String) -> UInt64 {
        var hash: UInt64 = 14_695_981_037_393_186_711
        for byte in source.utf8 {
            hash ^= UInt64(byte)
            hash = hash &* 1_099_511_628_211
        }
        return hash
    }

    /// Renders `request` synchronously, off the main thread. The core's PNG as an image with its pixel size.
    public var render: (Request) -> Result<(image: UIImage, pixels: CGSize), Swift.Error> = { request in
        do {
            switch request.kind {
            case .mermaid:
                let rendered = try InkunoCore.renderMermaid(
                    source: request.source, dark: request.dark, widthPx: Double(request.widthPx)
                )
                return FigureCache.entry(of: rendered)
            case .mathDisplay, .mathInline:
                let rendered = try InkunoCore.renderMath(
                    source: request.source, display: request.display, ink: request.ink.core, sizePt: request.sizePt
                )
                return FigureCache.entry(of: rendered)
            }
        } catch {
            return .failure(error)
        }
    }

    /// Called on the main thread when a render lands or fails, so the editor redraws its figures.
    /// Multicast: the editor and the fullscreen viewer both observe.
    private var changeHandlers: [UUID: () -> Void] = [:]

    /// Observes render completions on the main thread. The token removes the observation.
    public func observeChanges(_ handler: @escaping () -> Void) -> UUID {
        lock.lock()
        let id = UUID()
        changeHandlers[id] = handler
        lock.unlock()
        return id
    }

    /// Removes an observation added by `observeChanges`.
    public func removeObserver(_ id: UUID) {
        lock.lock()
        changeHandlers.removeValue(forKey: id)
        lock.unlock()
    }

    /// A figure source by its kind and hash, ignoring size/theme: what `rememberedEntry` keeps.
    private struct ContentKey: Hashable {
        let kind: FigureKind
        let sourceHash: UInt64
    }

    private let lock = NSLock()
    private var entries: [Key: Entry] = [:]
    /// The last ready render of each source at its probe rate (Mermaid at width 0, math at any width:
    /// the rates `FigureLayout.blockSize` divides by), so a re-render at a new size keeps the height
    /// the source already measured instead of collapsing to the estimate while it loads.
    private var lastReady: [ContentKey: Entry] = [:]
    /// Content keys in the order they last rendered, oldest first; over `rememberedCapacity` the oldest goes.
    private var lastReadyOrder: [ContentKey] = []
    /// How many sources' last ready renders are kept for `rememberedEntry`.
    public static let rememberedCapacity = 32
    /// Keys in the order they rendered, oldest first; over capacity the oldest goes.
    private var order: [Key] = []
    private let queue = DispatchQueue(label: "inkuno.figures", qos: .userInitiated)

    /// The key `request` caches under.
    public static func key(for request: Request) -> Key {
        Key(kind: request.kind, sourceHash: hash(request.source), dark: request.dark,
            widthPx: request.widthPx, display: request.display, ink: request.ink, sizePt: request.sizePt)
    }

    /// The entry for `request`, kicking off its render when it is missing. Always returns at once; a render
    /// that lands calls `onChange` on the main thread.
    public func entry(for request: Request) -> Entry {
        let key = Self.key(for: request)
        lock.lock()
        if let entry = entries[key] {
            lock.unlock()
            return entry
        }
        entries[key] = .loading
        lock.unlock()
        queue.async { [weak self] in
            let result = self?.render(request)
            DispatchQueue.main.async { [weak self] in
                self?.store(key: key, result: result)
            }
        }
        return .loading
    }

    /// The last ready render of `request`'s source (kind and content), at the probe rate above, or nil
    /// when the source never rendered ready. Keyed by content alone, so it answers while the exact
    /// request (a new width or theme) is still loading.
    public func rememberedEntry(for request: Request) -> Entry? {
        lock.lock()
        defer { lock.unlock() }
        return lastReady[ContentKey(kind: request.kind, sourceHash: Self.hash(request.source))]
    }

    /// Forgets every entry, so a theme change renders the figures in the new colours.
    public func reset() {
        lock.lock()
        entries = [:]
        order = []
        lastReady = [:]
        lastReadyOrder = []
        lock.unlock()
    }

    private func store(key: Key, result: Result<(image: UIImage, pixels: CGSize), Swift.Error>?) {
        lock.lock()
        if case .success((let image, let pixels)) = result {
            entries[key] = .ready(image: image, pixels: pixels)
            order.removeAll { $0 == key }
            order.append(key)
            while order.count > max(Self.capacity, needed) {
                entries.removeValue(forKey: order.removeFirst())
            }
            if key.widthPx == 0 || key.kind != .mermaid {
                let content = ContentKey(kind: key.kind, sourceHash: key.sourceHash)
                lastReady[content] = entries[key]
                lastReadyOrder.removeAll { $0 == content }
                lastReadyOrder.append(content)
                while lastReadyOrder.count > Self.rememberedCapacity {
                    lastReady.removeValue(forKey: lastReadyOrder.removeFirst())
                }
            }
        } else {
            entries[key] = .failed
        }
        let handlers = Array(changeHandlers.values)
        lock.unlock()
        for handler in handlers {
            handler()
        }
    }

    /// An image entry of the core's rendered PNG, nil when the PNG is not an image.
    private static func entry(of rendered: InkunoCore.FigureImage) -> Result<(image: UIImage, pixels: CGSize), Swift.Error> {
        guard var image = UIImage(data: Data(rendered.png)) else {
            struct BadPNG: Swift.Error {}
            return .failure(BadPNG())
        }
        // A formula's baseline rides on the image (in its pixels: the image is at scale 1), so inline
        // math can sit on the text's baseline.
        if rendered.baselinePx > 0 {
            image = image.withBaselineOffset(fromBottom: CGFloat(rendered.baselinePx))
        }
        return .success((image, CGSize(width: CGFloat(rendered.width), height: CGFloat(rendered.height))))
    }
}
