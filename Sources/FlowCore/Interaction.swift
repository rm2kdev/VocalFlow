import Foundation

public enum Activation: String, CaseIterable, Sendable {
    case rightOption = "Right Option"
    case rightControl = "Right Control"
    case rightCommand = "Right Command"
    case f18 = "F18"
    case f19 = "F19"

    public var keyCode: Int64 {
        switch self {
        case .rightOption: 61
        case .rightControl: 62
        case .rightCommand: 54
        case .f18: 79
        case .f19: 80
        }
    }
    // Device-specific bits from IOKit/hidsystem/IOLLEvent.h.
    public var mask: UInt64? {
        switch self {
        case .rightOption: 0x40
        case .rightControl: 0x2000
        case .rightCommand: 0x10
        default: nil
        }
    }
}

public struct GestureMachine {
    public enum Action { case begin, lock, finish, cancel, chord, cycle, cycleAndFinish, none }
    public static let threshold = 0.32
    private static let optionTapLimit = 0.5
    private var down: TimeInterval?
    private var locked = false
    private var option: (code: Int64, time: TimeInterval)?

    public mutating func optionChanged(code: Int64, down pressed: Bool, at time: TimeInterval, modified: Bool) -> Action {
        guard down != nil || locked else { return .none }
        if pressed {
            guard option == nil, !modified else { return chord() }
            option = (code, time)
            return .none
        }
        defer { option = nil }
        guard let option, option.code == code, !modified, time - option.time < Self.optionTapLimit else { return .none }
        return .cycle
    }

    public mutating func resetOption() { option = nil }
    public init() {}
    public mutating func press(at time: TimeInterval, modified: Bool = false) -> Action {
        guard down == nil, !modified else { return .none }
        option = nil
        down = time
        return locked ? .none : .begin
    }
    public mutating func release(at time: TimeInterval) -> Action {
        guard let start = down else { return .none }
        down = nil
        if locked || time - start >= Self.threshold {
            locked = false
            // The user may release Control a fraction before Option at the end of a hold.
            defer { option = nil }
            if let option, time - option.time < Self.optionTapLimit { return .cycleAndFinish }
            return .finish
        }
        // Preserve an overlapping Option tap until its own key-up in toggle mode.
        locked = true
        return .lock
    }
    public mutating func chord() -> Action {
        option = nil
        guard down != nil else { return .none }
        down = nil
        return locked ? .none : .chord
    }
}

public struct FocusGuard {
    public private(set) var valid: Bool
    public init(captured: Bool) { valid = captured }
    public mutating func observe(matches: Bool) { valid = valid && matches }
    public func deliver(_ text: String, matches: () -> Bool, write: (String) -> Bool) throws {
        guard valid && matches() else {
            throw FlowError("Focus, selection or field changed. Copy your result instead.")
        }
        guard write(text) else {
            throw FlowError("Couldn’t verify insertion. Check the field before pasting.")
        }
    }
}

public enum InsertionCheck {
    // Rich text editors may expose a trailing paragraph break and nonbreaking spaces to AX.
    public static func matches(_ actual: String, expected: String) -> Bool {
        func normalized(_ value: String) -> String {
            value.replacingOccurrences(of: "\r\n", with: "\n")
                .replacingOccurrences(of: "\u{00a0}", with: " ")
                .trimmingCharacters(in: .newlines)
        }
        return normalized(actual) == normalized(expected)
    }
}
