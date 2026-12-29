import SwiftUI
import AppKit
import FlowCore

// Keep the original editor active and allow a normal click during a Right Control hold.
private final class RecordingPanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override func sendEvent(_ event: NSEvent) {
        guard [.leftMouseDown, .leftMouseUp, .rightMouseDown, .rightMouseUp].contains(event.type),
              event.modifierFlags.contains(.control), let mouse = event.cgEvent?.copy() else {
            super.sendEvent(event)
            return
        }
        mouse.flags.remove(.maskControl)
        mouse.type = [.leftMouseDown, .rightMouseDown].contains(event.type) ? .leftMouseDown : .leftMouseUp
        mouse.setIntegerValueField(.mouseEventButtonNumber, value: 0)
        super.sendEvent(NSEvent(cgEvent: mouse) ?? event)
    }
}

private final class PanelContent: NSHostingView<CaptureView> {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    let session = Session()
    var item: NSStatusItem!
    let overlay: NSPanel = RecordingPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    lazy var hud: NSHostingView<CaptureView> = PanelContent(rootView: CaptureView(session: session))
    lazy var settings: NSWindow = {
        let window = NSWindow(contentViewController: NSHostingController(rootView: SettingsView(session: session)))
        window.styleMask = [.titled, .closable, .resizable, .miniaturizable, .fullSizeContentView]
        window.title = "VocalFlow"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.setContentSize(NSSize(width: 824, height: 668))
        window.center()
        window.isReleasedWhenClosed = false
        return window
    }()

    func applicationDidFinishLaunching(_ notification: Notification) {
        item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        let menu = NSMenu()
        menu.delegate = self
        item.menu = menu
        installEditingMenu()
        overlay.isOpaque = false
        overlay.backgroundColor = .clear
        overlay.level = .floating
        overlay.isFloatingPanel = true
        overlay.hidesOnDeactivate = false
        overlay.becomesKeyOnlyIfNeeded = true
        overlay.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        overlay.contentView = hud
        session.shortcut.isPanelClick = { [weak self] in
            guard let self else { return false }
            return overlay.isVisible && overlay.frame.contains(NSEvent.mouseLocation)
        }
        session.panel = { [weak self] visible in self?.display(visible) }
        session.presentSettings = { [weak self] page in self?.open(page) }
        session.updateIcon = { [weak self] in self?.icon() }
        #if DEBUG
        if CommandLine.arguments.contains("--preview") {
            preview()
            return
        }
        #endif
        session.start()
        icon()
        if !session.input || !session.mic || !session.access { open(0) }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        open(0)
        return true
    }

    func installEditingMenu() {
        let bar = NSMenu()
        let main = bar.addItem(withTitle: "VocalFlow", action: nil, keyEquivalent: "")
        main.submenu = NSMenu()
        main.submenu?.addItem(withTitle: "Close", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        main.submenu?.addItem(withTitle: "Quit VocalFlow", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let edit = bar.addItem(withTitle: "Edit", action: nil, keyEquivalent: "")
        edit.submenu = NSMenu(title: "Edit")
        for (title, action, key) in [("Cut", "cut:", "x"), ("Copy", "copy:", "c"), ("Paste", "paste:", "v"), ("Select All", "selectAll:", "a")] {
            edit.submenu?.addItem(withTitle: title, action: Selector(action), keyEquivalent: key)
        }
        NSApp.mainMenu = bar
    }

    func icon() {
        let idleIcon = session.route == nil ? "waveform" : "folder.fill"
        let name = session.phase == .recording ? "record.circle.fill" : idleIcon
        item.button?.image = NSImage(systemSymbolName: name, accessibilityDescription: "VocalFlow")
        item.button?.contentTintColor = session.phase == .recording ? .systemRed : nil
        let mode = session.route?.name ?? "Dictation"
        item.button?.toolTip = "VocalFlow · \(mode) · \(session.key.rawValue)"
    }

    func display(_ visible: Bool) {
        guard visible else { overlay.orderOut(nil); return }
        let current = overlay.isVisible ? overlay.screen : nil
        guard let screen = current ?? NSScreen.screens.first(where: { $0.frame.contains(NSEvent.mouseLocation) }) ?? NSScreen.main else { return }
        hud.layoutSubtreeIfNeeded()
        let size = hud.fittingSize
        let area = screen.visibleFrame
        overlay.setFrame(NSRect(x: area.midX - size.width / 2, y: area.minY + 22,
                                width: size.width, height: size.height), display: true)
        overlay.orderFrontRegardless()
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        func add(_ title: String, _ action: Selector?) {
            let entry = menu.addItem(withTitle: title, action: action, keyEquivalent: "")
            entry.target = self
            entry.isEnabled = action != nil
        }
        menu.autoenablesItems = false
        add("VocalFlow  ·  " + session.key.rawValue, nil)
        if session.phase == .recording { add("Finish recording", #selector(finish)) }
        if session.phase.busy { add("Cancel", #selector(cancel)) }
        menu.addItem(.separator())
        if session.cycleEnabled, let project = session.selected {
            let switcher = menu.addItem(withTitle: session.cycleKey + " opens · " + project.name, action: nil, keyEquivalent: "")
            let choices = NSMenu()
            for project in session.library.projects {
                let entry = choices.addItem(withTitle: session.library.title(for: project), action: #selector(choose(_:)), keyEquivalent: "")
                entry.target = self
                entry.representedObject = project.id
                entry.toolTip = project.root.path
                entry.state = session.selected?.id == project.id ? .on : .off
            }
            switcher.submenu = choices
            switcher.isEnabled = !session.phase.busy
        }
        add("Projects…", #selector(projects))
        add("Settings…", #selector(preferences))
        menu.addItem(.separator())
        add("Quit VocalFlow", #selector(quit))
    }

    func open(_ page: Int) {
        if !session.phase.busy && !session.hasRecovery { session.cancel() }
        session.tab = page
        session.refresh()
        NSApp.activate(ignoringOtherApps: true)
        settings.makeKeyAndOrderFront(nil)
    }
    @objc func preferences() { open(0) }
    @objc func projects() { open(1) }
    @objc func choose(_ item: NSMenuItem) {
        guard !session.phase.busy, let id = item.representedObject as? UUID else { return }
        session.library.select(id)
    }
    @objc func finish() { session.finish() }
    @objc func cancel() { session.cancel() }
    @objc func quit() { NSApp.terminate(nil) }
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard session.phase.busy || session.setup.busy else { return .terminateNow }
        Task {
            await session.shutdown()
            sender.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }
}


@main
struct VocalFlowApp {
    @MainActor static func main() {
        let app = NSApplication.shared
        let delegate = AppDelegate()
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(delegate) { app.run() }
    }
}
