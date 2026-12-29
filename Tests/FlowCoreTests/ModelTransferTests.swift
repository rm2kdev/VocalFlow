import XCTest
@testable import FlowCore

private final class MockPublisher: URLProtocol {
    static let responseBody = Data(repeating: 5, count: 16_384)
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        let url = request.url!
        let status = url.lastPathComponent == "missing" ? 404 : 200
        let reply = HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1",
                                    headerFields: ["Content-Length": String(Self.responseBody.count)])!
        client?.urlProtocol(self, didReceive: reply, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Self.responseBody)
        client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
}

final class ModelTransferTests: XCTestCase {
    func testHTTPTransferAndRejection() async throws {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [MockPublisher.self]
        let target = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: target) }
        let body = MockPublisher.responseBody
        for path in ["missing", "oversized", "ok"] {
            let limit = path == "oversized" ? Int64(42) : Int64(body.count)
            let url = URL(string: "https://example.invalid/" + path)!
            let received = expectation(description: "Publisher response")
            do {
                try await ModelTransfer.fetch(url, to: target, bytes: limit, progress: { step in
                    if path == "ok", step == .downloading(Int64(body.count)) { received.fulfill() }
                }, config: config)
                XCTAssertEqual(path, "ok")
                XCTAssertEqual(try Data(contentsOf: target), body)
                await fulfillment(of: [received], timeout: 1)
            } catch {
                received.fulfill()
                await fulfillment(of: [received], timeout: 1)
                XCTAssertNotEqual(path, "ok", error.localizedDescription)
                XCTAssertFalse(FileManager.default.fileExists(atPath: target.path))
            }
        }
    }
}
