import Foundation
import InkunoMarkdown

/// Watches the open note's file for changes another process makes: the Dropbox or iCloud file provider replacing it
/// with the version saved on the Mac. `onChange` runs on the main queue; the note view then reads the file again
/// (`NoteView.checkDisk`), which also covers the app's own saves (the file then holds what the editor wrote).
///
/// A file provider does not always tell presenters, so the note view also checks the file when the app comes back.
final class NoteFilePresenter: NSObject, NSFilePresenter, @unchecked Sendable {
    private let lock = NSLock()
    private var url: URL?
    private let onChange: @MainActor () -> Void

    let presentedItemOperationQueue: OperationQueue = {
        let queue = OperationQueue()
        queue.maxConcurrentOperationCount = 1
        queue.name = "inkuno.note-presenter"
        return queue
    }()

    var presentedItemURL: URL? {
        lock.lock()
        defer { lock.unlock() }
        return url
    }

    init(onChange: @escaping @MainActor () -> Void) {
        self.onChange = onChange
    }

    /// Starts watching `url`, or stops with nil. The coordinator is told, so it notifies the new file only.
    func watch(_ url: URL?) {
        lock.lock()
        let watching = self.url
        lock.unlock()
        guard watching != url else { return }
        if watching != nil { NSFileCoordinator.removeFilePresenter(self) }
        lock.lock()
        self.url = url
        lock.unlock()
        if url != nil { NSFileCoordinator.addFilePresenter(self) }
    }

    func presentedItemDidChange() {
        notify()
    }

    func presentedItemDidGain(_ version: NSFileVersion) {
        notify()
    }

    func presentedItemDidMove(to newURL: URL) {
        // The note view follows its own renames; one done elsewhere leaves this watching the new place.
        lock.lock()
        url = newURL
        lock.unlock()
    }

    private func notify() {
        let onChange = onChange
        DispatchQueue.main.async { MainActor.assumeIsolated { onChange() } }
    }
}

extension Notification.Name {
    /// The app came back to the foreground: an open note checks its file, which another device may have changed.
    static let inkunoAppBecameActive = Notification.Name("inkunoAppBecameActive")
    /// The app is going to the background: an open note saves now, so the file provider can upload the edit before
    /// the app is suspended (the one-second save delay would otherwise wait for the next launch).
    static let inkunoAppWentBackground = Notification.Name("inkunoAppWentBackground")
}
