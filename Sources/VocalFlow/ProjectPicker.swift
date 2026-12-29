import SwiftUI
import FlowCore

/// Inline buttons keep the field in the other app focused even while the list is open.
struct RecordingProjects: View {
    @ObservedObject var session: Session
    private var selectedID: String { session.route?.id.uuidString ?? "plain" }

    var body: some View {
        VStack(spacing: 5) {
            if session.showingCaption { Divider().overlay(.white.opacity(0.06)).padding(.bottom, 2) }
            HStack {
                Text("Entire recording").fontWeight(.medium)
                Spacer()
                if session.cycleEnabled {
                    let next = session.cycle.next(after: session.route)?.name ?? "Dictation"
                    Text(session.cycleKey + " → " + next)
                        .lineLimit(1).truncationMode(.middle).help(next)
                }
            }.font(.caption).foregroundStyle(.white.opacity(0.7)).padding(.horizontal, 10)
            ScrollViewReader { reader in
                ScrollView {
                    VStack(spacing: 0) {
                        row(nil)
                        ForEach(session.cycle.projects) { row($0) }
                    }
                }
                .frame(height: CGFloat(min(6, 1 + session.library.projects.count)) * 30)
                .onAppear { reader.scrollTo(selectedID, anchor: .center) }
                .onChange(of: selectedID) { _, id in reader.scrollTo(id, anchor: .center) }
            }
            Divider().overlay(.white.opacity(0.1))
        }.padding(.horizontal, 7).padding(.top, session.showingCaption ? 7 : 12)
            .onHover { if $0 { session.keepPickerOpen() } }
    }

    private func row(_ project: Project?) -> some View {
        let active = project == session.route
        return Button { session.choose(project) } label: {
            HStack(spacing: 9) {
                Image(systemName: project == nil ? "text.cursor" : active ? "folder.fill" : "folder").frame(width: 16)
                Text(project.map(session.library.title) ?? "Dictation")
                    .lineLimit(1).truncationMode(.middle)
                Spacer(minLength: 2)
                Text(project == nil ? "Local" : session.agent.rawValue).font(.callout).foregroundStyle(.white.opacity(0.7))
                Image(systemName: "checkmark").fontWeight(.semibold).opacity(active ? 1 : 0)
            }
            .padding(.horizontal, 10).frame(height: 30)
            .foregroundStyle(active ? mint : .white)
            .background(active ? mint.opacity(0.12) : .clear, in: RoundedRectangle(cornerRadius: 8))
            .contentShape(Rectangle())
        }.buttonStyle(.plain).id(project?.id.uuidString ?? "plain")
            .accessibilityAddTraits(active ? .isSelected : [])
            .help(project?.root.path ?? "Insert the local transcript without refinement")
    }
}

struct RecordingModeButton: View {
    @ObservedObject var session: Session
    @State private var hovered = false
    var body: some View {
        let title = session.route.map(session.library.title) ?? "Dictation"
        let available = !session.library.projects.isEmpty
        Button {
            session.choose(session.route, keepOpen: !session.showingProjects)
        } label: {
            HStack(spacing: 5) {
                Text(title).font(.system(size: 12, weight: .semibold)).lineLimit(1)
                    .minimumScaleFactor(0.91).truncationMode(.middle)
                if available {
                    Image(systemName: session.showingProjects ? "chevron.down" : "chevron.up")
                        .font(.system(size: 9, weight: .bold)).foregroundStyle(.white.opacity(0.65))
                }
            }
            .foregroundStyle(session.route == nil ? .white.opacity(0.91) : mint)
            .frame(maxWidth: .infinity).frame(height: 27)
            .background(.white.opacity(hovered && available ? 0.1 : 0), in: Capsule())
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain).disabled(!available)
        .onHover { hovered = $0 }
        .accessibilityValue(title)
        .help(available ? title + " · Choose a project for the entire recording" : "Local dictation")
    }
}
