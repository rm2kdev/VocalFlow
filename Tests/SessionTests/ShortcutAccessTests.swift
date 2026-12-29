import XCTest
import CoreGraphics
@testable import VocalFlow

@MainActor
final class ShortcutAccessTests: XCTestCase {
    func testEnabledModifierOnlyListenerIsInsufficient() async {
        var tap = CGEventTapInformation()
        tap.tappingProcess = getpid()
        tap.enabled = true
        tap.tapPoint = .cgSessionEventTap
        tap.options = .listenOnly
        // The two masks observed before and after enabling Input Monitoring.
        tap.eventsOfInterest = 4106
        XCTAssertFalse(Shortcut.acceptsKeyboardEvents(tap))
        tap.eventsOfInterest = 7178
        XCTAssertTrue(Shortcut.acceptsKeyboardEvents(tap))
        for event in [CGEventType.keyDown, .keyUp, .flagsChanged] {
            tap.eventsOfInterest = 7178 & ~(1 << event.rawValue)
            XCTAssertFalse(Shortcut.acceptsKeyboardEvents(tap))
        }
        tap.eventsOfInterest = 7178
        tap.enabled = false
        XCTAssertFalse(Shortcut.acceptsKeyboardEvents(tap))
        tap.enabled = true
        tap.tappingProcess = -1
        XCTAssertFalse(Shortcut.acceptsKeyboardEvents(tap))
    }
}
