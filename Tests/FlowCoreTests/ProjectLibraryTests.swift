import Foundation
import XCTest
@testable import FlowCore

final class ProjectLibraryTests: XCTestCase {
    func testEmptyAndSingleProjectCycling() throws {
        let url = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: url) }
        var library = ProjectLibrary()
        XCTAssertNil(library.next(after: nil))
        try library.connect(url)
        let only = try XCTUnwrap(library.selected)
        XCTAssertEqual(library.next(after: nil), only)
        XCTAssertEqual(library.next(after: only), only)
        library.disconnect(only.id)
        XCTAssertNil(library.next(after: only))
    }

    func testSelectionRestoresAndCapturedProjectStaysFixed() throws {
        let id = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: id))
        let root = FileManager.default.temporaryDirectory.appending(path: id)
        defer {
            defaults.removePersistentDomain(forName: id)
            try? FileManager.default.removeItem(at: root)
        }
        var library = ProjectLibrary()
        for n in 1...12 {
            let url = root.appending(path: "Client-\(n)/Website")
            try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
            try library.connect(url)
        }
        let first = try XCTUnwrap(library.projects.first)
        let last = try XCTUnwrap(library.projects.last)
        XCTAssertNotEqual(library.title(for: first), library.title(for: last))
        try library.connect(first.root)
        XCTAssertEqual(library.projects.count, 12)
        let recording = Capture(project: library.selected, samples: [])
        XCTAssertEqual(library.next(after: nil), first)
        XCTAssertEqual(library.next(after: last), first)
        XCTAssertEqual(library.next(after: first), library.projects[1])
        library.select(last.id)
        try library.save(to: defaults)
        var restored = try ProjectLibrary.load(from: defaults)
        XCTAssertEqual(restored.projects, library.projects)
        XCTAssertEqual(restored.selected, last)
        XCTAssertEqual(restored.next(after: nil), last)
        XCTAssertEqual(recording.project, first)
        restored.disconnect(last.id)
        XCTAssertEqual(restored.selected, first)
        XCTAssertEqual(restored.projects.count, 11)
        XCTAssertTrue(FileManager.default.fileExists(atPath: last.idea.path))
        try restored.connect(last.root)
        XCTAssertEqual(restored.selected, last)
    }
}
