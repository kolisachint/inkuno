import WebKit
import XCTest
@testable import Inkuno
import InkunoMarkdown

/// The network block for vault pages (see `PageContentRules`): every `http`/`https` subresource is
/// stopped, while the `file://` page and its same-folder files load, and outside links still reach
/// the ask-before-Safari policy.
///
/// The rule list's shape is asserted exactly here; compiling it runs in the app at page open
/// (`HTMLPageView.task`), since the unsigned simulator test host cannot run the WebKit content-rule
/// compiler (the compile call never completes there and takes the runner down with it).
final class PageSecurityTests: XCTestCase {
    /// The rules are exactly one block rule over network subresources: no `document` type (the page
    /// itself and outside top-level links still load to reach the Safari question), and a plain
    /// block action.
    func testRulesBlockNetworkSubresources() throws {
        let data = try XCTUnwrap(PageContentRules.json.data(using: .utf8))
        let rules = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [[String: Any]])
        XCTAssertEqual(rules.count, 1)
        let rule = try XCTUnwrap(rules.first)
        XCTAssertEqual(rule.count, 2)
        let trigger = try XCTUnwrap(rule["trigger"] as? [String: Any])
        XCTAssertEqual(trigger.count, 2)
        XCTAssertEqual(trigger["url-filter"] as? String, "^https?://")
        let types = try XCTUnwrap(trigger["resource-type"] as? [String])
        XCTAssertEqual(types.sorted(), ["font", "image", "media", "raw", "script", "style-sheet", "svg-document"])
        let action = try XCTUnwrap(rule["action"] as? [String: Any])
        XCTAssertEqual(action as? [String: String], ["type": "block"])
    }

    /// The store identifier is stable, so the app compiles the list once and reuses the cache.
    func testRulesIdentifierIsStable() {
        XCTAssertEqual(PageContentRules.identifier, "inkuno.block-network")
    }

    // The navigation policy is the core's (`routes::route`, `page_route`), tested in Rust.
}
