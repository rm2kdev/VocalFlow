import Foundation

/// The saved selection is the first Option shortcut target. Each recording starts without a project.
public struct ProjectLibrary: Codable, Sendable {
    public private(set) var projects: [Project] = []
    public private(set) var activeID: UUID?
    public var selected: Project? { projects.first { $0.id == activeID } }

    public init() {}

    public mutating func connect(_ url: URL) throws {
        let project = try Project.open(url)
        guard !projects.contains(where: { $0.id == project.id && $0.root.path != project.root.path }) else {
            throw FlowError("This folder duplicates another project ID. Choose the original folder.")
        }
        if !projects.contains(project) {
            projects.append(project)
            projects.sort { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        }
        activeID = project.id
    }

    public mutating func select(_ id: UUID) {
        if projects.contains(where: { $0.id == id }) { activeID = id }
    }

    public mutating func disconnect(_ id: UUID) {
        projects.removeAll { $0.id == id }
        if activeID == id { activeID = projects.first?.id }
    }

    public func title(for project: Project) -> String {
        guard projects.contains(where: { $0.id != project.id && $0.name == project.name }) else { return project.name }
        return project.name + "  ·  " + project.root.deletingLastPathComponent().path
    }

    public func save(to defaults: UserDefaults) throws {
        defaults.set(try JSONEncoder().encode(self), forKey: "projectLibrary")
    }

    public static func load(from defaults: UserDefaults) throws -> Self {
        guard let data = defaults.data(forKey: "projectLibrary") else { return Self() }
        var library = try JSONDecoder().decode(Self.self, from: data)
        if library.selected == nil { library.activeID = library.projects.first?.id }
        return library
    }
}

/// A fixed order for one recording. Remembering each new selection must not move
/// the end of the list while the user is cycling. nil represents local Dictation.
public struct RecordingCycle {
    public let projects: [Project]

    public init(_ library: ProjectLibrary) {
        let all = library.projects
        let start = all.firstIndex { $0.id == library.activeID } ?? 0
        projects = Array(all[start...] + all[..<start])
    }

    public func next(after current: Project?) -> Project? {
        guard let current else { return projects.first }
        guard let i = projects.firstIndex(of: current), i + 1 < projects.count else { return nil }
        return projects[i + 1]
    }
}
