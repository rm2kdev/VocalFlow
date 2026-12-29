#if DEBUG
import AppKit
import SwiftUI
import FlowCore

extension AppDelegate {
    // Render fixture states without a microphone, system access or a Codex call.
    func preview() {
        Task { @MainActor in
            @MainActor func snapshot(_ view: NSView, _ name: String) throws {
                view.layoutSubtreeIfNeeded()
                guard let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { return }
                view.cacheDisplay(in: view.bounds, to: rep)
                let path = URL(fileURLWithPath: FileManager.default.currentDirectoryPath).appending(path: ".build/" + name + ".png")
                try rep.representation(using: .png, properties: [:])?.write(to: path)
                print(path.path, view.bounds)
            }
            do {
                session.loadPreferences()
                session.input = true
                session.mic = true
                session.access = true
                session.cli = Agent.codex.detectedPath
                session.setup.folder = Parakeet.sharedFolder
                let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
                defer {
                    try? FileManager.default.removeItem(at: root)
                    UserDefaults.standard.removePersistentDomain(forName: "dev.rm2k.VocalFlow.preview")
                }
                for name in ["Field Notes", "Studio", "Trail Maps"] {
                    let folder = root.appending(path: "Projects").appending(path: name)
                    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                    try session.library.connect(folder)
                }
                _ = settings
                session.phase = .recording
                session.levels = (0..<52).map { i in
                    let x = Double(i)
                    return max(0, (sin(x * 0.32) + 0.68) * (0.32 + cos(x * 2.1) * 0.19))
                }
                session.seconds = 1
                session.message = "Release to finish"
                display(true)
                let baseline = overlay.frame.minY
                try await Task.sleep(for: .milliseconds(300))
                try snapshot(hud, "listening")
                session.seconds = 6
                session.partial = "Keep Wi-Fi as the default, but let hikers use mobile data if they ask."
                try await Task.sleep(for: .milliseconds(450))
                assert(overlay.frame.minY == baseline && hud.bounds.height > 42)
                try snapshot(hud, "hud")
                session.shortcut.action(.cycle)
                try await Task.sleep(for: .milliseconds(400))
                assert(overlay.frame.minY == baseline && hud.bounds.height > 180)
                try snapshot(hud, "switcher")
                try await Task.sleep(for: .milliseconds(1800))
                if session.showingProjects { session.choose(session.selected) }
                session.shortcut.action(.lock)
                try await Task.sleep(for: .milliseconds(300))
                assert(overlay.frame.minY == baseline && hud.bounds.height < 100)
                try snapshot(hud, "project-hud")
                for _ in 1..<session.library.projects.count { session.shortcut.action(.cycle) }
                try await Task.sleep(for: .milliseconds(250))
                try snapshot(hud, "before-dictation")
                session.shortcut.action(.cycle)
                try await Task.sleep(for: .milliseconds(250))
                assert(session.route == nil && session.showingProjects)
                try snapshot(hud, "back-to-dictation")
                session.choose(session.cycle.projects.first)
                session.seconds = 1288
                session.partial = "This is a longer preview to check how the panel handles a thought that keeps changing. Let hikers use mobile data if they ask."
                try await Task.sleep(for: .milliseconds(200))
                try snapshot(hud, "long-hud")
                session.finish() // The preview has no audio frames.
                try await Task.sleep(for: .milliseconds(350))
                try snapshot(hud, "empty")
                session.cancel()
                session.recoveryText = "Test"
                session.expires = Date().addingTimeInterval(300)
                session.phase = .error
                session.message = "The field is no longer selected. Copy your transcript to paste manually."
                display(true)
                try await Task.sleep(for: .milliseconds(450))
                try snapshot(hud, "recovery")
                session.cancel()
                try await Task.sleep(for: .milliseconds(250))
                try snapshot(settings.contentView!, "settings")
                display(false)
                session.tab = 2
                try await Task.sleep(for: .milliseconds(350))
                try snapshot(settings.contentView!, "agents")
                session.tab = 1
                try await Task.sleep(for: .milliseconds(350))
                try snapshot(settings.contentView!, "projects")
                session.input = false
                let permissionView = NSHostingView(rootView: PermissionGuide(session: session, permission: .shortcut).background(Color(nsColor: .windowBackgroundColor)))
                let modelView = NSHostingView(rootView: ModelSettings(setup: SpeechSetup()).background(Color(nsColor: .windowBackgroundColor)))
                for (view, name): (NSView, String) in [(permissionView, "input-guide"), (modelView, "model-guide")] {
                    let sheet = NSWindow(contentRect: .zero, styleMask: .borderless, backing: .buffered, defer: false)
                    sheet.contentView = view
                    sheet.setContentSize(view.fittingSize)
                    try await Task.sleep(for: .milliseconds(120))
                    try snapshot(view, name)
                }
            } catch { print(error) }
            NSApp.terminate(nil)
        }
    }
}
#endif
