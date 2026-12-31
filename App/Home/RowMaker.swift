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
    /// So many in a row about one title may have stood in another just before. For what the viewer loved a moment ago it can be more, as
    /// that row answers them, and nobody is in enough titles for it to matter.
    private static let again = 4, moreAgain = 8
    /// The picks wait so long for the lists, and so long for what is closest to the titles below them.
    private static let patience = Duration.milliseconds(1500), patienceForLikes = Duration.milliseconds(800)
    /// What Top picks leaves for the row about a title: every second one of the closest, so that both have good ones.
    private static let places = [1, 3, 5, 7, 9]
    /// Shorter ones are no film for an evening, in minutes.
    private static let shortest = 40

    private let only: String?
    private let day, seed: String
    private let lists: PopularLists
    private let alike: AlikeLibrary
    private let rest: PicksRest
    private let start: TasteStart
    private let findTaste: @Sendable () async -> TasteOrder
    private let findFinished: @Sendable () async -> WatchedPast.Lately
    private let chart: @Sendable () async -> [AlikeTitle]
    private let findAbove: @Sendable () async -> Set<String>
    private let watching, loved, liked: [AlikeTitle]
    /// Has a row of its own already.
    private let waiting: Set<String>
    private var finished = WatchedPast.Lately()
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
    /// What belongs to rows that are still to come, by the row's id.
    private var reserved: [String: Set<String>] = [:]

    /// - Parameters:
    ///   - waiting: the ids of what waits in the library, if Home shows that.
    ///   - day: as "2026-12-26".
    ///   - turn: how often the viewer asked for other rows today.
    ///   - rest: what was at the top for days already.
    ///   - finished: what the viewer has watched to its end.
    ///   - chart: what is watched most this week, films and series each in their order.
    ///   - above: the ids of what Home shows as most popular already.
    init(only: String?, watching: [AlikeTitle] = [], loved: [AlikeTitle] = [], liked: [AlikeTitle] = [], waiting: Set<String> = [], day: String, turn: Int = 0,
         lists: PopularLists = .shared, alike: AlikeLibrary = .shared, rest: PicksRest = PicksRest(), start: TasteStart = .shared,
         taste: @escaping @Sendable () async -> TasteOrder = { TasteOrder() }, finished: @escaping @Sendable () async -> WatchedPast.Lately = { WatchedPast.Lately() },
         chart: @escaping @Sendable () async -> [AlikeTitle] = { [] }, above: @escaping @Sendable () async -> Set<String> = { [] }) {
        (self.only, self.day, self.lists, self.alike, self.start, self.waiting) = (only, day, lists, alike, start, waiting)
        (self.watching, self.loved, self.liked, self.rest, findTaste, findFinished, self.chart, findAbove) = (watching, loved, liked, rest, taste, finished, chart, above)
        seed = turn == 0 ? day : "\(day)/\(turn)"
        used = Set((watching + loved + liked).map(\.id))
    }

    /// These stay on the page, and it goes on below them. Before the first `next`.
    func goOn(after rows: [Row]) {
        dropped.formUnion(rows.map(\.id))
        names.formUnion(rows.map(\.name))
        recent = Array(rows.flatMap(\.items).map(\.id).suffix(Self.memory))
        upright = rows.reversed().prefix { !$0.isWide }.count
        made = rows.count
    }

    /// - Parameter seen: what the viewer has watched or begun. None of that is recommended.
    func next(_ count: Int, seen: SeenTitles) async -> Answer {
        var answer = Answer(), failures = 0
        if wholePlan == nil {
            (taste, finished) = await (findTaste(), findFinished())
            used.formUnion(finished.titles.map(\.id))
            plan = HomePlan.ideas(only: only, watching: watching, loved: loved, liked: liked, finished: finished, taste: taste, day: day, seed: seed)[...]
            await reserve(seen: seen)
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
                reserved[idea.id] = nil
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
            reserved[idea.id] = nil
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
        let items = pick(await alike.titles(like: title, orAmong: []), seen: known, new: 0, again: Self.moreAgain, keepsWaiting: true)
        guard !items.isEmpty else { return nil }
        used.insert(title.id)
        names.insert(idea.name)
        dropped.formUnion([idea.id, HomeIdea.watched(title).id])
        recent = Array((recent + items.map(\.id)).suffix(Self.memory))
        return Row(id: idea.id, name: idea.name, items: items)
    }

    /// The first two rows about a title come right below Top picks, which would take the closest ones from them.
    private func reserve(seen: SeenTitles) async {
        let titles = plan.prefix(12).compactMap { idea in if case .like(let title) = idea.way, !dropped.contains(idea.id) { (id: idea.id, title: title) } else { nil } }.prefix(2)
        guard !titles.isEmpty, !dropped.contains(Self.picks) else { return }
        let alike = self.alike, found = await withTaskGroup(of: (String, [Poster]?).self) { group in
            for (id, title) in titles { group.addTask { (id, await within(Self.patienceForLikes) { await alike.titles(like: title, orAmong: []) }) } }
            return await group.reduce(into: [String: [Poster]]()) { $0[$1.0] = $1.1 }
        }
        for (id, _) in titles {
            let new = suggested(found[id] ?? [], seen: seen)
            reserved[id] = Set(Self.places.filter(new.indices.contains).map { new[$0].id })
        }
    }

    /// Without what the viewer has seen, and as long as there is plenty without what waits in the library, which has a row of its own.
    private func suggested(_ titles: [Poster], seen: SeenTitles) -> [Poster] {
        let new = titles.filter { !seen.contains($0) && $0.poster != nil }, others = new.filter { !waiting.contains($0.id) }
        return others.count < 12 ? new : others
    }

    private func suggested(_ titles: [AlikeTitle], seen: SeenTitles) -> [AlikeTitle] {
        let new = titles.filter { !seen.contains($0) && $0.poster != nil && AlikeOrder.isOut($0, day) && !($0.type == HomePlan.films && $0.minutes ?? .max <= Self.shortest) }
        let others = new.filter { !waiting.contains($0.id) }
        return others.count < 12 ? new : others
    }

    /// Now and then a row has large pictures, so that the page doesn't look the same all the way down.
    private func widen(_ row: inout Row) {
        let wide = row.items.filter { $0.background != nil }
        guard upright >= Self.between, wide.count >= Self.fewestWide, wide.count * 3 >= row.items.count * 2 else { return upright += 1 }
        (row.items, row.isWide, upright) = (wide, true, 0)
    }

    /// `nil` when its lists don't answer. Without items when there is too little for it.
    private func make(_ idea: HomeIdea, seen: SeenTitles) async -> Row? {
        var row = Row(id: idea.id, name: idea.name, items: []), above: Set<String> = []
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
            above = await findAbove()
            let top = await chart().filter { (only == nil || $0.type == only) && !above.contains($0.id) }.map { known[$0.id] ?? $0 }
            if top.count >= Self.fewest { row.items = best(top, seen: seen, keepsWaiting: true) { place, _ in -0.15 * Double(place) / Double(top.count) } }
            if !row.items.isEmpty { return row }
        default: break
        }
        let lists = self.lists, hasTable = !taste.table.titles.isEmpty
        let listed = idea.way == .picks && hasTable ? await within(Self.patience) { await lists.titles(idea.pages) } ?? nil : await lists.titles(idea.pages)
        // The picks go without the lists if they must.
        guard let all = listed ?? (idea.way == .picks && hasTable ? [] : nil) else { return nil }
        let out = all.filter { AlikeOrder.isOut($0, day) }
        switch idea.way {
        case .like, .mood: break
        case .likeSeen:
            let past = finished.before.filter { only == nil || $0.type == only }
            guard let title = past.first(where: { !used.contains($0.id) }) ?? out.first(where: { seen.contains($0) && !used.contains($0.id) }) else { return row }
            used.insert(title.id)
            row.name = tr("Because you watched \(title.name)")
            row.items = pick(await alike.titles(like: title, orAmong: []), seen: seen)
        case .person:
            guard let (name, isMaker, titles) = person(in: out) else { return row }
            used.insert(name)
            shared.formUnion(titles.map(\.id))
            row.name = isMaker ? tr("Made by \(name)") : tr("Starring \(name)")
            row.items = pick(taste.sorted(titles).map(\.title.asPoster), seen: seen, fewest: 5, new: 0, again: Self.moreAgain)
        case .picks:
            row.name = taste.isKnown ? tr("Top picks for you") : tr("Good places to start")
            row.items = picks(AlikeTitle.once(out + taste.table.titles.filter { (only == nil || $0.type == only) && AlikeOrder.isOut($0, day) }), seen: seen)
        case .fitting where idea.isHidden && idea.pages.first?.type == HomePlan.films && hasTable:
            // The table knows better than any list which good films few people have seen.
            row.items = best(taste.table.titles.filter { title in
                guard title.type == HomePlan.films, idea.genres.allSatisfy(title.genres.contains), let entry = taste.table.entry(title.id) else { return false }
                // Those from the last years before the ratings end were too young then for many to know them.
                return entry.fame < 0 && entry.quality >= 66 && title.year ?? 0 < 2017
            }, seen: seen)
        case .fitting, .chart:
            // Of what nobody has rated yet, nobody knows if it is good.
            var from = all.filter { ($0.rating != nil || taste.table.entry($0.id) != nil) && !above.contains($0.id) }
            // The lists leave out many good ones of each genre.
            if idea.order == .usual, let type = idea.pages.first?.type { from = AlikeTitle.once(from + taste.table.titles.filter { $0.type == type }) }
            let fitting = idea.fitting(from, day: day), count = Double(max(fitting.count, 1))
            // What the row is about still comes first: what is watched now, or what is best.
            let weight = switch idea.order { case .usual: 0.06; case .trend: 0.15; case .rating: 0.1 }
            row.items = best(fitting, seen: seen, atLeast: Self.leastQuality, keepsWaiting: idea.way == .chart) { place, _ in -weight * Double(place) / count }
        }
        return row
    }

    /// The best of these for the viewer that no row had lately, a little different every day.
    /// - Parameters:
    ///   - least: how good they have to be in the middle.
    ///   - keepsWaiting: also with what waits in the library, where the row says what everyone watches.
    ///   - extra: what else counts for a title at its place.
    private func best(_ titles: [AlikeTitle], seen: SeenTitles, atLeast least: Double = 0, keepsWaiting: Bool = false,
                      extra: (Int, AlikeTitle) -> Double = { _, _ in 0 }) -> [Poster] {
        let recent = Set(recent), new = titles.filter { !recent.contains($0.id) }
        let sorted = taste.sorted(keepsWaiting ? new.filter { !seen.contains($0) && $0.poster != nil && AlikeOrder.isOut($0, day) } : suggested(new, seen: seen)) {
            extra($0, $1) + chance($1.id, seed)
        }
        let items = TasteOrder.varied(sorted, Self.most)
        guard items.count >= Self.fewest, items.reduce(0, { $0 + $1.entry.quality }) / Double(items.count) >= least else { return [] }
        return items.map(\.title.asPoster)
    }

    /// Films and series in turn, as much of each as the viewer likes. All of them are good, whoever watches them.
    private func picks(_ titles: [AlikeTitle], seen: SeenTitles) -> [Poster] {
        let suggested = suggested(titles, seen: seen), hasTable = !taste.table.titles.isEmpty
        if !taste.isKnown, let first = firsts(of: suggested) { return first }
        let year = Int(day.prefix(4)) ?? 2026, reserved = reserved.values.reduce(Set()) { $0.union($1) }
        // A few fans give a new film a 9, and nobody else has seen it. It takes many who watch it now to be here, and then not in front.
        func isUnproven(_ title: AlikeTitle) -> Bool { hasTable && taste.table.entry(title.id) == nil }
        let new = suggested.filter { !reserved.contains($0.id) && !rest.isResting($0.id, day: day) && (!isUnproven($0) || $0.trend ?? 0 >= 100) }
        let sorted = taste.sorted(new) { _, title in
            // The old films among them are the ones that most people have seen long before PPlay. This is the one thing in here that the
            // measure is against, by one title in 150, as it only knows what people had seen.
            (isUnproven(title) ? 0 : 0.05 * max(0, 1 - Double(year - (title.year ?? 0)) / 12)) + chance(title.id, day) + (taste.isKnown ? 0 : 0.05 * taste.table.entry(title).fame)
        }.filter { $0.entry.quality >= 62 }
        let unproven = TasteOrder.varied(sorted.filter { isUnproven($0.title) }, 2), room = Self.most - unproven.count
        func some(_ type: String, _ count: Int, _ least: Double = -.infinity) -> [TasteOrder.Scored] {
            TasteOrder.varied(sorted.filter { $0.title.type == type && !isUnproven($0.title) && taste.fit($0.entry.place) >= least }, count)
        }
        var row: [TasteOrder.Scored]
        if let only {
            row = some(only, room)
        } else {
            // What they like more of, and the other kind.
            let isSeries = taste.seriesShare >= 0.5, share = isSeries ? taste.seriesShare : 1 - taste.seriesShare
            let kinds = isSeries ? (HomePlan.series, HomePlan.films) : (HomePlan.films, HomePlan.series)
            var most = some(kinds.0, Int((Double(room) * share).rounded())), fewer = some(kinds.1, room - most.count)
            // Whoever only watches Korean series doesn't want a third of the row to be American films.
            let fits = most.map { taste.fit($0.entry.place) }.sorted()
            let holdsBack = taste.isKnown && share > 0.5 && !fits.isEmpty
            if holdsBack {
                let least = 0.6 * fits[fits.count / 2]
                fewer = some(kinds.1, room - most.count, least)
                if fewer.count < 4 {
                    let closest = sorted.filter { $0.title.type == kinds.1 && !isUnproven($0.title) }.map { ($0, taste.fit($0.entry.place)) }.sorted { $0.1 > $1.1 }
                    fewer = TasteOrder.varied(closest.prefix(8).map(\.0), 4)
                }
                most = some(kinds.0, room - fewer.count)
            }
            func spread(_ titles: [TasteOrder.Scored], _ shift: Double) -> [(Double, TasteOrder.Scored)] {
                titles.enumerated().map { ((Double($0.offset) + shift) / Double(titles.count), $0.element) }
            }
            // The first two are what they like most.
            let front = holdsBack ? Array(most.prefix(2)) : []
            row = front + (spread(Array(most.dropFirst(front.count)), 0.49) + spread(fewer, 0.5)).sorted { $0.0 < $1.0 }.map(\.1)
        }
        for (title, place) in zip(unproven, [7, 14]) { row.insert(title, at: min(place, row.count)) }
        return row.count < Self.fewest ? [] : row.map(\.title.asPoster)
    }

    /// Nobody knows what someone new likes, so they get what most people do. `nil` when they have seen nearly all of it.
    private func firsts(of titles: [AlikeTitle]) -> [Poster]? {
        let known = Dictionary(titles.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        func some(_ type: String, _ count: Int) -> [Poster] { start.ids(type, day: day).compactMap { known[$0]?.asPoster }.prefix(count).map { $0 } }
        if let only {
            let row = some(only, Self.most)
            return row.count < Self.fewest ? nil : row
        }
        let films = some(HomePlan.films, Self.most / 2), series = some(HomePlan.series, Self.most / 2)
        let row = (0..<max(films.count, series.count)).flatMap { place in [films, series].compactMap { $0.indices.contains(place) ? $0[place] : nil } }
        return row.count < Self.fewest ? nil : row
    }

    /// Enough to change places with a neighbour from one day to the next.
    private func chance(_ id: String, _ seed: String) -> Double {
        var dice = Dice(seed + id)
        return Double.random(in: 0..<0.05, using: &dice)
    }

    /// In their order. Those that didn't just stand in another row, and then a few that did.
    /// - Parameters:
    ///   - fewest: with fewer there is no row.
    ///   - least: so many of them have to be new.
    private func pick(_ titles: [Poster], seen: SeenTitles, fewest: Int = fewest, new least: Int = fewest, again: Int = again, keepsWaiting: Bool = false) -> [Poster] {
        let all = keepsWaiting ? titles.filter { !seen.contains($0) && $0.poster != nil } : suggested(titles, seen: seen)
        let recent = Set(recent), some = all.prefix(Self.most * 2), fresh = some.filter { !recent.contains($0.id) }.prefix(Self.most)
        let items = Array(fresh + some.filter { recent.contains($0.id) }.prefix(min(again, max(0, Self.most - fresh.count))))
        return fresh.count < least || items.count < fewest ? [] : items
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
