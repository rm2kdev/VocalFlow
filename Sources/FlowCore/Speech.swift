import Foundation
import CoreML
import CryptoKit

public struct FlowError: LocalizedError {
    public let errorDescription: String?
    public init(_ message: String) { errorDescription = message }
}

public protocol Transcribing: Sendable {
    /// Return empty text for silence. Throw only if transcription failed and may need a retry.
    func transcribe(_ samples: [Float]) async throws -> String
}

public protocol LiveTranscribing: Transcribing {
    func preview(_ samples: [Float]) async throws -> String
}

public actor Parakeet: LiveTranscribing {
    public static let sharedFolder = URL.applicationSupportDirectory
        .appending(path: "FluidAudio/Models/fluid-parakeet-pro-coreml")
    // Pin the inspected v0.1.0 package. Never load an unknown model with this tensor contract.
    private static let fingerprint = "94651862cdad19f1ba0a2bed8ec205d664fd2ecd5c031098b347fff77fd79f1d"
    private let customFolder: URL?
    private var network: Network?
    public private(set) var loadedFolder: URL?
    public init(folder: URL? = nil) { self.customFolder = folder }

    public static func validate(_ folder: URL) throws {
        struct Manifest: Decodable {
            struct Entry: Decodable { let path, sha256: String; let size: Int }
            let files: [Entry]
        }
        func hash(_ data: Data) -> String {
            SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        }
        guard let data = try? Data(contentsOf: folder.appending(path: "manifest.json")),
              hash(data) == fingerprint else {
            throw FlowError("Fluid Parakeet Pro 0.1.0 is missing or changed. Open Capture → Speech to get the model.")
        }
        for entry in try JSONDecoder().decode(Manifest.self, from: data).files {
            try Task.checkCancellation()
            let bytes = try Data(contentsOf: folder.appending(path: entry.path), options: .mappedIfSafe)
            guard bytes.count == entry.size, hash(bytes) == entry.sha256 else {
                throw FlowError("Speech model verification failed for \(entry.path).")
            }
        }
    }

    public func prepare(reload: Bool = false) throws {
        if !reload, network != nil { return }
        let locations = customFolder.map { [$0] } ?? [ModelInstaller.destination, Self.sharedFolder]
        var failure: Error?
        for folder in locations where FileManager.default.fileExists(atPath: folder.path) {
            do {
                try Self.validate(folder)
                try Task.checkCancellation()
                network = try Network(folder)
                loadedFolder = folder
                return
            } catch is CancellationError { throw CancellationError() }
            catch { if failure == nil { failure = error } }
        }
        if let failure { throw failure }
        throw FlowError("No speech model found. Open Capture → Speech and choose Get model.")
    }

    public func preview(_ samples: [Float]) async throws -> String {
        try Task.checkCancellation()
        try prepare()
        guard let network else { throw FlowError("Speech model unavailable.") }
        return try autoreleasepool { try network.recognize(samples.suffix(240_000)) }
    }

    public func transcribe(_ samples: [Float]) async throws -> String {
        try prepare()
        guard let network else { throw FlowError("Speech model unavailable.") }
        var text = "", start = 0
        while start < samples.count {
            try Task.checkCancellation()
            let end = Self.boundary(samples, start: start)
            let part = try autoreleasepool { try network.recognize(samples[start..<end]) }
            if !part.isEmpty { text += (text.isEmpty ? "" : " ") + part }
            start = end
        }
        return text
    }

    // Use a low-energy 100 ms boundary near the end of each fixed-size model window.
    static func boundary(_ samples: [Float], start: Int) -> Int {
        guard samples.count - start > 240_000 else { return samples.count }
        var best = start + 200_000, energy = Float.infinity
        for i in stride(from: start + 239_200, through: start + 176_000, by: -800) {
            let e = samples[(i-800)..<(i+800)].reduce(Float(0)) { $0 + $1 * $1 }
            if e < energy { best = i; energy = e }
        }
        return best
    }
}

private final class Network {
    let pre, encoder, decoder, joint: MLModel
    let vocab: [String:String]

    init(_ folder: URL) throws {
        func load(_ name: String, _ units: MLComputeUnits = .cpuOnly) throws -> MLModel {
            let config = MLModelConfiguration()
            config.computeUnits = units
            return try MLModel(contentsOf: folder.appending(path: name + ".mlmodelc"), configuration: config)
        }
        pre = try load("Preprocessor")
        encoder = try load("Encoder", .cpuAndNeuralEngine)
        decoder = try load("Decoder")
        joint = try load("JointDecision")
        vocab = try JSONDecoder().decode([String:String].self, from: Data(contentsOf: folder.appending(path: "parakeet_vocab.json")))
    }

    func recognize(_ samples: ArraySlice<Float>) throws -> String {
        guard samples.contains(where: { abs($0) > 0.001 }) else { return "" }
        let wave = try floats([1,240000])
        samples.withUnsafeBufferPointer {
            wave.dataPointer.copyMemory(from: $0.baseAddress!, byteCount: $0.count * MemoryLayout<Float>.size)
        }
        let features = try pre.run(["audio_signal": wave, "audio_length": integer(samples.count)])
        let encoded = try encoder.run(["mel": features.array("mel"), "mel_length": features.array("mel_length")])
        let frames = try encoded.array("encoder")
        let length = min(188, try encoded.array("encoder_length")[0].intValue)
        let step = try floats([1,1024,1])
        let stride = frames.strides[1].intValue
        let frameStride = frames.strides[2].intValue
        let source = frames.dataPointer.assumingMemoryBound(to: Float.self)
        let dest = step.dataPointer.assumingMemoryBound(to: Float.self)
        let blank = 8192
        func predict(_ token: Int, after state: MLFeatureProvider?) throws -> MLFeatureProvider {
            try decoder.run(["targets": integer(token, shape: [1,1]), "target_length": integer(1),
                             "h_in": state?.array("h_out") ?? floats([2,1,640]),
                             "c_in": state?.array("c_out") ?? floats([2,1,640])])
        }
        var state = try predict(blank, after: nil)
        var frame = 0, repeats = 0, text = ""
        // Greedy token-and-duration transducer. Blanks advance time without advancing the LSTM.
        while frame < length {
            try Task.checkCancellation()
            for i in 0..<1024 { dest[i] = source[i * stride + frame * frameStride] }
            let decision = try joint.run(["encoder_step": step, "decoder_step": state.array("decoder")])
            let id = try decision.array("token_id")[0].intValue
            let duration = try decision.array("duration")[0].intValue
            if id != blank {
                guard let token = vocab[String(id)] else { throw FlowError("Invalid speech token.") }
                if !token.hasPrefix("<|") && token != "<unk>" { text += token }
                state = try predict(id, after: state)
            }
            if duration > 0 || id == blank || repeats >= 9 {
                frame += max(duration, 1)
                repeats = 0
            } else { repeats += 1 }
        }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func floats(_ shape: [NSNumber]) throws -> MLMultiArray {
        let a = try MLMultiArray(shape: shape, dataType: .float32)
        memset(a.dataPointer, 0, a.count * 4)
        return a
    }
    func integer(_ value: Int, shape: [NSNumber] = [1]) throws -> MLMultiArray {
        let a = try MLMultiArray(shape: shape, dataType: .int32)
        a[0] = NSNumber(value: value)
        return a
    }
}

private extension MLModel {
    func run(_ inputs: [String:MLMultiArray]) throws -> MLFeatureProvider {
        try prediction(from: MLDictionaryFeatureProvider(dictionary: inputs))
    }
}
private extension MLFeatureProvider {
    func array(_ name: String) throws -> MLMultiArray {
        guard let result = featureValue(for: name)?.multiArrayValue else {
            throw FlowError("Missing speech model output \(name).")
        }
        return result
    }
}
