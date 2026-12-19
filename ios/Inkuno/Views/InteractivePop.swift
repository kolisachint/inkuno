import UIKit

/// The note hides the navigation bar (prototype v6.2 row 7), and a hidden bar turns off UIKit's edge swipe back. This
/// keeps the swipe: the stack's own gesture goes back whenever there is a page under the top one.
extension UINavigationController: UIGestureRecognizerDelegate {
    override open func viewDidLoad() {
        super.viewDidLoad()
        interactivePopGestureRecognizer?.delegate = self
    }

    public func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        viewControllers.count > 1
    }
}
