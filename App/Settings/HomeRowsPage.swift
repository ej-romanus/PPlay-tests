import SwiftUI

/// Which of the add-ons' rows Home has, and in what order.
struct HomeRowsPage: View {
    let goBack: () -> Void
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    private let shelf = HomeShelf.shared

    var body: some View {
        let usual = HomeShown.usual(core), rows = shelf.order.sorted(usual)
        let isLast = rows.filter { !shelf.order.hidden.contains($0.id) }.count < 2
        NamedPage(name: "Home", goBack: goBack, limit: 640) {
            if rows.isEmpty {
                Message(icon: .rows, title: "No rows yet", text: "They come from your add-ons.").padding(.horizontal, measures.margin)
            } else {
                Card {
                    ForEach(Array(rows.enumerated()), id: \.element.id) { place, row in
                        if place > 0 { Rule() }
                        line(row, place, of: rows.count, isLast: isLast, usual)
                    }
                }
                Remark("Hold a row and drag it to move it. What you were watching always comes first, and between these rows PPlay adds more of its own.")
                if !shelf.order.isUsual {
                    Button("The usual order") { shelf.arrange(HomeOrder()) }.buttonStyle(.theme(.quiet)).padding(.horizontal, measures.margin)
                }
            }
        }
    }

    private func line(_ row: HomeShown.Row, _ place: Int, of count: Int, isLast: Bool, _ usual: [HomeShown.Row]) -> some View {
        let isShown = !shelf.order.hidden.contains(row.id)
        return HStack(spacing: 0) {
            Menu {
                if place > 0 {
                    Button("Move to the top") { move(row.id, to: 0, usual) }
                    Button("Move up") { move(row.id, to: place - 1, usual) }
                }
                if place < count - 1 {
                    Button("Move down") { move(row.id, to: place + 1, usual) }
                    Button("Move to the end") { move(row.id, to: count - 1, usual) }
                }
            } label: {
                IconView(.grip, size: 20).foregroundStyle(theme.muted).frame(width: 50, height: 54).contentShape(Rectangle())
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.press)
            .disabled(count < 2)
            .accessibilityLabel("Move \(row.name)")
            Toggle(isOn: Binding { isShown } set: { show(row.id, $0) }) { Text(row.name).opacity(isShown ? 1 : 0.6) }
                .toggleStyle(SwitchLook())
                // Home without any row would look broken.
                .disabled(isShown && isLast)
                .padding(.leading, -14)
        }
        .contentShape(Rectangle())
        .draggable(row.id) { Text(row.name).lettering(16, .medium).padding(10) }
        .dropDestination(for: String.self) { dropped, _ in
            guard let moved = dropped.first, moved != row.id, usual.contains(where: { $0.id == moved }) else { return false }
            move(moved, to: place, usual)
            return true
        }
    }

    private func move(_ id: String, to place: Int, _ usual: [HomeShown.Row]) {
        var order = shelf.order
        order.move(id, to: place, in: usual)
        withAnimation(.easeOut(duration: 0.2)) { shelf.arrange(order) }
    }

    private func show(_ id: String, _ isShown: Bool) {
        var order = shelf.order
        if isShown { order.hidden.remove(id) } else { order.hidden.insert(id) }
        shelf.arrange(order)
    }
}
