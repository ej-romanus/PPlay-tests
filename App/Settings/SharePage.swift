import SwiftUI

/// Everything a friend needs to start, in one message.
struct SharePage: View {
    let goBack: () -> Void
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures
    @Environment(\.theme) private var theme
    @State private var left: Set<String> = []

    var body: some View {
        let (can, cannot) = Invitation.own(core.addons)
        let invitation = Invitation(addons: can.map(\.url).filter { !left.contains($0) }, touchPage: NewVersion.shared.page)
        NamedPage(name: tr("Share PPlay"), goBack: goBack) {
            Remark(can.isEmpty ? tr("One message with where to get PPlay for a Mac, iPad or iPhone, and how to start. Your account and what you watch aren’t in it.")
                : tr("One message with where to get PPlay for a Mac, iPad or iPhone, how to start, and your add-ons. Your account and what you watch aren’t in it."))
            ShareLink(item: invitation.text) { Caption(tr("Send it to a friend"), .send, size: 22) }
                .buttonStyle(.theme(.main, height: 50, padding: 18))
                .padding(.horizontal, measures.margin)
            if !can.isEmpty {
                HomeSection(name: tr("Add-ons in it")) {
                    Card {
                        ForEach(can) { addon in
                            if addon.id != can.first?.id { Rule() }
                            Toggle(isOn: binding(addon.url)) { LineWords(name: addon.name, note: addon.url) }.toggleStyle(SwitchLook())
                        }
                    }
                }
            }
            if !cannot.isEmpty {
                Message(icon: .lock, title: cannot.count == 1 ? tr("\(cannot[0].name) stays here") : tr("\(Words.list(cannot.map(\.name))) stay here"),
                        text: tr("What you filled in, such as a key of yours, can be in the address. A friend sets these up with their own."))
                    .padding(.horizontal, measures.margin)
            }
        }
    }

    private func binding(_ address: String) -> Binding<Bool> {
        Binding { !left.contains(address) } set: { if $0 { left.remove(address) } else { left.insert(address) } }
    }
}
