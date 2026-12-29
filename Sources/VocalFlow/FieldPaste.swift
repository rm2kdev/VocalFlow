import AppKit
import FlowCore

/// A single paste triggers the normal editing event, including in rich text editors.
/// Scope the paste to one process, revalidate after clipboard access, and never send Return.
@MainActor
enum FieldPaste {
    enum Readback { case pending, verified, lostFocus }

    static func deliver(_ text: String, pid: pid_t, validate: () -> Bool,
                        readback: () -> Readback) async throws {
        guard let down = CGEvent(keyboardEventSource: nil, virtualKey: 9, keyDown: true),
              let up = CGEvent(keyboardEventSource: nil, virtualKey: 9, keyDown: false) else {
            throw FlowError("Paste is unavailable. Copy the result manually.")
        }
        down.flags = .maskCommand
        up.flags = .maskCommand
        try await pasteOnce(text, board: .general, validate: validate, post: {
            down.postToPid(pid)
            up.postToPid(pid)
        }, readback: readback)
    }

    // Keep the clipboard transaction and its verification together. A chat draft can
    // exist for only a few frames before the user sends it and the editor clears.
    static func pasteOnce(_ text: String, board: NSPasteboard, validate: () -> Bool,
                          post: () -> Void, readback: () -> Readback) async throws {
        let before = board.changeCount
        let snapshot = try ClipboardSnapshot(reading: board)
        try Task.checkCancellation()
        guard before == board.changeCount, validate() else {
            throw FlowError("The clipboard or field changed. Copy your result instead.")
        }
        let item = NSPasteboardItem()
        item.setString(text, forType: .string)
        item.setData(Data(), forType: .init("org.nspasteboard.TransientType"))
        board.prepareForNewContents(with: .currentHostOnly)
        let written = board.writeObjects([item])
        let ownChange = board.changeCount
        var restored = false
        func restore() {
            // Respect a subsequent user copy, even if the field failed to accept our paste.
            if !restored && board.changeCount == ownChange { snapshot.restore(to: board) }
            restored = true
        }
        defer { restore() }
        guard written, validate(), board.changeCount == ownChange else {
            throw FlowError("Couldn’t safely paste. Copy your result instead.")
        }
        post()
        let start = ContinuousClock.now
        var lostFocus = false
        // Sample immediately, then back off. Allow a slow client the original 420 ms
        // to consume the clipboard, plus 400 ms for delayed Accessibility updates.
        for offset in [0, 8, 16, 28, 44, 64, 90, 125, 170, 230, 310, 420, 500, 580, 660, 740, 820] {
            if lostFocus && offset < 420 { continue }
            let deadline = start + .milliseconds(offset)
            if deadline > .now {
                // Once posted, cancellation must not swap the old clipboard back mid-paste.
                await Task.detached { try? await Task.sleep(until: deadline, clock: .continuous) }.value
            }
            if offset >= 420 { restore() }
            if lostFocus { break }
            switch readback() {
            case .verified: return
            case .pending: continue
            case .lostFocus: lostFocus = true
            }
        }
        throw FlowError("Couldn’t verify insertion. Check your draft or sent message before pasting.")
    }
}
