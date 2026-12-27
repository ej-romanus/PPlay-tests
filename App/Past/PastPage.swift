import SwiftUI

/// What the viewer has watched: how much of it, what took most of the time, and all of it by month.
struct PastPage: View {
    let isOnScreen: Bool
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var past: WatchedPast?

    private struct Wish: Equatable {
        var isOnScreen: Bool
        var isReady: Bool
    }

    var body: some View {
        NamedPage(name: "What you’ve watched", goBack: { places.goBack() }, limit: measures.grid) {
            if let past {
                if past.titles.isEmpty { nothing } else { content(past) }
            } else {
                BlankStrip(size: measures.poster)
            }
        }
        // It may be another one by the time the viewer comes back from a title.
        .task(id: Wish(isOnScreen: isOnScreen, isReady: core.phase == .ready)) {
            guard isOnScreen, let now = await core.past(), now != past else { return }
            withAnimation(Motion.page(reduced: reducesMotion)) { past = now }
        }
    }

    @ViewBuilder private func content(_ past: WatchedPast) -> some View {
        Figures(past: past)
        if past.most.count > 2 {
            HomeSection(name: "Most of your time") {
                Strip { ForEach(past.most) { PastCard(entry: $0, size: measures.poster, showsTime: true) } }
            }
            .padding(.top, 8)
        }
        ForEach(PastWords.months(past.titles)) { month in
            HomeSection(name: month.name) {
                Strip { ForEach(month.titles) { PastCard(entry: $0, size: measures.poster) } }
            }
            .padding(.top, 8)
        }
    }

    private var nothing: some View {
        Notice(icon: .stats, title: "Nothing watched yet", text: "Every film and episode you finish comes together here, month by month.") {
            Button("Find something") { places.show(.home) }.buttonStyle(.theme(.main, height: 50, fills: true))
        }
        .padding(.horizontal, 24)
        .padding(.top, 60)
    }
}

/// The large numbers at the top.
private struct Figures: View {
    let past: WatchedPast
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let isPhone = measures.kind == .phone
        let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10)) : AnyLayout(HStackLayout(alignment: .top, spacing: isPhone ? 26 : 48))
        VStack(alignment: .leading, spacing: 10) {
            layout {
                ForEach(PastWords.figures(past)) { figure in
                    VStack(alignment: .leading, spacing: 0) {
                        Text(figure.number).titleLettering(isPhone ? 46 : 72).lineLimit(1).minimumScaleFactor(0.5)
                        Text(figure.name).lettering(isPhone ? 15 : 17, .semibold).foregroundStyle(theme.muted)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            if let days = PastWords.days(past.seconds) { Text(days).lettering(15).foregroundStyle(theme.muted) }
        }
        .padding(.horizontal, measures.margin)
        .padding(.vertical, 6)
    }
}

private struct PastCard: View {
    let entry: WatchedPast.Entry
    let size: CGSize
    var showsTime = false
    @Environment(\.theme) private var theme

    var body: some View {
        let poster = Poster(entry.title), time = showsTime ? PastWords.time(entry.seconds) : nil
        TitleCard(title: TitleRef(entry.title), preview: poster, art: { Artwork(address: poster.poster, size: size, shape: .poster) }) {
            VStack(alignment: .leading, spacing: 6) {
                PosterView(name: poster.name, address: poster.poster, size: size)
                if let time { Text(time).lettering(14, .semibold).foregroundStyle(theme.muted) }
            }
        }
        .accessibilityLabel([poster.name, time].compactMap { $0 }.joined(separator: ", "))
        .titleMenu(poster)
    }
}
