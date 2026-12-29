import Foundation
import CryptoKit

private let fm = FileManager.default

private func ensureDirectory(_ url: URL) throws {
    try fm.createDirectory(at: url, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
}

private func createOnce(_ data: Data, at url: URL) throws {
    if fm.fileExists(atPath: url.path) {
        guard try Data(contentsOf: url) == data else {
            throw FlowError("An existing file differs at \(url.path). It was left intact.")
        }
    } else {
        try data.write(to: url, options: .withoutOverwriting)
    }
}

public struct Project: Codable, Identifiable, Hashable, Sendable {
    public let id: UUID
    public let root: URL
    public var name: String { root.lastPathComponent }
    public var folder: URL { root.appending(path: ".vocalflow") }
    public var idea: URL { folder.appending(path: "Idea.md") }

    public static func open(_ url: URL) throws -> Project {
        let root = url.standardizedFileURL.resolvingSymlinksInPath()
        guard root.isFileURL, try root.resourceValues(forKeys: [.isDirectoryKey]).isDirectory == true,
              !root.pathComponents.contains(".vocalflow") else { throw FlowError("Choose a project root folder.") }
        let folder = root.appending(path: ".vocalflow")
        let marker = folder.appending(path: "project.json")
        if fm.fileExists(atPath: folder.path) {
            let p = try JSONDecoder().decode(Project.self, from: Data(contentsOf: marker))
            guard p.root.path == root.path else { throw FlowError("This project folder was moved or copied. Check project.json before reconnecting.") }
            try p.check()
            return p
        }
        let p = Project(id: UUID(), root: root)
        try ensureDirectory(folder)
        try createOnce(Data("*\n".utf8), at: folder.appending(path: ".gitignore"))
        try createOnce(Data(), at: p.idea)
        try createOnce(JSONEncoder().encode(p), at: marker)
        return p
    }

    func check() throws {
        for file in [folder, idea, folder.appending(path: "project.json")] {
            guard file.resolvingSymlinksInPath().path == file.path, fm.fileExists(atPath: file.path) else {
                throw FlowError("Missing or redirected project file. Check \(file.path).")
            }
        }
        guard try JSONDecoder().decode(Project.self, from: Data(contentsOf: folder.appending(path: "project.json"))) == self else {
            throw FlowError("Project identity changed. Reopen the original folder.")
        }
    }

    func vision() throws -> String {
        try check()
        return try String(contentsOf: idea, encoding: .utf8)
    }

    func commit(_ result: Translation, replacing original: String) throws {
        guard try vision() == original else { throw FlowError("Idea.md changed. Copy the prompt and review the change before applying it.") }
        try Task.checkCancellation()
        try Data(result.idea.utf8).write(to: idea, options: .atomic)
    }
}

public enum Stage: Sendable { case transcribing, refining }

/// The one in-flight recording. Never serialized. Each successful stage releases its input.
public actor Capture {
    public nonisolated let project: Project?
    private var samples: [Float]
    private var raw = ""
    private var base: Data?
    private var candidate: Translation?
    private var finished: String?
    private var processing = false

    public init(project: Project?, samples: [Float]) {
        self.project = project
        self.samples = samples
    }

    public var recoverableText: String { finished ?? candidate?.prompt ?? raw }
    var hasAudio: Bool { !samples.isEmpty }
    var hasRaw: Bool { !raw.isEmpty }

    func process(speech: Transcribing, translator: Refining, filterFillers: Bool,
                 progress: @Sendable (Stage) async -> Void) async throws -> String {
        guard !processing else { throw FlowError("Already processing this recording.") }
        processing = true
        defer { processing = false }
        try Task.checkCancellation()
        if let finished { return finished }
        if let project, base == nil, let original = try? project.vision() {
            base = Data(SHA256.hash(data: Data(original.utf8)))
        }
        if raw.isEmpty && candidate == nil {
            await progress(.transcribing)
            let text = try await speech.transcribe(samples)
            samples = []
            try Task.checkCancellation()
            guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw SpeechCleanup.NoSpeech()
            }
            raw = filterFillers ? SpeechCleanup.removingFillers(from: text) : text
            if raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                raw = ""
                throw SpeechCleanup.OnlyFillers()
            }
        }
        try Task.checkCancellation()
        let output: String
        if let project {
            let original = try project.vision()
            let digest = Data(SHA256.hash(data: Data(original.utf8)))
            if let base, base != digest {
                throw FlowError("Idea.md changed since recording. Copy the text and review your correction.")
            }
            base = digest
            await progress(.refining)
            try Task.checkCancellation()
            if candidate == nil {
                let result = try await translator.refine(idea: original, dictation: raw)
                try result.validate()
                candidate = result
                raw = ""
            }
            guard let candidate else { throw FlowError("Missing refinement.") }
            try project.commit(candidate, replacing: original)
            output = candidate.prompt
            self.candidate = nil
        } else {
            output = raw
            raw = ""
        }
        finished = output
        return output
    }
}

public struct Pipeline: Sendable {
    let speech: Transcribing
    let translator: Refining
    let filterFillers: Bool
    public init(speech: Transcribing, translator: Refining, filterFillers: Bool = true) {
        self.filterFillers = filterFillers
        self.speech = speech
        self.translator = translator
    }

    public func process(_ input: Capture, progress: @Sendable (Stage) async -> Void = { _ in }) async throws -> String {
        try await input.process(speech: speech, translator: translator, filterFillers: filterFillers, progress: progress)
    }
}
