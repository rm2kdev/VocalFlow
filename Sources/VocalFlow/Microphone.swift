import AVFoundation
import FlowCore

protocol RecordingInput: AnyObject {
    var stream: LiveAudio { get }
    var running: Bool { get }
    func stop() -> Error?
}

final class Microphone: RecordingInput {
    let stream: LiveAudio
    private let engine = AVAudioEngine()
    var running: Bool { engine.isRunning }

    init() throws {
        guard AVCaptureDevice.authorizationStatus(for: .audio) == .authorized else {
            throw FlowError("Allow microphone access in VocalFlow settings.")
        }
        guard AVCaptureDevice.default(for: .audio) != nil else {
            throw FlowError("No audio input. Connect a microphone.")
        }
        let node = engine.inputNode
        let format = node.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else {
            throw FlowError("The default microphone has no available input channels.")
        }
        let audio = try LiveAudio(format: format)
        stream = audio
        node.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
            audio.accept(buffer)
        }
        do { try engine.start() }
        catch {
            node.removeTap(onBus: 0)
            audio.close()
            throw error
        }
    }

    func stop() -> Error? {
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        return stream.close()
    }
}
