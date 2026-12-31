import Accessibility
import SwiftUI

/// "What shall I watch?": one title at a time as a large card that one swipes away, keeps or opens. Nothing here moves by itself.
struct DeckPage: View {
    let isOnScreen: Bool

    /// The card that flies out while the next one can be moved already.
    private struct Flying: Identifiable, Equatable {
        var title: Poster
        var side: Deck.Side
        /// What its word said when it was let go.
        var wasKept = false
        var id: String { title.id }
    }

    @State private var deck = Deck()
    /// All that were on this page, so that more of them are new ones.
    @State private var had: Set<String> = []
    @State private var flying: [Flying] = []
    /// Came back, and from which side.
    @State private var back: Flying?
    /// More about the titles. The core forgets what it isn't asked for any more.
    @State private var known: [String: About] = [:]
    /// Asked about a second time, after the first failed.
    @State private var retried: Set<String> = []
    @State private var tints: [String: Tone] = [:]
    @State private var area = CardPlace()
    @State private var hasLooked = false
    @AccessibilityFocusState private var focus: String?
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(Stage.self) private var stage
    @Environment(Look.self) private var look
    @Environment(\.openTitle) private var openTitle
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        let place = DeckPlace(measures)
        VStack(spacing: 0) {
            head
            if deck.front == nil, flying.isEmpty {
                if hasLooked { nothing.padding(.top, place.isLow ? 0 : 60) }
                Spacer(minLength: 0)
            } else if place.isLow {
                HStack(spacing: 36) { cards(place); buttons.frame(maxWidth: 300) }.frame(maxWidth: .infinity)
                Spacer(minLength: 0)
            } else {
                cards(place)
                buttons.frame(maxWidth: 420).frame(height: DeckPlace.buttons)
                Spacer(minLength: 0)
            }
        }
        .padding(.top, measures.top)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .ignoresSafeArea(edges: measures.hasTopBar ? [] : .vertical)
        .background { ground }
        .background { if isOnScreen, deck.front != nil { keys } }
        .onAppear { if deck.left.isEmpty, deck.gone.isEmpty { deal() } }
        // Home may still have been loading.
        .onChange(of: HomeShelf.shared.rows.filter { !$0.items.isEmpty }.count) { if deck.left.isEmpty, deck.gone.isEmpty { deal() } }
        .onChange(of: core.about, initial: true) { learn() }
        // What is known already came for another page, and wouldn't come again.
        .onChange(of: deck.table.map(\.id), initial: true) { learn(); ask() }
        .onChange(of: isOnScreen, initial: true) { _, isOn in
            SwipesAcross.shared.place = isOn ? area : nil
            if isOn { ask() }
        }
        .task(id: deck.table.map(\.id)) {
            for title in deck.table {
                if let poster = title.poster, tints[title.id] == nil, let tint = await Pictures.shared.tint(of: poster) { tints[title.id] = tint }
            }
        }
        .escapes({ places.goBack() }, isFree: isOnScreen)
        #if DEBUG
        .onAppear { Showcase.deck = { if let side = $0 { take(to: side) } else { undo() } } }
        #endif
    }

    // MARK: What is on it

    private var head: some View {
        HStack(spacing: 4) {
            if !measures.hasTopBar {
                IconButton(tr("Back"), .back, size: 26) { places.goBack() }.padding(.leading, -12).keyboardShortcut("[", modifiers: .command)
            }
            Text("What shall I watch?").titleLettering(26, for: tr("What shall I watch?")).lineLimit(1).minimumScaleFactor(0.6).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 8)
            IconButton(tr("Undo"), .turn, action: undo)
                .opacity(deck.gone.isEmpty ? 0 : 1)
                .disabled(deck.gone.isEmpty)
                .accessibilityHint("Brings the last title back")
                .animation(.easeOut(duration: 0.15), value: deck.gone.isEmpty)
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .frame(height: DeckPlace.head)
        .padding(.horizontal, measures.margin)
    }

    /// Only the one in front moves with a finger. When it goes, the others move up, and their pictures have been there for a while.
    private func cards(_ place: DeckPlace) -> some View {
        let table = Array(deck.table), front = deck.front?.id
        return ZStack {
            ForEach(flying.map(\.title).filter { title in !table.contains { $0.id == title.id } } + table) { title in
                let depth = table.firstIndex { $0.id == title.id } ?? 0, out = title.id == front ? nil : flying.first { $0.id == title.id }
                // One that comes back flies in from outside, and nothing shines through it on its way.
                let fliesIn = back?.id == title.id && !reducesMotion
                DeckCard(title: title, about: known[title.id], isKept: out?.wasKept ?? core.saved.contains(title.id), size: place.card, window: measures.window.width, hasWords: !place.isLow,
                         depth: depth, gone: out?.side, from: back?.id == title.id ? back?.side : nil, canPlay: core.givesSources,
                         swipe: { take(to: $0, byHand: true) }, open: { open(title, $0) }, play: { play(title) })
                    .accessibilityFocused($focus, equals: title.id)
                    .accessibilityHidden(title.id != front)
                    .allowsHitTesting(title.id == front)
                    .zIndex(out == nil ? Double(-depth) : 1)
                    .transition(fliesIn ? .asymmetric(insertion: .identity, removal: .opacity) : .opacity)
            }
        }
        .frame(width: place.card.width, height: place.card.height)
        .padding(.top, 6).padding(.bottom, DeckPlace.behind + 6)
        .background { Color.clear.tellsPlace().environment(\.cardPlace, area) }
    }

    private var buttons: some View {
        let isKept = deck.front.map { core.saved.contains($0.id) } ?? false
        return HStack(alignment: .top, spacing: 0) {
            DeckButton(text: tr("Not tonight"), icon: .close) { take(to: .left) }
            if core.givesSources { DeckButton(text: tr("Play"), icon: .play, isMain: true) { if let front = deck.front { play(front) } } }
            DeckButton(text: isKept ? tr("In your library") : tr("Add to library"), icon: isKept ? .check : .plus) { take(to: .right) }
        }
        .disabled(deck.front == nil)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private var nothing: some View {
        let isOver = !deck.gone.isEmpty, more = isOver && !next(only: 1).isEmpty
        return Notice(icon: .cards, title: isOver ? tr("That was all of them") : tr("Nothing to choose from yet"),
                      text: !isOver ? tr("As soon as Home has a few rows, there are titles here to go through.")
                          : more ? tr("Nothing for tonight? There is more where they came from.") : tr("What you kept waits in your library.")) {
            if more { Button("Show more titles") { deal() }.buttonStyle(.theme(.main, height: 50, fills: true)) }
            Button("Back to Home") { places.leaveDeck() }.buttonStyle(.theme(more ? .quiet : .main, height: 50, fills: true))
        }
        .padding(.horizontal, 24)
    }

    private struct Shown: Equatable {
        var isOnScreen: Bool
        var tint: Tone?
    }

    /// The colour of the card in front, as on a title's page. It never changes while a card is under a finger.
    private var ground: some View {
        let tint = deck.front.flatMap { tints[$0.id] ?? Pictures.shared.knownTint(of: $0.poster) }
        let theme = look.theme(tint: tint)
        return LinearGradient(colors: [theme.glow.color, theme.background.color, theme.background.color], startPoint: .top, endPoint: .bottom)
            .animation(Motion.fade, value: tint)
            .ignoresSafeArea()
            // The bars have it too.
            .onChange(of: Shown(isOnScreen: isOnScreen, tint: tint), initial: true) { _, shown in if shown.isOnScreen { (look.tint, look.isPastGlow) = (shown.tint, false) } }
    }

    /// For a keyboard. The arrows are there only while this page is.
    private var keys: some View {
        ZStack {
            Button("Not tonight") { take(to: .left) }.keyboardShortcut(.leftArrow, modifiers: [])
            Button("Add to library") { take(to: .right) }.keyboardShortcut(.rightArrow, modifiers: [])
            Button("See details") { if let front = deck.front { open(front, nil) } }.keyboardShortcut(.upArrow, modifiers: [])
            Button("Play") { if let front = deck.front { if core.givesSources { play(front) } else { open(front, nil) } } }.keyboardShortcut(.return, modifiers: [])
            Button("Undo", action: undo).keyboardShortcut("z", modifiers: .command)
        }
        .opacity(0)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    // MARK: What happens

    /// - Parameter byHand: a finger moved it, and felt it already.
    private func take(to side: Deck.Side, byHand: Bool = false) {
        guard let title = deck.front else { return }
        let isNew = side == .right && !core.saved.contains(title.id)
        back = nil
        // It may have come back while it still flew.
        flying.removeAll { $0.id == title.id }
        flying.append(Flying(title: title, side: side, wasKept: core.saved.contains(title.id)))
        withAnimation(reducesMotion ? nil : .easeOut(duration: 0.28)) { _ = deck.take(to: side, isNew: isNew) }
        // Without the note that the library has elsewhere, which would lie over the buttons. The way back is at the top.
        if isNew { core.send(.keepTitle(title: Listed(TitleRef(title), shape: title.shape))) }
        if side == .right, !byHand { Feel.done.play() }
        Task {
            try? await Task.sleep(for: .milliseconds(320))
            if deck.front?.id != title.id { flying.removeAll { $0.id == title.id } }
        }
        readNext()
        if deck.left.count < Deck.shown { EndlessRows.of(nil).more(seen: core.seenTitles) }
    }

    private func undo() {
        guard let last = deck.gone.last else { return }
        back = flying.contains { $0.id == last.title.id } ? nil : Flying(title: last.title, side: last.side)
        flying.removeAll { $0.id == last.title.id }
        withAnimation(reducesMotion ? nil : .easeOut(duration: 0.28)) { _ = deck.undo() }
        if last.isNew { core.send(.removeFromLibrary(id: last.title.id)) }
        readNext()
    }

    private func play(_ title: Poster) { stage.play(TitleRef(title), with: core) }

    private func open(_ title: Poster, _ origin: PageOrigin?) { openTitle(TitleRef(title), from: origin) }

    /// VoiceOver goes on with the card that is in front now.
    private func readNext() {
        guard Device.readsScreenAloud, let next = deck.front?.id else { return }
        Task {
            try? await Task.sleep(for: .milliseconds(400))
            focus = next
        }
    }

    // MARK: What it is made of

    private func next(only count: Int = Deck.size) -> [Poster] {
        // A title can have been watched or kept away since the rows were made.
        let seen = core.seenTitles, made = EndlessRows.of(nil).rows
        let likes = made.filter { row in [RowMaker.picks, "like/", "liked/", "loved/", "seen/", "mood/"].contains { row.id.hasPrefix($0) } }.prefix(8).map(\.items)
        // Of what an add-on has only the half that goes best with what they like.
        let taste = TasteKeeper.shared.order
        let rows = HomeShelf.shared.rows.filter { !$0.isFiles }.prefix(4).map { row in
            let sorted = taste.sorted(row.items.map(AlikeTitle.init)), ids = Set(sorted.prefix(max(10, row.items.count / 2)).map(\.title.id))
            return row.items.filter { ids.contains($0.id) }
        }
        var dice = Dice(UUID().uuidString)
        return Array(Deck.mixed([core.toWatch.map(Poster.init)] + likes + rows, leaves: { had.contains($0.id) || seen.contains($0) }, &dice).prefix(count))
    }

    private func deal() {
        let titles = next()
        hasLooked = true
        guard !titles.isEmpty else { return }
        had.formUnion(titles.map(\.id))
        (flying, back) = ([], nil)
        withAnimation(.easeOut(duration: 0.2)) { deck = Deck(titles) }
    }

    private func ask() {
        guard isOnScreen else { return }
        let wanted = deck.table.filter { known[$0.id] == nil }.map { Described(type: $0.type, id: $0.id) }
        if !wanted.isEmpty { HomeShelf.shared.tellMore(about: wanted) }
    }

    private func learn() {
        for title in deck.table {
            if let about = core.about.first(where: { $0.id == title.id && $0.type == title.type && $0.state == .ready }) { known[title.id] = about }
        }
        // A bad connection loses an answer now and then. Without any, Home asks again by itself.
        let failed = Set(deck.table.filter { title in core.about.contains { $0.id == title.id && $0.type == title.type && $0.state == .failed } }.map(\.id))
        guard isOnScreen, !core.isOffline, !failed.isSubset(of: retried) else { return }
        let again = failed.subtracting(retried)
        retried.formUnion(again)
        Task {
            try? await Task.sleep(for: .milliseconds(600))
            HomeShelf.shared.askAgain(about: again)
        }
    }
}

/// A disc with a word below it.
private struct DeckButton: View {
    let text: String
    let icon: Icon
    var isMain = false
    let action: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: action) {
            VStack(spacing: 7) {
                ChangingIcon(icon, size: 24)
                    .foregroundStyle(isMain ? theme.onMain : theme.text)
                    .frame(width: 56, height: 56)
                    .background(isMain ? theme.mainBack : theme.surface, in: .circle)
                    .overlay { if let edge = isMain ? theme.mainEdge : theme.line { Circle().strokeBorder(edge, lineWidth: isMain ? 2 : 1) } }
                Text(text).lettering(13, .semibold).lineLimit(1).minimumScaleFactor(0.7).foregroundStyle(theme.text)
            }
            .frame(maxWidth: .infinity)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
    }
}

/// The large poster on a card. By itself, so that a finger that moves the card doesn't make it anew.
private struct DeckPoster: View {
    let title: TitleRef
    let size: CGSize
    let anchor: UnitPoint
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.displayScale) private var scale

    var body: some View { TitlePicture(title: title, size: size, shape: .card, anchor: anchor, before: before) }

    /// The small one that Home showed, for as long as the large one isn't there.
    private var before: PageOrigin? {
        let small = measures.poster
        guard Pictures.shared.ready(title.poster, Artwork.cut(small, .poster, scale: scale, theme)) != nil else { return nil }
        return PageOrigin(area: CGRect(origin: .zero, size: small), art: AnyView(TitlePicture(title: title, size: small)), corner: theme.posterCorner, poster: title.poster)
    }
}

/// Moves a card, and remembers where it is while it moves by itself, for the finger that catches it.
private struct DeckMove: ViewModifier, Animatable {
    /// Changes with every step, so nothing is drawn again for it.
    final class Now { var moved = CGSize.zero }

    var moved: CGSize
    let now: Now

    var animatableData: CGSize.AnimatableData {
        get { moved.animatableData }
        set { moved.animatableData = newValue }
    }

    func body(content: Content) -> some View {
        now.moved = moved
        return content.offset(moved)
    }
}

/// One of the cards. It has its own movement, so nothing else of the page is worked out again while a finger moves it.
private struct DeckCard: View {
    let title: Poster
    let about: About?
    let isKept: Bool
    let size: CGSize
    /// How wide the window is.
    let window: Double
    let hasWords: Bool
    /// 0 in front.
    let depth: Int
    /// It is on its way out to this side.
    let gone: Deck.Side?
    let canPlay: Bool
    let swipe: (Deck.Side) -> Void
    let open: (PageOrigin?) -> Void
    let play: () -> Void

    @State private var moved: CGSize
    @State private var speed = CGSize.zero
    @State private var shown = DeckMove.Now()
    /// Where the finger that is on it took hold of it. `nil` while there is none.
    @State private var caught: CGSize?
    @State private var place = CardPlace()
    @State private var hasCrossed = false
    @State private var isPale = false
    /// The finger left it by itself.
    @State private var isLetGo = false
    /// It is let go when the system takes the finger away too, such as for a call.
    @GestureState private var isHeld = false
    @Environment(Look.self) private var look
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private static let returns = Animation.spring(duration: 0.35, bounce: 0.15)

    /// - Parameter from: the side that it comes back from.
    init(title: Poster, about: About?, isKept: Bool, size: CGSize, window: Double, hasWords: Bool, depth: Int, gone: Deck.Side?, from: Deck.Side?, canPlay: Bool,
         swipe: @escaping (Deck.Side) -> Void, open: @escaping (PageOrigin?) -> Void, play: @escaping () -> Void) {
        (self.title, self.about, self.isKept, self.size, self.hasWords, self.depth, self.gone) = (title, about, isKept, size, hasWords, depth, gone)
        (self.window, self.canPlay, self.swipe, self.open, self.play) = (window, canPlay, swipe, open, play)
        _moved = State(initialValue: from.map { DeckSwipe.exit($0, card: size.width, window: window) } ?? .zero)
    }

    var body: some View {
        let glance = TitleGlance(title, about: about), shape = RoundedRectangle(cornerRadius: theme.cardCorner, style: .circular)
        let across = Double(moved.width)
        ZStack(alignment: .bottom) {
            // What is cut off lies under the words.
            DeckPoster(title: TitleRef(title), size: size, anchor: hasWords ? .top : .center).tellsPlace()
            if hasWords {
                shape.inset(by: -0.5).fill(theme.posterFade.gradient)
                words(glance)
            }
            promise(across)
        }
        .frame(width: size.width, height: size.height)
        .overlay { shape.strokeBorder(theme.posterBorder?.tone ?? theme.line, lineWidth: theme.posterBorder?.width ?? 1) }
        // It goes pale as one thing, or the poster's own title would show through the shade.
        .compositingGroup()
        .environment(\.cardPlace, place)
        .contentShape(Rectangle())
        .gesture(drag)
        .rotationEffect(.degrees(reducesMotion ? 0 : DeckSwipe.turn(across)), anchor: .bottom)
        .modifier(DeckMove(moved: reducesMotion ? .zero : moved, now: shown))
        .scaleEffect(1 - 0.05 * Double(depth), anchor: .bottom)
        .offset(y: 14 * Double(depth))
        .opacity(isPale ? 0 : 1)
        .onAppear { if moved != .zero { withAnimation(Self.returns) { moved = .zero } } }
        .onChange(of: gone) { _, gone in
            guard let gone else {
                withAnimation(Self.returns) { (moved, isPale) = (.zero, false) }
                return
            }
            withAnimation(.easeOut(duration: 0.28)) {
                if reducesMotion { isPale = true } else { moved = DeckSwipe.exit(gone, card: size.width, window: window, from: moved, speed: speed) }
            }
        }
        .onChange(of: isHeld) { _, isHeld in
            guard !isHeld else { return }
            caught = nil
            if !isLetGo, gone == nil, moved != .zero { letGo() }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(([title.name] + glance.facts + [glance.story].compactMap { $0 }).joined(separator: ", "))
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { openHere() }
        .accessibilityAction(named: Text(isKept ? tr("In your library") : tr("Add to library"))) { swipe(.right) }
        .accessibilityAction(named: Text("Not tonight")) { swipe(.left) }
        .accessibilityActions { if canPlay { Button("Play", action: play) } }
    }

    /// Each has its room from the start, so nothing moves when more is known.
    private func words(_ glance: TitleGlance) -> some View {
        VStack(spacing: 10) {
            TitleName(name: title.name, logo: glance.about?.logo ?? title.logo, size: 34, width: size.width - 40, isCentred: true)
            ZStack {
                Text(verbatim: " ").lettering(15).hidden()
                if !glance.facts.isEmpty || glance.imdb != nil { Facts(facts: glance.facts, imdb: glance.imdb) }
            }
            Text(glance.story ?? " ").lettering(14, .medium).lineLimit(2, reservesSpace: true).multilineTextAlignment(.center)
        }
        .foregroundStyle(theme.heroText)
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
        .padding(.horizontal, 20).padding(.bottom, 20)
    }

    /// What letting go will do. Each side has its word from the start, so that one never sees the other's on the way.
    private func promise(_ across: Double) -> some View {
        let side: Deck.Side? = gone ?? (across > 0 ? .right : across < 0 ? .left : nil), seen = reducesMotion ? 0 : DeckSwipe.word(across)
        return ZStack {
            word(isKept ? tr("In your library") : tr("Add to library"), theme.onAccent, on: theme.accent).opacity(side == .right ? seen : 0)
            word(tr("Not tonight"), .white, on: .black.opacity(0.8)).opacity(side == .left ? seen : 0)
        }
        .padding(.horizontal, 16).padding(.top, 26)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .allowsHitTesting(false)
    }

    private func word(_ text: String, _ tone: Tone, on ground: Tone) -> some View {
        Text(text)
            .lettering(19, .bold)
            .foregroundStyle(tone)
            .lineLimit(1).minimumScaleFactor(0.7)
            .padding(.horizontal, 18).frame(height: 46)
            .background(ground, in: .capsule)
    }

    // MARK: The finger

    /// It follows from the first point on. What hardly moved was a tap.
    private var drag: some Gesture {
        DragGesture(minimumDistance: 0, coordinateSpace: .global)
            .updating($isHeld) { _, isHeld, _ in isHeld = true }
            .onChanged { drag in
                guard gone == nil else { return }
                if caught == nil {
                    caught = shown.moved
                    Feel.ready()
                }
                let now = reached(by: drag)
                isLetGo = false
                Motion.followed { moved = now }
                guard !hasCrossed, !reducesMotion, case .away = DeckSwipe.end(now, speed: drag.velocity, width: size.width) else { return }
                hasCrossed = true
                Feel.step.play()
            }
            .onEnded { drag in
                guard gone == nil else { return }
                let now = reached(by: drag)
                (hasCrossed, isLetGo, caught) = (false, true, nil)
                if abs(drag.translation.width) < 6, abs(drag.translation.height) < 6 {
                    letGo()
                    return openHere()
                }
                // Without movement the buttons lead.
                guard !reducesMotion else { return moved = .zero }
                switch DeckSwipe.end(now, speed: drag.velocity, width: size.width) {
                case .back: letGo()
                case .open:
                    openHere()
                    letGo()
                case .away(let side):
                    speed = drag.velocity
                    swipe(side)
                }
            }
    }

    /// It may have been on its way back when the finger took it.
    private func reached(by drag: DragGesture.Value) -> CGSize {
        let from = caught ?? .zero
        return CGSize(width: from.width + drag.translation.width, height: from.height + drag.translation.height)
    }

    private func letGo() {
        hasCrossed = false
        withAnimation(Self.returns) { moved = .zero }
    }

    private func openHere() {
        let ref = TitleRef(title)
        open(place.area.map {
            PageOrigin(area: $0, art: AnyView(TitlePicture(title: ref, size: size, shape: .card)), corner: theme.cardCorner, poster: ref.poster,
                       tint: PageOrigin.tint(of: ref.poster, on: look))
        })
    }
}

extension View {
    /// Leads to the stack from the end of Home's first row head, where there is room for a word.
    func leadsToDeck(_ isFirst: Bool) -> some View { overlay(alignment: .topTrailing) { if isFirst { DeckWord() } } }
}

private struct DeckWord: View {
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures

    var body: some View {
        if measures.hasTopBar {
            WordButton(tr("What shall I watch?"), size: 15) { places.openDeck() }
                .padding(.trailing, measures.margin)
                // In line with the row's name, which has less room above it.
                .offset(y: -11)
        }
    }
}
