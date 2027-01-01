import Foundation
import Observation

/// The titles of one list, a page at a time as they are needed. Main thread only.
@MainActor @Observable
final class ListReader {
    enum State: Equatable { case loading, showing, empty, failed(MDBList.Failure) }

    struct Wish: Equatable {
        var path: String
        var kind: TitleList.Kind
        var order = ListOrder.own
    }

    private(set) var state = State.loading
    /// Those of the last wish. They are gone as soon as there is another one.
    private(set) var titles: [ListedTitle] = []
    /// The next ones didn't come.
    private(set) var isStuck = false
    var hasMore: Bool { next != nil }

    private var next: String?
    @ObservationIgnored private var wish: Wish?
    @ObservationIgnored private var isAsking = false
    /// A late answer to an older wish counts no more.
    @ObservationIgnored private var round = 0
    @ObservationIgnored private let base: MDBList
    /// Whole pages can have nothing that can be opened. Not more than so many are gone through at once.
    private static let mostEmpty = 5

    init(base: MDBList = .shared) { self.base = base }

    /// Reads it from its beginning. What is there already stays, unless it isn't what was wished for.
    func open(_ wish: Wish) async {
        if self.wish == wish, state == .showing || state == .empty { return }
        (self.wish, state, titles, next, isStuck) = (wish, .loading, [], nil, false)
        round += 1
        await read(wish, from: nil)
    }

    func more() async {
        guard let wish, state == .showing, let next, !isAsking else { return }
        isStuck = false
        await read(wish, from: next)
    }

    private func read(_ wish: Wish, from cursor: String?) async {
        let round = round
        var cursor = cursor
        isAsking = true
        defer { if round == self.round { isAsking = false } }
        for _ in 0..<Self.mostEmpty {
            do {
                let answer = try await base.page(wish.path + "/items", Self.questions(wish, cursor)).answer
                guard round == self.round else { return }
                guard let page = ListedTitle.read(answer) else { throw MDBList.Failure.unreachable }
                let known = Set(titles.map(\.id)), new = page.titles.filter { $0.type == wish.kind.type && !known.contains($0.id) }
                titles += new
                // One that leads to itself would never end.
                next = page.next == cursor ? nil : page.next
                cursor = next
                if !new.isEmpty || next == nil { break }
            } catch {
                guard round == self.round else { return }
                if titles.isEmpty { state = .failed(error as? MDBList.Failure ?? .unreachable) } else { isStuck = true }
                return
            }
        }
        state = titles.isEmpty ? .empty : .showing
    }

    private static func questions(_ wish: Wish, _ cursor: String?) -> [(name: String, value: String)] {
        var all = [("limit", "100"), ("mediatype", wish.kind.word), ("append_to_response", "poster,ratings_all")]
        if let sort = wish.order.sort { all += [("sort", sort), ("order", "asc")] }
        if let cursor { all.append(("cursor", cursor)) }
        return all.map { (name: $0.0, value: $0.1) }
    }
}
