import XCTest
import AVFoundation
@testable import FlowCore

final class WorkflowTests: XCTestCase {
    /// Run locally with the documented blue-button fixture only. Never forward arbitrary audio to Codex.
    func testSpeechThroughTwoProjectContexts() async throws {
        let env = ProcessInfo.processInfo.environment
        guard env["VOCALFLOW_TEST_WORKFLOW"] == "1", let file = env["VOCALFLOW_TEST_AUDIO"] else {
            throw XCTSkip("Opt in to the two-project integration test.")
        }
        let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        var library = ProjectLibrary()
        let speech = Parakeet()
        let pipeline = Pipeline(speech: speech, translator: AgentCLI())
        let fixture = "Please add a blue button to the project settings and keep the existing keyboard shortcuts."
        let source = try AVAudioFile(forReading: URL(fileURLWithPath: file))
        let stream = try LiveAudio(format: source.processingFormat)
        let buffer = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: source.processingFormat, frameCapacity: 1024))
        while source.framePosition < source.length {
            try source.read(into: buffer, frameCount: 1024)
            stream.accept(buffer)
        }
        XCTAssertNil(stream.close())
        let samples = stream.takeSamples()
        let plain = Capture(project: nil, samples: samples)
        let local = try await pipeline.process(plain)
        guard local == fixture else {
            XCTFail("The recording must match the public test sentence exactly. No dictation sent.")
            return
        }
        for name in ["Orchard", "Harbor"] {
            let folder = root.appending(path: name)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try library.connect(folder)
            let project = try XCTUnwrap(library.selected)
            let topic = name == "Orchard" ? "harvest" : "marina"
            let idea = "# \(name)\nThe project settings button opens the \(topic) schedule."
            try Data(idea.utf8).write(to: project.idea)
        }
        var saved = [UUID:String]()
        for project in library.projects {
            library.select(project.id)
            let recording = Capture(project: library.selected, samples: samples)
            let result = try await pipeline.process(recording)
            let vision = try project.vision()
            XCTAssertNotEqual(result, vision)
            XCTAssertTrue(result.lowercased().contains("blue"))
            XCTAssertTrue(result.lowercased().contains("shortcut"))
            let excluded = project.name == "Orchard" ? "marina" : "harvest"
            XCTAssertFalse(result.lowercased().contains(excluded))
            XCTAssertFalse(vision.lowercased().contains(excluded))
            XCTAssertTrue(vision.lowercased().contains(project.name == "Orchard" ? "harvest" : "marina"))
            XCTAssertFalse(FileManager.default.fileExists(atPath: project.folder.appending(path: "Transcript").path))
            saved[project.id] = vision
        }
        for project in library.projects {
            XCTAssertEqual(try project.vision(), saved[project.id])
        }
    }
}
