import AppKit
import XCTest
@testable import FlowCore
@testable import VocalFlow

@MainActor
final class FieldPasteTests: XCTestCase {
    // Isolate every test from the user's clipboard and never post real keyboard events.
    private func clipboard() -> NSPasteboard {
        let board = NSPasteboard.withUniqueName()
        board.clearContents()
        board.setString("before", forType: .string)
        return board
    }

    func testQuickSendDuringOriginalClipboardDelayConfirmsOnlyOnePaste() async throws {
        let board = clipboard()
        defer { board.releaseGlobally() }
        var posts = 0, checks = 0
        var start = ContinuousClock.now
        let expected = "Start here"
        try await FieldPaste.pasteOnce("here", board: board, validate: { true }, post: {
            posts += 1
            start = .now
            XCTAssertEqual(board.string(forType: .string), "here")
        }, readback: {
            checks += 1
            let elapsed = start.duration(to: .now)
            // The editor takes one frame to accept the text, then Return clears it.
            let value = elapsed < .milliseconds(16) ? "Start " :
                elapsed < .milliseconds(150) ? "Start here\n" : ""
            return InsertionCheck.matches(value, expected: expected) ? .verified : .pending
        })
        XCTAssertGreaterThan(checks, 1)
        XCTAssertEqual(posts, 1)
        XCTAssertEqual(board.string(forType: .string), "before")
    }

    func testImmediateReadbackIsFinalEvenWhenTheNextReadWouldBeEmpty() async throws {
        let board = clipboard()
        defer { board.releaseGlobally() }
        var checks = 0
        try await FieldPaste.pasteOnce("Hello", board: board, validate: { true }, post: {}, readback: {
            checks += 1
            return checks == 1 ? .verified : .pending
        })
        XCTAssertEqual(checks, 1)
        XCTAssertEqual(board.string(forType: .string), "before")
    }

    func testDelayedReadbackAfterClipboardRestoration() async throws {
        let board = clipboard()
        defer { board.releaseGlobally() }
        var posts = 0
        try await FieldPaste.pasteOnce("Hello", board: board, validate: { true }, post: {
            posts += 1
        }, readback: {
            board.string(forType: .string) == "before" ? .verified : .pending
        })
        XCTAssertEqual(posts, 1)
    }

    func testAnEmptyComposerAloneDoesNotProveItWasSent() async {
        let board = clipboard()
        defer { board.releaseGlobally() }
        var posts = 0
        do {
            try await FieldPaste.pasteOnce("Hello", board: board, validate: { true }, post: {
                posts += 1
            }, readback: { .pending })
            XCTFail("Unverified paste must leave Copy available")
        } catch {
            XCTAssertTrue(error.localizedDescription.contains("verify insertion"))
        }
        XCTAssertEqual(posts, 1)
        XCTAssertEqual(board.string(forType: .string), "before")
    }

    func testFocusLossCannotBeReversedByALaterMatch() async {
        let board = clipboard()
        defer { board.releaseGlobally() }
        var checks = 0
        do {
            try await FieldPaste.pasteOnce("Hello", board: board, validate: { true }, post: {}, readback: {
                checks += 1
                return checks == 1 ? .lostFocus : .verified
            })
            XCTFail("Lost focus must fail verification")
        } catch {
            XCTAssertTrue(error.localizedDescription.contains("verify insertion"))
        }
        XCTAssertEqual(checks, 1)
        XCTAssertEqual(board.string(forType: .string), "before")
    }

    func testNewUserCopyWinsEvenOnQuickSuccess() async throws {
        let board = clipboard()
        defer { board.releaseGlobally() }
        try await FieldPaste.pasteOnce("Hello", board: board, validate: { true }, post: {
            board.clearContents()
            board.setString("My next copy", forType: .string)
        }, readback: { .verified })
        XCTAssertEqual(board.string(forType: .string), "My next copy")
    }

    func testLateValidationFailureRestoresClipboardWithoutPosting() async {
        let board = clipboard()
        defer { board.releaseGlobally() }
        var validations = 0
        do {
            try await FieldPaste.pasteOnce("Hello", board: board, validate: {
                validations += 1
                return validations == 1
            }, post: { XCTFail("Must not post after a focus change") }, readback: { .pending })
            XCTFail("Changed destination must fail")
        } catch {
            XCTAssertEqual(validations, 2)
            XCTAssertEqual(board.string(forType: .string), "before")
        }
    }
}
