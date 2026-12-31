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
    private static let memory = 300
    /// A row of a genre whose titles are worth less than this in the middle isn't worth looking at.
    private static let leastQuality = 54.0
    static let picks = "picks"
    /// A row that has so many needs none that just stood in another.
    private static let enough = 14

    private let only: String?
    private let day: String
    private let lists: PopularLists
    private let alike: AlikeLibrary
    private let rest: PicksRest
    private let findTaste: @Sendable () async -> TasteOrder
    private let chart: @Sendable () async -> [AlikeTitle]
    private let watching, loved, liked: [AlikeTitle]
    private var taste = TasteOrder(Taste(), table: .none)
    /// `nil` until the viewer's taste is known.
    private var wholePlan: ArraySlice<HomeIdea>?
    private var plan: ArraySlice<HomeIdea> { get { wholePlan ?? [] } set { wholePlan = newValue } }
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

    /// - Parameters:
    ///   - day: as "2026-12-26".
    ///   - rest: what was at the top for days already.
    ///   - chart: what is watched most this week, films and series each in their order.
    init(only: String?, watching: [AlikeTitle] = [], loved: [AlikeTitle] = [], liked: [AlikeTitle] = [], day: String, lists: PopularLists = .shared,
         alike: AlikeLibrary = .shared, rest: PicksRest = PicksRest(), taste: @escaping @Sendable () async -> TasteOrder = { TasteOrder() },
         chart: @escaping @Sendable () async -> [AlikeTitle] = { [] }) {
        (self.only, self.day, self.lists, self.alike) = (only, day, lists, alike)
        (self.watching, self.loved, self.liked, self.rest, findTaste, self.chart) = (watching, loved, liked, rest, taste, chart)
        used = Set((watching + loved + liked).map(\.id))
    }

    /// - Parameter seen: what the viewer has watched or begun. None of that is recommended.
    func next(_ count: Int, seen: SeenTitles) async -> Answer {
        var answer = Answer(), failures = 0
        if wholePlan == nil {
            taste = await findTaste()
            plan = HomePlan.ideas(only: only, watching: watching, loved: loved, liked: liked, taste: taste, day: day)[...]
        }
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
        let items = pick(await alike.titles(like: title, orAmong: []), seen: known)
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
        switch idea.way {
        case .like(let title):
            var known = seen
            known.ids.insert(title.id)
            row.items = pick(await alike.titles(like: title, orAmong: []), seen: known)
            return row
        case .mood(let mood):
            let ids = taste.table.collections[mood.key] ?? []
            row.items = best(taste.table.titles.filter { ids.contains($0.id) && (only == nil || $0.type == only) }, seen: seen)
            return row
        case .chart:
            let known = Dictionary(taste.table.titles.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
            let top = await chart().filter { only == nil || $0.type == only }.map { known[$0.id] ?? $0 }
            if top.count >= Self.fewest { row.items = best(top, seen: seen) { place, _ in -0.15 * Double(place) / Double(top.count) } }
            if !row.items.isEmpty { return row }
        default: break
        }
        let listed = await lists.titles(idea.pages)
        // The picks go without the lists if they must.
        guard let all = listed ?? (idea.way == .picks && !taste.table.titles.isEmpty ? [] : nil) else { return nil }
        let out = all.filter { AlikeOrder.isOut($0, day) }
        switch idea.way {
        case .like, .mood: break
        case .likeSeen:
            guard let title = out.first(where: { seen.contains($0) && !used.contains($0.id) }) else { return row }
            used.insert(title.id)
            row.name = tr("Because you watched \(title.name)")
            row.items = pick(await alike.titles(like: title, orAmong: []), seen: seen)
        case .person:
            guard let (name, isMaker, titles) = person(in: out) else { return row }
            used.insert(name)
            shared.formUnion(titles.map(\.id))
            row.name = isMaker ? tr("Made by \(name)") : tr("Starring \(name)")
            row.items = pick(taste.sorted(titles).map(\.title.asPoster), seen: seen, fewest: 5)
        case .picks:
            row.name = taste.isKnown ? tr("Top picks for you") : tr("Good places to start")
            row.items = picks(AlikeTitle.once(out + taste.table.titles.filter { (only == nil || $0.type == only) && AlikeOrder.isOut($0, day) }), seen: seen)
        case .fitting where idea.isHidden && idea.pages.first?.type == HomePlan.films && !taste.table.titles.isEmpty:
            // The table knows better than any list which good films few people have seen.
            row.items = best(taste.table.titles.filter { title in
                guard title.type == HomePlan.films, idea.genres.allSatisfy(title.genres.contains), let entry = taste.table.entry(title.id) else { return false }
                // Newer ones were too young then for many to know them.
                return entry.fame < 0 && entry.quality >= 66 && title.year ?? 0 < 2021
            }, seen: seen)
        case .fitting, .chart:
            // Of what nobody has rated yet, nobody knows if it is good.
            var from = all.filter { $0.rating != nil || taste.table.entry($0.id) != nil }
            // The lists leave out many good ones of each genre.
            if idea.order == .usual, let type = idea.pages.first?.type { from = AlikeTitle.once(from + taste.table.titles.filter { $0.type == type }) }
            let fitting = idea.fitting(from, day: day), count = Double(max(fitting.count, 1))
            // What the row is about still comes first: what is watched now, or what is best.
            let weight = switch idea.order { case .usual: 0.06; case .trend: 0.15; case .rating: 0.1 }
            row.items = best(fitting, seen: seen, atLeast: Self.leastQuality) { place, _ in -weight * Double(place) / count }
        }
        return row
    }

    /// The best of these for the viewer that no row had lately, a little different every day.
    /// - Parameters:
    ///   - least: how good they have to be in the middle.
    ///   - extra: what else counts for a title at its place.
    private func best(_ titles: [AlikeTitle], seen: SeenTitles, atLeast least: Double = 0, extra: (Int, AlikeTitle) -> Double = { _, _ in 0 }) -> [Poster] {
        let recent = Set(recent)
        let sorted = taste.sorted(titles.filter { !seen.contains($0) && $0.poster != nil && !recent.contains($0.id) && AlikeOrder.isOut($0, day) }) { extra($0, $1) + chance($1.id) }
        let items = TasteOrder.varied(sorted, Self.most)
        guard items.count >= Self.fewest, items.reduce(0, { $0 + $1.entry.quality }) / Double(items.count) >= least else { return [] }
        return items.map(\.title.asPoster)
    }

    /// Films and series in turn, as much of each as the viewer likes. All of them are good, whoever watches them.
    private func picks(_ titles: [AlikeTitle], seen: SeenTitles) -> [Poster] {
        let year = Int(day.prefix(4)) ?? 2026
        let new = titles.filter { !seen.contains($0) && $0.poster != nil && !rest.isResting($0.id, day: day) }
        let sorted = taste.sorted(new) { _, title in
            // The old films among them are the ones that most people have seen long before PPlay. This is the one thing in here that the
            // measure is against, by one title in 150, as it only knows what people had seen.
            0.05 * max(0, 1 - Double(year - (title.year ?? 0)) / 12) + chance(title.id) + (taste.isKnown ? 0 : 0.05 * taste.table.entry(title).fame)
        }.filter { $0.entry.quality >= 62 }
        func some(_ type: String, _ share: Double) -> [Poster] {
            TasteOrder.varied(sorted.filter { $0.title.type == type }, Int((Double(Self.most) * share).rounded())).map(\.title.asPoster)
        }
        let series = some(HomePlan.series, only == nil ? taste.seriesShare : 1), films = some(HomePlan.films, only == nil ? 1 - taste.seriesShare : 1)
        guard series.count + films.count >= Self.fewest else { return [] }
        let places = films.enumerated().map { ((Double($0.offset) + 0.5) / Double(films.count), $0.element) }
            + series.enumerated().map { ((Double($0.offset) + 0.49) / Double(series.count), $0.element) }
        return places.sorted { $0.0 < $1.0 }.map(\.1)
    }

    /// Enough to change places with a neighbour from one day to the next.
    private func chance(_ id: String) -> Double {
        var dice = Dice(day + id)
        return Double.random(in: 0..<0.05, using: &dice)
    }

    /// In their order. Those that didn't just stand in another row, as long as there are plenty.
    private func pick(_ titles: [Poster], seen: SeenTitles, fewest: Int = fewest) -> [Poster] {
        let new = titles.filter { !seen.contains($0) && $0.poster != nil }.prefix(Self.most * 2), recent = Set(recent)
        guard new.count >= fewest else { return [] }
        let fresh = new.filter { !recent.contains($0.id) }.prefix(Self.most)
        // With a few of those that did, rather than some that have less to do with it.
        return Array(fresh + new.filter { recent.contains($0.id) }.prefix(max(0, Self.enough - fresh.count)))
    }

    /// They are named as writers of every film about the heroes they drew.
    private static let drew: Set = ["Stan Lee", "Jack Kirby", "Bob Kane", "Bill Finger", "Jerry Siegel", "Joe Shuster", "Steve Ditko", "Don Heck", "Larry Lieber", "Joe Simon"]

    /// Whoever is in most of these titles and had no row yet.
    private func person(in titles: [AlikeTitle]) -> (name: String, isMaker: Bool, titles: [AlikeTitle])? {
        var makers: [String: [AlikeTitle]] = [:], cast: [String: [AlikeTitle]] = [:]
        for title in titles {
            for name in title.makers { makers[name, default: []].append(title) }
            for name in title.cast { cast[name, default: []].append(title) }
        }
        // Of someone the viewer likes rather than of whoever made most.
        func score(_ titles: [AlikeTitle]) -> Double {
            taste.isKnown ? titles.map { taste.scored($0).score }.reduce(0, +) / Double(titles.count) + 0.01 * Double(min(titles.count, 10)) : Double(titles.count)
        }
        func best(_ all: [String: [AlikeTitle]]) -> (name: String, titles: [AlikeTitle])? {
            all.filter { $0.value.count >= 5 && !used.contains($0.key) && !Self.drew.contains($0.key) && $0.value.filter { !shared.contains($0.id) }.count * 2 > $0.value.count }
                .map { (name: $0.key, titles: $0.value, score: score($0.value)) }.max { ($0.score, $1.name) < ($1.score, $0.name) }.map { ($0.name, $0.titles) }
        }
        let maker = best(makers), player = best(cast)
        if let player, player.titles.count >= maker?.titles.count ?? 0 { return (player.name, false, player.titles) }
        return maker.map { ($0.name, true, $0.titles) }
    }
}
