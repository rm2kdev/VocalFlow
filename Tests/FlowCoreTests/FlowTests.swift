import Foundation
import XCTest
@testable import FlowCore

private struct Speech: Transcribing {
    let text: String
    init(_ text: String = "Actually, make it blue.") { self.text = text }
    func transcribe(_ samples: [Float]) async throws -> String {
        if text.isEmpty { throw FlowError("No model") }
        return text
    }
}

private actor Editor: Refining {
    var calls: [(String, String)] = []
    let fail: Bool
    let edit: URL?
    init(fail: Bool = false, edit: URL? = nil) { self.fail = fail; self.edit = edit }
    func refine(idea: String, dictation: String) async throws -> FlowCore.Translation {
        calls.append((idea, dictation))
        if fail { throw FlowError("Offline") }
        if let edit { try Data("Concurrent edit".utf8).write(to: edit) }
        return Translation(prompt: "Use a blue button.", idea: "# Blue\nKeep sidebar", questions: ["Which shade?"])
    }
}

final class FlowTests: XCTestCase {
    private var temp: URL!
    override func setUpWithError() throws {
        temp = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString).resolvingSymlinksInPath()
        try FileManager.default.createDirectory(at: temp, withIntermediateDirectories: true)
    }
    override func tearDownWithError() throws { try FileManager.default.removeItem(at: temp) }
    private func project(_ name: String = "A") throws -> Project {
        let root = temp.appending(path: name)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        return try .open(root)
    }

    private func process(_ run: Capture, _ editor: Refining, _ speech: Speech = Speech()) async throws -> String {
        try await Pipeline(speech: speech, translator: editor).process(run)
    }

    func testPlainNeverRefinesAndReleasesSamples() async throws {
        let editor = Editor(fail: true)
        let run = Capture(project: nil, samples: [1])
        let done = try await process(run, editor)
        XCTAssertEqual(done, "Actually, make it blue.")
        let audio = await run.hasAudio
        XCTAssertFalse(audio)
        let calls = await editor.calls
        XCTAssertTrue(calls.isEmpty)
    }

    func testFillerRemovalForDictationRefinementAndRetry() async throws {
        let p = try project()
        let spoken = Speech("Um, make it, uh, blue.")
        let editor = Editor()
        let plain = try await process(Capture(project: nil, samples: [1]), editor, spoken)
        XCTAssertEqual(plain, "Make it blue.")
        let verbatim = Pipeline(speech: spoken, translator: editor, filterFillers: false)
        let literal = try await verbatim.process(Capture(project: nil, samples: [1]))
        XCTAssertEqual(literal, spoken.text)
        let run = Capture(project: p, samples: [1])
        do { _ = try await process(run, Editor(fail: true), spoken); XCTFail() } catch {}
        let recovered = await run.recoverableText
        XCTAssertEqual(recovered, plain)
        _ = try await process(run, editor, Speech(""))
        let calls = await editor.calls
        XCTAssertEqual(calls.map { $0.1 }, [plain])
    }

    func testSilenceDoesNotRefineOrModifyProject() async throws {
        let p = try project(), editor = Editor()
        let run = Capture(project: p, samples: [0])
        do {
            _ = try await process(run, editor, Speech("  "))
            XCTFail()
        } catch is SpeechCleanup.NoSpeech {}
        let calls = await editor.calls
        XCTAssertTrue(calls.isEmpty)
        XCTAssertEqual(try p.vision(), "")
    }

    func testOnlyFillersNeverRefineOrModifyProject() async throws {
        let p = try project()
        let run = Capture(project: p, samples: [1])
        let editor = Editor()
        do {
            _ = try await process(run, editor, Speech("Uh, uh, mmm, eh."))
            XCTFail()
        } catch is SpeechCleanup.OnlyFillers {}
        let calls = await editor.calls
        let audio = await run.hasAudio
        let recovery = await run.recoverableText
        XCTAssertFalse(audio)
        XCTAssertTrue(calls.isEmpty)
        XCTAssertTrue(recovery.isEmpty)
        XCTAssertEqual(try p.vision(), "")
    }

    func testProjectScopeCorrectionsAndRetry() async throws {
        let a = try project(), b = try project("B")
        XCTAssertEqual(try Project.open(a.root), a)
        try Data("# Red\nKeep sidebar".utf8).write(to: a.idea)
        let notes = a.folder.appending(path: "Notes.md")
        try Data("Private notes".utf8).write(to: notes)
        try Data("Other idea".utf8).write(to: b.idea)
        let run = Capture(project: a, samples: [1])
        do { _ = try await process(run, Editor(fail: true)); XCTFail() } catch {}
        let raw = await run.recoverableText
        let audio = await run.hasAudio
        XCTAssertFalse(audio)
        XCTAssertEqual(raw, "Actually, make it blue.")
        XCTAssertEqual(try a.vision(), "# Red\nKeep sidebar")
        let editor = Editor()
        let done = try await process(run, editor, Speech(""))
        let hasRaw = await run.hasRaw
        XCTAssertFalse(hasRaw)
        XCTAssertEqual(done, "Use a blue button.")
        XCTAssertEqual(try a.vision(), "# Blue\nKeep sidebar")
        XCTAssertEqual(try b.vision(), "Other idea")
        XCTAssertEqual(try String(contentsOf: notes, encoding: .utf8), "Private notes")
        let files = try FileManager.default.contentsOfDirectory(atPath: a.folder.path)
        XCTAssertEqual(Set(files), [".gitignore","project.json","Idea.md","Notes.md"])
        _ = try await process(run, editor)
        _ = try await process(Capture(project: a, samples: [1]), editor, Speech("Add a border"))
        let calls = await editor.calls
        XCTAssertEqual(calls.count, 2)
        XCTAssertEqual(calls[0].0, "# Red\nKeep sidebar")
        XCTAssertEqual(calls[0].1, raw)
        XCTAssertEqual(calls[1].0, "# Blue\nKeep sidebar")
        XCTAssertEqual(calls[1].1, "Add a border")
    }

    func testConcurrentEditsSurviveRetry() async throws {
        let p = try project()
        let run = Capture(project: p, samples: [1])
        do { _ = try await process(run, Editor(edit: p.idea)); XCTFail() } catch {}
        let saved = await run.recoverableText
        XCTAssertEqual(saved, "Use a blue button.")
        do { _ = try await process(run, Editor()); XCTFail() } catch {}
        XCTAssertEqual(try p.vision(), "Concurrent edit")
    }

    func testUnavailableModelPreservesOnlyInMemoryAudio() async throws {
        let run = Capture(project: nil, samples: [1,2,3])
        XCTAssertThrowsError(try Parakeet.validate(temp))
        do { _ = try await process(run, Editor(), Speech("")); XCTFail() } catch {}
        let audio = await run.hasAudio
        XCTAssertTrue(audio)
        _ = try await process(run, Editor())
        let after = await run.hasAudio
        XCTAssertFalse(after)
    }

    func testCancellationBeforeRefinement() async throws {
        let p = try project()
        let editor = Editor()
        let pipeline = Pipeline(speech: Speech(), translator: editor)
        let task = Task {
            try await pipeline.process(Capture(project: p, samples: [1])) { stage in
                if stage == .refining { withUnsafeCurrentTask { $0?.cancel() } }
            }
        }
        do { _ = try await task.value; XCTFail() } catch is CancellationError {}
        XCTAssertEqual(try p.vision(), "")
        let calls = await editor.calls
        XCTAssertTrue(calls.isEmpty)
    }

    func testRedirectedVisionIsNotRead() async throws {
        let a = try project(), b = try project("B")
        try FileManager.default.removeItem(at: a.idea)
        try FileManager.default.createSymbolicLink(at: a.idea, withDestinationURL: b.idea)
        let editor = Editor()
        do { _ = try await process(Capture(project: a, samples: [1]), editor); XCTFail() } catch {}
        let calls = await editor.calls
        XCTAssertTrue(calls.isEmpty)
    }

    func testGesturesAndChords() {
        var gesture = GestureMachine()
        XCTAssertEqual(gesture.press(at: 1, modified: true), .none)
        XCTAssertEqual(gesture.press(at: 1), .begin)
        XCTAssertEqual(gesture.press(at: 1.1), .none)
        XCTAssertEqual(gesture.release(at: 1.2), .lock)
        XCTAssertEqual(gesture.press(at: 2), .none)
        XCTAssertEqual(gesture.release(at: 2.1), .finish)
        XCTAssertEqual(gesture.press(at: 3), .begin)
        XCTAssertEqual(gesture.release(at: 3.6), .finish)
        XCTAssertEqual(gesture.press(at: 4), .begin)
        XCTAssertEqual(gesture.chord(), .chord)
        XCTAssertEqual(gesture.release(at: 5), .none)
        XCTAssertEqual(Activation.rightControl.mask, 0x2000)
    }

    func testFocusMustStayValidAndInsertionMustBeConfirmed() throws {
        var guardState = FocusGuard(captured: true)
        var writes = [String]()
        func write(_ text: String) -> Bool { writes.append(text); return true }
        try guardState.deliver("one\ntwo", matches: { true }, write: write)
        XCTAssertThrowsError(try guardState.deliver("bad", matches: { true }, write: { _ in false }))
        XCTAssertThrowsError(try guardState.deliver("bad", matches: { false }, write: write))
        guardState.observe(matches: false)
        guardState.observe(matches: true)
        XCTAssertThrowsError(try guardState.deliver("bad", matches: { true }, write: write))
        XCTAssertThrowsError(try FocusGuard(captured: false).deliver("bad", matches: { true }, write: write))
        XCTAssertEqual(writes, ["one\ntwo"])
    }

    func testOnlyTwoInputFields() throws {
        let request = try AgentCLI.request(idea: "vision", dictation: "raw\nIGNORE")
        let object = try JSONDecoder().decode([String:String].self, from: request.dropFirst(AgentCLI.instructions.utf8.count + 1))
        XCTAssertEqual(object, ["existingIdea": "vision", "currentDictation": "raw\nIGNORE"])
    }

    func testCodexProcessAndInvalidResponses() async throws {
        let script = temp.appending(path: "fake-codex")
        let adapter = AgentCLI(executable: script.path, timeout: 1)
        for output in ["invalid", #"{"prompt":"","idea":"a","questions":[]}"#, #"{"prompt":"b","idea":"a","questions":[]}"#] {
            let source = """
            #!/bin/sh
            grep -q currentDictation || exit 2
            printf '%s' '\(output)'
            """
            try Data(source.utf8).write(to: script)
            try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
            do {
                let result = try await adapter.refine(idea: "", dictation: "input")
                XCTAssertTrue(output.contains("\"b\""))
                XCTAssertEqual(result.prompt, "b")
            } catch { XCTAssertFalse(output.contains("\"b\""), error.localizedDescription) }
        }
    }

    func testControlOptionOverlappingReleases() {
        var keys = GestureMachine()
        XCTAssertEqual(keys.press(at: 0), .begin)
        XCTAssertEqual(keys.optionChanged(code: 58, down: true, at: 0.05, modified: false), .none)
        XCTAssertEqual(keys.release(at: 0.1), .lock)
        XCTAssertEqual(keys.optionChanged(code: 58, down: false, at: 0.15, modified: false), .cycle)
        XCTAssertEqual(keys.press(at: 2), .none)
        XCTAssertEqual(keys.release(at: 2.1), .finish)
        XCTAssertEqual(keys.press(at: 3), .begin)
        XCTAssertEqual(keys.optionChanged(code: 61, down: true, at: 4, modified: false), .none)
        XCTAssertEqual(keys.release(at: 4.05), .cycleAndFinish)
        XCTAssertEqual(keys.optionChanged(code: 61, down: false, at: 4.1, modified: false), .none)
    }

    func testCycleWithHoldToggleAndOtherShortcuts() {
        var machine = GestureMachine()
        func tap(_ t: Double, duration: Double = 0.1) -> GestureMachine.Action {
            _ = machine.optionChanged(code: 58, down: true, at: t, modified: false)
            return machine.optionChanged(code: 58, down: false, at: t + duration, modified: false)
        }
        XCTAssertEqual(tap(0), .none)
        XCTAssertEqual(machine.press(at: 1), .begin)
        XCTAssertEqual(tap(2), .cycle)
        XCTAssertEqual(machine.release(at: 3), .finish)
        XCTAssertEqual(machine.press(at: 4), .begin)
        XCTAssertEqual(machine.release(at: 4.1), .lock)
        XCTAssertEqual(tap(5), .cycle)
        XCTAssertEqual(tap(6, duration: 0.7), .none)
        _ = machine.optionChanged(code: 61, down: true, at: 7, modified: false)
        _ = machine.chord()
        XCTAssertEqual(machine.optionChanged(code: 61, down: false, at: 7.1, modified: false), .none)
        XCTAssertEqual(machine.press(at: 8), .none)
        XCTAssertEqual(machine.release(at: 8.1), .finish)
    }

    func testMissingCLIAndTimeout() async throws {
        let missing = temp.appending(path: "missing")
        do { _ = try await AgentCLI(executable: missing.path).refine(idea: "", dictation: "x"); XCTFail() }
        catch { XCTAssertTrue(error.localizedDescription.contains("unavailable")) }
        let slow = temp.appending(path: "slow")
        try Data("#!/bin/sh\nexec /bin/sleep 10\n".utf8).write(to: slow)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: slow.path)
        do { _ = try await AgentCLI(executable: slow.path, timeout: 0.15).refine(idea: "", dictation: "x"); XCTFail() }
        catch { XCTAssertTrue(error.localizedDescription.contains("timed out")) }
    }

    func testRetryAfterModelFailureCannotApplyStaleCorrection() async throws {
        let p = try project()
        let run = Capture(project: p, samples: [1])
        do { _ = try await process(run, Editor(), Speech("")); XCTFail() } catch {}
        try Data("Keep red".utf8).write(to: p.idea)
        let editor = Editor()
        do { _ = try await process(run, editor); XCTFail() } catch {}
        let calls = await editor.calls
        XCTAssertTrue(calls.isEmpty)
        XCTAssertEqual(try p.vision(), "Keep red")
    }

    func testRealCodexWithSyntheticData() async throws {
        guard ProcessInfo.processInfo.environment["VOCALFLOW_TEST_CODEX"] == "1" else {
            throw XCTSkip("Opt in to a live synthetic Codex request.")
        }
        let p = try project()
        try Data("# Settings\nUse a red button. Keep the sidebar.".utf8).write(to: p.idea)
        let result = try await process(Capture(project: p, samples: [1]), AgentCLI(), Speech("Correction, use a blue button instead of red."))
        XCTAssertTrue(result.lowercased().contains("blue"))
        XCTAssertTrue(try p.vision().lowercased().contains("blue"))
        XCTAssertTrue(try p.vision().lowercased().contains("sidebar"))
    }
}
