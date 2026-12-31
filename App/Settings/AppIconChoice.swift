#if os(iOS)
import SwiftUI

/// The app's icons, one in the colours of each theme.
private struct AppIcon: Identifiable {
    var name: String
    /// In Look.xcassets. `nil` for the app's first icon.
    var file: String?
    var back, front, shade: Tone

    var id: String { name }

    static let all = [
        AppIcon(name: tr("Cinema"), back: Tone("#FF6B95"), front: Tone("#3A0A1B"), shade: Tone("#D93C6C")),
        AppIcon(name: tr("Blackout"), file: "AppIcon-Blackout", back: Tone("#000000"), front: Tone("#FFFFFF"), shade: Tone("#6E6E6E")),
        AppIcon(name: tr("Daylight"), file: "AppIcon-Daylight", back: Tone("#CFEBDD"), front: Tone("#0A7B53"), shade: Tone("#7CC3A5")),
        AppIcon(name: tr("Drive-in"), file: "AppIcon-DriveIn", back: Tone("#0C1D33"), front: Tone("#5FE3C4"), shade: Tone("#FFF3DC")),
        AppIcon(name: tr("Ticket stub"), file: "AppIcon-Ticket", back: Tone("#F6B8C8"), front: Tone("#1B1B4F"), shade: Tone("#D4728F")),
    ]
}

struct AppIconChoice: View {
    @State private var chosen = UIApplication.shared.alternateIconName
    @State private var hasFailed = false
    @Environment(\.measures) private var measures

    var body: some View {
        let size = measures.kind == .phone ? 54.0 : 72
        VStack(alignment: .leading, spacing: 10) {
            Spread(items: AppIcon.all, size: size + 11) { icon in
                IconChoice(icon: icon, size: size, isChosen: icon.file == chosen) { choose(icon) }
            }
            if hasFailed { Remark(tr("The icon couldn’t be changed. Try again in a moment.")) }
        }
    }

    private func choose(_ icon: AppIcon) {
        guard icon.file != chosen else { return }
        Task {
            do {
                try await UIApplication.shared.setAlternateIconName(icon.file)
                hasFailed = false
            } catch { hasFailed = true }
            chosen = UIApplication.shared.alternateIconName
        }
    }
}

private struct IconChoice: View {
    let icon: AppIcon
    let size: Double
    let isChosen: Bool
    let choose: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        let corner = size * 0.235, shape = RoundedRectangle(cornerRadius: corner)
        Button(action: choose) {
            Mark(height: (size * 0.46).rounded(), front: icon.front, back: icon.shade)
                .frame(width: size, height: size)
                .background(icon.back, in: shape)
                .overlay { shape.strokeBorder(Color.gray.opacity(0.45), lineWidth: 1) }
                .padding(5.5)
                .overlay { RoundedRectangle(cornerRadius: corner + 5.5).strokeBorder(isChosen ? theme.ink : theme.ink.opacity(0), lineWidth: 2.5) }
        }
        .buttonStyle(.press)
        .accessibilityLabel(tr("\(icon.name) icon"))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
    }
}
#endif
