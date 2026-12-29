import SwiftUI
import FlowCore

let sea = Color(red: 0.02, green: 0.45, blue: 0.39)
let mint = Color(red: 0.4, green: 0.93, blue: 0.78)
enum Ink {
    static let lighter = Color(red: 0.105, green: 0.155, blue: 0.175)
    static let base = Color(red: 0.052, green: 0.078, blue: 0.1)
    static let accent = Color(nsColor: NSColor(name: nil) { appearance in
        appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        ? NSColor(srgbRed: 0.40, green: 0.93, blue: 0.78, alpha: 1)
        : NSColor(srgbRed: 0.015, green: 0.40, blue: 0.34, alpha: 1)
    })
}

struct KeyCap: View {
    let key: String
    init(_ key: String) { self.key = key }
    var body: some View {
        Text(key).font(.system(size: 11, weight: .medium)).fixedSize()
            .foregroundStyle(.white.opacity(0.9))
            .padding(.horizontal, 6).frame(height: 21)
            .background(.white.opacity(0.07), in: RoundedRectangle(cornerRadius: 5))
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(.white.opacity(0.19)))
    }
}

struct SettingsView: View {
    @ObservedObject var session: Session
    @State private var guide: Permission?
    @State private var query = ""
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        HStack(spacing: 0) {
            sidebar
            VStack(alignment: .leading, spacing: 0) {
                if !session.warning.isEmpty {
                    HStack {
                        Image(systemName: "exclamationmark.triangle").foregroundStyle(.orange)
                        Text(session.warning).textSelection(.enabled)
                        Spacer()
                        Button("Dismiss") { session.warning = "" }
                    }.padding([.horizontal, .top], 22)
                }
                ScrollView {
                    VStack(alignment: .leading, spacing: 24) {
                        switch session.tab {
                        case 0: capture
                        case 1: projects
                        default: agentSettings
                        }
                    }.padding(.horizontal, 32).padding(.top, 38).padding(.bottom, 28)
                        .frame(maxWidth: 820, alignment: .topLeading)
                        .frame(maxWidth: .infinity)
                }.id(session.tab)
            }
            .background(scheme == .dark ? Color(nsColor: .windowBackgroundColor) : Color(white: 0.983))
        }
        .frame(minWidth: 770, idealWidth: 810, minHeight: 570, idealHeight: 630)
        .ignoresSafeArea(.container, edges: .top)
        .tint(sea)
        .sheet(item: $guide) { PermissionGuide(session: session, permission: $0) }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in session.refresh() }
    }

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 9) {
                HStack(spacing: 2.5) {
                    ForEach([9, 19, 13, 26, 15, 20, 8], id: \.self) { h in
                        Capsule().fill(mint).frame(width: 2.5, height: CGFloat(h))
                    }
                }.accessibilityHidden(true)
                Text("VocalFlow").font(.system(size: 20, weight: .semibold, design: .rounded))
            }.padding(.leading, 11).padding(.bottom, 32)
            VStack(spacing: 5) {
                navigation("Capture", "waveform", 0)
                navigation("Projects", "folder", 1)
                navigation("Agent", "terminal", 2)
            }
            Spacer(minLength: 35)
            VStack(alignment: .leading, spacing: 13) {
                Text("Shortcuts").font(.headline)
                hotkey("Record", session.key.rawValue)
                if session.cycleEnabled { hotkey("Projects", session.cycleKey) }
                hotkey("Cancel", "Esc")
                Divider().overlay(.white.opacity(0.13)).padding(.vertical, 3)
                HStack(spacing: 6) {
                    Circle().fill(session.phase == .recording ? Color.red : mint).frame(width: 6, height: 6)
                    Text(session.phase.busy ? session.phase.rawValue : "Menu bar app")
                    Spacer()
                    if let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String {
                        Text(version).monospacedDigit()
                    }
                }.font(.caption).foregroundStyle(.white.opacity(0.74))
            }.padding(.horizontal, 11)
        }
        .padding(.horizontal, 14).padding(.top, 50).padding(.bottom, 23)
        .frame(width: 202).frame(maxHeight: .infinity)
        .background(LinearGradient(colors: [Ink.lighter, Ink.base], startPoint: .topLeading, endPoint: .bottomTrailing))
        .environment(\.colorScheme, .dark)
    }

    private func navigation(_ label: String, _ symbol: String, _ page: Int) -> some View {
        let selected = session.tab == page
        return Button { session.tab = page } label: {
            HStack(spacing: 11) {
                Image(systemName: symbol).frame(width: 19)
                Text(label).fontWeight(selected ? .semibold : .medium)
                Spacer()
                if page == 1 && !session.library.projects.isEmpty {
                    Text("\(session.library.projects.count)").monospacedDigit().font(.callout)
                }
            }.font(.system(size: 14)).padding(.horizontal, 12).frame(height: 38)
                .foregroundStyle(selected ? mint : .white.opacity(0.83))
                .background(selected ? mint.opacity(0.13) : .clear, in: RoundedRectangle(cornerRadius: 9))
                .contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityAddTraits(selected ? .isSelected : [])
    }

    private func hotkey(_ label: String, _ key: String) -> some View {
        HStack {
            Text(label).font(.callout).foregroundStyle(.white.opacity(0.76))
            Spacer()
            KeyCap(key)
        }
    }

    private func heading(_ title: String, _ detail: String) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title).font(.system(size: 25, weight: .bold))
            Text(detail).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func section(_ title: String) -> some View {
        Text(title).font(.system(size: 15, weight: .semibold))
    }

    private var capture: some View {
        Group {
            heading("Capture", "Every recording starts in Dictation. Choose a project while you speak.")
            VStack(alignment: .leading, spacing: 0) {
                section("Recording")
                PreferenceRow("keyboard", "Activation key", "Hold to talk and release to finish, or tap to start and stop.") {
                    Picker("Activation key", selection: $session.key) {
                        ForEach(Activation.allCases, id: \.self) { key in Text(key.rawValue).tag(key) }
                    }.labelsHidden().frame(width: 136)
                }
                Divider()
                PreferenceRow("folder", "Switch projects with " + session.cycleKey,
                              session.selected.map { "Tap once for " + session.library.title(for: $0) + ". Keep tapping to return to Dictation." }
                              ?? "Connect a folder in Projects to get started.") {
                    Toggle("Switch projects", isOn: $session.cycleEnabled).labelsHidden()
                }
                Divider()
                PreferenceRow("text.badge.minus", "Remove filler sounds", "Skip hesitations like “uh”, “um” and “mmm”.") {
                    Toggle("Remove filler sounds", isOn: $session.filterFillers).labelsHidden()
                }
            }.toggleStyle(.switch).disabled(session.phase.busy)
            VStack(alignment: .leading, spacing: 0) {
                section("Speech")
                SpeechRow(setup: session.setup)
            }
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    section("Permissions")
                    Spacer()
                    Button { session.refresh() } label: { Label("Refresh", systemImage: "arrow.clockwise") }
                        .buttonStyle(.plain).foregroundStyle(Ink.accent).font(.callout)
                }.padding(.bottom, 3)
                permission(.microphone, "mic", "Use the default audio input")
                Divider()
                permission(.insertion, "cursorarrow", Permission.insertion.pane == "Accessibility"
                           ? "Insert text in the original field" : "Device Control and Data Access in macOS")
                Divider()
                permission(.shortcut, "command", "Listen for " + session.key.rawValue + " and Esc")
                if !session.input {
                    Text("Enable VocalFlow in Input Monitoring, then choose Quit & Reopen.")
                        .font(.callout).foregroundStyle(.secondary).padding(.top, 5)
                }
            }
        }
    }

    private func permission(_ kind: Permission, _ icon: String, _ detail: String) -> some View {
        PreferenceRow(icon, kind.rawValue, detail) {
            if session.enabled(kind) {
                if kind == .shortcut {
                    Button("Help…") { guide = kind }.controlSize(.small).disabled(session.phase.busy)
                }
                Label("Enabled", systemImage: "checkmark.circle.fill").font(.callout).foregroundStyle(Ink.accent)
            } else {
                Button("Allow…") {
                    guide = kind
                    session.request(kind)
                }.disabled(session.phase.busy)
            }
        }
    }

    private var projects: some View {
        Group {
            HStack(alignment: .center, spacing: 12) {
                heading("Projects", "Each folder keeps its own Idea.md.")
                Spacer()
                Button { session.connect(); query = "" } label: {
                    Label("Connect folder…", systemImage: "plus")
                }.buttonStyle(.borderedProminent).disabled(session.phase.busy)
            }
            if session.library.projects.isEmpty {
                ContentUnavailableView("Connect your first folder", systemImage: "folder.badge.plus",
                    description: Text("Choose a folder to keep your project decisions together."))
                    .frame(height: 260)
            } else {
                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 7) {
                        Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                        TextField("Search projects", text: $query).textFieldStyle(.plain)
                        if !query.isEmpty {
                            Button { query = "" } label: { Image(systemName: "xmark.circle.fill") }
                                .buttonStyle(.plain).accessibilityLabel("Clear search")
                        }
                    }.padding(9).background(.primary.opacity(0.046), in: RoundedRectangle(cornerRadius: 8))
                    let matches = session.library.projects.filter {
                        query.isEmpty || $0.root.path.localizedCaseInsensitiveContains(query)
                    }
                    if matches.isEmpty {
                        Text("No matching projects").foregroundStyle(.secondary).padding(.vertical, 18)
                    }
                    ForEach(matches) { project in
                        projectRow(project)
                    }
                }
                if let project = session.selected {
                    VStack(alignment: .leading, spacing: 6) {
                        section("Project context")
                        PreferenceRow("doc.text", "Idea.md", "Open the current vision for " + project.name + ".") {
                            Button("Open") {
                                if !NSWorkspace.shared.open(project.idea) {
                                    NSWorkspace.shared.activateFileViewerSelecting([project.idea])
                                }
                            }
                        }
                        Divider()
                        Text("When you finish, " + session.agent.rawValue + " receives this file and the whole recording as text. Only the project selected at the end is updated.")
                            .font(.callout).foregroundStyle(.secondary).padding(.top, 8)
                    }
                }
            }
        }
    }

    private func projectRow(_ project: Project) -> some View {
        let active = session.library.activeID == project.id
        return HStack(spacing: 8) {
            Button { session.library.select(project.id) } label: {
                HStack(spacing: 13) {
                    Image(systemName: active ? "folder.fill" : "folder").font(.title2).foregroundStyle(Ink.accent)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(project.name).fontWeight(.semibold).lineLimit(1).truncationMode(.middle)
                        Text(session.library.title(for: project) == project.name
                             ? project.root.deletingLastPathComponent().lastPathComponent
                             : (project.root.deletingLastPathComponent().path as NSString).abbreviatingWithTildeInPath)
                            .font(.callout).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                    }
                    Spacer()
                    if active {
                        Label("Selected", systemImage: "checkmark")
                            .font(.callout).foregroundStyle(Ink.accent).fixedSize()
                    }
                }.contentShape(Rectangle())
            }.buttonStyle(.plain).help(project.root.path).accessibilityAddTraits(active ? .isSelected : [])
            Menu {
                Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([project.folder]) }
                Button("Disconnect", role: .destructive) { session.library.disconnect(project.id) }
            } label: { Image(systemName: "ellipsis").frame(width: 24, height: 24) }
                .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
                .accessibilityLabel("Actions for " + project.name)
        }.padding(13).background(active ? Ink.accent.opacity(0.09) : .clear, in: RoundedRectangle(cornerRadius: 10))
            .disabled(session.phase.busy)
    }

    private var agentSettings: some View {
        Group {
            heading("Agent", "Choose how VocalFlow turns your project dictation into a prompt.")
            VStack(alignment: .leading, spacing: 12) {
                section("Project refinement")
                Picker("Agent", selection: $session.agent) {
                    ForEach(Agent.allCases, id: \.self) { agent in Text(agent.rawValue).tag(agent) }
                }.labelsHidden().pickerStyle(.segmented).controlSize(.large)
            }
            VStack(alignment: .leading, spacing: 12) {
                section("Command-line tool")
                HStack {
                    TextField("Absolute path to a trusted CLI", text: $session.cli).textFieldStyle(.roundedBorder)
                    if session.agent != .custom { Button("Detect") { session.cli = session.agent.detectedPath } }
                    Button("Browse…") {
                        let picker = NSOpenPanel()
                        picker.canChooseDirectories = false
                        if picker.runModal() == .OK, let url = picker.url { session.cli = url.path }
                    }
                }
                if session.agent == .custom {
                    TextField("Arguments as a JSON array of strings", text: $session.arguments).textFieldStyle(.roundedBorder)
                    Text("Use [] for no arguments. The tool receives input on stdin and must print JSON with prompt, idea and questions. Configure it to disable tools and history.").foregroundStyle(.secondary)
                } else {
                    let found = FileManager.default.isExecutableFile(atPath: session.cli)
                    Label(found ? "Executable found. Sign in with this tool before use." : "Executable unavailable. Check the path.",
                          systemImage: found ? "checkmark.circle.fill" : "exclamationmark.triangle")
                        .foregroundStyle(found ? Ink.accent : Color.primary).font(.callout)
                }
            }
            VStack(alignment: .leading, spacing: 0) {
                section("What the agent receives")
                PreferenceRow("text.quote", "Current dictation", "Your final transcript and VocalFlow’s editing instructions.") { EmptyView() }
                Divider()
                PreferenceRow("doc.text", "Selected project’s Idea.md", "The full vision, including earlier decisions and open questions.") { EmptyView() }
                Divider()
                PreferenceRow("lock", "Kept on this Mac", "Audio and plain dictation stay local. Other project files are excluded.") { EmptyView() }
                Text("Use a trusted agent. Its provider, plugins and logs may retain data. Check your privacy settings before sharing sensitive information.")
                    .font(.callout).foregroundStyle(.secondary).padding(.top, 12)
            }
        }.disabled(session.phase.busy)
    }
}

struct PreferenceRow<Control: View>: View {
    let icon: String
    let title: String
    let detail: String
    let control: Control

    init(_ icon: String, _ title: String, _ detail: String, @ViewBuilder control: () -> Control) {
        self.icon = icon
        self.title = title
        self.detail = detail
        self.control = control()
    }

    var body: some View {
        HStack(spacing: 13) {
            Image(systemName: icon).font(.system(size: 16)).foregroundStyle(Ink.accent)
                .frame(width: 22).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(title).fontWeight(.medium)
                Text(detail).font(.callout).foregroundStyle(.secondary).lineLimit(2).truncationMode(.middle).help(detail)
            }
            Spacer(minLength: 1)
            control
        }.padding(.vertical, 11)
    }
}
