import UIKit

/// Loads the files a note's embedded pictures name, off the main thread, and caches the images by
/// their URL. The editor asks the cache for each picture after styling and draws what is ready,
/// refreshing when a load lands. A remote picture is never fetched: its entry is broken at once,
/// and the caption draws alone.
final class ImageCache {
    /// What to load: the resolved file URL of one `![alt](src)` run.
    struct Request: Equatable {
        var url: URL
    }

    /// The state of one picture: loading, ready with its image and pixel size, or broken (missing
    /// file, undecodable data, or remote).
    enum Entry: Equatable {
        case loading
        case ready(image: UIImage, pixels: CGSize)
        case broken

        static func == (lhs: Entry, rhs: Entry) -> Bool {
            switch (lhs, rhs) {
            case (.loading, .loading), (.broken, .broken): return true
            case (.ready(_, let a), .ready(_, let b)): return a == b
            default: return false
            }
        }
    }

    /// The most pictures kept.
    static let capacity = 64

    /// Loads `url` from the disk. A test replaces this to avoid the disk.
    var load: (URL) -> UIImage? = { UIImage(contentsOfFile: $0.path) }

    /// Called on the main thread when a load lands or fails, so the editor redraws its pictures.
    /// Multicast: the editor and its tests observe.
    private var changeHandlers: [UUID: () -> Void] = [:]

    /// Observes load completions on the main thread. The token removes the observation.
    func observeChanges(_ handler: @escaping () -> Void) -> UUID {
        lock.lock()
        let id = UUID()
        changeHandlers[id] = handler
        lock.unlock()
        return id
    }

    /// Removes an observation added by `observeChanges`.
    func removeObserver(_ id: UUID) {
        lock.lock()
        changeHandlers.removeValue(forKey: id)
        lock.unlock()
    }

    private let lock = NSLock()
    private var entries: [URL: Entry] = [:]
    /// URLs in the order they loaded, oldest first; over capacity the oldest goes.
    private var order: [URL] = []
    private let queue = DispatchQueue(label: "inkuno.images", qos: .userInitiated)

    /// The entry for `request`, kicking off its load when it is missing. Always returns at once; a
    /// load that lands calls `onChange` on the main thread.
    func entry(for request: Request) -> Entry {
        lock.lock()
        if let entry = entries[request.url] {
            lock.unlock()
            return entry
        }
        entries[request.url] = .loading
        lock.unlock()
        queue.async { [weak self] in
            let image = self?.load(request.url)
            DispatchQueue.main.async { [weak self] in
                self?.store(url: request.url, image: image)
            }
        }
        return .loading
    }

    /// Forgets every entry, so a vault change reloads the pictures from the disk.
    func reset() {
        lock.lock()
        entries = [:]
        order = []
        lock.unlock()
    }

    private func store(url: URL, image: UIImage?) {
        lock.lock()
        if let image {
            let pixels = CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
            entries[url] = .ready(image: image, pixels: pixels)
            order.removeAll { $0 == url }
            order.append(url)
            while order.count > Self.capacity {
                entries.removeValue(forKey: order.removeFirst())
            }
        } else {
            entries[url] = .broken
        }
        let handlers = Array(changeHandlers.values)
        lock.unlock()
        for handler in handlers {
            handler()
        }
    }
}
