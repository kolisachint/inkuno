import ImageIO
import UIKit

/// Loads the files a note's embedded pictures name, off the main thread, and caches the images by
/// their URL and width. A picture is decoded at the size it draws (ImageIO thumbnail, no larger than the
/// column in pixels), so a large photo costs its display size, not its full decode, and the decode never
/// happens during the first draw on the main thread. The editor asks the cache for each picture after styling
/// and draws what is ready, refreshing when a load lands. A remote picture is never fetched: its entry is
/// broken at once, and the caption draws alone.
public final class ImageCache {
    /// Public, since the default init of a package type is internal.
    public init() {}

    /// What to load: the resolved file URL of one `![alt](src)` run, and the longest side in pixels it is
    /// decoded to. The default keeps the picture at its natural size.
    public struct Request: Hashable {
        public var url: URL
        public var maxPixel: Int = Int.max

        /// Public, since the memberwise init of a package type is internal.
        public init(url: URL, maxPixel: Int = Int.max) {
            self.url = url
            self.maxPixel = maxPixel
        }
    }

    /// A decoded picture: the image to draw, and its natural pixel size (the size the layout fits to the column,
    /// which is the file's size, not the thumbnail's).
    public struct Loaded {
        public let image: UIImage
        public let pixels: CGSize

        /// Public, since the memberwise init of a package type is internal.
        public init(image: UIImage, pixels: CGSize) {
            self.image = image
            self.pixels = pixels
        }
    }

    /// The state of one picture: loading, ready with its image and pixel size, or broken (missing
    /// file, undecodable data, or remote).
    public enum Entry: Equatable {
        case loading
        case ready(image: UIImage, pixels: CGSize)
        case broken

        public static func == (lhs: Entry, rhs: Entry) -> Bool {
            switch (lhs, rhs) {
            case (.loading, .loading), (.broken, .broken): return true
            case (.ready(_, let a), .ready(_, let b)): return a == b
            default: return false
            }
        }
    }

    /// The most pictures kept.
    public static let capacity = 64
    /// How many pictures the note on screen needs: kept over `capacity`, as `FigureCache.needed`.
    public var needed = 0

    /// Decodes the picture a request names. A test replaces this to avoid the disk. Runs off the main thread.
    public var load: (Request) -> Loaded? = { ImageCache.decode($0) }

    /// Called on the main thread when a load lands or fails, so the editor redraws its pictures.
    /// Multicast: the editor and its tests observe.
    private var changeHandlers: [UUID: () -> Void] = [:]

    /// Observes load completions on the main thread. The token removes the observation.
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

    private let lock = NSLock()
    private var entries: [Request: Entry] = [:]
    /// Requests in the order they loaded, oldest first; over capacity the oldest goes.
    private var order: [Request] = []
    private let queue = DispatchQueue(label: "inkuno.images", qos: .userInitiated)

    /// The entry for `request`, kicking off its load when it is missing. Always returns at once; a
    /// load that lands calls `onChange` on the main thread.
    public func entry(for request: Request) -> Entry {
        lock.lock()
        if let entry = entries[request] {
            lock.unlock()
            return entry
        }
        entries[request] = .loading
        lock.unlock()
        queue.async { [weak self] in
            let loaded = self?.load(request)
            DispatchQueue.main.async { [weak self] in
                self?.store(request: request, loaded: loaded)
            }
        }
        return .loading
    }

    /// Forgets every entry, so a vault change reloads the pictures from the disk.
    public func reset() {
        lock.lock()
        entries = [:]
        order = []
        lock.unlock()
    }

    private func store(request: Request, loaded: Loaded?) {
        lock.lock()
        if let loaded {
            entries[request] = .ready(image: loaded.image, pixels: loaded.pixels)
            order.removeAll { $0 == request }
            order.append(request)
            while order.count > max(Self.capacity, needed) {
                entries.removeValue(forKey: order.removeFirst())
            }
        } else {
            entries[request] = .broken
        }
        let handlers = Array(changeHandlers.values)
        lock.unlock()
        for handler in handlers {
            handler()
        }
    }

    /// Decodes the file of `request` as a thumbnail no larger than `request.maxPixel` on its longest side, never
    /// upscaled. The EXIF orientation is applied, and the natural size reports the picture as it is turned. Nil
    /// when the file is missing or is not an image. Blocking: call it off the main thread.
    public static func decode(_ request: Request) -> Loaded? {
        let sourceOptions: [CFString: Any] = [kCGImageSourceShouldCache: false]
        guard let source = CGImageSourceCreateWithURL(request.url as CFURL, sourceOptions as CFDictionary),
              let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, sourceOptions as CFDictionary) as? [CFString: Any],
              let width = properties[kCGImagePropertyPixelWidth] as? Int,
              let height = properties[kCGImagePropertyPixelHeight] as? Int,
              width > 0, height > 0
        else { return nil }
        // Orientations 5 to 8 turn the picture a quarter turn, so its displayed sides are the file's swapped.
        let orientation = properties[kCGImagePropertyOrientation] as? Int ?? 1
        let turned = (5...8).contains(orientation)
        let pixels = turned ? CGSize(width: height, height: width) : CGSize(width: width, height: height)
        let longest = max(width, height)
        let thumbnailOptions: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: max(1, min(longest, request.maxPixel)),
        ]
        guard let thumbnail = CGImageSourceCreateThumbnailAtIndex(source, 0, thumbnailOptions as CFDictionary) else {
            return nil
        }
        return Loaded(image: UIImage(cgImage: thumbnail), pixels: pixels)
    }
}
