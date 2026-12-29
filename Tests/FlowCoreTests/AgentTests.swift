import XCTest
@testable import FlowCore

final class AgentTests: XCTestCase {
    private func script(_ body: String) throws -> URL {
        let file = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try Data(("#!/bin/sh\nset -eu\n" + body).utf8).write(to: file)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: file.path)
        return file
    }

    func testOtherAgentsUsePipesAndNoShellInterpolation() async throws {
        let file = try script(#"""
        if [ "$1" = debug ]; then
            [ "$OPENCODE_DB" = :memory: ] || exit 2
            echo :memory:
            exit
        fi
        [ -z "$(ls -A)" ] || exit 3
        grep currentDictation > /dev/null
        case "$1" in
          run)
            [ "$2" = --standalone ] || exit 4
            echo '{"type":"step_start"}'
            printf '%s\n' '{"type":"text","part":{"text":"{\"prompt\":\"blue\",\"idea\":\"vision\",\"questions\":[]}"}}'
            exit ;;
          --print) echo "$@" | grep -q -- '--no-session-persistence' ;;
          custom) [ "$2" = '$HOME *' ] || exit 5 ;;
          *) exit 6 ;;
        esac
        echo '{"prompt":"blue","idea":"vision","questions":[]}'
        """#)
        defer { try? FileManager.default.removeItem(at: file) }
        for agent in [Agent.claude, .openCode, .custom] {
            let cli = AgentCLI(agent, executable: file.path, customArguments: #"["custom","$HOME *"]"#)
            let output = try await cli.refine(idea: String(repeating: "x", count: 100000), dictation: "blue")
            XCTAssertEqual(output.prompt, "blue")
        }
    }

    func testOpenCodeRejectsPersistentDatabaseBeforeSendingInput() async throws {
        let file = try script("echo /some/database")
        defer { try? FileManager.default.removeItem(at: file) }
        do {
            _ = try await AgentCLI(.openCode, executable: file.path).refine(idea: "", dictation: "blue")
            XCTFail()
        } catch { XCTAssertTrue(error.localizedDescription.contains("memory-only")) }
    }
}
