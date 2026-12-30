import SwiftUI

/// Which of the large cards one is at. The first one has a name of its own, because its title can become another one.
struct HomeTurn: Equatable {
    static let first = "first"
    /// Someone who comes back after this long starts with the first one again.
    static let long = Duration.seconds(600)

    /// The names of all of them, in order.
    var names: [String]
    /// `nil` before anyone turned.
    var current: String?

    /// The place of the current one. One that is gone counts as the first.
    var place: Int { current.flatMap(names.firstIndex) ?? 0 }

    /// The one so many further. It stays where there are no more.
    func next(_ steps: Int) -> String { names.isEmpty ? Self.first : names[min(names.count - 1, max(0, place + steps))] }
}

/// The large card at the top of Home, and a few more beside it for a finger to turn to. It never turns by itself.
///
/// Home opens with the first one alone, exactly as if there were no others. They come once the app has time.
struct HomeTurns: View {
    let featured: HomeFeatured
    let others: [HomeFeatured]
    let canPlay: Bool
    let height: Double
    let isOnScreen: Bool
    /// How much room the words of the highest one take.
    @Binding var words: Double
    /// The one it came to rest at, for the page's colour. `nil` for the first.
    @Binding var turned: TitleRef?

    @State private var isReady = false
    @State private var current: String?
    /// So many were in sight or are the next ones. The rest is only made when someone gets near it.
    @State private var made = 2
    @State private var heights: [String: Double] = [:]
    @State private var left: ContinuousClock.Instant?
    @Environment(\.measures) private var measures
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private struct Card: Identifiable {
        var id: String
        var featured: HomeFeatured
    }

    private var turn: HomeTurn { HomeTurn(names: [HomeTurn.first] + others.map(\.title.id), current: current) }

    var body: some View {
        let turns = isReady && !others.isEmpty
        // The first card is the same view before and after the others come, so a press on it in that moment isn't lost.
        row(turns)
        .leans(isOnScreen)
        .stepsBack()
        .overlay(alignment: .bottom) { if turns { TurnDots(turn: turn, go: go).offset(y: TurnDots.height) } }
        .task {
            // Everything that belongs to opening the app comes first.
            do { try await Task.sleep(for: .milliseconds(900)) } catch { return }
            await Openings.quiet()
            if !Task.isCancelled { isReady = true }
        }
        .task(id: turn.place) {
            made = max(made, turn.place + 2)
            // A finger that turns on doesn't stop here, and so the page takes only the colour of the last one.
            do { try await Task.sleep(for: .milliseconds(350)) } catch { return }
            settle()
        }
        .onChange(of: turn.names) { _, names in
            // The one that is shown can go, such as when it was begun.
            if let current, !names.contains(current) { self.current = HomeTurn.first }
            heights = heights.filter { names.contains($0.key) }
            settle()
        }
        #if DEBUG
        .onChange(of: turn.names, initial: true) { if isOnScreen { Showcase.turn = go } }
        #endif
        .onChange(of: scene) { _, scene in
            if scene == .background { left = .now }
            guard scene == .active, let left else { return }
            self.left = nil
            if left.duration(to: .now) > HomeTurn.long { current = HomeTurn.first }
        }
    }

    private func row(_ turns: Bool) -> some View {
        let cards = [Card(id: HomeTurn.first, featured: featured)] + (turns ? others.map { Card(id: $0.title.id, featured: $0) } : []), place = turn.place
        return ScrollView(.horizontal) {
            HStack(spacing: 0) {
                ForEach(Array(cards.enumerated()), id: \.element.id) { index, card in
                    Group { if index < made { hero(card, turns: turns) } else { Color.clear } }
                        .frame(width: measures.page, height: height)
                        .accessibilityHidden(index != place)
                }
            }
            .scrollTargetLayout()
        }
        .scrollDisabled(!turns)
        .scrollTargetBehavior(.paging)
        .scrollPosition(id: $current)
        .scrollIndicators(.hidden)
        .frame(width: measures.page, height: height)
        // The colour of a card's page comes with its poster, which isn't what it shows.
        .task(id: [made, cards.count]) { for card in cards.prefix(made).dropFirst() { if let poster = card.featured.title.poster { _ = await Pictures.shared.tint(of: poster) } } }
    }

    private func hero(_ card: Card, turns: Bool = false) -> some View {
        HomeHero(featured: card.featured, canPlay: canPlay, height: height, turns: turns, words: Binding { heights[card.id] ?? 0 } set: { tall in
            heights[card.id] = tall
            // Never lower while one turns, or the rows below would move.
            words = heights.values.max() ?? tall
        })
    }

    private func settle() {
        let place = turn.place, now = place > 0 && place <= others.count ? others[place - 1].title : nil
        guard now != turned else { return }
        withAnimation(.easeOut(duration: 0.3)) { turned = now }
    }

    private func go(_ steps: Int) {
        withAnimation(reducesMotion ? nil : .easeInOut(duration: 0.35)) { current = turn.next(steps) }
    }
}

/// Below the card, in the room that is there anyway: how many there are, and which one this is.
private struct TurnDots: View {
    static let height = 22.0

    let turn: HomeTurn
    let go: (Int) -> Void
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        let place = turn.place
        HStack(spacing: 6) {
            if Device.isClicked { arrow(.back, -1).opacity(place > 0 ? 1 : 0.3) }
            ForEach(Array(turn.names.indices), id: \.self) { index in
                Capsule().fill(theme.text.opacity(index == place ? 0.9 : 0.3)).frame(width: index == place ? 16 : 6, height: 6)
            }
            if Device.isClicked { arrow(.right, 1).opacity(place < turn.names.count - 1 ? 1 : 0.3) }
        }
        .animation(reducesMotion ? nil : .easeOut(duration: 0.2), value: place)
        .frame(height: Self.height)
        .transition(.opacity)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Titles at the top")
        .accessibilityValue(tr("\(String(place + 1)) of \(String(turn.names.count))"))
        .accessibilityAdjustableAction { go($0 == .increment ? 1 : -1) }
    }

    /// Many mice can't scroll sideways.
    private func arrow(_ icon: Icon, _ way: Int) -> some View {
        Button { go(way) } label: { IconView(icon, size: 16).foregroundStyle(theme.muted).frame(width: 30, height: Self.height).contentShape(Rectangle()) }
            .buttonStyle(.press)
    }
}

extension View {
    /// While a row of cards turns, the words on a card move a little further than the card, so that its picture seems to lie behind them.
    /// They only go past the card's edge on the side that is out of sight.
    /// - Parameters:
    ///   - isWanted: off for a card that is alone.
    ///   - start: where these words begin at rest, and `width` how far it is to the next card.
    func goesAhead(_ isWanted: Bool, from start: Double, of width: Double) -> some View { modifier(GoesAhead(isWanted: isWanted, start: start, width: width)) }
}

private struct GoesAhead: ViewModifier {
    let isWanted: Bool
    let start, width: Double
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    func body(content: Content) -> some View {
        let isOn = isWanted && !reducesMotion
        content.visualEffect { [isOn, start, width] words, area in
            let part = isOn ? (area.frame(in: .scrollView(axis: .horizontal)).minX - start) / max(1, width) : 0
            return words.offset(x: 24 * min(1, max(-1, part)))
        }
    }
}
