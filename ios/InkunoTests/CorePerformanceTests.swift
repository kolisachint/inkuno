import Foundation
import InkunoCore
import XCTest
@testable import Inkuno
import InkunoMarkdown

/// Measures, not checks: how long the shared core takes for what the iPhone asks of it on a big vault, and the
/// rules moved from Swift to the core against the Swift they replaced. The lines start with `PERF` in the test
/// log. CI runs a Debug build in the simulator: the numbers compare, they do not predict a phone.
@MainActor
final class CorePerformanceTests: XCTestCase {
    private func body(_ i: Int, of count: Int) -> String {
        "# Note \(i)\n\nArea: [[Note \((i * 7) % count)]] #tag\(i % 30)\n\n- [ ] task \(i)\n"
            + String(repeating: "Some words about the project and its plan. ", count: 20) + "\n"
    }

    private func time(_ work: () -> Void) -> Double {
        let start = Date()
        work()
        return Date().timeIntervalSince(start) * 1000
    }

    func testPerfIndexAndSearchOfABigVault() {
        for count in [2_000, 10_000] {
            let inputs = (0..<count).map {
                NoteInput(path: "folder \($0 % 40)/Note \($0).md", body: body($0, of: count), mtimeUnix: 1_765_000_000)
            }
            var index: VaultIndex?
            let build = time { index = VaultIndex(notes: inputs) }
            var hits = 0
            let search = time { hits = index?.search(query: "project plan", limit: 50).count ?? 0 }
            print(String(format: "PERF %d notes: index build %.1f ms, search %.2f ms (%d hits)", count, build, search, hits))
            XCTAssertEqual(index?.count(), UInt64(count))
        }
    }

    func testPerfRulesMovedFromSwift() {
        let texts = (0..<2_000).map { body($0, of: 2_000) }
        var core = ""
        var swift = ""
        let coreExcerpt = time { for text in texts { core = NoteExcerpt.of(text) } }
        let swiftExcerpt = time { for text in texts { swift = OldSwift.excerpt(text) } }
        XCTAssertEqual(core, swift)
        let base = texts[0]
        let ours = base + "typed here\n"
        let disk = "changed on the Mac\n" + base
        var a: VaultStore.Reconciled = .ours
        var b: VaultStore.Reconciled = .ours
        let coreSave = time { for _ in 0..<200 { a = VaultStore.reconcile(ours: ours, base: base, disk: disk) } }
        let swiftSave = time { for _ in 0..<200 { b = OldSwift.reconcile(ours: ours, base: base, disk: disk) } }
        XCTAssertEqual(a, b)
        print(String(format: "PERF excerpt of 2,000 notes: core %.1f ms, old Swift %.1f ms", coreExcerpt, swiftExcerpt))
        print(String(format: "PERF 200 saves reconciled: core %.1f ms, old Swift %.1f ms", coreSave, swiftSave))
    }

    func testPerfSettlingConflictCopies() async throws {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("inkuno-perf-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        for i in 0..<2_000 {
            try Data(body(i, of: 2_000).utf8).write(to: root.appendingPathComponent("Note \(i).md"))
        }
        try Data((body(1, of: 2_000) + "from the Mac\n").utf8)
            .write(to: root.appendingPathComponent("Note 1 (Mac's conflicted copy).md"))
        let store = VaultStore(vaultURL: root, defaults: UserDefaults(suiteName: "inkuno-perf-\(UUID().uuidString)")!)
        let start = Date()
        let settled = await store.settleConflictCopies()
        let ms = Date().timeIntervalSince(start) * 1000
        print(String(format: "PERF settle pass over 2,000 notes with one copy: %.1f ms", ms))
        XCTAssertEqual(settled.map(\.outcome), [.merged])
    }
}

/// The Swift these rules were before the core took them, kept here only to compare.
private enum OldSwift {
    static func excerpt(_ text: String) -> String {
        var inCode = false
        for raw in text.split(separator: "\n", omittingEmptySubsequences: false) {
            let trimmed = raw.trimmingCharacters(in: .whitespaces)
            if trimmed.hasPrefix("```") {
                inCode.toggle()
                continue
            }
            if inCode || trimmed.isEmpty || (trimmed.first == "#" && trimmed.drop(while: { $0 == "#" }).first == " ") {
                continue
            }
            var rest = trimmed
            for marker in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "> "] where rest.hasPrefix(marker) {
                rest = String(rest.dropFirst(marker.count))
                break
            }
            let line = rest.replacingOccurrences(of: "**", with: "").replacingOccurrences(of: "`", with: "")
                .trimmingCharacters(in: .whitespaces)
            if !line.isEmpty { return String(line.prefix(140)) }
        }
        return ""
    }

    static func reconcile(ours: String, base: String, disk: String?) -> VaultStore.Reconciled {
        guard let disk, disk != base, disk != ours else { return .ours }
        if ours == base { return .merged(disk) }
        if let merged = InkunoCore.mergeTexts(base: base, ours: ours, theirs: disk) { return .merged(merged) }
        return .clash(theirs: disk)
    }
}
