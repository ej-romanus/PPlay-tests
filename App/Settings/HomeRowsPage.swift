import SwiftUI

/// What Home leads with, which rows it has, and in what order.
struct HomeRowsPage: View {
    let goBack: () -> Void
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    private let shelf = HomeShelf.shared

    var body: some View {
        let usual = HomeShown.usual(core), rows = shelf.order.sorted(usual)
        let isLast = rows.filter { !shelf.order.hidden.contains($0.id) }.count < 2
        NamedPage(name: tr("Home"), goBack: goBack, limit: 640) {
            Card {
                ChoiceLine(text: tr("At the top"), choices: [false, true], value: choice(\.leadsWithNew)) { $0 ? tr("Something new") : tr("What you were watching") }
                Rule()
                Toggle(isOn: choice(\.showsLibrary)) { LineWords(name: tr("Waiting in your library"), note: tr("A row of what you kept and haven’t started")) }
                Rule()
                Toggle(isOn: choice(\.showsComing)) { LineWords(name: tr("Coming this week"), note: tr("The next episodes of the series in your library")) }
                Rule()
                Toggle(isOn: choice(\.showsMade)) { LineWords(name: tr("PPlay’s own rows"), note: tr("More to discover, for as long as you scroll")) }
            }
            .toggleStyle(SwitchLook())
            RowHead(tr("From your add-ons"))
            if rows.isEmpty {
                Message(icon: .rows, title: tr("No rows yet"), text: tr("They come from your add-ons.")).padding(.horizontal, measures.margin)
            } else {
                Card {
                    ForEach(Array(rows.enumerated()), id: \.element.id) { place, row in
                        if place > 0 { Rule() }
                        line(row, place, of: rows.count, isLast: isLast, usual)
                    }
                }
                Remark(Device.isClicked ? tr("Drag a row to move it. What you were watching always comes before them.")
                    : tr("Touch and hold a row, then drag it to move it. What you were watching always comes before them."))
                if !shelf.order.hasUsualRows {
                    Button("The usual order") { change { ($0.ids, $0.hidden) = ([], []) } }.buttonStyle(.theme(.quiet)).padding(.horizontal, measures.margin)
                }
            }
            UnwantedList()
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
            .accessibilityLabel(tr("Move \(row.name)"))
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

    private func choice(_ part: WritableKeyPath<HomeOrder, Bool>) -> Binding<Bool> {
        Binding { shelf.order[keyPath: part] } set: { isOn in change { $0[keyPath: part] = isOn } }
    }

    private func change(_ change: (inout HomeOrder) -> Void) {
        var order = shelf.order
        change(&order)
        shelf.arrange(order)
    }

    private func move(_ id: String, to place: Int, _ usual: [HomeShown.Row]) {
        var order = shelf.order
        order.move(id, to: place, in: usual)
        withAnimation(Motion.page(reduced: reducesMotion)) { shelf.arrange(order) }
    }

    private func show(_ id: String, _ isShown: Bool) {
        change { if isShown { $0.hidden.remove(id) } else { $0.hidden.insert(id) } }
    }
}

/// What the viewer isn't interested in, to take it back.
private struct UnwantedList: View {
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    private let unwanted = Unwanted.shared

    var body: some View {
        if !unwanted.titles.isEmpty {
            RowHead(tr("Not interested"))
            Card {
                LazyVStack(spacing: 0) {
                    ForEach(unwanted.titles) { title in
                        if title.id != unwanted.titles.first?.id { Rule() }
                        HStack(spacing: 10) {
                            LineWords(name: title.name, note: title.kindAndYears).frame(maxWidth: .infinity, alignment: .leading)
                            Button("Suggest again") { withAnimation(Motion.page(reduced: reducesMotion)) { unwanted.remove(title.id) } }
                                .buttonStyle(.press)
                                .lettering(15, .semibold)
                                .foregroundStyle(theme.ink)
                                .frame(minHeight: 44)
                                .accessibilityLabel(tr("Suggest \(title.name) again"))
                        }
                        .padding(.horizontal, 14).padding(.vertical, 6)
                    }
                }
            }
            Remark(tr("Home and “More like this” leave these out. Search still finds them."))
        }
    }
}
