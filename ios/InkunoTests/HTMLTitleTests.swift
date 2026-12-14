import Foundation
import XCTest
@testable import Inkuno
import InkunoMarkdown

/// The HTML page title (v4-ios row 9): `<title>` from the head (core `html_title`), else the file name.
@MainActor
final class HTMLTitleTests: XCTestCase {
    // The `<title>` scan is the core's (`html::html_title`), tested in Rust.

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
