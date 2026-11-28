import Foundation
import XCTest
@testable import Inkuno

/// The HTML page title (v4-ios row 9): `<title>` from the head, else the file name.
/// Mirrors the core's `inkuno_logic::html::html_title`, so the tree matches the Mac tab.
@MainActor
final class HTMLTitleTests: XCTestCase {
    func testSimpleTitle() {
        XCTAssertEqual(HTMLTitle.title(of: "<html><head><title>My page</title></head>"), "My page")
    }

    func testTagCaseAndAttributes() {
        XCTAssertEqual(HTMLTitle.title(of: #"<HEAD><TITLE lang="en">Notes</TITLE>"#), "Notes")
        XCTAssertEqual(HTMLTitle.title(of: "<title\n>Spread</Title>"), "Spread")
    }

    func testAnotherElementIsNoTitle() {
        XCTAssertNil(HTMLTitle.title(of: "<titles>No</titles>"))
        XCTAssertEqual(HTMLTitle.title(of: "<titlex>No</titlex><title>Yes</title>"), "Yes")
    }

    func testTitleInCommentOrScriptIsHidden() {
        XCTAssertEqual(HTMLTitle.title(of: "<!-- <title>Old</title> --><title>New</title>"), "New")
        XCTAssertEqual(
            HTMLTitle.title(of: "<script>var s = '<title>No</title>';</script><title>Yes</title>"),
            "Yes"
        )
        XCTAssertEqual(
            HTMLTitle.title(of: "<svg><title>Icon</title></svg><title>Page</title>"),
            "Page"
        )
        XCTAssertNil(HTMLTitle.title(of: "<!-- <title>No</title>"))
    }

    func testEntitiesDecodeOnce() {
        XCTAssertEqual(
            HTMLTitle.title(of: "<title>A &amp; B &lt;3 &quot;x&quot; &#39;y&#39; &gt;</title>"),
            "A & B <3 \"x\" 'y' >"
        )
        XCTAssertEqual(HTMLTitle.title(of: "<title>&amp;lt;</title>"), "&lt;")
    }

    func testWhitespaceCollapses() {
        XCTAssertEqual(HTMLTitle.title(of: "<title>\n  Two\t\nlines  </title>"), "Two lines")
    }

    func testMissingOrEmptyTitleIsNil() {
        XCTAssertNil(HTMLTitle.title(of: ""))
        XCTAssertNil(HTMLTitle.title(of: "<title>   </title>"))
        XCTAssertNil(HTMLTitle.title(of: "<title>never closed"))
    }

    func testLongTitleCutsToEightyCharacters() {
        let long = String(repeating: "é", count: 100)
        let title = HTMLTitle.title(of: "<title>\(long)</title>")
        XCTAssertEqual(title?.count, 80)
    }

    func testFirstTitleWins() {
        XCTAssertEqual(HTMLTitle.title(of: "<title>One</title><title>Two</title>"), "One")
    }

    // MARK: Listing

    /// `.html` lists as a page and a conflict copy is detected; the page shows its `<title>`.
    func testHTMLListsAsAPageWithItsTitle() throws {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-html-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-html-\(UUID().uuidString)")!)
        try Data("<title>Launch metrics</title>".utf8).write(to: root.appendingPathComponent("launch-report.html"))
        try Data("x".utf8).write(to: root.appendingPathComponent("Week plan (conflict 2026-11-25).md"))

        let entries = try store.entries(in: root)
        let page = try XCTUnwrap(entries.first { $0.kind == .page })
        XCTAssertEqual(HTMLTitle.displayTitle(for: page.url, vault: store), "Launch metrics")

        let copy = try XCTUnwrap(entries.first { $0.isConflictCopy })
        XCTAssertEqual(copy.conflictSourceURL?.lastPathComponent, "Week plan.md")
    }

    func testPageWithoutTitleFallsBackToTheFileName() throws {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-html-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-html-\(UUID().uuidString)")!)
        try Data("<h1>No title here</h1>".utf8).write(to: root.appendingPathComponent("notes.html"))

        let entries = try store.entries(in: root)
        let page = try XCTUnwrap(entries.first { $0.kind == .page })
        XCTAssertEqual(HTMLTitle.displayTitle(for: page.url, vault: store), "notes")
    }
}
