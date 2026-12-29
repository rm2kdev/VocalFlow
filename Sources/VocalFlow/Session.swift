import AppKit
import AVFoundation
import SwiftUI
import FlowCore

enum Phase: String {
    case idle = "Idle", recording = "Recording", transcribing = "Transcribing", refining = "Refining"
    case inserting = "Inserting"
    case empty = "No speech detected"
    case ready = "Ready", error = "Needs attention"
    var busy: Bool { self == .recording || self == .transcribing || self == .refining || self == .inserting }
}

@MainActor
final class Session: NSObject, ObservableObject {
    private let defaults: UserDefaults
    private static let appDefaults: UserDefaults = {
        #if DEBUG
        if CommandLine.arguments.contains("--preview") { return UserDefaults(suiteName: "dev.rm2k.VocalFlow.preview")! }
        #endif
        return .standard
    }()
    let shortcut = Shortcut()
    let setup = SpeechSetup()
    var speech: Parakeet { setup.recognizer }
    @Published var library = ProjectLibrary() {
        didSet {
            do { try library.save(to: defaults) }
            catch { warning = "Couldn’t save the project selection." }
            updateIcon()
        }
    }
    var selected: Project? { library.selected }
    @Published var key: Activation = .rightControl {
        didSet {
            shortcut.key = key
            shortcut.machine = GestureMachine()
            defaults.set(key.rawValue, forKey: "key")
            updateIcon()
        }
    }
    @Published var agent: Agent = .codex {
        didSet {
            defaults.set(agent.rawValue, forKey: "agent")
            cli = defaults.string(forKey: pathKey) ?? agent.detectedPath
        }
    }
    private var pathKey: String { agent == .codex ? "cli" : "cli." + agent.rawValue }
    @Published var cli = Agent.codex.detectedPath { didSet { defaults.set(cli, forKey: pathKey) } }
    @Published var arguments = "[]" { didSet { defaults.set(arguments, forKey: "customArguments") } }
    @Published var filterFillers = true {
        didSet { defaults.set(filterFillers, forKey: "filterFillers") }
    }
    @Published var cycleEnabled = true {
        didSet {
            shortcut.cycleEnabled = cycleEnabled
            defaults.set(cycleEnabled, forKey: "cycleEnabled")
        }
    }
    var cycleKey: String { key == .rightOption ? "Left Option" : "Option" }
    @Published var warning = ""
    @Published var mic = false
    @Published var input = false
    @Published var access = false
    @Published var phase = Phase.idle
    @Published private(set) var fading = false
    static let fadeSeconds = 0.2
    @Published var message = ""
    @Published var levels = [Double](repeating: 0, count: 52)
    @Published var partial = "" {
        didSet { if !partial.isEmpty { revealCaption() } }
    }
    @Published private(set) var showingCaption = false
    @Published var previewNotice = "Listening…"
    private var previewTask: Task<Void, Never>?
    private var lastInput = Date()
    @Published var seconds = 0.0
    @Published var route: Project?
    private var recordingCycle: RecordingCycle?
    var cycle: RecordingCycle { recordingCycle ?? RecordingCycle(library) }
    @Published var showingProjects = false
    private var pickerDismissal: Task<Void, Never>?
    @Published var recoveryText = ""
    @Published var expires: Date?
    private var pending: Capture?
    var hasRecovery: Bool { pending != nil || !recoveryText.isEmpty }
    var canRetry: Bool { pending != nil }
    @Published var tab = 0
    var presentSettings: (Int) -> Void = { _ in }
    var panel: (Bool) -> Void = { _ in }
    var updateIcon: () -> Void = {}
    private let openInput: @MainActor () throws -> (TextDestination?, RecordingInput)
    private var recorder: RecordingInput?
    private var meter: Timer?
    private var destination: TextDestination?
    private let recoverySeconds: TimeInterval

    init(recoverySeconds: TimeInterval = 300, defaults: UserDefaults? = nil,
         openInput: @escaping @MainActor () throws -> (TextDestination?, RecordingInput) = {
             (Destination(), try Microphone())
         }) {
        self.defaults = defaults ?? Self.appDefaults
        self.recoverySeconds = recoverySeconds
        self.openInput = openInput
    }
    private var task: Task<Void, Never>?
    private var dismissal: Task<Void, Never>?
    @Published private(set) var locked = false
    private var cancelling = false
    private var began = Date()
    private var observer: NSObjectProtocol?

    func loadPreferences() {
        do { library = try ProjectLibrary.load(from: defaults) }
        catch { warning = "Could not read the project list. Reconnect your folders." }
        defaults.removeObject(forKey: "projectMode") // Retire the old sticky mode even on upgrades.
        key = Activation(rawValue: defaults.string(forKey: "key") ?? "") ?? .rightControl
        agent = Agent(rawValue: defaults.string(forKey: "agent") ?? "") ?? .codex
        arguments = defaults.string(forKey: "customArguments") ?? "[]"
        filterFillers = defaults.object(forKey: "filterFillers") as? Bool ?? true
        cycleEnabled = defaults.object(forKey: "cycleEnabled") as? Bool ?? true
        shortcut.action = { [weak self] action in self?.handle(action) }
        shortcut.interrupted = { [weak self] in self?.interrupted() }
    }

    func start() {
        loadPreferences()
        observer = NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.willSleepNotification,
                object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.interrupted() } }
        refresh()
        setup.check { [weak self] in
            guard let self, !self.phase.busy, self.mic && self.input && self.access else { return }
            self.presentSettings(0)
        }
    }

    func refresh() {
        checkPermissions()
    }

    func checkPermissions() {
        let microphone = AVCaptureDevice.authorizationStatus(for: .audio) == .authorized
        let trusted = AXIsProcessTrusted() && CGPreflightPostEventAccess()
        if mic != microphone { mic = microphone }
        if access != trusted { access = trusted }
        let allowed = trusted || CGPreflightListenEventAccess()
        if allowed { shortcut.start() }
        else if shortcut.active { shortcut.stop() }
        if input && !shortcut.active { interrupted() }
        if input != shortcut.active { input = shortcut.active }
    }

    func connect() {
        let dialog = NSOpenPanel()
        dialog.canChooseFiles = false
        dialog.canChooseDirectories = true
        dialog.canCreateDirectories = true
        dialog.prompt = "Connect folder"
        dialog.message = "Keep the refined vision in .vocalflow/Idea.md inside this folder."
        guard dialog.runModal() == .OK, !phase.busy, let url = dialog.url else { return }
        do {
            try library.connect(url)
            warning = ""
        } catch { warning = error.localizedDescription }
    }

    private func handle(_ action: GestureMachine.Action) {
        switch action {
        case .begin:
            guard !phase.busy, !hasRecovery else {
                shortcut.machine = GestureMachine()
                panel(true)
                return
            }
            begin()
        case .lock:
            guard phase == .recording else { return }
            locked = true
            message = "Tap \(key.rawValue) to finish"
        case .cycle, .cycleAndFinish:
            guard phase == .recording else { return }
            if !library.projects.isEmpty {
                choose(cycle.next(after: route), keepOpen: true)
                if action == .cycle { brieflyShowPicker() }
            }
            if action == .cycleAndFinish { finish() }
        case .chord:
            if phase == .recording { cancel() }
        case .cancel: cancel()
        case .finish: finish()
        case .none: break
        }
    }

    func choose(_ project: Project?, keepOpen: Bool = false) {
        guard phase == .recording else { return }
        keepPickerOpen()
        if recordingCycle == nil { recordingCycle = RecordingCycle(library) }
        if let project, project.id != library.activeID, library.projects.contains(project) { library.select(project.id) }
        route = project
        showingProjects = keepOpen
        updateIcon()
        panel(true)
    }

    func keepPickerOpen() {
        pickerDismissal?.cancel()
        pickerDismissal = nil
    }

    // Option previews the choice. A click or pointer interaction keeps the list open.
    private func brieflyShowPicker() {
        pickerDismissal = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(2)) } catch { return }
            guard let self, phase == .recording, showingProjects, !shortcut.isPanelClick() else { return }
            showingProjects = false
            panel(true)
        }
    }

    private func show(_ state: Phase, _ detail: String) {
        phase = state
        message = detail
        updateIcon()
        panel(true)
    }

    private func clear(hidePanel: Bool = true) {
        dismissal?.cancel()
        dismissal = nil
        fading = false
        expires = nil
        recoveryText = ""
        pending = nil
        route = nil
        recordingCycle = nil
        destination = nil
        message = ""
        showingProjects = false
        phase = .idle
        if hidePanel { panel(false) }
        updateIcon()
    }

    private func showEmptyCapture() {
        clear(hidePanel: false)
        show(.empty, "Press \(key.rawValue) to try again")
        // Starting another capture cancels either sleep, including during the fade.
        dismissal = Task {
            do {
                try await Task.sleep(for: .seconds(2))
                fading = true
                try await Task.sleep(for: .seconds(Self.fadeSeconds))
                clear()
            } catch { return }
        }
    }

    private func begin() {
        clear(hidePanel: phase != .empty)
        cancelling = false
        locked = false
        do {
            let (target, device) = try openInput()
            destination = target
            recorder = device
            seconds = 0
            levels = device.stream.status.levels
            partial = ""
            previewNotice = "Listening…"
            began = Date()
            lastInput = began
            startPreview(device)
            show(.recording, "Release now to keep recording")
            meter = Timer.scheduledTimer(withTimeInterval: 0.06, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.tick() }
            }
        } catch {
            mic = AVCaptureDevice.authorizationStatus(for: .audio) == .authorized
            fail(error.localizedDescription)
        }
    }

    private func startPreview(_ device: RecordingInput) {
        previewTask = Task {
            while !Task.isCancelled {
                do {
                    try await Task.sleep(for: .milliseconds(650))
                    guard recorder === device else { return }
                    let samples = device.stream.previewSamples()
                    guard samples.count >= 6400 else { continue }
                    let text = try await speech.preview(samples)
                    guard !Task.isCancelled, recorder === device else { return }
                    partial = filterFillers ? SpeechCleanup.removingFillers(from: text) : text
                } catch {
                    if !Task.isCancelled, recorder === device {
                        previewNotice = "Live text unavailable · Still recording"
                        revealCaption()
                    }
                    return
                }
            }
        }
    }

    // Grow above the stationary controls once. A pause or partial revision must not move them.
    private func revealCaption() {
        guard phase == .recording, !showingCaption else { return }
        showingCaption = true
        panel(true)
    }

    private func tick() {
        guard let recorder else { return }
        let status = recorder.stream.status
        if status.seconds > seconds { lastInput = Date() }
        guard recorder.running, status.error == nil, shortcut.active, Date().timeIntervalSince(lastInput) < 3 else {
            interrupted()
            return
        }
        seconds = status.seconds
        levels = status.levels
        if !showingCaption && seconds > 2 && levels.allSatisfy({ $0 == 0 }) { revealCaption() }
        if !locked && Date().timeIntervalSince(began) >= GestureMachine.threshold { message = "Release to finish" }
        if seconds >= 1800 { finish() }
    }

    private func stop(keep: Bool) -> Error? {
        keepPickerOpen()
        shortcut.machine = GestureMachine()
        meter?.invalidate()
        meter = nil
        previewTask?.cancel()
        previewTask = nil
        recordingCycle = nil
        partial = ""
        showingCaption = false
        locked = false
        levels = Array(repeating: 0, count: 52)
        seconds = 0
        showingProjects = false
        guard let device = recorder else { return nil }
        let error = device.stop()
        recorder = nil
        if keep {
            let samples = device.stream.takeSamples()
            if !samples.isEmpty { pending = Capture(project: route, samples: samples) }
        }
        return error
    }

    func interrupted() {
        destination = nil
        if phase == .recording {
            _ = stop(keep: true)
            guard pending != nil else { showEmptyCapture(); return }
            fail("Recording interrupted. Retry with the audio captured so far.")
        }
    }

    func finish() {
        guard phase == .recording else { return }
        if let error = stop(keep: true) {
            fail("Audio interrupted. " + error.localizedDescription)
            return
        }
        guard pending != nil else { showEmptyCapture(); return }
        process()
    }

    func retry() {
        guard !phase.busy, pending != nil else { return }
        process()
    }

    private func process() {
        guard let run = pending else { return }
        let pipeline = Pipeline(speech: speech, translator: AgentCLI(agent, executable: cli, customArguments: arguments),
                                filterFillers: filterFillers)
        startProcessing(run, using: pipeline, into: destination)
    }

    @discardableResult
    func startProcessing(_ run: Capture, using pipeline: Pipeline, into target: TextDestination?) -> Task<Void, Never> {
        dismissal?.cancel()
        expires = nil
        recoveryText = ""
        cancelling = false
        pending = run
        destination = target
        show(.transcribing, "On this Mac")
        let job = Task {
            defer { task = nil }
            do {
                let result = try await pipeline.process(run) { [weak self] stage in
                    if stage == .refining { await self?.refining() }
                }
                try Task.checkCancellation()
                pending = nil
                if let destination {
                    show(.inserting, "Checking the original field")
                    try await destination.insert(result)
                    clear()
                } else {
                    recoveryText = result
                    let reason = AXIsProcessTrusted() ? "Copy and paste into the intended field." : "Allow Accessibility for insertion. Copy and paste manually."
                    show(.ready, reason)
                    expireRecovery()
                }
            } catch is SpeechCleanup.NoSpeech {
                if Task.isCancelled { clear() } else { showEmptyCapture() }
            } catch is SpeechCleanup.OnlyFillers {
                clear()
            } catch {
                if Task.isCancelled { clear() }
                else {
                    recoveryText = await run.recoverableText
                    fail(error.localizedDescription)
                }
            }
        }
        task = job
        return job
    }

    private func refining() {
        if !cancelling { show(.refining, "Updating Idea.md with " + agent.rawValue) }
    }

    private func fail(_ reason: String) {
        shortcut.machine = GestureMachine()
        destination = nil
        show(.error, reason)
        if hasRecovery { expireRecovery() }
    }

    private func expireRecovery() {
        dismissal?.cancel()
        expires = Date().addingTimeInterval(recoverySeconds)
        panel(true)
        dismissal = Task {
            do { try await Task.sleep(for: .seconds(recoverySeconds)) } catch { return }
            clear()
        }
    }

    func shutdown() async {
        cancel()
        await setup.shutdown()
        await task?.value
        clear()
    }

    func cancel() {
        if phase == .inserting || phase == .idle { return }
        destination = nil
        if phase == .recording { _ = stop(keep: false) }
        else if phase.busy {
            cancelling = true
            message = "Cancelling…"
            task?.cancel()
            return
        }
        clear()
    }

    func copy() {
        guard !phase.busy, !recoveryText.isEmpty else { return }
        NSPasteboard.general.clearContents()
        if NSPasteboard.general.setString(recoveryText, forType: .string) { clear() }
        else { show(.error, "Copy failed. Try again before the timer expires.") }
    }
}
