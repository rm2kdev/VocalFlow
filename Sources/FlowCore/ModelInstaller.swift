import CryptoKit
import Foundation

public enum ModelStep: Sendable, Equatable {
    case downloading(Int64), verifying, unpacking, checking
}

/// Only the pinned Mac release may be installed. No feed, latest-version lookup or background updates.
public struct ModelInstaller: Sendable {
    public static let destination = URL.applicationSupportDirectory.appending(path: "VocalFlow/Models/fluid-parakeet-pro-coreml")
    public static let source = URL(string: "https://models.fluidvoice.com/parakeet/fluid-pro/1.0.0/fluid-parakeet-pro-coreml.tar")!
    public static let byteCount: Int64 = 652_482_560
    private static let sha256 = "f7af24d8352757b088dd18d150dfbbd2adf37f1d5013ebb036674f507a794333"

    public init() {}

    public func install(progress: @escaping @Sendable (ModelStep) async -> Void) async throws {
        try await install(at: Self.destination, size: Self.byteCount, digest: Self.sha256,
                          progress: progress, fetch: { url, report in
            try await ModelTransfer.fetch(Self.source, to: url, bytes: Self.byteCount, progress: report)
        }, validate: { folder in
            // Check the inner manifest, all 23 files and the actual Core ML load before switching.
            try await Parakeet(folder: folder).prepare()
        })
    }

    typealias Report = @Sendable (ModelStep) async -> Void
    func install(at destination: URL, size: Int64, digest: String, progress: @escaping Report,
                 fetch: (URL, Report) async throws -> Void, validate: (URL) async throws -> Void) async throws {
        try Task.checkCancellation()
        let fm = FileManager.default
        let parent = destination.deletingLastPathComponent()
        try fm.createDirectory(at: parent, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        if let free = try parent.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
            .volumeAvailableCapacityForImportantUsage, free < size * 2 + 100_000_000 {
            throw FlowError("Free at least 1.5 GB for the download and installation.")
        }
        let work = parent.appending(path: ".install-" + UUID().uuidString)
        try fm.createDirectory(at: work, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: work) }
        let archive = work.appending(path: "model.tar")
        await progress(.downloading(0))
        try Task.checkCancellation()
        try await fetch(archive, progress)
        try Task.checkCancellation()
        await progress(.verifying)
        let handle = try FileHandle(forReadingFrom: archive)
        defer { try? handle.close() }
        var hash = SHA256()
        var count: Int64 = 0
        while let block = try handle.read(upToCount: 1024 * 1024), !block.isEmpty {
            try Task.checkCancellation()
            count += Int64(block.count)
            hash.update(data: block)
        }
        guard count == size, hash.finalize().map({ String(format: "%02x", $0) }).joined() == digest else {
            throw FlowError("The model download was incomplete or changed. No files were installed.")
        }
        await progress(.unpacking)
        try Task.checkCancellation()
        let extracted = work.appending(path: "unpacked")
        try fm.createDirectory(at: extracted, withIntermediateDirectories: false)
        let tar = Process()
        tar.executableURL = URL(fileURLWithPath: "/usr/bin/tar")
        tar.arguments = ["-xf", archive.path, "-C", extracted.path, "--no-same-owner", "--no-same-permissions"]
        tar.environment = ["PATH": "/usr/bin:/bin", "COPYFILE_DISABLE": "1"]
        tar.standardError = FileHandle.nullDevice
        try tar.run()
        do {
            while tar.isRunning { try await Task.sleep(for: .milliseconds(50)) }
        } catch {
            if tar.isRunning { tar.terminate() }
            tar.waitUntilExit()
            throw error
        }
        guard tar.terminationStatus == 0 else { throw FlowError("Could not unpack the speech model. Check free disk space.") }
        await progress(.checking)
        try Task.checkCancellation()
        let nested = extracted.appending(path: destination.lastPathComponent)
        let model = fm.fileExists(atPath: nested.path) ? nested : extracted
        try await validate(model)
        try Task.checkCancellation()
        if fm.fileExists(atPath: destination.path) {
            guard try destination.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink == false else {
                throw FlowError("The model folder is a symbolic link. Check the VocalFlow model folder.")
            }
            _ = try fm.replaceItemAt(destination, withItemAt: model)
        } else {
            try fm.moveItem(at: model, to: destination)
        }
    }
}

// URLSession owns the temporary file until didFinishDownloadingTo returns. The delegate
// moves it to private staging and reports progress without buffering the weights in RAM.
final class ModelTransfer: NSObject, URLSessionDownloadDelegate, Sendable {
    private let target: URL
    private let limit: Int64
    private let events: AsyncThrowingStream<Int64, Error>.Continuation

    private init(target: URL, bytes: Int64, events: AsyncThrowingStream<Int64, Error>.Continuation) {
        self.target = target
        self.limit = bytes
        self.events = events
    }

    static func fetch(_ source: URL, to target: URL, bytes: Int64, progress: ModelInstaller.Report,
                      config: URLSessionConfiguration = .ephemeral) async throws {
        let (stream, events) = AsyncThrowingStream<Int64, Error>.makeStream(bufferingPolicy: .bufferingNewest(1))
        let delegate = ModelTransfer(target: target, bytes: bytes, events: events)
        config.timeoutIntervalForRequest = 45
        config.timeoutIntervalForResource = 3600
        config.urlCache = nil
        let session = URLSession(configuration: config, delegate: delegate, delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        try Task.checkCancellation()
        session.downloadTask(with: source).resume()
        var last: Int64 = 0
        for try await bytesReceived in stream {
            if bytesReceived - last >= 1_000_000 || bytesReceived == bytes {
                await progress(.downloading(bytesReceived))
                last = bytesReceived
            }
        }
        try Task.checkCancellation()
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
        completionHandler(nil)
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
                    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        if totalBytesWritten > limit || totalBytesExpectedToWrite > limit {
            events.finish(throwing: FlowError("The publisher's file size has changed. Check for an updated VocalFlow release."))
            downloadTask.cancel()
        } else { events.yield(totalBytesWritten) }
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo url: URL) {
        guard let response = downloadTask.response as? HTTPURLResponse, response.statusCode == 200 else {
            events.finish(throwing: FlowError("The speech model is unavailable from the publisher. Please retry later."))
            return
        }
        do { try FileManager.default.moveItem(at: url, to: target) }
        catch { events.finish(throwing: error) }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        events.finish(throwing: error)
    }
}
