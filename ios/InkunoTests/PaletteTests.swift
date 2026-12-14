import Foundation
import InkunoCore
import XCTest
@testable import Inkuno
import InkunoMarkdown

/// Palette ranking, commands and search, through the core (`rank.rs` `fuzzy`, `palette_list.rs`, `search`,
/// `snippet_line`).
final class PaletteTests: XCTestCase {
    /// The core scores folded text, as the palette passes it.
    private func score(_ query: String, _ name: String) -> Int32? {
        fuzzyScore(query: foldText(text: query), name: foldText(text: name))
    }

    func testEmptyQueryMatchesEverything() {
        XCTAssertNotNil(score("", "Courses"))
    }

    func testSubstringBeatsSubsequenceAndEarlierBeatsLater() {
        let courses = score("cou", "courses")!
        let lesCourses = score("cou", "les courses")!
        XCTAssertGreaterThan(courses, lesCourses)

        let sub = score("crs", "courses")
        let full = score("ours", "courses")
        XCTAssertNotNil(sub)
        XCTAssertGreaterThan(full!, sub!)
    }

    func testNoMatchIsNil() {
        XCTAssertNil(score("xyz", "courses"))
    }

    func testFoldsAccents() {
        XCTAssertEqual(foldText(text: "Thème Été"), "theme ete")
        XCTAssertNotNil(score("theme", "Thème"))
    }

    /// The core lists the commands (`palette_list.rs`, tested there); every id it gives has an action here.
    func testEveryCoreCommandHasAnAction() {
        let all = paletteCommands(hasNote: true, hasPending: true, hasFormatHost: true, hasPanelHost: true)
        XCTAssertFalse(all.isEmpty)
        for info in all {
            XCTAssertNotNil(PaletteCommand.action(for: info.id), info.id)
        }
        let rows = PaletteCommand.all(for: URL(fileURLWithPath: "/v/Note.md"), hasPanelHost: true, hasPending: true, hasFormatHost: true)
        XCTAssertEqual(rows.map(\.id), all.map(\.id))
        XCTAssertFalse(PaletteCommand.all(for: nil, hasPanelHost: true).map(\.title).contains("Save version"))
    }

    func testSearchListsNamesThenTextWithTheMatchingLine() {
        let index = VaultIndex(notes: [
            NoteInput(path: "courses.md", body: "- lait", mtimeUnix: 0),
            NoteInput(path: "Notes.md", body: "# Plan\n\n- [ ] **Book** the flight\n", mtimeUnix: 0),
        ])

        let byName = index.search(query: "cou", limit: 10)
        XCTAssertEqual(byName.map(\.name), ["courses"])
        XCTAssertEqual(byName.first?.kind, .byName)

        let byText = index.search(query: "book", limit: 10)
        XCTAssertEqual(byText.map(\.name), ["Notes"])
        XCTAssertEqual(byText.first?.kind, .byText)
        XCTAssertEqual(byText.first?.snippet?.text.contains("Book"), true)
        XCTAssertTrue(index.search(query: "nothing", limit: 10).isEmpty)
    }
}
