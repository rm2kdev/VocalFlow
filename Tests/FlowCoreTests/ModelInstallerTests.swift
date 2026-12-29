import CryptoKit
import XCTest
@testable import FlowCore

private actor InstallProgress {
    var steps = [ModelStep]()
    func record(_ step: ModelStep) { steps.append(step) }
}

final class ModelInstallerTests: XCTestCase {
    private let fm = FileManager.default
    private var root: URL!
    private var target: URL!
    private let installer = ModelInstaller()

    override func setUpWithError() throws {
        root = fm.temporaryDirectory.appending(path: UUID().uuidString)
        target = root.appending(path: "models/test-model")
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws { try fm.removeItem(at: root) }

    // Tiny synthetic archives exercise the same tar and commit paths without downloading weights.
    private func archive(nested: Bool) throws -> Data {
        let source = root.appending(path: "input")
        let folder = nested ? source.appending(path: target.lastPathComponent) : source
        try fm.createDirectory(at: folder, withIntermediateDirectories: true)
        try Data("fixture".utf8).write(to: folder.appending(path: "manifest.json"))
        let path = root.appending(path: "fixture.tar")
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/tar")
        process.arguments = ["-cf", path.path, "-C", source.path, "."]
        try process.run()
        process.waitUntilExit()
        XCTAssertEqual(process.terminationStatus, 0)
        return try Data(contentsOf: path)
    }

    private func hash(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    private func verifyNoStaging() throws {
        let siblings = try fm.contentsOfDirectory(atPath: target.deletingLastPathComponent().path)
        XCTAssertFalse(siblings.contains { $0.hasPrefix(".install-") })
    }

    func testFirstInstallAndReplacementWithDifferentLayouts() async throws {
        for nested in [true, false] {
            let data = try archive(nested: nested)
            let steps = InstallProgress()
            try await installer.install(at: target, size: Int64(data.count), digest: hash(data),
                progress: { await steps.record($0) }, fetch: { file, report in
                    try data.write(to: file)
                    await report(.downloading(Int64(data.count)))
                }, validate: { folder in
                    XCTAssertEqual(try Data(contentsOf: folder.appending(path: "manifest.json")), Data("fixture".utf8))
                })
            let history = await steps.steps
            XCTAssertEqual(history, [.downloading(0), .downloading(Int64(data.count)), .verifying, .unpacking, .checking])
            XCTAssertEqual(try Data(contentsOf: target.appending(path: "manifest.json")), Data("fixture".utf8))
            try verifyNoStaging()
            try fm.removeItem(at: root.appending(path: "input"))
        }
    }

    func testCorruptionCancellationAndRejectedManifestLeaveOldCopyUntouched() async throws {
        let data = try archive(nested: true)
        try fm.createDirectory(at: target, withIntermediateDirectories: true)
        let existing = target.appending(path: "manifest.json")
        try Data("original".utf8).write(to: existing)
        for fault in ["short", "hash", "manifest", "cancel", "network"] {
            do {
                try await installer.install(at: target, size: Int64(data.count), digest: fault == "hash" ? "bad" : hash(data),
                    progress: { _ in }, fetch: { file, _ in
                        if fault == "network" { throw URLError(.notConnectedToInternet) }
                        try (fault == "short" ? data.prefix(1) : data).write(to: file)
                        if fault == "cancel" { throw CancellationError() }
                    }, validate: { folder in
                        XCTAssertEqual(fault, "manifest")
                        try Parakeet.validate(folder)
                    })
                XCTFail("Accepted invalid fixture: " + fault)
            } catch {
                if fault == "cancel" { XCTAssertTrue(error is CancellationError) }
                if fault == "manifest" { XCTAssertTrue(error.localizedDescription.contains("missing or changed")) }
                if fault == "hash" || fault == "short" { XCTAssertTrue(error.localizedDescription.contains("incomplete or changed")) }
            }
            XCTAssertEqual(try Data(contentsOf: existing), Data("original".utf8))
            try verifyNoStaging()
        }
    }

    func testCancellationWhileValidatingDoesNotCommit() async throws {
        let data = try archive(nested: false)
        let job = Task {
            try await installer.install(at: target, size: Int64(data.count), digest: hash(data),
                progress: { _ in }, fetch: { file, _ in try data.write(to: file) },
                validate: { _ in withUnsafeCurrentTask { $0?.cancel() } })
        }
        do { try await job.value; XCTFail("Unexpected install") } catch is CancellationError {}
        XCTAssertFalse(fm.fileExists(atPath: target.path))
        try verifyNoStaging()
    }
}
