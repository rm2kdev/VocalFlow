import AppKit
import FlowCore

// Listen only. No global interception of other applications' keyboard events.
@MainActor
final class Shortcut {
    private var port: CFMachPort?
    private var source: CFRunLoopSource?
    var key: Activation = .rightControl
    var machine = GestureMachine()
    var action: (GestureMachine.Action) -> Void = { _ in }
    var isPanelClick: () -> Bool = { false }
    var cycleEnabled = true
    var interrupted: () -> Void = {}
    var active: Bool { port.map { CGEvent.tapIsEnabled(tap: $0) } ?? false }

    private static let keyboardMask: CGEventMask = [CGEventType.flagsChanged, .keyDown, .keyUp]
        .reduce(0) { $0 | (1 << $1.rawValue) }

    // macOS can create an enabled listener but strip keyDown and keyUp from its mask.
    // That prevents Escape and ordinary shortcut chords from being detected.
    static func acceptsKeyboardEvents(_ tap: CGEventTapInformation) -> Bool {
        tap.tappingProcess == getpid() && tap.enabled && tap.tapPoint == .cgSessionEventTap &&
        tap.options == .listenOnly && tap.eventsOfInterest & keyboardMask == keyboardMask
    }

    private func keyboardAccess() -> Bool {
        var count: UInt32 = 0
        guard CGGetEventTapList(0, nil, &count) == .success else { return CGPreflightListenEventAccess() }
        var taps = Array(repeating: CGEventTapInformation(), count: Int(count) + 4)
        guard CGGetEventTapList(UInt32(taps.count), &taps, &count) == .success else { return CGPreflightListenEventAccess() }
        return taps.prefix(Int(count)).contains(where: Self.acceptsKeyboardEvents)
    }

    func stop() {
        machine = GestureMachine()
        if let source { CFRunLoopRemoveSource(CFRunLoopGetMain(), source, .commonModes) }
        if let port { CFMachPortInvalidate(port) }
        source = nil
        port = nil
    }

    func start() {
        if active && keyboardAccess() { return }
        stop()
        let mask = Self.keyboardMask | (1 << CGEventType.leftMouseDown.rawValue) | (1 << CGEventType.rightMouseDown.rawValue)
        port = CGEvent.tapCreate(tap: .cgSessionEventTap, place: .tailAppendEventTap,
            options: .listenOnly, eventsOfInterest: mask, callback: { _, type, event, info in
                let hotkey = Unmanaged<Shortcut>.fromOpaque(info!).takeUnretainedValue()
                // Keep synchronous AX and audio setup outside the tap callback.
                let code = event.getIntegerValueField(.keyboardEventKeycode)
                let repeatKey = type == .keyDown && event.getIntegerValueField(.keyboardEventAutorepeat) != 0
                let time = Double(event.timestamp) / 1e9
                let flags = event.flags.rawValue
                if !repeatKey {
                    DispatchQueue.main.async {
                        hotkey.receive(type, code: code, time: time, flags: flags)
                    }
                }
                return Unmanaged.passUnretained(event)
            }, userInfo: Unmanaged.passUnretained(self).toOpaque())
        if let port {
            source = CFMachPortCreateRunLoopSource(nil, port, 0)
            CFRunLoopAddSource(CFRunLoopGetMain(), source, .commonModes)
            CGEvent.tapEnable(tap: port, enable: true)
            if !keyboardAccess() { stop() }
        }
    }

    func receive(_ type: CGEventType, code: Int64, time: Double, flags: UInt64) {
        if type == .tapDisabledByTimeout || type == .tapDisabledByUserInput {
            machine = GestureMachine()
            if let port { CGEvent.tapEnable(tap: port, enable: true) }
            interrupted()
            return
        }
        if type == .keyDown && code == 53 {
            machine = GestureMachine()
            action(.cancel)
            return
        }
        if code == key.keyCode && (type == .flagsChanged || type == .keyDown || type == .keyUp) {
            let down = key.mask.map { flags & $0 != 0 } ?? (type == .keyDown)
            let modified = flags & 0x207f & ~(key.mask ?? 0) != 0
            action(down ? machine.press(at: time, modified: modified) : machine.release(at: time))
        } else if type == .flagsChanged && cycleEnabled && (code == 58 || code == 61) {
            let mask: UInt64 = code == 58 ? 0x20 : 0x40
            let other = flags & 0x207f & ~mask & ~(key.mask ?? 0)
            action(machine.optionChanged(code: code, down: flags & mask != 0, at: time, modified: other != 0))
        } else if (type == .leftMouseDown || type == .rightMouseDown) && isPanelClick() {
            machine.resetOption()
        } else if type != .keyUp {
            action(machine.chord())
        }
    }
}
