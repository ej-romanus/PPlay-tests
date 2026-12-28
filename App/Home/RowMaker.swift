import Foundation

/// Makes Home's own rows, a few at a time and for as long as someone scrolls.
actor RowMaker {
    struct Row: Identifiable, Equatable, Sendable {
        var id: String
        var name: String
        var items: [Poster]
        /// Shown with their wide artwork. All of them have it.
        var isWide = false
    }

    struct Answer: Sendable {
        var rows: [Row] = []
        /// The lists don't answer, so it is worth another try later.
        var hasFailed = false
        var isOver = false
    }

    /// With fewer it isn't worth a row.
    private static let fewest = 8
    private static let most = 24
    /// So many rows of posters are at least between two rows of wide artwork, and so many titles it takes.
    private static let between = 3, fewestWide = 6
    /// So many titles later, one may come again.
    private static let memory = 160

    private let only: String?
    private let day: String
    private let lists: PopularLists
    private let alike: AlikeLibrary
    private var plan: ArraySlice<HomeIdea>
    private var round = 0
    /// The rows since this round began.
    private var made = 0
    /// The rows of posters since the last one with wide artwork. The second row is the first that can be one.
    private var upright = RowMaker.between - 1
    private var names: Set<String> = []
    private var recent: [String] = []
    /// What a row already was about.
    private var used: Set<String> = []
    /// What stood in the rows about people. All of a series of films has the same few.
    private var shared: Set<String> = []
    /// What the plan has to leave out now.
    private var dropped: Set<String> = []

    /// - Parameter day: as "2026-12-26".
    init(only: String?, watching: [AlikeTitle] = [], loved: [AlikeTitle] = [], liked: [AlikeTitle] = [], taste: [String] = [], day: String, lists: PopularLists = .shared, alike: AlikeLibrary = .shared) {
        (self.only, self.day, self.lists, self.alike) = (only, day, lists, alike)
        plan = HomePlan.ideas(only: only, watching: watching, loved: loved, liked: liked, taste: taste, day: day)[...]
        used = Set((watching + loved + liked).map(\.id))
    }

    /// - Parameter seen: what the viewer has watched or begun. None of that is recommended.
    func next(_ count: Int, seen: SeenTitles) async -> Answer {
        var answer = Answer(), failures = 0
        while answer.rows.count < count, !Task.isCancelled {
            guard let idea = plan.first else {
                // A whole round without a row: the lists have no more.
                if round > 0, made == 0 { answer.isOver = true; break }
                plan = HomePlan.further(round, only: only)[...]
                (round, made) = (round + 1, 0)
                continue
            }
            guard !dropped.contains(idea.id) else {
                plan.removeFirst()
                continue
            }
            guard var row = await make(idea, seen: seen) else {
                failures += 1
                if failures >= 3 { answer.hasFailed = true; break }
                // It stays next in line behind the others.
                plan.removeFirst()
                plan.append(idea)
                continue
            }
            plan.removeFirst()
            failures = 0
            // From the second round on each genre's name comes again, far below the last time.
            guard !row.items.isEmpty, !dropped.contains(idea.id), names.insert(row.name).inserted || round > 1 else { continue }
            widen(&row)
            answer.rows.append(row)
            made += 1
            recent = Array((recent + row.items.map(\.id)).suffix(Self.memory))
        }
        return answer
    }

    /// One more, for what the viewer said a moment ago that they love. `nil` when too little is like it, or nothing answers.
    func row(lovedNow title: AlikeTitle, seen: SeenTitles) async -> Row? {
        let idea = HomeIdea.loved(title)
        var known = seen
        known.ids.insert(title.id)
        let all = await alike.titles(like: title, orAmong: []), just = Set(recent)
        // "Because you watched" it may stand a little further up, with the same ones.
        let new = pick(all.filter { !just.contains($0.id) }, seen: known, keepsOrder: true)
        let items = new.isEmpty ? pick(all, seen: known, keepsOrder: true) : new
        guard !items.isEmpty else { return nil }
        used.insert(title.id)
        names.insert(idea.name)
        dropped.formUnion([idea.id, HomeIdea.watched(title).id])
        recent = Array((recent + items.map(\.id)).suffix(Self.memory))
        return Row(id: idea.id, name: idea.name, items: items)
    }

    /// Now and then a row has large pictures, so that the page doesn't look the same all the way down.
    private func widen(_ row: inout Row) {
        let wide = row.items.filter { $0.background != nil }
        guard upright >= Self.between, wide.count >= Self.fewestWide, wide.count * 3 >= row.items.count * 2 else { return upright += 1 }
        (row.items, row.isWide, upright) = (wide, true, 0)
    }

    /// `nil` when its lists don't answer. Without items when there is too little for it.
    private func make(_ idea: HomeIdea, seen: SeenTitles) async -> Row? {
        var row = Row(id: idea.id, name: idea.name, items: [])
        if case .like(let title) = idea.way {
            var known = seen
            known.ids.insert(title.id)
            row.items = pick(await alike.titles(like: title, orAmong: []), seen: known, keepsOrder: true)
            return row
        }
        guard let all = await lists.titles(idea.pages) else { return nil }
        let out = all.filter { AlikeOrder.isOut($0, day) }
        switch idea.way {
        case .like: break
        case .likeSeen:
            guard let title = out.first(where: { seen.contains($0) && !used.contains($0.id) }) else { return row }
            used.insert(title.id)
            row.name = tr("Because you watched \(title.name)")
            row.items = pick(await alike.titles(like: title, orAmong: []), seen: seen, keepsOrder: true)
        case .person:
            guard let (name, isMaker, titles) = person(in: out) else { return row }
            used.insert(name)
            shared.formUnion(titles.map(\.id))
            row.name = isMaker ? tr("Made by \(name)") : tr("Starring \(name)")
            row.items = pick(titles.map(\.asPoster), seen: seen, fewest: 5, keepsOrder: true)
        case .fitting:
            row.items = pick(idea.fitting(all, day: day).map(\.asPoster), seen: seen)
        }
        return row
    }

    /// Those that didn't just stand in another row come first.
    private func pick(_ titles: [Poster], seen: SeenTitles, fewest: Int = fewest, keepsOrder: Bool = false) -> [Poster] {
        let new = titles.filter { !seen.contains($0) && $0.poster != nil }
        guard new.count >= fewest else { return [] }
        if keepsOrder { return Array(new.prefix(Self.most)) }
        let recent = Set(recent), fresh = new.filter { !recent.contains($0.id) }
        return Array((fresh + new.filter { recent.contains($0.id) }).prefix(fresh.count >= fewest ? min(fresh.count, Self.most) : fewest))
    }

    /// Whoever is in most of these titles and had no row yet.
    private func person(in titles: [AlikeTitle]) -> (name: String, isMaker: Bool, titles: [AlikeTitle])? {
        var makers: [String: [AlikeTitle]] = [:], cast: [String: [AlikeTitle]] = [:]
        for title in titles {
            for name in title.makers { makers[name, default: []].append(title) }
            for name in title.cast { cast[name, default: []].append(title) }
        }
        func best(_ all: [String: [AlikeTitle]]) -> (name: String, titles: [AlikeTitle])? {
            all.filter { $0.value.count >= 5 && !used.contains($0.key) && $0.value.filter { !shared.contains($0.id) }.count * 2 > $0.value.count }.max { ($0.value.count, $1.key) < ($1.value.count, $0.key) }.map { ($0.key, $0.value) }
        }
        let maker = best(makers), player = best(cast)
        if let player, player.titles.count >= maker?.titles.count ?? 0 { return (player.name, false, player.titles) }
        return maker.map { ($0.name, true, $0.titles) }
    }
}
