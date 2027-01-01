import Foundation
import Testing
@testable import PPlay

/// What "Pick for me" picks, and what runs past.
struct ReelTests {
    private func title(_ id: Int, watched: Bool = false, begun: Bool = false) -> KeptTitle {
        KeptTitle(id: "\(id)", type: "movie", name: "Film \(id)", shape: .poster, progress: 0, watched: watched, newEpisodes: 0, begun: begun)
    }

    @Test func picksOnlyWhatIsNotBegunAndNeverTheSameTwice() {
        var dice = Dice("a")
        let reel = Reel([title(1), title(2, watched: true), title(3), title(4, begun: true)])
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
        // What has no picture never goes past.
        #expect(Set(column.map(\.id)) == ["1", "2", "3", "5"])
        // Those whose pictures are there stand where it is slow.
        #expect(Set([column[0], column[2], column[3]].map(\.id)) == ["1", "2", "3"])
    }

    @Test func aSmallLibraryComesRoundAgain() {
        var dice = Dice("c")
        let titles = [title(1), title(2), title(3)], column = Reel.column(to: title(1), from: titles, ready: ["2", "3"], &dice)
        #expect(column.count == Reel.length && zip(column, column.dropFirst()).allSatisfy { $0.id != $1.id })
        // Hardly any pictures, no run.
        for ready in [[], ["2"]] as [Set<String>] {
            let alone = Reel.column(to: title(1), from: titles, ready: ready, &dice)
            #expect(alone.map(\.id) == ["1"] && Reel.place(in: alone) == 0)
        }
    }

    @Test func theNextRunBeginsWithTheOneInTheWindow() {
        var dice = Dice("d")
        for _ in 0..<10 {
            let column = Reel.column(to: title(1), from: [title(1), title(2), title(3)], ready: ["1", "2", "3"], after: title(3), &dice)
            #expect(column.last?.id == "3" && column[Reel.place(in: column)].id == "1")
            #expect(zip(column, column.dropFirst()).allSatisfy { $0.id != $1.id })
        }
    }
}
