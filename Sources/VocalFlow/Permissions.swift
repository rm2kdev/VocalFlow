import AVFoundation
import AppKit
import IOKit.hidsystem
import SwiftUI

enum Permission: String, Identifiable {
    case microphone = "Microphone"
    case insertion = "Accessibility"
    case shortcut = "Input Monitoring"

    var id: String { rawValue }
    var pane: String {
        if self == .insertion, #available(macOS 27, *) { return "Device Control and Data Access" }
        return rawValue
    }
    var reason: String {
        switch self {
        case .microphone: "VocalFlow records your voice only when you start a capture."
        case .insertion: "VocalFlow checks the focused field, pastes once and restores the clipboard."
        case .shortcut: "VocalFlow listens for your shortcut and Esc while you use other apps. macOS can require Input Monitoring even when Accessibility is on."
        }
    }
    var link: String {
        switch self {
        case .microphone: "Microphone"
        case .insertion: "Accessibility"
        case .shortcut: "ListenEvent"
        }
    }

    @MainActor func openSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_" + link) {
            NSWorkspace.shared.open(url)
        }
    }
}

extension Session {
    func enabled(_ permission: Permission) -> Bool {
        switch permission {
        case .microphone: mic
        case .insertion: access
        case .shortcut: input
        }
    }

    func request(_ permission: Permission) {
        checkPermissions()
        guard !enabled(permission) else { return }
        switch permission {
        case .microphone:
            if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
                Task { _ = await AVCaptureDevice.requestAccess(for: .audio); checkPermissions() }
            } else { permission.openSettings() }
        case .insertion:
            let key = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
            _ = AXIsProcessTrustedWithOptions([key: true] as CFDictionary)
        case .shortcut:
            // Ask macOS to list VocalFlow here. The live keyboard check determines readiness.
            let status = IOHIDCheckAccess(kIOHIDRequestTypeListenEvent)
            if status == kIOHIDAccessTypeUnknown {
                _ = IOHIDRequestAccess(kIOHIDRequestTypeListenEvent)
            } else if status == kIOHIDAccessTypeDenied {
                permission.openSettings()
            }
        }
        checkPermissions()
    }
}

struct PermissionGuide: View {
    @ObservedObject var session: Session
    let permission: Permission
    @Environment(\.dismiss) private var dismiss
    @State private var copied = false
    private let bundle = Bundle.main.bundleURL

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Text(permission.pane).font(.title2.bold())
                Spacer()
                if session.enabled(permission) {
                    Label("Enabled", systemImage: "checkmark.circle.fill").foregroundStyle(sea)
                } else {
                    Label("Waiting for access", systemImage: "clock").foregroundStyle(.secondary)
                }
            }
            if session.enabled(permission) && permission != .shortcut {
                Text("VocalFlow has access. You can close this window.")
            } else {
                Text(permission.reason)
                if permission == .shortcut {
                    Text("1. Open **System Settings → Privacy & Security → Input Monitoring**.")
                    Text("2. Turn on **VocalFlow**. Choose **Quit & Reopen**. If no prompt appears, quit VocalFlow from the menu bar and open it again.")
                    Text("3. Click a text field and tap **\(session.key.rawValue)**. Look for the waveform and red lock, then press **Esc** to cancel.")
                } else {
                    Text("1. Approve the macOS prompt. If you don’t see one, open System Settings → Privacy & Security → " + permission.pane + ".")
                    Text("2. Turn on VocalFlow. Choose Quit & Reopen if prompted. This window checks for changes automatically.")
                }
                if permission != .microphone {
                    HStack(spacing: 16) {
                        VStack(spacing: 4) {
                            Image(nsImage: NSWorkspace.shared.icon(forFile: bundle.path))
                                .resizable().frame(width: 58, height: 58)
                            Text("Drag me").font(.caption.bold())
                        }
                        .onDrag { NSItemProvider(object: bundle as NSURL) }
                        VStack(alignment: .leading, spacing: 6) {
                            Text("Missing from the list?").font(.headline)
                            Text("Use + and select this copy of VocalFlow. Choose Show in Finder to locate it.")
                            HStack {
                                Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([bundle]) }
                                Button(copied ? "Path copied" : "Copy app path") {
                                    NSPasteboard.general.clearContents()
                                    copied = NSPasteboard.general.setString(bundle.path, forType: .string)
                                }
                            }.controlSize(.small)
                        }
                    }.padding(12).background(sea.opacity(0.08), in: RoundedRectangle(cornerRadius: 12))
                    Text("Already on? Quit and reopen VocalFlow. After a rebuild, select only the old VocalFlow entry and click −. If access still isn’t detected, add this copy and turn it on again.")
                        .font(.callout).foregroundStyle(.secondary)
                }
            }
            Divider()
            HStack {
                if !session.enabled(permission) || permission == .shortcut {
                    Button("Open System Settings") { permission.openSettings() }
                }
                if !session.enabled(permission) {
                    Button("Request again") { session.request(permission) }
                }
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .padding(24).frame(width: 510)
        .task {
            #if DEBUG
            if CommandLine.arguments.contains("--preview") { return }
            #endif
            while !Task.isCancelled {
                session.checkPermissions()
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }
}
