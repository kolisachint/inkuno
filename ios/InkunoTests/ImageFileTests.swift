import Foundation
import UIKit
import XCTest
@testable import Inkuno

/// Image files: listing, quick-open inputs, fit math and renderer choice.
@MainActor
final class ImageFileTests: XCTestCase {
    /// A 1×1 PNG.
    private static let pngBytes = Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==")!

    private func makeVault() throws -> (root: URL, store: VaultStore) {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-image-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-image-\(UUID().uuidString)")!)
        return (root, store)
    }

    private func touch(_ root: URL, _ name: String, _ contents: Data = Data("x".utf8)) throws {
        try contents.write(to: root.appendingPathComponent(name))
    }

    // MARK: Detection

    func testImageExtensions() {
        for ext in ["png", "jpg", "jpeg", "gif", "webp", "heic", "bmp", "tiff", "svg"] {
            XCTAssertTrue(VaultEntry.isImageFile(URL(fileURLWithPath: "pic.\(ext)")), ext)
        }
        XCTAssertTrue(VaultEntry.isImageFile(URL(fileURLWithPath: "PIC.PNG")))
        for ext in ["md", "html", "txt", "mp4", ""] {
            XCTAssertFalse(VaultEntry.isImageFile(URL(fileURLWithPath: "pic.\(ext)")), ext)
        }
    }

    // MARK: Listing

    func testImagesListAsImagesAndOthersDoNot() throws {
        let (root, store) = try makeVault()
        defer { try? FileManager.default.removeItem(at: root) }
        for name in ["cat.png", "photo.JPG", "anim.gif", "shot.webp", "pic.heic", "pic.bmp", "pic.tiff", "vector.svg"] {
            try touch(root, name)
        }
        try touch(root, "note.md")
        try touch(root, "page.html")
        try touch(root, "clip.mp4")
        try touch(root, ".hidden.png")

        let entries = try store.entries(in: root)
        let images = entries.filter { $0.kind == .image }.map(\.title).sorted()
        XCTAssertEqual(images, ["anim", "cat", "photo", "pic", "pic", "pic", "shot", "vector"])
        XCTAssertFalse(entries.contains { $0.title == "clip" })
        XCTAssertFalse(entries.contains { $0.title == ".hidden" })
        XCTAssertTrue(entries.contains { $0.kind == .note })
        XCTAssertTrue(entries.contains { $0.kind == .page })
    }

    func testImagePlaceholderKeepsItsRealKind() throws {
        let (root, store) = try makeVault()
        defer { try? FileManager.default.removeItem(at: root) }
        try touch(root, ".Pic.png.icloud")

        let entries = try store.entries(in: root)
        XCTAssertEqual(entries.count, 1)
        XCTAssertEqual(entries.first?.kind, .image)
        XCTAssertEqual(entries.first?.notDownloaded, true)
        XCTAssertEqual(entries.first?.url.lastPathComponent, "Pic.png")
    }

    func testImagesAreExcludedFromNotesAndIndexedNever() throws {
        let (root, store) = try makeVault()
        defer { try? FileManager.default.removeItem(at: root) }
        try touch(root, "cat.png")
        try touch(root, "note.md", Data("hello".utf8))

        XCTAssertEqual(try store.allImages().map(\.title), ["cat"])
        XCTAssertEqual(try store.allNotes().map(\.title), ["note"])
        XCTAssertEqual(try store.allPages().map(\.title), [])
        // The index (and so backlinks, search and recall) never sees the image bytes: the image
        // is no note, and no note links to it.
        let imageURL = root.appendingPathComponent("cat.png")
        XCTAssertTrue(try store.backlinks(to: imageURL).isEmpty)
    }

    // MARK: Fit math

    func testFittedNeverUpscalesPastNatural() {
        // A small image shows 1:1, centered in the larger bounds.
        XCTAssertEqual(ImageFit.fitted(natural: CGSize(width: 100, height: 80), in: CGSize(width: 400, height: 400)), CGSize(width: 100, height: 80))
        // A large image fits, keeping its aspect.
        XCTAssertEqual(ImageFit.fitted(natural: CGSize(width: 800, height: 400), in: CGSize(width: 400, height: 400)), CGSize(width: 400, height: 200))
        XCTAssertEqual(ImageFit.fitted(natural: CGSize(width: 400, height: 800), in: CGSize(width: 400, height: 400)), CGSize(width: 200, height: 400))
        // Exact fit is the natural size.
        XCTAssertEqual(ImageFit.fitted(natural: CGSize(width: 400, height: 400), in: CGSize(width: 400, height: 400)), CGSize(width: 400, height: 400))
        // Empty sizes stay empty.
        XCTAssertEqual(ImageFit.fitted(natural: .zero, in: CGSize(width: 400, height: 400)), .zero)
        XCTAssertEqual(ImageFit.fitted(natural: CGSize(width: 100, height: 100), in: .zero), .zero)
    }

    // MARK: Renderer choice

    func testRasterDecodesToAnImage() throws {
        let state = ImageSource.state(forExtension: "png", data: Self.pngBytes)
        guard case .raster(let image) = state else { return XCTFail("expected raster") }
        XCTAssertEqual(ImageSource.pixelSize(of: image), CGSize(width: 1, height: 1))
        XCTAssertEqual(ImageSource.caption(name: "a.png", image: image), "a.png · 1×1")
    }

    func testVectorsAndAnimatedFormatsUseTheWebview() {
        for ext in ["svg", "gif", "webp"] {
            let state = ImageSource.state(forExtension: ext, data: Data("<svg/>".utf8))
            guard case .web = state else { return XCTFail("expected web for \(ext)") }
        }
    }

    func testGarbageBytesAreBroken() {
        guard case .broken = ImageSource.state(forExtension: "png", data: Data("not an image".utf8)) else {
            return XCTFail("expected broken")
        }
    }

    // MARK: Rename keeps the extension

    func testRenameTargetKeepsTheExtension() {
        XCTAssertEqual(ImageFileView.renameTarget(name: "dog", originalExtension: "png"), "dog.png")
        XCTAssertEqual(ImageFileView.renameTarget(name: "  dog  ", originalExtension: "png"), "dog.png")
        XCTAssertEqual(ImageFileView.renameTarget(name: "dog.jpg", originalExtension: "png"), "dog.jpg")
        XCTAssertEqual(ImageFileView.renameTarget(name: "dog", originalExtension: ""), "dog")
    }
}
