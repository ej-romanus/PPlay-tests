import Foundation
import Testing
@testable import PPlay

/// The stack of titles of "What shall I watch?".
struct DeckTests {
    private func poster(_ id: String, picture: Bool = true, shape: PosterShape = .poster) -> Poster {
        Poster(id: id, type: "movie", name: "Film \(id)", poster: picture ? URL(string: "https://films.example/\(id).jpg") : nil, shape: shape)
    }

    private func list(_ name: String, _ count: Int) -> [Poster] { (0..<count).map { poster("\(name)\($0)") } }

    @Test func theLastOneComesBack() {
        var deck = Deck(list("a", 5))
        #expect(deck.table.map(\.id) == ["a0", "a1", "a2"])
        deck.take(to: .left, isNew: false)
        deck.take(to: .right, isNew: true)
        #expect(deck.front?.id == "a2" && deck.gone.map(\.side) == [.left, .right])
        #expect(deck.undo() == Deck.Gone(title: poster("a1"), side: .right, isNew: true))
        #expect(deck.front?.id == "a1")
        #expect(deck.undo()?.title.id == "a0" && deck.undo() == nil)
        #expect(deck.left.map(\.id) == ["a0", "a1", "a2", "a3", "a4"])
    }

    @Test func anEmptyOneGivesNothing() {
        var deck = Deck()
        #expect(deck.front == nil && deck.take(to: .left, isNew: false) == nil && deck.gone.isEmpty)
    }

    @Test func mixesOneOfEachListInTurn() {
        var dice = Dice("a")
        let mixed = Deck.mixed([list("a", 30), list("b", 30), list("c", 2)], leaves: { _ in false }, &dice)
        #expect(mixed.count == Deck.size && Set(mixed.map(\.id)).count == Deck.size)
        #expect(mixed.prefix(6).map { String($0.id.prefix(1)) } == ["a", "b", "c", "a", "b", "c"])
        #expect(mixed.filter { $0.id.hasPrefix("a") }.count == 9)
        var other = Dice("b")
        #expect(Deck.mixed([list("a", 30)], leaves: { _ in false }, &other) != Deck.mixed([list("a", 30)], leaves: { _ in false }, &dice))
    }

    @Test func leavesOutWhatHasNoPosterOrWasSeen() {
        var dice = Dice("a")
        let titles = [poster("1"), poster("2", picture: false), poster("3", shape: .landscape), poster("4"), poster("1")]
        #expect(Deck.mixed([titles, [poster("1"), poster("5")]], leaves: { $0.id == "4" }, &dice).map(\.id).sorted() == ["1", "5"])
        #expect(Deck.mixed([], leaves: { _ in false }, &dice).isEmpty)
    }
}

/// What a finger does to the card in front.
struct DeckSwipeTests {
    @Test func turnsABitAndNoFurther() {
        #expect(DeckSwipe.turn(100) == 5 && DeckSwipe.turn(-1000) == -10)
        #expect(DeckSwipe.word(30) == 0 && DeckSwipe.word(-70) == 0.5 && DeckSwipe.word(300) == 1)
    }

    @Test func aFlickCountsAsMuchAsALongWay() {
        func end(_ x: Double, _ y: Double, speed: CGSize = .zero) -> DeckSwipe.End { DeckSwipe.end(CGSize(width: x, height: y), speed: speed, width: 340) }
        #expect(end(100, 0) == .back && end(150, 10) == .away(.right) && end(-150, 10) == .away(.left))
        #expect(end(40, 0, speed: CGSize(width: 800, height: 0)) == .away(.right))
        // Thrown back at the last moment.
        #expect(end(150, 0, speed: CGSize(width: -500, height: 0)) == .back)
        #expect(end(10, -140) == .open && end(10, 200) == .back)
    }

    @Test func fliesOutOfAnyWindow() {
        for (card, window) in [(342.0, 390.0), (420, 1376), (149, 844)] {
            #expect(DeckSwipe.exit(.right, card: card, window: window).width - card / 2 >= window / 2)
            #expect(DeckSwipe.exit(.left, card: card, window: window).width < 0)
        }
    }
}

/// The card and its buttons have room in every window.
struct DeckPlaceTests {
    @Test(arguments: [(320.0, 568.0, 20.0, 0.0), (390, 844, 47, 34), (440, 956, 62, 34), (844, 390, 0, 21), (1210, 834, 24, 20), (834, 1210, 24, 20), (1376, 1032, 24, 20)])
    func fits(_ width: Double, _ height: Double, _ top: Double, _ bottom: Double) {
        let measures = Measures(window: CGSize(width: width, height: height), safe: .init(top: top, leading: 0, bottom: bottom, trailing: 0))
        let place = DeckPlace(measures), buttons = place.isLow ? 0 : DeckPlace.buttons
        #expect(place.card.width <= 420 && place.card.width <= width - 40 && place.card.height >= 200)
        #expect(measures.top + DeckPlace.head + place.card.height + DeckPlace.behind + buttons <= measures.pageHeight - (measures.hasTopBar ? 0 : Measures.bar))
        #expect(place.isLow == (width == 844))
    }
}
