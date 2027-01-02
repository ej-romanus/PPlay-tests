import Foundation

/// The titles of "What shall I watch?", which one goes through one at a time. Apart from the views, so that it can be tested.
struct Deck: Equatable {
    enum Side: Equatable {
        /// Not tonight. It is gone from here, and from nowhere else.
        case left
        /// Into the library.
        case right
    }

    struct Gone: Equatable {
        var title: Poster
        var side: Side
        /// It wasn't in the library before.
        var isNew: Bool
    }

    static let size = 20
    /// So many are on the table: the one in front and those that look out behind it.
    static let shown = 3

    private(set) var left: [Poster]
    private(set) var gone: [Gone] = []

    init(_ titles: [Poster] = []) { left = titles }

    var front: Poster? { left.first }
    var table: ArraySlice<Poster> { left.prefix(Self.shown) }

    @discardableResult mutating func take(to side: Side, isNew: Bool) -> Gone? {
        guard !left.isEmpty else { return nil }
        let taken = Gone(title: left.removeFirst(), side: side, isNew: isNew)
        gone.append(taken)
        return taken
    }

    /// Brings the last one back.
    mutating func undo() -> Gone? {
        guard let last = gone.popLast() else { return nil }
        left.insert(last.title, at: 0)
        return last
    }

    /// One of each list in turn, and of each list in another order every time.
    /// - Parameter leaves: what isn't to come, such as what the viewer has watched.
    static func mixed(_ lists: [[Poster]], leaves: (Poster) -> Bool, _ dice: inout some RandomNumberGenerator) -> [Poster] {
        var used: Set<String> = [], mixed: [Poster] = []
        var lists = lists.map { list in ArraySlice(list.filter { $0.poster != nil && $0.shape == .poster && !leaves($0) }.shuffled(using: &dice)) }
        while mixed.count < size, lists.contains(where: { !$0.isEmpty }) {
            for place in lists.indices where mixed.count < size {
                // One that another list had already doesn't cost this one its turn.
                while let title = lists[place].popFirst() {
                    guard used.insert(title.id).inserted else { continue }
                    mixed.append(title)
                    break
                }
            }
        }
        return mixed
    }
}

/// What a finger does to the card in front.
enum DeckSwipe {
    enum End: Equatable { case back, open, away(Deck.Side) }

    /// In degrees. As if it was held below its middle.
    static func turn(_ across: Double) -> Double { min(10, max(-10, across / 20)) }

    /// How much one sees of the word that says what letting go will do.
    static func word(_ across: Double) -> Double { min(1, max(0, (abs(across) - 40) / 60)) }

    /// By where the card would come to rest, so a flick counts as much as a long way.
    static func end(_ moved: CGSize, speed: CGSize, width: Double) -> End {
        let across = moved.width + speed.width * 0.2, down = moved.height + speed.height * 0.2
        if abs(across) >= abs(down) { return abs(across) > width * 0.4 ? .away(across > 0 ? .right : .left) : .back }
        return down < -width * 0.35 ? .open : .back
    }

    /// Where it goes: out of the window, on a line with the finger's last movement.
    static func exit(_ side: Deck.Side, card: Double, window: Double, from moved: CGSize = .zero, speed: CGSize = .zero) -> CGSize {
        let far = max(card * 1.3, window / 2 + card * 0.7)
        return CGSize(width: side == .right ? far : -far, height: moved.height + min(200, max(-200, speed.height * 0.2)))
    }
}

/// How large the card is, and what stands around it.
struct DeckPlace: Equatable {
    var card: CGSize
    /// A phone on its side has no room for words on the card, nor for buttons below it.
    var isLow: Bool

    static let head = 52.0, buttons = 96.0
    /// How far the last card looks out below the first.
    static let behind = 28.0

    init(_ measures: Measures) {
        isLow = !measures.hasTopBar && measures.hasWideHero
        let bottom = measures.hasTopBar ? 24 : Measures.bar + measures.barBelow + 8
        let room = measures.pageHeight - measures.top - Self.head - Self.behind - 12 - bottom - (isLow ? 0 : Self.buttons)
        let height = max(120, min(room, 640 * measures.growth))
        // A narrow card is still a poster, and a wide one leaves room for the turning.
        let width = min(420 * measures.growth, isLow ? 300 : measures.page - 48, height / (isLow ? 1.5 : 1.35))
        card = CGSize(width: width.rounded(), height: min(height, width * 1.5).rounded())
    }
}
