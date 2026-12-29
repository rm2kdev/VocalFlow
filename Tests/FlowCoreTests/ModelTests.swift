import XCTest
import AVFoundation
@testable import FlowCore

final class ModelTests: XCTestCase {
    func testLocalSpeech() async throws {
        guard let file = ProcessInfo.processInfo.environment["VOCALFLOW_TEST_AUDIO"] else {
            throw XCTSkip("Set VOCALFLOW_TEST_AUDIO to the speech fixture. See README.")
        }
        let source = try AVAudioFile(forReading: URL(fileURLWithPath: file))
        let stream = try LiveAudio(format: source.processingFormat)
        let chunk = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: source.processingFormat, frameCapacity: 1024))
        let model = Parakeet()
        var preview = ""
        while source.framePosition < source.length {
            let length = min(1024, source.length - source.framePosition)
            try source.read(into: chunk, frameCount: AVAudioFrameCount(length))
            stream.accept(chunk)
            if preview.isEmpty && stream.status.seconds >= 3 {
                preview = try await model.preview(stream.previewSamples())
            }
        }
        XCTAssertTrue(preview.lowercased().contains("blue button"), preview)
        XCTAssertNil(stream.close())
        let text = try await model.transcribe(stream.takeSamples())
        if let expected = ProcessInfo.processInfo.environment["VOCALFLOW_EXPECT_CLEAN"] {
            XCTAssertEqual(SpeechCleanup.removingFillers(from: text), expected)
        }
        XCTAssertTrue(text.lowercased().contains("blue button"))
        XCTAssertTrue(text.lowercased().contains("keyboard shortcuts"))
        let silence = try await model.transcribe(Array(repeating: 0, count: 16_000))
        XCTAssertTrue(silence.isEmpty)
    }
}
