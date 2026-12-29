import SwiftUI
import FlowCore

@MainActor
final class SpeechSetup: ObservableObject {
    let recognizer = Parakeet()
    @Published var folder: URL?
    @Published private(set) var step: ModelStep?
    @Published private(set) var checking = false
    @Published private(set) var failure = ""
    private var job: Task<Void, Never>?
    var busy: Bool { job != nil }
    var ready: Bool { folder != nil }

    var status: String {
        if step != nil { return "Installing Fluid Speech Pro…" }
        if checking { return "Checking local model…" }
        guard let folder else { return failure.isEmpty ? "No model installed" : "Speech model unavailable" }
        return "Verified · Fluid Speech Pro · " + (folder == ModelInstaller.destination ? "VocalFlow" : "Shared")
    }

    func check(onMissing: (() -> Void)? = nil) {
        guard !busy else { return }
        failure = ""
        checking = true
        job = Task {
            defer { job = nil; checking = false }
            do {
                try await recognizer.prepare(reload: true)
                folder = await recognizer.loadedFolder
            } catch {
                folder = nil
                failure = error.localizedDescription
                if !Task.isCancelled { onMissing?() }
            }
        }
    }

    func download() {
        guard !busy else { return }
        step = .downloading(0)
        failure = ""
        job = Task {
            defer { job = nil; step = nil }
            do {
                try await ModelInstaller().install { update in
                    await self.show(update)
                }
                try await recognizer.prepare(reload: true)
                folder = await recognizer.loadedFolder
                if folder != ModelInstaller.destination {
                    failure = "VocalFlow could not open its new copy. The existing shared model is still active."
                }
            } catch {
                if !Task.isCancelled { failure = error.localizedDescription }
            }
        }
    }

    private func show(_ update: ModelStep) { step = update }
    func cancel() { job?.cancel() }
    func shutdown() async { cancel(); await job?.value }
}

struct SpeechRow: View {
    @ObservedObject var setup: SpeechSetup
    @State private var open = false

    var body: some View {
        PreferenceRow("waveform", "On-device model", setup.status) {
            Button(setup.ready || setup.step != nil ? "Manage…" : "Get model…") { open = true }
                .disabled(setup.checking)
        }
        .sheet(isPresented: $open) { ModelSettings(setup: setup) }
    }
}

struct ModelSettings: View {
    @ObservedObject var setup: SpeechSetup
    @Environment(\.dismiss) private var dismiss
    @State private var confirming = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 14) {
                Image(systemName: "waveform").font(.title).foregroundStyle(mint)
                    .frame(width: 48, height: 48).background(Ink.lighter, in: RoundedRectangle(cornerRadius: 12))
                VStack(alignment: .leading, spacing: 3) {
                    Text("Fluid Speech Pro").font(.title2.bold())
                    Text("Local transcription  ·  Core ML  ·  652 MB").foregroundStyle(.secondary)
                }
            }
            if let step = setup.step {
                progress(step)
            } else {
                VStack(alignment: .leading, spacing: 9) {
                    Label(setup.status, systemImage: setup.ready ? "checkmark.circle.fill" : "internaldrive")
                        .font(.headline).foregroundStyle(setup.ready ? Ink.accent : Color.primary)
                    if let folder = setup.folder {
                        Text(folder == ModelInstaller.destination
                             ? "VocalFlow has its own verified copy. You can dictate offline."
                             : "Your shared copy works offline. Download a separate copy to keep using VocalFlow if that model is removed.")
                        Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([folder]) }
                            .controlSize(.small)
                    } else {
                        Text("Download once to enable dictation and live text. No other voice app or account is required.")
                    }
                }.frame(maxWidth: .infinity, alignment: .leading).padding(14)
                    .background(sea.opacity(0.075), in: RoundedRectangle(cornerRadius: 12))
            }
            if !setup.failure.isEmpty {
                Text(setup.failure).foregroundStyle(.orange).textSelection(.enabled)
            }
            Text("The download comes from models.fluidvoice.com. Allow 1.5 GB of free space during setup. VocalFlow verifies the archive and model files before use.")
                .foregroundStyle(.secondary)
            HStack {
                Link("Model details", destination: URL(string: "https://fluidvoice.com/fluid/blog/fluidspeech-pro")!)
                Text("·")
                Link("CC BY 4.0", destination: URL(string: "https://creativecommons.org/licenses/by/4.0/")!)
            }
            Text("FluidVoice Labs · Fluid Parakeet Pro 0.1.0, based on NVIDIA Parakeet TDT 0.6B v3 and Moondream Parakeet Ultra. Weights used unchanged.")
                .font(.caption).foregroundStyle(.secondary)
            Divider()
            HStack {
                if setup.step != nil {
                    Button("Cancel download") { setup.cancel() }
                } else {
                    Button("Check again") { setup.check() }.disabled(setup.checking)
                }
                Spacer()
                Button("Done") { dismiss() }
                if setup.step == nil && setup.folder != ModelInstaller.destination {
                    Button(setup.ready ? "Download separate copy…" : "Download…") { confirming = true }
                        .buttonStyle(.borderedProminent).disabled(setup.checking)
                }
            }
        }
        .fixedSize(horizontal: false, vertical: true).padding(24).frame(width: 520).tint(sea)
        .alert("Download Fluid Speech Pro?", isPresented: $confirming) {
            Button("Cancel", role: .cancel) {}
            Button("Download 652 MB") { setup.download() }
        } message: {
            Text("VocalFlow will download and install a verified copy from models.fluidvoice.com in its own Application Support folder. Any shared copy stays untouched.")
        }
    }

    @ViewBuilder private func progress(_ step: ModelStep) -> some View {
        switch step {
        case .downloading(let bytes):
            ProgressView(value: Double(bytes), total: Double(ModelInstaller.byteCount)) {
                Text("Downloading · \\(bytes / 1_000_000) of 652 MB").monospacedDigit()
            }
        default:
            HStack {
                ProgressView().controlSize(.small)
                Text(step == .verifying ? "Verifying download…" : step == .unpacking ? "Unpacking model…" : "Verifying model files and loading Core ML…")
            }
        }
    }
}
