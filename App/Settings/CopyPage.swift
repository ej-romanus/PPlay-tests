import SwiftUI

/// The settings as a file, and back from it.
struct CopyPage: View {
    let goBack: () -> Void
    @State private var file: URL?
    @State private var picks = false
    @State private var picked: URL?
    @State private var note: (icon: Icon, title: String, text: String)?
    @Environment(\.measures) private var measures

    var body: some View {
        NamedPage(name: tr("Copy your settings"), goBack: goBack) {
            Remark(tr("Everything you chose in Settings, in one small file. Send it to your other device and open it here on that one. Your account, add-ons, searches and what you watched aren’t in it."))
            Card {
                if let file {
                    ShareLink(item: file) { Line(text: tr("Save or send the file"), icon: .send, opens: false) }.buttonStyle(.press)
                    Rule()
                }
                Button { picks = true } label: { Line(text: tr("Use a settings file"), icon: .doc, opens: false) }.buttonStyle(.press)
            }
            if let note { Message(icon: note.icon, title: note.title, text: note.text).padding(.horizontal, measures.margin) }
        }
        .onAppear { file = SettingsFile.export() }
        .fileImporter(isPresented: $picks, allowedContentTypes: [SettingsFile.type]) { result in
            if case .success(let file) = result { picked = file }
        }
        .confirmationDialog("Use these settings?", isPresented: Binding { picked != nil } set: { if !$0 { picked = nil } }, titleVisibility: .visible, presenting: picked) { picked in
            Button("Use them") { take(picked) }
        } message: { _ in Text("They take the place of the ones on this device.") }
    }

    private func take(_ picked: URL) {
        do {
            try SettingsFile.take(picked)
            note = (.check, tr("Done"), tr("This device now has the settings from the file."))
            file = SettingsFile.export()
        } catch { note = (.info, tr("The file wasn’t used"), error.localizedDescription) }
    }
}
