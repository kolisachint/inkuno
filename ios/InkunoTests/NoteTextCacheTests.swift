import XCTest
@testable import Inkuno

/// The note text cache: a lookup answers only while the file keeps the date and size its text was read with, and the
/// least recently used note goes past the capacity. Pure: no files, no store.
final class NoteTextCacheTests: XCTestCase {
    private let a = URL(fileURLWithPath: "/vault/a.md")
    private let b = URL(fileURLWithPath: "/vault/b.md")
    private let when = Date(timeIntervalSince1970: 1_800_000_000)

    func testHitOnTheSameModificationDateAndSize() {
        var cache = NoteTextCache()
        cache.put("hello", url: a, modified: when, size: 5)
        XCTAssertEqual(cache.get(url: a, modified: when, size: 5), "hello")
    }

    func testMissOnADifferentModificationDate() {
        var cache = NoteTextCache()
        cache.put("hello", url: a, modified: when, size: 5)
        XCTAssertNil(cache.get(url: a, modified: when.addingTimeInterval(1), size: 5))
    }

    func testMissOnADifferentSize() {
        var cache = NoteTextCache()
        cache.put("hello", url: a, modified: when, size: 5)
        XCTAssertNil(cache.get(url: a, modified: when, size: 6))
    }

    func testAStaleEntryIsDropped() {
        var cache = NoteTextCache()
        cache.put("hello", url: a, modified: when, size: 5)
        XCTAssertNil(cache.get(url: a, modified: when, size: 6))
        XCTAssertNil(cache.get(url: a, modified: when, size: 5))
    }

    func testUnknownNoteMisses() {
        var cache = NoteTextCache()
        XCTAssertNil(cache.get(url: a, modified: when, size: 5))
    }

    func testPastCapacityTheLeastRecentlyUsedNoteGoes() {
        var cache = NoteTextCache(capacity: 2)
        let c = URL(fileURLWithPath: "/vault/c.md")
        cache.put("a", url: a, modified: when, size: 1)
        cache.put("b", url: b, modified: when, size: 1)
        cache.put("c", url: c, modified: when, size: 1)
        XCTAssertNil(cache.get(url: a, modified: when, size: 1))
        XCTAssertEqual(cache.get(url: b, modified: when, size: 1), "b")
        XCTAssertEqual(cache.get(url: c, modified: when, size: 1), "c")
    }

    func testAGetRefreshesRecencySoAnotherNoteGoesFirst() {
        var cache = NoteTextCache(capacity: 2)
        let c = URL(fileURLWithPath: "/vault/c.md")
        cache.put("a", url: a, modified: when, size: 1)
        cache.put("b", url: b, modified: when, size: 1)
        XCTAssertEqual(cache.get(url: a, modified: when, size: 1), "a")
        cache.put("c", url: c, modified: when, size: 1)
        XCTAssertEqual(cache.get(url: a, modified: when, size: 1), "a")
        XCTAssertNil(cache.get(url: b, modified: when, size: 1))
    }
}
