import XCTest
import AVFoundation
import CoreGraphics
@testable import FlowCore
@testable import VocalFlow

private struct Recognizer: Transcribing {
    func transcribe(_ samples: [Float]) async throws -> String {
        guard samples == [1, 2, 3] else { throw FlowError("Incomplete recording") }
        return "whole recording"
    }
}

private final class SilentInput: RecordingInput {
    let stream: LiveAudio
    var running = true

    init() throws {
        stream = try LiveAudio(format: XCTUnwrap(AVAudioFormat(standardFormatWithSampleRate: 16000, channels: 1)))
    }

    func stop() -> Error? {
        running = false
        return stream.close()
    }
}

private struct Writer: Refining {
    func refine(idea: String, dictation: String) async throws -> FlowCore.Translation {
        guard idea == "Second", dictation == "whole recording" else { throw FlowError("Wrong context") }
        return Translation(prompt: "focused prompt", idea: "refined idea", questions: [])
    }
}

@MainActor
private final class Field: TextDestination {
    var attempts = [String]()
    var fail = false
    func insert(_ text: String) async throws {
        attempts.append(text)
        if fail { throw FlowError("Unverified") }
    }
}

@MainActor
final class SessionTests: XCTestCase {
    private let pipeline = Pipeline(speech: Recognizer(), translator: Writer())

    func testCaptionExpandsOnceAndKeyboardPickerCollapsesWithoutChangingRoute() async throws {
        let id = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: id))
        let root = FileManager.default.temporaryDirectory.appending(path: id)
        defer {
            defaults.removePersistentDomain(forName: id)
            try? FileManager.default.removeItem(at: root)
        }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let session = Session(defaults: defaults)
        session.loadPreferences()
        try session.library.connect(root)
        session.phase = .recording
        var layouts = 0
        session.panel = { if $0 { layouts += 1 } }
        XCTAssertFalse(session.showingCaption)
        session.partial = "A word"
        session.partial = "A word or two"
        XCTAssertTrue(session.showingCaption)
        XCTAssertEqual(layouts, 1)
        session.shortcut.action(.cycle)
        let project = try XCTUnwrap(session.route)
        XCTAssertTrue(session.showingProjects)
        try await Task.sleep(for: .milliseconds(2300))
        XCTAssertFalse(session.showingProjects)
        XCTAssertEqual(session.route, project)
        XCTAssertTrue(session.showingCaption)
        session.cancel()
        XCTAssertFalse(session.showingCaption)
        XCTAssertTrue(session.partial.isEmpty)
    }

    func testOptionRecallsLastProjectCyclesAndSurvivesRelaunch() async throws {
        let id = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: id))
        let root = FileManager.default.temporaryDirectory.appending(path: id)
        defer {
            defaults.removePersistentDomain(forName: id)
            try? FileManager.default.removeItem(at: root)
        }
        defaults.set(true, forKey: "projectMode")
        let session = Session(defaults: defaults)
        for name in ["A", "C", "B"] {
            let url = root.appending(path: name)
            try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
            try session.library.connect(url)
        }
        session.loadPreferences()
        XCTAssertEqual(session.key, .rightControl)
        XCTAssertNil(defaults.object(forKey: "projectMode"))
        XCTAssertNil(session.route)
        let field = Field()
        await session.startProcessing(Capture(project: session.route, samples: [1,2,3]), using: pipeline, into: field).value
        XCTAssertEqual(field.attempts, ["whole recording"])
        XCTAssertEqual(session.selected?.name, "B")

        // Simulate the microphone having started, then feed real device-side modifier bits.
        session.phase = .recording
        let shortcut = session.shortcut
        XCTAssertEqual(shortcut.machine.press(at: 0), .begin)
        shortcut.receive(.flagsChanged, code: 58, time: 0.5, flags: 0x2020)
        shortcut.receive(.flagsChanged, code: 58, time: 0.6, flags: 0x2000)
        XCTAssertEqual(session.route?.name, "B")
        XCTAssertTrue(session.showingProjects)
        shortcut.receive(.flagsChanged, code: 61, time: 1, flags: 0x2040)
        shortcut.receive(.flagsChanged, code: 61, time: 1.1, flags: 0x2000)
        XCTAssertEqual(session.route?.name, "C")
        shortcut.receive(.flagsChanged, code: 58, time: 1.4, flags: 0x2020)
        shortcut.receive(.flagsChanged, code: 58, time: 1.5, flags: 0x2000)
        XCTAssertEqual(session.route?.name, "A")
        shortcut.receive(.flagsChanged, code: 58, time: 1.6, flags: 0x2020)
        shortcut.receive(.flagsChanged, code: 58, time: 1.7, flags: 0x2000)
        XCTAssertNil(session.route)
        XCTAssertTrue(session.showingProjects)
        XCTAssertEqual(session.selected?.name, "A")
        XCTAssertEqual(session.cycle.next(after: nil)?.name, "B")
        session.cancel()

        let next = Session(defaults: defaults)
        next.loadPreferences()
        next.phase = .recording
        XCTAssertNil(next.route)
        XCTAssertEqual(next.shortcut.machine.press(at: 2), .begin)
        next.shortcut.receive(.flagsChanged, code: 62, time: 2.1, flags: 0)
        next.shortcut.receive(.flagsChanged, code: 58, time: 3, flags: 0x20)
        next.shortcut.receive(.flagsChanged, code: 58, time: 3.1, flags: 0)
        XCTAssertEqual(next.route?.name, "A")
        next.choose(next.library.projects.last)
        next.cancel()
        XCTAssertNil(next.route)
        XCTAssertEqual(try ProjectLibrary.load(from: defaults).selected?.name, "C")
    }

    func testOptionCanReturnToLocalDictationWithoutChangingAnyProject() async throws {
        let id = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: id))
        let root = FileManager.default.temporaryDirectory.appending(path: id)
        defer {
            defaults.removePersistentDomain(forName: id)
            try? FileManager.default.removeItem(at: root)
        }
        let session = Session(defaults: defaults)
        session.loadPreferences()
        for name in ["Harbor", "Orchard"] {
            let folder = root.appending(path: name)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try session.library.connect(folder)
        }
        session.phase = .recording
        let shortcut = session.shortcut
        XCTAssertEqual(shortcut.machine.press(at: 0), .begin)
        shortcut.receive(.flagsChanged, code: 62, time: 0.1, flags: 0)
        for (index, name) in ["Orchard", "Harbor", nil, "Orchard", "Harbor", nil].enumerated() {
            let time = Double(index + 1)
            shortcut.receive(.flagsChanged, code: 58, time: time, flags: 0x20)
            shortcut.receive(.flagsChanged, code: 58, time: time + 0.1, flags: 0)
            XCTAssertEqual(session.route?.name, name)
        }
        let field = Field()
        let run = Capture(project: session.route, samples: [1, 2, 3])
        await session.startProcessing(run, using: pipeline, into: field).value
        XCTAssertEqual(field.attempts, ["whole recording"])
        XCTAssertEqual(session.phase, .idle)
        for project in session.library.projects { XCTAssertEqual(try project.vision(), "") }
        XCTAssertEqual(session.cycle.next(after: nil)?.name, "Harbor")
    }

    func testFinalChoiceReceivesWholeRecordingAndSuccessClosesImmediately() async throws {
        let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        func make(_ name: String) throws -> Project {
            let url = root.appending(path: name)
            try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
            let p = try Project.open(url)
            try Data(name.utf8).write(to: p.idea)
            return p
        }
        let session = Session(), field = Field()
        var visibleStates = [Phase]()
        session.panel = { [weak session] visible in
            if visible, let session { visibleStates.append(session.phase) }
        }
        let a = try make("First"), b = try make("Second")
        session.phase = .recording
        session.choose(a)
        session.choose(nil)
        session.choose(b, keepOpen: true)
        let run = Capture(project: session.route, samples: [1, 2, 3])
        await session.startProcessing(run, using: pipeline, into: field).value
        XCTAssertEqual(try a.vision(), "First")
        XCTAssertEqual(try b.vision(), "refined idea")
        XCTAssertEqual(visibleStates.suffix(3), [.transcribing, .refining, .inserting])
        XCTAssertEqual(field.attempts, ["focused prompt"])
        XCTAssertEqual(session.phase, .idle)
        XCTAssertNil(session.route)
        XCTAssertFalse(session.hasRecovery)
    }

    func testFailedPasteKeepsOnlyResultUntilTimeout() async throws {
        let session = Session(recoverySeconds: 0.12), field = Field()
        field.fail = true
        let run = Capture(project: nil, samples: [1, 2, 3])
        await session.startProcessing(run, using: pipeline, into: field).value
        XCTAssertEqual(session.phase, .error)
        XCTAssertEqual(session.recoveryText, "whole recording")
        XCTAssertFalse(session.canRetry)
        session.retry()
        XCTAssertEqual(field.attempts.count, 1)
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertEqual(session.phase, .idle)
        XCTAssertFalse(session.hasRecovery)
    }

    func testFillerOnlyRecordingClosesWithoutInsertingOrHoldingForRetry() async {
        struct Hesitation: Transcribing {
            func transcribe(_ samples: [Float]) async throws -> String { "Uh, mmm, eh." }
        }
        let session = Session(), field = Field()
        let pipeline = Pipeline(speech: Hesitation(), translator: Writer())
        await session.startProcessing(Capture(project: nil, samples: [1]), using: pipeline, into: field).value
        XCTAssertEqual(session.phase, .idle)
        XCTAssertFalse(session.hasRecovery)
        XCTAssertTrue(field.attempts.isEmpty)
    }

    func testNoSpeechReleasesAudioFadesAndCloses() async throws {
        struct Silence: Transcribing {
            func transcribe(_ samples: [Float]) async throws -> String { " \n" }
        }
        let session = Session(), field = Field()
        let run = Capture(project: nil, samples: [0, 0])
        let pipeline = Pipeline(speech: Silence(), translator: Writer())
        var visible = false
        session.panel = { visible = $0 }
        var fades = [Bool]()
        let observation = session.$fading.sink { fades.append($0) }
        defer { observation.cancel() }
        await session.startProcessing(run, using: pipeline, into: field).value
        XCTAssertEqual(session.phase, .empty)
        XCTAssertTrue(visible)
        XCTAssertFalse(session.hasRecovery)
        XCTAssertNil(session.expires)
        let audio = await run.hasAudio
        XCTAssertFalse(audio)
        XCTAssertTrue(field.attempts.isEmpty)
        try await Task.sleep(for: .milliseconds(2500))
        XCTAssertTrue(fades.contains(true))
        XCTAssertFalse(session.fading)
        XCTAssertFalse(visible)
        XCTAssertEqual(session.phase, .idle)
    }

    func testRightControlRestartsDuringNoticeAndFadeWithoutStaleDismissal() async throws {
        let id = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: id))
        defer { defaults.removePersistentDomain(forName: id) }
        let session = Session(defaults: defaults, openInput: { (nil, try SilentInput()) })
        session.loadPreferences()
        defer { session.cancel() }
        func control(_ down: Bool, _ time: Double) {
            session.shortcut.receive(.flagsChanged, code: 62, time: time, flags: down ? 0x2000 : 0)
        }
        control(true, 0)
        control(false, 0.6) // Hold, with no input frames.
        XCTAssertEqual(session.phase, .empty)
        XCTAssertFalse(session.hasRecovery)
        control(true, 1)
        XCTAssertEqual(session.phase, .recording)
        control(false, 1.1)
        XCTAssertEqual(session.message, "Tap Right Control to finish")
        control(true, 2)
        control(false, 2.1)
        XCTAssertEqual(session.phase, .empty)

        let fade = expectation(description: "Empty notice begins to fade")
        let observation = session.$fading.sink { if $0 { fade.fulfill() } }
        await fulfillment(of: [fade], timeout: 4)
        observation.cancel()
        control(true, 5)
        XCTAssertEqual(session.phase, .recording)
        XCTAssertFalse(session.fading)
        control(false, 5.6)
        XCTAssertEqual(session.phase, .empty)
        try await Task.sleep(for: .milliseconds(400))
        XCTAssertEqual(session.phase, .empty, "The old timer must not close the new panel")
        session.shortcut.receive(.keyDown, code: 53, time: 6, flags: 0)
        XCTAssertEqual(session.phase, .idle)
    }

    func testDiscardAndCancelClearPendingWork() async {
        let session = Session(), field = Field()
        await session.startProcessing(Capture(project: nil, samples: [1]), using: pipeline, into: field).value
        XCTAssertTrue(session.canRetry)
        session.cancel()
        XCTAssertFalse(session.hasRecovery)
        let job = session.startProcessing(Capture(project: nil, samples: [1, 2, 3]), using: pipeline, into: field)
        session.cancel()
        await job.value
        XCTAssertEqual(session.phase, .idle)
        XCTAssertFalse(session.hasRecovery)
        XCTAssertTrue(field.attempts.isEmpty)
    }
}
