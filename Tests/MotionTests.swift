import SwiftUI
import Testing
@testable import PPlay

/// What the movements go by, apart from the views.
struct MotionTests {
    @Test func aCardGoesDeeperThanAButton() {
        #expect(Press.depth(isCard: true) < Press.depth(isCard: false))
        #expect(Press.depth(isCard: false) < 1 && Press.depth(isCard: true) >= 0.9)
        #expect(Press.motion(isPressed: true) != Press.motion(isPressed: false))
    }
}

/// The way of a poster into the library.
struct FlightArcTests {
    private let poster = CGRect(x: 40, y: 300, width: 116, height: 174)

    @Test func goesFromThePosterToTheIcon() {
        let arc = FlightArc(from: poster, to: CGRect(x: 330, y: 790, width: 54, height: 28))
        #expect(arc.middle(at: 0) == CGPoint(x: 98, y: 387))
        #expect(abs(arc.middle(at: 1).x - 357) < 0.001 && abs(arc.middle(at: 1).y - 804) < 0.001)
        #expect(arc.scale(at: 0) == 1 && arc.scale(at: 1) * 174 < 30)
        #expect(arc.opacity(at: 0.5) == 1 && arc.opacity(at: 1) < 0.5)
    }

    /// It bends, but it never leaves the window on its way.
    @Test func bendsAndStaysInTheWindow() {
        let window = CGRect(x: 0, y: 0, width: 390, height: 844)
        for end in [CGRect(x: 330, y: 790, width: 54, height: 28), CGRect(x: 300, y: 30, width: 70, height: 40)] {
            let arc = FlightArc(from: poster, to: end), way = stride(from: 0.0, through: 1, by: 0.05).map(arc.middle)
            #expect(way.allSatisfy { window.contains($0) })
            let half = arc.middle(at: 0.5), straight = (arc.from.y + arc.to.y) / 2
            #expect(half.y < straight - 20)
        }
    }

    @Test func startsInTheMiddleOfWhatIsSeen() {
        let window = CGRect(x: 0, y: 0, width: 390, height: 844), size = CGSize(width: 116, height: 174)
        let small = FlightArc.start(in: poster, poster: size, window: window)
        #expect(small == poster)
        // A large card, of which half is above the window.
        let large = FlightArc.start(in: CGRect(x: 20, y: -300, width: 350, height: 600), poster: size, window: window)
        #expect(large.size == size && large.midX == 195 && large.midY == 150)
        // A low one.
        #expect(FlightArc.start(in: CGRect(x: 0, y: 0, width: 212, height: 87), poster: size, window: window).width == 58)
    }
}

/// The note about the library, and what takes it back.
struct KeptNoteTests {
    private let film = Listed(type: "movie", id: "tt1", name: "One"), other = Listed(type: "series", id: "tt2", name: "Two")

    @Test func undoDoesTheOppositeOnce() {
        var note = KeptNote()
        note.say([film], .kept)
        #expect(note.undo() == .removeManyFromLibrary(ids: ["tt1"]))
        #expect(note.now == nil && note.undo() == nil)
        note.say([film, other], .removed)
        #expect(note.undo() == .keepTitles(titles: [film, other]))
        // Nothing was forgotten yet, so there is nothing to send.
        for what in [KeptNote.What.forgotten, .unlisted] {
            note.say([film], what)
            #expect(note.now?.canUndo == true)
            #expect(note.undo() == nil && note.now == nil)
        }
    }

    /// What isn't about the library is taken back by whoever did it.
    @Test func onlyTheLibraryIsTheCores() {
        for what in KeptNote.What.allCases where ![.kept, .removed].contains(what) {
            var note = KeptNote()
            note.say([film], what, canUndo: what != .watched)
            #expect(note.now?.canUndo == (what != .watched))
            #expect(note.undo() == nil && note.now == nil)
        }
    }

    @Test func eachSaysSomethingOfItsOwn() {
        let words = KeptNote.What.allCases.map { $0.words() }
        #expect(Set(words).count == words.count && !words.contains(""))
        #expect(KeptNote.What.removed.words(12) == "Removed 12 titles")
        #expect(KeptNote.What.watched.words(3) == "Marked 3 films as watched")
    }

    @Test func onlyTheLastOneCounts() {
        var note = KeptNote()
        let first = note.say([film], .kept), second = note.say([other], .removed)
        // The time of the first one is over while the second is there.
        note.end(first)
        #expect(note.now?.titles == [other] && note.now?.what == .removed)
        note.end(second)
        #expect(note.now == nil)
    }
}

/// Where the line of what someone is watching starts to move.
struct LinesSeenTests {
    @Test func startsWhereItWasLastSeen() {
        var lines = LinesSeen()
        #expect(lines.start(of: "home/tt1/tt1", now: 0.4) == 0.4)
        lines.saw("home/tt1/tt1", at: 0.4)
        #expect(lines.start(of: "home/tt1/tt1", now: 0.7) == 0.4)
        // The title's page has its own, and so has another episode.
        #expect(lines.start(of: "page/tt1/tt1", now: 0.7) == 0.7)
        lines.saw("home/tt1/tt1", at: 0.7)
        #expect(lines.start(of: "home/tt1/tt1", now: 0.2) == 0.7)
    }
}

struct OpeningTests {
    /// Laying the page out holds everything up, so nothing may still be on its way then.
    @Test func theSheetIsThereBeforeThePage() { #expect(Openings.growth < Openings.covered) }

    @Test func theSheetIsRoundOnItsWay() {
        let corners = SheetCorners(small: 8, middle: 28, end: 0)
        #expect(corners.radius(at: 0) == 8 && corners.radius(at: 1) == 0)
        #expect(corners.radius(at: 0.125) == 18 && corners.radius(at: 0.25) == 28 && corners.radius(at: 0.94) == 28)
        #expect(abs(corners.radius(at: 0.97) - 14) < 0.001)
        // A spring goes a little too far.
        #expect(corners.radius(at: -0.02) == 8 && corners.radius(at: 1.02) == 0)
    }

    /// The store is asked for it at the tap, so it has to be what the page asks for later.
    @MainActor @Test func theArtworkIsCutAsThePageCutsIt() {
        let phone = Measures(window: CGSize(width: 390, height: 844)), pad = Measures(window: CGSize(width: 1376, height: 1032))
        let art = phone.titleCut(Theme(.cinema), scale: 3), wide = pad.titleCut(Theme(.cinema), scale: 2), card = pad.titleCut(Theme(.daylight), scale: 2)
        #expect(art.size == CGSize(width: 390, height: phone.titleHero) && art.corner == 0 && !art.melts)
        #expect(wide.size == CGSize(width: pad.column, height: pad.titleSpread ?? 0) && wide.melts)
        #expect(card.size == CGSize(width: pad.column, height: pad.titleHero) && card.corner > 0 && !card.melts)
    }
}

@MainActor
struct CardPlaceTests {
    @Test func anEmptyCopyDoesntHideThePlace() {
        let place = CardPlace(), bar = UUID(), empty = UUID()
        #expect(place.area == nil)
        place.add(bar) { CGRect(x: 728, y: 48, width: 56, height: 22) }
        place.add(empty) { .zero }
        #expect(place.area?.minX == 728)
        place.remove(bar)
        #expect(place.area == nil)
    }

    @Test func theNewestPlaceCounts() {
        let place = CardPlace(), old = UUID(), new = UUID()
        place.add(old) { CGRect(x: 1, y: 1, width: 24, height: 24) }
        place.add(new) { CGRect(x: 2, y: 2, width: 24, height: 24) }
        #expect(place.area?.minX == 2)
        place.remove(new)
        #expect(place.area?.minX == 1)
    }
}

/// Pulling a title's page down to close it.
struct PullTests {
    private let page = CGRect(x: 0, y: 0, width: 390, height: 844)

    @Test func beginsOnlyAtTheTopAndStraightDown() {
        let down = CGPoint(x: 40, y: 300)
        #expect(Pull.begins(above: 0, speed: down, still: nil))
        #expect(!Pull.begins(above: 200, speed: down, still: nil))
        #expect(!Pull.begins(above: 0, speed: CGPoint(x: 0, y: -300), still: nil))
        // Back with a swipe, or along a row.
        #expect(!Pull.begins(above: 0, speed: CGPoint(x: 300, y: 300), still: nil))
        #expect(!Pull.begins(above: 0, speed: CGPoint(x: -300, y: 20), still: nil))
    }

    /// One flick more than it took to get to the top.
    @Test func scrollingInHasteDoesNotClose() {
        let flick = CGPoint(x: 0, y: 3000)
        #expect(!Pull.begins(above: 0, speed: flick, still: .milliseconds(200)))
        #expect(Pull.begins(above: 0, speed: flick, still: .seconds(1)))
    }

    @Test func closesPastThePointOrWithAFlick() {
        #expect(!Pull.closes(distance: Pull.far - 1, speed: 0))
        #expect(Pull.closes(distance: Pull.far, speed: 0))
        #expect(Pull.closes(distance: 50, speed: 1500))
        #expect(!Pull.closes(distance: 10, speed: 1500))
        // Back up at the last moment.
        #expect(!Pull.closes(distance: 200, speed: -600))
        #expect(!Pull(distance: Pull.far - 1).isFar && Pull(distance: Pull.far).isFar)
    }

    @Test func thePageFollowsTheFinger() {
        let finger = CGPoint(x: 100, y: 300)
        #expect(Pull().area(of: page, finger: finger) == page && Pull().corner == 0)
        for distance in [20.0, 110, 300, 900] {
            let pull = Pull(distance: distance), area = pull.area(of: page, finger: finger)
            // What was under the finger still is.
            let x: Double = area.minX, y: Double = area.minY
            #expect(abs(x + 100 * pull.scale - 100) < 0.001)
            #expect(abs(y + 300 * pull.scale - 300 - distance) < 0.001)
            #expect(pull.dim < Pull().dim && pull.dim > 0.1)
            #expect(pull.scale < 1 && pull.scale > 0.8 && pull.corner > 0 && pull.corner <= 36)
        }
    }

    @Test func thingsOnThePageMoveWithIt() {
        let pulled = PulledPage(page: page, area: CGRect(x: 39, y: 200, width: 312, height: 675.2), corner: 36, picture: AnyView(Color.red))
        let art = pulled.place(of: CGRect(x: 0, y: 0, width: 390, height: 520))
        #expect(abs(art.minX - 39) < 0.001 && abs(art.minY - 200) < 0.001 && abs(art.width - 312) < 0.001 && abs(art.height - 416) < 0.001)
    }
}

/// Which side another season comes from.
struct SeasonChangeTests {
    @Test func laterOnesComeFromTheRight() {
        let seasons = [1, 2, 10, 0, nil].map { Season(number: $0, episodes: []) }
        #expect(SeasonChange.goesOn(from: 1, to: 2, in: seasons) && SeasonChange.goesOn(from: 2, to: 10, in: seasons))
        #expect(!SeasonChange.goesOn(from: 10, to: 1, in: seasons))
        // The specials stand after the others.
        #expect(SeasonChange.goesOn(from: 10, to: 0, in: seasons) && !SeasonChange.goesOn(from: 0, to: 1, in: seasons))
        #expect(SeasonChange.goesOn(from: 0, to: nil, in: seasons))
    }
}

/// The large cards on Home that a finger turns to.
struct HomeTurnTests {
    @Test func staysAtTheEnds() {
        var turn = HomeTurn(names: [HomeTurn.first, "1", "2"])
        #expect(turn.place == 0 && turn.next(1) == "1" && turn.next(-1) == HomeTurn.first)
        turn.current = "2"
        #expect(turn.place == 2 && turn.next(1) == "2" && turn.next(-1) == "1")
        // One that went.
        turn.names = [HomeTurn.first, "1"]
        #expect(turn.place == 0)
        #expect(HomeTurn(names: []).next(1) == HomeTurn.first)
    }
}
