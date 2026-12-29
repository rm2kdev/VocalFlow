import AVFoundation
import Foundation

/// One source feeds in-memory transcription, levels and a rolling preview. The tap never waits for ASR.
public final class LiveAudio: @unchecked Sendable {
    public struct Status {
        public let seconds: Double
        public let levels: [Double]
        public let error: Error?
    }
    private let lock = NSLock()
    private let converter: AVAudioConverter
    private var closed = false
    private var failure: Error?
    private var count = 0
    private var recording = [Float]()
    private var levels = [Double](repeating: 0, count: 52)
    private var power = 0.0

    public init(format: AVAudioFormat) throws {
        guard let mono = AVAudioFormat(standardFormatWithSampleRate: 16000, channels: 1),
              let converter = AVAudioConverter(from: format, to: mono) else {
            throw FlowError("Unsupported microphone format.")
        }
        self.converter = converter
    }

    public func accept(_ input: AVAudioPCMBuffer) {
        lock.withLock {
            guard !closed, failure == nil else { return }
            do { try convert(input) } catch { failure = error }
        }
    }

    private func convert(_ input: AVAudioPCMBuffer?) throws {
        let frames = Double(input?.frameLength ?? 0) * 16000 / converter.inputFormat.sampleRate
        guard let buffer = AVAudioPCMBuffer(pcmFormat: converter.outputFormat, frameCapacity: AVAudioFrameCount(frames.rounded(.up)) + 512) else {
            throw FlowError("Unable to allocate recording buffer.")
        }
        var supplied = false
        var error: NSError?
        let status = converter.convert(to: buffer, error: &error) { _, status in
            guard let input else { status.pointee = .endOfStream; return nil }
            if supplied { status.pointee = .noDataNow; return nil }
            supplied = true
            status.pointee = .haveData
            return input
        }
        if let error { throw error }
        guard status != .error else { throw FlowError("Failed to convert microphone input.") }
        guard buffer.frameLength > 0, let samples = buffer.floatChannelData?[0] else { return }
        recording.append(contentsOf: UnsafeBufferPointer(start: samples, count: Int(buffer.frameLength)))
        for i in 0..<Int(buffer.frameLength) {
            let sample = samples[i]
            power += Double(sample * sample)
            count += 1
            if count % 512 == 0 {
                // 32 ms RMS bins, compressed for quiet voices. Digital silence stays flat.
                let rms = sqrt(power / 512)
                levels.removeFirst()
                levels.append(min(1, max(0, (20 * log10(max(0.00001, rms)) + 58) / 52)))
                power = 0
            }
        }
    }

    public var status: Status {
        lock.withLock { Status(seconds: Double(count) / 16000, levels: levels, error: failure) }
    }

    public func previewSamples() -> [Float] {
        lock.withLock { closed ? [] : Array(recording.suffix(160_000)) }
    }

    public func takeSamples() -> [Float] {
        lock.withLock {
            guard closed else { return [] }
            defer { recording = [] }
            return recording
        }
    }

    @discardableResult public func close() -> Error? {
        lock.withLock {
            if !closed {
                closed = true
                if failure == nil {
                    do { try convert(nil) } catch { failure = error }
                }
                levels = Array(repeating: 0, count: levels.count)
                power = 0
            }
            return failure
        }
    }
}
