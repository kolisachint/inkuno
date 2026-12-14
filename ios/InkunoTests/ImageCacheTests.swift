import UIKit
import XCTest
@testable import Inkuno
import InkunoMarkdown

// The picture cache decodes a thumbnail no larger than the column in pixels, and reports the file's natural size,
// which the layout fits to the column. These read the decode directly, without a view.
final class ImageCacheDecodeTests: XCTestCase {
    private var folder: URL!

    override func setUpWithError() throws {
        folder = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-decode-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: folder)
    }

    /// Writes a 400 x 200 pixel PNG and returns its URL.
    private func writePNG() throws -> URL {
        var format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        let size = CGSize(width: 400, height: 200)
        let image = UIGraphicsImageRenderer(size: size, format: format).image { context in
            UIColor.red.setFill()
            context.fill(CGRect(origin: .zero, size: size))
        }
        let url = folder.appendingPathComponent("chart.png")
        try XCTUnwrap(image.pngData()).write(to: url)
        return url
    }

    func testThumbnailIsNoLargerThanTheLimitAndKeepsTheNaturalSize() throws {
        let url = try writePNG()
        let loaded = try XCTUnwrap(ImageCache.decode(ImageCache.Request(url: url, maxPixel: 100)))
        XCTAssertEqual(loaded.pixels, CGSize(width: 400, height: 200))
        XCTAssertEqual(loaded.image.size.width, 100, accuracy: 1)
        XCTAssertEqual(loaded.image.size.height, 50, accuracy: 1)
    }

    func testNoUpscaleBeyondTheNaturalSize() throws {
        let url = try writePNG()
        let loaded = try XCTUnwrap(ImageCache.decode(ImageCache.Request(url: url)))
        XCTAssertEqual(loaded.pixels, CGSize(width: 400, height: 200))
        XCTAssertEqual(loaded.image.size.width, 400, accuracy: 1)
        XCTAssertEqual(loaded.image.size.height, 200, accuracy: 1)
    }

    func testMissingFileLoadsNothing() {
        let url = folder.appendingPathComponent("missing.png")
        XCTAssertNil(ImageCache.decode(ImageCache.Request(url: url, maxPixel: 100)))
    }
}
