import AppKit
import FlowCore

private extension AXUIElement {
    func attribute(_ key: String) -> CFTypeRef? {
        var result: CFTypeRef?
        guard AXUIElementCopyAttributeValue(self, key as CFString, &result) == .success else { return nil }
        return result
    }
    func element(_ key: String) -> AXUIElement? {
        guard let value = attribute(key), CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
        return (value as! AXUIElement)
    }
    var selection: CFRange? {
        guard let value = attribute(kAXSelectedTextRangeAttribute),
              CFGetTypeID(value) == AXValueGetTypeID() else { return nil }
        var range = CFRange()
        return AXValueGetValue(value as! AXValue, .cfRange, &range) ? range : nil
    }
}

@MainActor
protocol TextDestination {
    func insert(_ text: String) async throws
}

// Keep the original AX identity and selection until the paste is dispatched.
@MainActor
final class Destination: TextDestination {
    private let pid: pid_t
    private let app, field, window: AXUIElement
    private let original: NSString
    private let range: NSRange
    private var guardState = FocusGuard(captured: true)
    private var activation: NSObjectProtocol?
    private var timer: Timer?

    init?() {
        guard AXIsProcessTrusted(), let target = NSWorkspace.shared.frontmostApplication,
              target.processIdentifier != getpid() else { return nil }
        pid = target.processIdentifier
        let ax = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(ax, 0.15)
        guard let selected = ax.element(kAXFocusedUIElementAttribute),
              let win = ax.element(kAXFocusedWindowAttribute),
              let role = selected.attribute(kAXRoleAttribute) as? String,
              ["AXTextField","AXTextArea","AXComboBox"].contains(role),
              selected.attribute(kAXSubroleAttribute) as? String != "AXSecureTextField",
              let selection = selected.selection, let value = selected.attribute(kAXValueAttribute) as? NSString,
              selection.location >= 0, selection.length >= 0, selection.location <= value.length,
              selection.length <= value.length - selection.location else { return nil }
        func writable(_ key: String) -> Bool {
            var settable = DarwinBoolean(false)
            return AXUIElementIsAttributeSettable(selected, key as CFString, &settable) == .success && settable.boolValue
        }
        guard writable(kAXSelectedTextAttribute) || writable(kAXValueAttribute) else { return nil }
        app = ax
        field = selected
        window = win
        original = value
        range = NSRange(location: selection.location, length: selection.length)
        activation = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main
        ) { [weak self] note in
            MainActor.assumeIsolated {
                if let self, (note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication)?.processIdentifier != self.pid {
                    self.guardState.observe(matches: false)
                }
            }
        }
        timer = Timer.scheduledTimer(withTimeInterval: 0.3, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.guardState.valid else { return }
                let matches = self.matches()
                self.guardState.observe(matches: matches)
            }
        }
    }

    deinit {
        timer?.invalidate()
        if let activation { NSWorkspace.shared.notificationCenter.removeObserver(activation) }
    }

    private func focused() -> Bool {
        guard AXIsProcessTrusted(), NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              let active = app.element(kAXFocusedUIElementAttribute), CFEqual(active, field),
              let win = app.element(kAXFocusedWindowAttribute), CFEqual(win, window),
              field.attribute(kAXSubroleAttribute) as? String != "AXSecureTextField" else { return false }
        return true
    }

    private func matches() -> Bool {
        guard focused(), let selection = field.selection, selection.location == range.location, selection.length == range.length,
              let value = field.attribute(kAXValueAttribute) as? NSString else { return false }
        return original.isEqual(value)
    }

    func insert(_ text: String) async throws {
        timer?.invalidate()
        let expected = original.replacingCharacters(in: range, with: text)
        try Task.checkCancellation()
        guard guardState.valid && matches() else { throw FlowError("Focus changed. Copy your result instead.") }
        // An identical replacement needs no paste. An unchanged draft must never
        // trigger early clipboard restoration while Command-V is still in flight.
        if original.isEqual(to: expected) { return }
        try await FieldPaste.deliver(text, pid: pid, validate: {
            guardState.valid && matches()
        }, readback: {
            guard guardState.valid && focused() else { return .lostFocus }
            guard let value = field.attribute(kAXValueAttribute) as? String,
                  !original.isEqual(to: value),
                  InsertionCheck.matches(value, expected: expected) else { return .pending }
            return .verified
        })
    }
}
