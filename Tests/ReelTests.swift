import Foundation
import Testing
@testable import PPlay

/// What "Pick for me" picks, and what runs past.
struct ReelTests {
    private func title(_ id: Int, watched: Bool = false) -> KeptTitle {
        KeptTitle(id: "\(id)", type: "movie", name: "Film \(id)", shape: .poster, progress: 0, watched: watched, newEpisodes: 0)
    }

    @Test func picksOnlyWhatIsNotWatchedAndNeverTheSameTwice() {
        var dice = Dice("a")
        let reel = Reel([title(1), title(2, watched: true), title(3)])
        #expect(reel.titles.map(\.id) == ["1", "3"])
        var last: String?
        for _ in 0..<30 {
            let next = reel.winner(after: last, &dice)?.id
            #expect(next != nil && next != "2" && next != last)
            last = next
        }
        // The only one there is comes again.
        #expect(Reel([title(1)]).winner(after: "1", &dice)?.id == "1")
        #expect(Reel([]).winner(after: nil, &dice) == nil)
    }

    @Test func stopsOnTheWinner() {
        var dice = Dice("b")
        let titles = (1...20).map { title($0) }
        let column = Reel.column(to: titles[4], from: titles, ready: ["1", "2", "3"], &dice)
        #expect(column.count == Reel.length && column[Reel.place(in: column)].id == "5")
        #expect(column.filter { $0.id == "5" }.count == 1)
        // Those whose pictures are there stand where it is slow.
        #expect(Set([column[0], column[2], column[3]].map(\.id)) == ["1", "2", "3"])
    }

    @Test func aSmallLibraryComesRoundAgain() {
        var dice = Dice("c")
        let column = Reel.column(to: title(1), from: [title(1), title(2), title(3)], ready: [], &dice)
        #expect(column.count == Reel.length && zip(column, column.dropFirst()).allSatisfy { $0.id != $1.id })
        let alone = Reel.column(to: title(1), from: [title(1)], ready: [], &dice)
        #expect(alone.count == 1 && Reel.place(in: alone) == 0)
    }
}
