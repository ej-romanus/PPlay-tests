import SwiftUI

/// What the viewer has watched: how much of it, what took most of the time, and all of it by month.
struct PastPage: View {
    let isOnScreen: Bool
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var shown: Shown?

    /// With its months, which take a while to sort out of thousands of titles.
    private struct Shown {
        let past: WatchedPast
        let months: [PastWords.Month]

        init(_ past: WatchedPast) { (self.past, months) = (past, PastWords.months(past.titles)) }
    }

    private struct Wish: Equatable {
        var isOnScreen: Bool
        var isReady: Bool
    }

    var body: some View {
        NamedPage(name: tr("What you’ve watched"), goBack: { places.goBack() }, limit: measures.grid) {
            if let shown {
                if shown.past.titles.isEmpty { nothing } else { content(shown) }
            } else {
                BlankStrip(size: measures.poster)
            }
        }
        // It may be another one by the time the viewer comes back from a title.
        .task(id: Wish(isOnScreen: isOnScreen, isReady: core.phase == .ready)) {
            guard isOnScreen, let now = await core.past(), now != shown?.past else { return }
            Years.shared.look(at: now, of: core.account)
            withAnimation(Motion.page(reduced: reducesMotion)) { shown = Shown(now) }
        }
        // The diary can come later than the page.
        .onChange(of: Letterboxd.shared.films) { if let shown { Years.shared.look(at: shown.past, of: core.account) } }
    }

    @ViewBuilder private func content(_ shown: Shown) -> some View {
        let past = shown.past
        if let year = Years.shared.year(of: core.account) { YearCard(year: year) }
        Figures(past: past)
        if past.most.count > 2 {
            HomeSection(name: tr("Most of your time")) {
                Strip { ForEach(past.most) { PastCard(entry: $0, size: measures.poster, showsTime: true) } }
            }
            .padding(.top, 8)
        }
        // Years of them, each with a row of posters, so only those in sight are made.
        LazyVStack(alignment: .leading, spacing: 28) {
            ForEach(shown.months) { month in
                HomeSection(name: month.name) {
                    Strip { ForEach(month.titles) { PastCard(entry: $0, size: measures.poster) } }
                }
            }
        }
        .padding(.top, 8)
    }

    private var nothing: some View {
        Notice(icon: .stats, title: tr("Nothing watched yet"), text: tr("Every film and episode you finish comes together here, month by month."),
               scene: EmptyScene(icon: .stats)) {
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
                ForEach(Array(PastWords.figures(past).enumerated()), id: \.offset) { place, figure in
                    VStack(alignment: .leading, spacing: 0) {
                        // Never from nothing, which would look like a wrong number. It waits until the page has come.
                        CountedNumber(number: figure.value, from: 0.8, delay: 0.2 + 0.06 * Double(place)).titleLettering(isPhone ? 46 : 72).lineLimit(1).minimumScaleFactor(0.5)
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
        TitleCard(title: TitleRef(entry.title), preview: poster, art: { TitlePicture(title: TitleRef(poster), size: size) }) {
            VStack(alignment: .leading, spacing: 6) {
                PosterView(title: TitleRef(poster), size: size)
                if let time { Text(time).lettering(14, .semibold).foregroundStyle(theme.muted) }
            }
        }
        .accessibilityLabel([poster.name, time].compactMap { $0 }.joined(separator: ", "))
        .titleMenu(poster)
    }
}
