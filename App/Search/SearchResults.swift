import SwiftUI

/// What was found: at once what the device knows, and below it what the add-ons say. Rows only change when there is something new for them.
struct SearchResults: View {
    let words: String
    /// `nil` for the moment that the first words take. It can still be for the words before.
    let found: SearchFound?
    let finder: TitleFinder?
    /// What the add-ons are asked for in place of the words.
    let asks: String
    /// The viewer may still be typing.
    let isTyped: Bool
    /// Something else, for when nothing is found.
    let instead: [Poster]
    /// The add-ons were asked for this name, because nobody has the words.
    let corrected: String?
    /// Searches for something else.
    let search: (String) -> Void
    /// Asks for a name instead of the words.
    let correct: (String) -> Void
    /// Asks for the words as they are after all.
    let keepWords: () -> Void
    /// A title or a person with this name was opened.
    let onOpen: (String) -> Void

    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var shown: SearchShown?
    /// The add-ons had six seconds for this. Whoever hasn't answered isn't waited for.
    @State private var late: String?
    @State private var tries = 0
    /// The rows are from the words before, and have been for a while.
    @State private var isDim = false
    /// What the words describe, if they do.
    @State private var wish: (words: String, wish: Wished?)?
    /// What fits a description. It stays while the next one is looked up.
    @State private var described: (words: String, rows: [DescribedFinder.Row])?
    /// The lists take so long that something has to stand in their place.
    @State private var isSlow = false
    /// The description stood above everything else for these words, and stays there.
    @State private var isFirstFor: String?
    @State private var announced: String?
    /// The words may be a question.
    @State private var asking = Asking()
    /// Whose ratings the viewer wants to see instead, and for which words.
    @State private var rater: (words: String, rater: Rater)?

    private struct Input: Equatable {
        var found: SearchFound?
        var search: Search?
        var isLate: Bool
        var asks: String
    }

    private struct Sent: Equatable {
        var asks: String?
        var tries: Int
    }

    /// What the add-ons have said to these words so far.
    private var answer: Search? { core.search.flatMap { $0.text == asks ? $0 : nil } }
    private var isCurrent: Bool { found?.words == words && shown?.words == words }
    private var isDescribing: Bool { wish.map { $0.words == words && $0.wish != nil && described?.words != words } == true }

    /// The rows that fit the description, or those before while the next ones are looked up.
    private var fitting: [DescribedFinder.Row] {
        guard let described, described.words == words || isDescribing && wish?.wish?.isSure == true else { return [] }
        return described.rows
    }

    var body: some View {
        // Whoever typed a film's whole name means the film.
        let isNamed = found?.isNamed == true || shown?.isNamed == true
        let isAsked = asking.question != nil
        let isSure = !isAsked && wish?.words == words && wish?.wish?.isSure == true, isFirst = isSure && (isFirstFor == words || !isNamed)
        let isWaiting = isFirst && isDescribing && fitting.isEmpty
        VStack(alignment: .leading, spacing: measures.rowGap) {
            if isAsked, !isNamed { questionRows }
            head
            if isFirst { description(isWaiting: isWaiting) }
            // Nothing comes that the description would push down again a moment later.
            if !isWaiting || isSlow {
                fromDevice
                // To whom a question only looks like a strange name.
                if !isAsked || isNamed { fromAddons }
            }
            if isAsked, isNamed { questionRows }
            if !isAsked, !isFirst, !fitting.isEmpty { DescribedRows(rows: fitting, leftOut: wish?.wish?.leftOut, onOpen: onOpen) }
        }
        .task(id: Input(found: found, search: answer, isLate: late == asks, asks: asks)) { await work() }
        .task(id: Sent(asks: answer == nil ? nil : asks, tries: tries)) {
            late = nil
            guard answer != nil else { return }
            do { try await Task.sleep(for: .seconds(6)) } catch { return }
            late = asks
        }
        .task(id: shown?.isHeld == true) {
            guard shown?.isHeld == true else { return isDim = false }
            do { try await Task.sleep(for: .milliseconds(600)) } catch { return }
            isDim = true
        }
        .task(id: words) { await describe() }
        .task(id: Asking.Wish(words: words, rater: rater.flatMap { $0.words == words ? $0.rater : nil }, isHere: places.isAtStart(of: .search))) {
            await asking.look(.init(words: words, rater: rater.flatMap { $0.words == words ? $0.rater : nil }, isHere: places.isAtStart(of: .search)),
                              pause: isTyped && rater?.words != words ? .milliseconds(350) : nil)
        }
        .task(id: words) {
            isSlow = false
            do { try await Task.sleep(for: .milliseconds(150)) } catch { return }
            isSlow = true
        }
        .onChange(of: isCurrent && shown?.isDone == true && !isDescribing) { _, isDone in if isDone { finish() } }
    }

    // MARK: What stands on the page

    private var questionRows: some View {
        AskedRows(asking: asking, rater: Binding { rater.flatMap { $0.words == words ? $0.rater : nil } } set: { new in rater = new.map { (words, $0) } }, onOpen: onOpen)
    }

    /// What else could be meant.
    @ViewBuilder private var head: some View {
        if let corrected {
            CorrectedNote(name: corrected, typed: words, keep: keepWords)
        } else if isCurrent, let found, let shown, shown.isDone, !shown.hasName, !found.meant.isEmpty, fitting.isEmpty, !isDescribing, asking.question == nil {
            MeantNames(names: found.meant, search: search)
        }
    }

    @ViewBuilder private func description(isWaiting: Bool) -> some View {
        if !isWaiting { DescribedRows(rows: fitting, leftOut: wish?.wish?.leftOut, onOpen: onOpen).opacity(isDescribing && isSlow ? 0.6 : 1) }
        else if isSlow, let wish = wish?.wish { DescribedBlanks(wish: wish) }
    }

    @ViewBuilder private var fromDevice: some View {
        let top = shown?.top ?? [], people = found?.people ?? [], isAbove = found?.arePeopleFirst == true
        if isAbove { PeopleRow(people: people, onOpen: onOpen) }
        if let found, found.areYoursFirst, !found.yours.isEmpty { YourTitles(titles: found.yours, onOpen: onOpen) }
        if !top.isEmpty { TopResults(posters: top, onOpen: onOpen) }
        if let found, !found.areYoursFirst, !found.yours.isEmpty { YourTitles(titles: found.yours, onOpen: onOpen) }
        if !isAbove, !people.isEmpty { PeopleRow(people: people, onOpen: onOpen) }
    }

    @ViewBuilder private var fromAddons: some View {
        if let shown {
            let rows = shown.isWaiting ? ["movie", "series"].map { SearchShown.Group(type: $0, items: []) } : shown.groups
            ForEach(rows) { SearchGroup(group: $0, onOpen: onOpen) }
                .opacity(isDim ? 0.6 : 1)
                .animation(reducesMotion ? nil : .easeOut(duration: 0.2), value: isDim)
            if isCurrent, !isDescribing, let lack = shown.lack { self.lack(lack, shown) }
        }
    }

    @ViewBuilder private func lack(_ lack: SearchShown.Lack, _ shown: SearchShown) -> some View {
        let hasOthers = found.map { !$0.yours.isEmpty || !$0.people.isEmpty } == true
        if !shown.top.isEmpty {
            // What the device knows is no reason to say nothing about the rest.
            MissingNote(tryAgain: tryAgain)
        } else if lack == .failed || fitting.isEmpty && found?.people.isEmpty != false {
            SearchLack(lack: lack, words: words, isBelowOthers: hasOthers || !fitting.isEmpty, isStillAsking: shown.isStillAsking, hasFailed: shown.hasFailed, tryAgain: tryAgain)
            if lack == .nothingFound, !instead.isEmpty {
                HomeSection(name: tr("You might like these")) {
                    Strip { ForEach(instead) { TitleCard($0, size: measures.poster).titleMenu($0) } }
                }
                .padding(.top, 20)
            }
        }
    }

    // MARK: Finding

    /// Puts everything in order, away from the page.
    private func work() async {
        guard let found, let finder else { return }
        let held = shown, answer = answer, isLate = late == asks, asks = asks
        let next = await Task.detached(priority: .userInitiated) {
            let typed = SearchWords(found.words), other = asks == found.words ? nil : SearchWords(asks)
            return SearchShown.next(after: held, answer, found, isLate: isLate) { poster, place in
                finder.score(poster, typed, place: place) ?? other.flatMap { finder.score(poster, $0, place: place) }
            }
        }.value
        if !Task.isCancelled { shown = next }
    }

    private func describe() async {
        let found = Wished(words, year: Calendar.viewers.component(.year, from: .now))
        wish = (words, found)
        guard let found else { return described = nil }
        if isTyped { do { try await Task.sleep(for: .milliseconds(250)) } catch { return } }
        let rows = await DescribedFinder().rows(found, seen: core.seenTitles, day: Date.now.formatted(.iso8601.year().month().day()))
        guard !Task.isCancelled else { return }
        if found.isSure, self.found?.isNamed != true, shown?.words != words || shown?.isNamed != true { isFirstFor = words }
        described = (words, rows ?? [])
    }

    /// Everyone has answered.
    private func finish() {
        guard let found, let shown, asking.question == nil else { return }
        if shown.hasNothing, !shown.isStillAsking, corrected == nil, found.meant.count == 1, found.yours.isEmpty, found.people.isEmpty, fitting.isEmpty { return correct(found.meant[0]) }
        guard announced != words, fitting.isEmpty || shown.lack == nil else { return }
        announced = words
        AccessibilityNotification.Announcement(shown.spoken).post()
    }

    private func tryAgain() {
        late = nil
        tries += 1
        core.send(.search(text: asks))
    }
}
