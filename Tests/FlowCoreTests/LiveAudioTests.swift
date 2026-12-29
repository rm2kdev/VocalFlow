import AVFoundation
import XCTest
@testable import FlowCore

final class LiveAudioTests: XCTestCase {
    func testWaveformAndRollingPreviewUseSameMicrophoneStream() throws {
        for rate in [16000.0, 44100.0, 48000.0] {
            let format = try XCTUnwrap(AVAudioFormat(standardFormatWithSampleRate: rate, channels: 1))
            let stream = try LiveAudio(format: format)
            let frames = AVAudioFrameCount(rate / 10)
            let buffer = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames))
            buffer.frameLength = frames
            func feed(_ amplitude: Float, blocks: Int) {
                let channel = buffer.floatChannelData![0]
                for i in 0..<Int(frames) { channel[i] = amplitude * sin(Float(i) * 0.1) }
                for _ in 0..<blocks { stream.accept(buffer) }
            }
            feed(0, blocks: 10)
            XCTAssertEqual(stream.status.levels.max(), 0)
            feed(0.3, blocks: 20)
            XCTAssertGreaterThan(stream.status.levels.min() ?? 0, 0.5)
            XCTAssertTrue(stream.previewSamples().contains { abs($0) > 0.2 })
            feed(0, blocks: 110)
            XCTAssertEqual(stream.previewSamples().count, 160000)
            XCTAssertFalse(stream.previewSamples().contains { abs($0) > 0.01 })
            XCTAssertEqual(stream.status.levels.max(), 0)
            XCTAssertNil(stream.close())
            XCTAssertEqual(stream.status.seconds, 14, accuracy: 0.01)
            XCTAssertTrue(stream.previewSamples().isEmpty)
            let recording = stream.takeSamples()
            XCTAssertEqual(Double(recording.count) / 16000, 14, accuracy: 0.01)
            XCTAssertTrue(stream.takeSamples().isEmpty)
            XCTAssertTrue(recording.contains { abs($0) > 0.2 })
            stream.accept(buffer)
            XCTAssertEqual(stream.status.seconds, 14, accuracy: 0.01)
        }
    }
}
