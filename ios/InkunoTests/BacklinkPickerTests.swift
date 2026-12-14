import Foundation
import InkunoCore
import XCTest
@testable import Inkuno
import InkunoMarkdown

/// The backlink picker's choices: their names, folders, order and search, and the Markdown each writes (core
/// `backlinkMarkdown`, the desktop picker's `wiki::file_link`).
final class BacklinkPickerTests: XCTestCase {
    private func choice(_ path: String, _ kind: BacklinkChoice.Kind) -> BacklinkChoice {
        BacklinkChoice(url: URL(fileURLWithPath: "/vault/" + path), kind: kind, relativePath: path)
    }

    func testANoteIsNamedWithoutItsExtensionAndAFileWithIt() {
        XCTAssertEqual(choice("ideas/Plan.md", .note).name, "Plan")
        XCTAssertEqual(choice("Pages/Year report.html", .page).name, "Year report.html")
        XCTAssertEqual(choice("chart.png", .image).name, "chart.png")
    }

    func testTheFolderIsThePathWithoutTheFileName() {
        XCTAssertEqual(BacklinkChoice.folder(of: "ideas/a/Plan.md"), "ideas/a")
        XCTAssertEqual(BacklinkChoice.folder(of: "Plan.md"), "")
        XCTAssertEqual(choice("Pages/Year.html", .page).folder, "Pages")
    }

    func testANoteOrAPageIsLinkedAndAPictureEmbeddedRelativeToTheNote() {
        XCTAssertEqual(choice("Plan.md", .note).markdown(fromNote: "ideas/Note.md"), "[Plan](../Plan.md)")
        XCTAssertEqual(
            choice("Pages/Year report.html", .page).markdown(fromNote: "Note.md"),
            "[Year report](Pages/Year%20report.html)"
        )
        XCTAssertEqual(
            choice("ideas/Attachments/chart.png", .image).markdown(fromNote: "ideas/Note.md"),
            "![chart](Attachments/chart.png)"
        )
        // A note outside the vault links from the vault's root.
        XCTAssertEqual(choice("Plan.md", .note).markdown(fromNote: nil), "[Plan](Plan.md)")
    }

    func testTheListGoesNotesThenPagesThenPicturesEachByName() {
        let ordered = BacklinkChoice.ordered([
            choice("b.png", .image),
            choice("Zeta.md", .note),
            choice("a.html", .page),
            choice("alpha.md", .note),
        ])
        XCTAssertEqual(ordered.map(\.relativePath), ["alpha.md", "Zeta.md", "a.html", "b.png"])
    }

    func testTheSearchFiltersByNameAndAnEmptyOneKeepsEverything() {
        let all = [choice("Plan.md", .note), choice("chart.png", .image), choice("Year.html", .page)]
        XCTAssertEqual(BacklinkChoice.matching(all, query: "").count, 3)
        XCTAssertEqual(BacklinkChoice.matching(all, query: "CHART").map(\.relativePath), ["chart.png"])
        XCTAssertEqual(BacklinkChoice.matching(all, query: "year").map(\.relativePath), ["Year.html"])
        XCTAssertTrue(BacklinkChoice.matching(all, query: "zzz").isEmpty)
    }
}
