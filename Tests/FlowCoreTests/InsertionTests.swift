import XCTest
import AppKit
@testable import FlowCore

final class InsertionTests: XCTestCase {
    func testReadbackNormalizesParagraphsButRejectsUnchangedAndDuplicateDrafts() {
        let text = "The blue notebook\nis on the desk."
        XCTAssertTrue(InsertionCheck.matches("The\u{00a0}blue notebook\r\nis on the desk.\n", expected: text))
        XCTAssertFalse(InsertionCheck.matches("", expected: text))
        XCTAssertFalse(InsertionCheck.matches(text + text, expected: text))
        XCTAssertFalse(InsertionCheck.matches("The blue notebook", expected: text))
    }

    func testClipboardRoundTripPreservesFormatsAndRejectsProtectedItems() throws {
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        let item = NSPasteboardItem()
        item.setString("example", forType: .string)
        item.setData(Data([12,34]), forType: .init("dev.vocalflow.test"))
        XCTAssertTrue(board.writeObjects([item]))
        let backup = try ClipboardSnapshot(reading: board)
        board.clearContents()
        board.setString("temporary", forType: .string)
        backup.restore(to: board)
        XCTAssertEqual(board.string(forType: .string), "example")
        XCTAssertEqual(board.data(forType: .init("dev.vocalflow.test")), Data([12,34]))
        board.clearContents()
        board.setData(Data(), forType: .init("org.nspasteboard.ConcealedType"))
        XCTAssertThrowsError(try ClipboardSnapshot(reading: board))
    }
}
