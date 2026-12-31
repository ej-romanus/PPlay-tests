import SwiftUI

/// A year in a few pictures, that one goes through with a swipe, a tap or the arrow keys. Nothing goes on by itself.
struct YearPage: View {
    let number: Int
    let isOnScreen: Bool

    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(Look.self) private var look
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var year: Year?
    @State private var hasLooked = false
    /// `nil` until the first swipe.
    @State private var shown: Year.Page?
    /// Pages that have come to rest once. Their words are there from then on.
    @State private var arrived: Set<Year.Page> = []

    #if DEBUG
    /// The page to go to, to look at it.
    static var showcase: Int?
    #endif

    private struct Rest: Equatable {
        var page: Year.Page
        var isSeen: Bool
    }

    private var page: Year.Page { shown ?? .start }

    var body: some View {
        VStack(spacing: 0) {
            head
            if let year {
                GeometryReader { room in pages(year, room.size) }
                    .frame(maxWidth: limit)
            } else if hasLooked {
                Notice(icon: .stats, title: tr("Nothing watched yet"), text: tr("Every film and episode you finish comes together here, month by month.")) {}
                    .padding(24)
                    .frame(maxHeight: .infinity)
            } else { Spacer(minLength: 0) }
        }
        .padding(.top, measures.hasTopBar ? measures.top : 0)
        .padding(.bottom, measures.below)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .ignoresSafeArea(edges: .bottom)
        .background { ground.ignoresSafeArea() }
        .background { keys }
        // White words on dark colours, whatever the theme is.
        .foregroundStyle(.white)
        .environment(\.theme, theme.onFilm)
        .task(id: isOnScreen && core.phase == .ready) {
            guard isOnScreen, year == nil, let past = await core.past() else { return }
            year = Years.shared.year(number, in: past, of: core.account)
            hasLooked = true
            #if DEBUG
            if let place = Self.showcase, let year, year.pages.indices.contains(place) {
                try? await Task.sleep(for: .seconds(1))
                shown = year.pages[place]
            }
            #endif
        }
        .onChange(of: isOnScreen && year != nil ? page : nil, initial: true) { _, page in
            let tones = page.map { Year.tones(of: year?.first(on: $0)) }
            look.barTone = measures.hasTopBar ? tones?.first : tones?.last
        }
        .onDisappear { look.barTone = nil }
        .escapes({ places.goBack() }, isFree: isOnScreen)
        .task(id: Rest(page: page, isSeen: isOnScreen && year != nil)) {
            guard isOnScreen, let year else { return }
            // A dark page lies under the clock and behind both bars. Whatever comes next sees to these itself.
            look.isOverArtwork = true
            do { try await Task.sleep(for: .milliseconds(200)) } catch { return }
            look.tint = Pictures.shared.knownTint(of: year.first(on: page)?.title.poster)
            arrived.insert(page)
        }
    }

    // MARK: Around the pages

    private var limit: Double { measures.kind == .phone ? .infinity : 900 }

    private var head: some View {
        HStack(spacing: 14) {
            if !measures.hasTopBar { IconButton(tr("Back"), .back, size: 26) { places.goBack() }.padding(.leading, -12).keyboardShortcut("[", modifiers: .command) }
            if let pages = year?.pages, let place = pages.firstIndex(of: page) {
                HStack(spacing: 5) {
                    ForEach(pages.indices, id: \.self) { Capsule().fill(.white.opacity($0 <= place ? 0.95 : 0.3)).frame(height: 3) }
                }
                .animation(Motion.quick(reduced: reducesMotion), value: place)
                .accessibilityHidden(true)
            }
        }
        .frame(maxWidth: limit, minHeight: 44)
        .padding(.horizontal, measures.margin)
    }

    /// One plain gradient for each page. Only their opacity changes.
    private var ground: some View {
        ZStack {
            Color.black
            if let year {
                ForEach(year.pages, id: \.self) { each in
                    LinearGradient(colors: Year.tones(of: year.first(on: each)).map(\.color), startPoint: .top, endPoint: .bottom).opacity(each == page ? 1 : 0)
                }
            }
        }
        .animation(.easeOut(duration: 0.3), value: page)
        .accessibilityHidden(true)
    }

    private var keys: some View {
        HStack {
            Button { go(-1) } label: { Color.clear }.keyboardShortcut(.leftArrow, modifiers: [])
            Button { go(1) } label: { Color.clear }.keyboardShortcut(.rightArrow, modifiers: [])
        }
        .buttonStyle(.plain)
        .frame(width: 1, height: 1)
        .opacity(0)
        .disabled(!isOnScreen)
        .accessibilityHidden(true)
    }

    private func go(_ steps: Int) {
        guard let pages = year?.pages, let place = pages.firstIndex(of: page), pages.indices.contains(place + steps) else { return }
        withAnimation(reducesMotion ? nil : .spring(duration: 0.4, bounce: 0)) { shown = pages[place + steps] }
    }

    // MARK: The pages

    private func pages(_ year: Year, _ room: CGSize) -> some View {
        let pages = year.pages, now = pages.firstIndex(of: page) ?? 0
        return ScrollView(.horizontal) {
            HStack(spacing: 0) {
                ForEach(pages, id: \.self) { each in
                    let isNear = abs((pages.firstIndex(of: each) ?? 0) - now) <= 1
                    Group {
                        // Its posters are only fetched when it is next.
                        if isNear || arrived.contains(each) { YearPicturePage(page: each, year: year, room: room, isThere: arrived.contains(each)) } else { Color.clear }
                    }
                    .frame(width: room.width, height: room.height)
                    .modifier(Told(sentence: each == .wall ? nil : YearWords.sentence(each, year)))
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.paging)
        .scrollPosition(id: $shown)
        .scrollIndicators(.hidden)
        .contentShape(Rectangle())
        .onTapGesture(coordinateSpace: .local) { go($0.x < room.width / 3 ? -1 : 1) }
    }
}

/// The page is one thing for VoiceOver. The last one has a button too, so it says its own.
private struct Told: ViewModifier {
    let sentence: String?

    func body(content: Content) -> some View {
        if let sentence { content.accessibilityElement(children: .ignore).accessibilityLabel(sentence) } else { content }
    }
}

private struct Rises: ViewModifier {
    let place: Int
    let isThere: Bool
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    func body(content: Content) -> some View {
        content
            .opacity(isThere ? 1 : 0)
            .offset(y: isThere || reducesMotion ? 0 : 16)
            .animation(.easeOut(duration: 0.35).delay(0.06 * Double(place)), value: isThere)
    }
}

extension View {
    /// Comes up softly, one after the other.
    fileprivate func rises(_ place: Int, _ isThere: Bool) -> some View { modifier(Rises(place: place, isThere: isThere)) }
}

private struct YearPicturePage: View {
    let page: Year.Page
    let year: Year
    let room: CGSize
    /// It has come to rest.
    let isThere: Bool
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.displayScale) private var scale
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private var width: Double { room.width - 48 }
    private var isWide: Bool { room.width > 700 }
    /// Pictures and words stand beside each other.
    private var isAcross: Bool { isWide && measures.hasWideHero }
    /// Of the lettering, which is made for an upright iPhone.
    private var part: Double { min(isWide ? 1.6 : 1.2, max(0.45, room.height / 600)) }

    var body: some View {
        VStack(alignment: .leading, spacing: 16 * part) {
            switch page {
            case .start: start
            case .numbers: numbers
            case .month: if let fullest = year.fullest { month(fullest.month, fullest.titles) }
            case .most: most
            case .ends: if let ends = year.ends { self.ends(ends.first, ends.last) }
            case .stars: if let title = year.starred { stars(title) }
            case .wall: wall
            }
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 10)
        .frame(width: room.width, height: room.height, alignment: .leading)
        // Pages don't scroll down, so very large text would be cut off.
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
    }

    private func poster(_ width: Double) -> CGSize { CGSize(width: width.rounded(.down), height: (width.rounded(.down) * 1.5).rounded()) }
    private func quiet(_ text: String) -> some View { Text(text).lettering(17, .semibold).foregroundStyle(theme.muted) }

    @ViewBuilder private var start: some View {
        Mark(height: 70 * part, front: .white, back: .white.opacity(0.45)).rises(0, isThere)
        BigTitle(text: YearWords.name(year.number), size: 72 * part, width: width).rises(1, isThere)
        quiet(tr("A look back at what you watched")).rises(2, isThere)
    }

    @ViewBuilder private var numbers: some View {
        let layout = isAcross ? AnyLayout(HStackLayout(alignment: .top, spacing: 60)) : AnyLayout(VStackLayout(alignment: .leading, spacing: 16 * part))
        layout {
            ForEach(Array(PastWords.figures(films: year.films, series: year.series).enumerated()), id: \.offset) { place, figure in
                VStack(alignment: .leading, spacing: 0) {
                    CountedNumber(number: figure.value, seconds: 0.7, most: 12, delay: 0.06 * Double(place), isWanted: isThere)
                        .titleLettering(130 * part).lineLimit(1).minimumScaleFactor(0.5)
                    Text(figure.name).lettering(24, .bold)
                }
                .rises(place, isThere)
            }
        }
        if let diary = YearWords.diary(year) { Text(diary).lettering(14).foregroundStyle(theme.muted).rises(2, isThere) }
    }

    @ViewBuilder private func month(_ month: Int, _ titles: [Year.Title]) -> some View {
        if isAcross {
            // The open fan is a little wider than two posters.
            let size = poster(min(width * 0.24, room.height / 3)), fan = size.width * 2.3
            HStack(spacing: 40) {
                VStack(alignment: .leading, spacing: 16 * part) { words(of: month, titles, width: width - fan - 40) }
                    .frame(maxWidth: .infinity, alignment: .leading)
                self.fan(titles, size).frame(width: fan)
            }
        } else {
            fan(titles, poster(min(width * 0.44, room.height * 0.28))).frame(maxWidth: .infinity).padding(.bottom, 14 * part)
            words(of: month, titles, width: width)
        }
    }

    @ViewBuilder private func words(of month: Int, _ titles: [Year.Title], width: Double) -> some View {
        quiet(tr("Your fullest month")).rises(0, isThere)
        BigTitle(text: YearWords.month(month), size: 60 * part, width: width).rises(1, isThere)
        Text(tr("\(count: titles.count) titles")).lettering(20, .bold).rises(2, isThere)
    }

    private func fan(_ titles: [Year.Title], _ size: CGSize) -> some View {
        let isOpen = isThere || reducesMotion
        return ZStack {
            ForEach(Array(titles.prefix(3).enumerated()), id: \.offset) { place, title in
                // The last one watched lies on top, in the middle.
                let side = [0.0, -1, 1][place]
                YearPoster(title: title, size: size)
                    .rotationEffect(.degrees(isOpen ? 7 * side : 0), anchor: .bottom)
                    .offset(x: isOpen ? size.width * 0.5 * side : 0)
                    .zIndex(Double(-place))
            }
        }
        .animation(reducesMotion ? nil : .spring(duration: 0.45, bounce: 0.2), value: isThere)
    }

    @ViewBuilder private var most: some View {
        let large = min((width - 24) * 0.46, room.height * 0.34)
        BigTitle(text: tr("Most of your time"), size: 42 * part, width: width).rises(0, isThere)
        HStack(alignment: .bottom, spacing: 12) {
            ForEach(Array(year.most.enumerated()), id: \.offset) { place, title in
                let wide = (place == 0 ? large : large * 0.58).rounded(.down)
                VStack(alignment: .leading, spacing: 6) {
                    YearPoster(title: title, size: poster(wide))
                    Text(PastWords.time(title.seconds) ?? "").lettering(place == 0 ? 20 : 15, .bold).lineLimit(1).minimumScaleFactor(0.6)
                        .frame(width: wide, alignment: .leading)
                    if isWide {
                        Text(title.title.name).lettering(15).foregroundStyle(theme.muted).lineLimit(1).frame(width: wide, alignment: .leading)
                    }
                }
                .rises(place + 1, isThere)
            }
        }
        // How the three were found.
        quiet(tr("All the time since you began each of them")).rises(4, isThere)
    }

    @ViewBuilder private func ends(_ first: Year.Title, _ last: Year.Title) -> some View {
        let size = poster(min((width - 16) / 2, room.height * 0.36))
        BigTitle(text: tr("First and last"), size: 48 * part, width: width).rises(0, isThere)
        HStack(alignment: .top, spacing: 16) {
            ForEach(Array([(tr("The first film"), first), (tr("The last title"), last)].enumerated()), id: \.offset) { place, end in
                VStack(alignment: .leading, spacing: 4) {
                    YearPoster(title: end.1, size: size).padding(.bottom, 6)
                    Text(end.0).lettering(18, .bold)
                    Text(LetterboxdWords.day(end.1.day) ?? "").lettering(15).foregroundStyle(theme.muted)
                }
                .lineLimit(2).minimumScaleFactor(0.8)
                .frame(width: size.width, alignment: .leading)
                .rises(place + 1, isThere)
            }
        }
    }

    @ViewBuilder private func stars(_ title: Year.Title) -> some View {
        if isAcross {
            let size = poster(min(width * 0.36, room.height * 0.4))
            HStack(spacing: 40) {
                YearPoster(title: title, size: size).rises(0, isThere)
                VStack(alignment: .leading, spacing: 16 * part) { words(of: title, width: width - size.width - 40) }
            }
        } else {
            YearPoster(title: title, size: poster(min(width * 0.6, room.height * 0.33))).rises(0, isThere)
            words(of: title, width: width)
        }
    }

    @ViewBuilder private func words(of title: Year.Title, width: Double) -> some View {
        quiet(tr("Your most stars")).rises(1, isThere)
        BigTitle(text: title.title.name, size: 42 * part, width: width).rises(2, isThere)
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(LetterboxdFilm.stars(title.rating ?? 0)).lettering(26, .bold)
            quiet(tr("On Letterboxd"))
        }
        .rises(3, isThere)
    }

    @ViewBuilder private var wall: some View {
        let titles = Array(year.titles.prefix(YearWall.most))
        VStack(alignment: .leading, spacing: 4) {
            BigTitle(text: YearWords.name(year.number), size: 42 * part, width: width)
            Text(YearWords.count(year)).lettering(17, .bold)
            if let diary = YearWords.diary(year) { Text(diary).lettering(14).foregroundStyle(theme.muted) }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(YearWords.sentence(.wall, year))
        .rises(0, isThere)
        GeometryReader { space in
            let grid = YearWall(count: titles.count, in: CGSize(width: width, height: max(60, space.size.height - 66)))
            VStack(alignment: .leading, spacing: 16) {
                VStack(alignment: .leading, spacing: YearWall.gap) {
                    ForEach(Array(stride(from: 0, to: titles.count, by: grid.columns)), id: \.self) { start in
                        HStack(spacing: YearWall.gap) {
                            ForEach(titles[start..<min(start + grid.columns, titles.count)]) { YearPoster(title: $0, size: grid.poster) }
                        }
                        .opacity(isThere ? 1 : 0)
                        .offset(y: isThere || reducesMotion ? 0 : 12)
                        .animation(.easeOut(duration: 0.2).delay(min(0.24, 0.04 * Double(start / grid.columns))), value: isThere)
                    }
                }
                .accessibilityHidden(true)
                YearShareButton(year: year, picture: YearShare(year: year, theme: theme, poster: grid.poster, scale: scale))
            }
        }
    }
}

private struct YearShareButton: View {
    let year: Year
    let picture: YearShare
    @Environment(\.measures) private var measures

    var body: some View {
        ShareLink(item: picture, preview: SharePreview(YearWords.name(year.number))) { Caption(tr("Share"), .send) }
            .buttonStyle(.theme(.heroMain, height: 50, padding: 26, isPill: measures.hasTopBar))
    }
}
