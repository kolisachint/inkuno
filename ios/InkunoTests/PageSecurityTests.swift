import WebKit
import XCTest
@testable import Inkuno

/// The network block for vault pages (see `PageContentRules`): every `http`/`https` subresource is
/// stopped, while the `file://` page and its same-folder files load, and outside links still reach
/// the ask-before-Safari policy.
final class PageSecurityTests: XCTestCase {
    /// The rule list compiles in the content-rule store.
    func testRulesCompile() async {
        let list = await PageContentRules.compiled()
        XCTAssertNotNil(list)
    }

    /// The rules block network subresources only: no `document` type (the page itself and outside
    /// top-level links still load to reach the Safari question), and a plain block action.
    func testRulesBlockNetworkSubresources() throws {
        let data = try XCTUnwrap(PageContentRules.json.data(using: .utf8))
        let rules = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [[String: Any]])
        XCTAssertEqual(rules.count, 1)
        let trigger = try XCTUnwrap(rules[0]["trigger"] as? [String: Any])
        XCTAssertEqual(trigger["url-filter"] as? String, "^https?://")
        let types = try XCTUnwrap(trigger["resource-type"] as? [String])
        XCTAssertTrue(types.contains("image"))
        XCTAssertTrue(types.contains("script"))
        XCTAssertTrue(types.contains("style-sheet"))
        XCTAssertTrue(types.contains("font"))
        XCTAssertTrue(types.contains("media"))
        XCTAssertFalse(types.contains("document"))
        XCTAssertFalse(types.contains("popup"))
        let action = try XCTUnwrap(rules[0]["action"] as? [String: Any])
        XCTAssertEqual(action["type"] as? String, "block")
    }
}
