import SwiftUI

/// What PPlay may tell while it is closed.
struct NoticesPage: View {
    let goBack: () -> Void
    private let notices = Notices.shared
    @Environment(\.measures) private var measures
    @Environment(\.openURL) private var openURL

    var body: some View {
        NamedPage(name: "Notifications", goBack: goBack, limit: 640) {
            Card {
                Toggle(isOn: binding(.episodes)) {
                    LineWords(name: "New episodes", note: "On the day they come out, for the series in your library")
                }
                Rule()
                Toggle(isOn: binding(.downloads)) { LineWords(name: "Finished downloads", note: "When a film or episode is ready to watch") }
            }
            .toggleStyle(SwitchLook())
            if notices.isRefused {
                VStack(alignment: .leading, spacing: 14) {
                    Message(icon: .info, title: "Notifications are off for PPlay", text: "Switch them on in the settings of this device, then try again here.")
                    if let settings { Button("Open its settings") { openURL(settings) }.buttonStyle(.theme(.quiet, height: 50, fills: true)) }
                }
                .padding(.horizontal, measures.margin)
            }
            Remark("What comes out at night is told in the morning. PPlay plans this on your device, so open it now and then to keep it up to date.")
        }
    }

    private func binding(_ subject: Notices.Subject) -> Binding<Bool> {
        Binding { notices.wanted.contains(subject) } set: { isOn in Task { await notices.set(subject, isOn) } }
    }

    private var settings: URL? {
        #if os(macOS)
        URL(string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension")
        #else
        URL(string: UIApplication.openNotificationSettingsURLString)
        #endif
    }
}
