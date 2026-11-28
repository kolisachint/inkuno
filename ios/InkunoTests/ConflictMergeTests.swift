import Foundation
import InkunoCore
import XCTest
@testable import Inkuno

/// The conflict-copy naming rule and the merge-both result (v4-ios row 8).
final class ConflictMergeTests: XCTestCase {
    // MARK: Naming (mirrors `shell/notes.rs` `conflict_path` / `free_conflict_path`)

    func testConflictCopyMapsToItsNote() {
        let copy = URL(fileURLWithPath: "/vault/Projects/Week plan (conflict 2026-11-25).md")
        XCTAssertEqual(
            ConflictMerge.target(ofConflictCopy: copy)?.path,
            "/vault/Projects/Week plan.md"
        )
    }

    func testNumberedConflictCopyMapsToItsNote() {
        let copy = URL(fileURLWithPath: "/vault/Week plan (conflict 2026-11-25) 2.md")
        XCTAssertEqual(
            ConflictMerge.target(ofConflictCopy: copy)?.path,
            "/vault/Week plan.md"
        )
    }

    func testOrdinaryNoteIsNoConflictCopy() {
        XCTAssertNil(ConflictMerge.target(ofConflictCopy: URL(fileURLWithPath: "/vault/Week plan.md")))
        XCTAssertNil(ConflictMerge.target(ofConflictCopy: URL(fileURLWithPath: "/vault/Week (plan).md")))
        XCTAssertNil(ConflictMerge.target(ofConflictCopy: URL(fileURLWithPath: "/vault/Week plan (conflict 2026-11-25) tomorrow.md")))
        XCTAssertFalse(ConflictMerge.isConflictCopy(URL(fileURLWithPath: "/vault/Week plan.md")))
        XCTAssertTrue(ConflictMerge.isConflictCopy(URL(fileURLWithPath: "/vault/Week plan (conflict 2026-11-25).md")))
    }

    // MARK: Missing-note tolerance

    func testOnlyARealNotFoundCountsAsMissing() {
        let notFound = NSError(domain: NSCocoaErrorDomain, code: NSFileReadNoSuchFileError)
        XCTAssertTrue(ConflictMerge.isMissingNote(notFound))
        XCTAssertFalse(ConflictMerge.isMissingNote(VaultError.notDownloaded(URL(fileURLWithPath: "/vault/Note.md"))))
        XCTAssertFalse(ConflictMerge.isMissingNote(VaultError.coordination("claimed")))
        XCTAssertFalse(ConflictMerge.isMissingNote(NSError(domain: NSCocoaErrorDomain, code: NSFileReadNoSuchFileError + 1)))
    }

    // MARK: Merge both (Mac first)

    func testMergeBothKeepsBothVariantsOfEachClashingLineMacFirst() {
        let mac = "- [ ] Spacing pass\n- [ ] Links: see [Roadmap](Roadmap.md)"
        let iphone = "- [ ] Spacing pass for the editor\n- [ ] Links: picker writes relative links"
        XCTAssertEqual(
            ConflictMerge.mergeBoth(ours: iphone, theirs: mac),
            "- [ ] Spacing pass\n- [ ] Spacing pass for the editor\n"
                + "- [ ] Links: see [Roadmap](Roadmap.md)\n- [ ] Links: picker writes relative links"
        )
    }

    func testMergeBothKeepsUnchangedLinesOnce() {
        XCTAssertEqual(
            ConflictMerge.mergeBoth(ours: "one\nmine\nthree", theirs: "one\ntheirs\nthree"),
            "one\ntheirs\nmine\nthree"
        )
    }

    func testMergeBothKeepsALongerSidesExtraLines() {
        XCTAssertEqual(
            ConflictMerge.mergeBoth(ours: "one\ntwo", theirs: "one\ntwo\nthree"),
            "one\ntwo\nthree"
        )
    }

    func testResultKeepsOneSide() {
        XCTAssertEqual(ConflictMerge.result(ours: "a", theirs: "b", choice: .iphone), "a")
        XCTAssertEqual(ConflictMerge.result(ours: "a", theirs: "b", choice: .mac), "b")
    }

    // MARK: Clean merge through the core

    func testCleanMergeAppliesToTheIPhoneText() throws {
        let base = "one\ntwo\nthree\n"
        let ours = "one\ntwo typed\nthree\n"
        let theirs = "one\ntwo\nthree agent\n"
        let edits = try XCTUnwrap(InkunoCore.mergeOnto(base: base, ours: ours, theirs: theirs))
        XCTAssertEqual(ConflictMerge.apply(edits: edits, to: ours), "one\ntwo typed\nthree agent\n")
    }

    func testClashingLinesHaveNoCleanMerge() {
        XCTAssertNil(InkunoCore.mergeOnto(base: "one\ntwo\n", ours: "one\nmine\n", theirs: "one\ntheirs\n"))
    }
}
