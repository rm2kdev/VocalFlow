import SwiftUI
import FlowCore

/// Each bar is the peak from two adjacent 32 ms bins, newest on the right.
struct VoiceTrace: View {
    let levels: [Double]
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let samples = levels.suffix(26)
        HStack(spacing: 2) {
            ForEach(0..<(samples.count / 2), id: \.self) { i in
                let start = samples.startIndex + 2 * i
                let level = max(samples[start], samples[start + 1])
                Capsule().fill(.white)
                    .frame(width: 2.5, height: 2.5 + 16 * level)
                    .opacity(0.45 + min(0.55, level * 3))
            }
        }
        .frame(width: 57, height: 20)
        .animation(reduceMotion ? nil : .linear(duration: 0.065), value: levels)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Microphone level")
        .accessibilityValue((levels.suffix(8).max() ?? 0) > 0 ? "Receiving sound" : "Quiet")
    }
}

private struct RoundControl: View {
    let symbol: String
    let title: String
    var confirm = false
    let action: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: confirm ? 12 : 10, weight: .bold))
                .foregroundStyle(confirm ? .black : .white)
                .frame(width: 24, height: 24)
                .background(confirm ? (hovered ? mint : .white) : .white.opacity(hovered ? 0.31 : 0.15), in: Circle())
                .frame(width: 30, height: 32)
                .contentShape(Rectangle())
        }.buttonStyle(.plain).onHover { hovered = $0 }.accessibilityLabel(title).help(title)
    }
}

struct CaptureView: View {
    @ObservedObject var session: Session
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private var recording: Bool { session.phase == .recording }
    private var recovery: Bool { session.phase == .error || session.phase == .ready }
    private var expanded: Bool { recovery || recording && (session.showingCaption || session.showingProjects) }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: expanded ? 17 : 21, style: expanded ? .continuous : .circular)
        VStack(spacing: 0) {
            if recording {
                if session.showingCaption { caption }
                if session.showingProjects { RecordingProjects(session: session) }
                controls
            } else if recovery {
                recoveryPanel
            } else {
                progress
            }
        }
        .frame(width: recovery ? 356 : 288)
        .background(LinearGradient(colors: [Color(white: 0.16), Color(white: 0.085)], startPoint: .top, endPoint: .bottom))
        .clipShape(shape)
        .overlay(shape.strokeBorder(LinearGradient(colors: [.white.opacity(0.28), .white.opacity(0.1)],
                                                   startPoint: .top, endPoint: .bottom)))
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
        .opacity(session.fading ? 0 : 1)
        .animation(session.fading && !reduceMotion ? .easeOut(duration: Session.fadeSeconds) : nil, value: session.fading)
    }

    private var controls: some View {
        HStack(spacing: 6) {
            dismiss
            HStack(spacing: 5) {
                Image(systemName: session.locked ? "lock.fill" : "circle.fill")
                    .font(.system(size: session.locked ? 10 : 7))
                    .foregroundStyle(Color(red: 1, green: 0.38, blue: 0.35)).frame(width: 9)
                Text(String(format: "%02d:%02d", Int(session.seconds)/60, Int(session.seconds)%60))
                    .font(.system(size: 12, weight: .medium)).monospacedDigit().fixedSize()
            }
            .accessibilityElement(children: .combine)
            .accessibilityLabel("Recording. " + session.message)
            .help(session.message)
            VoiceTrace(levels: session.levels)
            Rectangle().fill(.white.opacity(0.16)).frame(width: 1, height: 15)
            RecordingModeButton(session: session)
            RoundControl(symbol: "checkmark", title: "Finish recording", confirm: true) { session.finish() }
        }
        .padding(.horizontal, 6).frame(height: 42)
    }

    private var caption: some View {
        let quiet = session.seconds > 2 && (session.levels.max() ?? 0) == 0
        let notice = quiet ? "No signal · Check your microphone" : session.previewNotice
        // Clip at a line boundary. Multiline head truncation leaves a gap between
        // the first and last lines, which can change the meaning while speaking.
        return Text(session.partial.isEmpty ? notice : String(session.partial.suffix(180)))
            .font(.system(size: 13.5, weight: .medium))
            .foregroundStyle(.white.opacity(session.partial.isEmpty ? 0.7 : 0.97))
            .lineSpacing(2).fixedSize(horizontal: false, vertical: true)
            .frame(height: 34, alignment: .bottomLeading).clipped()
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 15).padding(.top, 11).padding(.bottom, 2)
            .accessibilityLabel("Live transcript")
            .accessibilityValue(session.partial.isEmpty ? notice : session.partial)
    }

    private var dismiss: some View {
        RoundControl(symbol: "xmark", title: session.phase.busy ? "Cancel (Esc)" : "Dismiss (Esc)") {
            session.cancel()
        }
    }

    private var progress: some View {
        HStack(spacing: 9) {
            if session.phase == .empty {
                Image(systemName: "mic.slash")
                Text("No speech detected").fontWeight(.medium).fixedSize()
                Spacer(minLength: 0)
            } else {
                ProgressView().controlSize(.small).frame(width: 16)
                Text(session.message == "Cancelling…" ? session.message : session.phase.rawValue + "…")
                    .fontWeight(.medium).fixedSize()
                Spacer(minLength: 0)
                if let route = session.route {
                    Text(route.name).foregroundStyle(mint).lineLimit(1).truncationMode(.middle)
                }
            }
            if session.phase != .inserting { dismiss }
        }.font(.callout).padding(.leading, 15).padding(.trailing, 6).frame(height: 42)
            .help(session.message).accessibilityHint(session.message)
    }

    private var recoveryPanel: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Image(systemName: session.phase == .error ? "exclamationmark.triangle" : "doc.on.clipboard")
                    .foregroundStyle(session.phase == .error ? .orange : mint)
                Text(session.phase.rawValue).font(.headline)
                Spacer()
                if let expiry = session.expires {
                    Text("Clears in").foregroundStyle(.white.opacity(0.7))
                    Text(timerInterval: Date.distantPast...expiry, countsDown: true, showsHours: false)
                        .monospacedDigit().frame(width: 42, alignment: .leading)
                }
            }.font(.callout)
            Text(session.message).foregroundStyle(.white.opacity(0.83)).font(.callout)
                .lineLimit(4).fixedSize(horizontal: false, vertical: true).help(session.message)
            HStack {
                Button("Settings") { session.presentSettings(0) }
                Spacer(minLength: 0)
                Button(session.hasRecovery ? "Discard" : "Dismiss") { session.cancel() }
                if session.canRetry {
                    Button(session.route == nil ? "Retry" : "Retry · " + session.agent.rawValue) { session.retry() }
                }
                if !session.recoveryText.isEmpty {
                    Button("Copy") { session.copy() }.buttonStyle(.borderedProminent).tint(sea)
                }
            }.controlSize(.small)
        }.padding(16)
    }
}
