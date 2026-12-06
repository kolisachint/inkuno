import Foundation
import InkunoCore
import XCTest
@testable import Inkuno

/// The conflict-copy naming rule, the missing-note tolerance and the clean merge (v4-ios row 8).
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

    // The merge-both result and the changed-line marks are the core's (`merge::conflict_result`,
    // `merge::conflict_lines`), tested in Rust.

    // MARK: Clean merge through the core

    func testCleanMergeAppliesToTheIPhoneText() {
        let base = "one\ntwo\nthree\n"
        let ours = "one\ntwo typed\nthree\n"
        let theirs = "one\ntwo\nthree agent\n"
        XCTAssertEqual(InkunoCore.mergeTexts(base: base, ours: ours, theirs: theirs), "one\ntwo typed\nthree agent\n")
    }

    func testClashingLinesHaveNoCleanMerge() {
        XCTAssertNil(InkunoCore.mergeTexts(base: "one\ntwo\n", ours: "one\nmine\n", theirs: "one\ntheirs\n"))
    }
}
