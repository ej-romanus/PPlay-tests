import Accessibility
import Observation
import SwiftUI

/// What was just done with a title or several, such as putting them into the library, for as long as the note about it is there. Only the last
/// one counts.
struct KeptNote: Equatable {
    struct Now: Equatable, Identifiable {
        let id: Int
        let titles: [Listed]
        let what: What
        /// There is a way back.
        var canUndo = true
    }

    enum What: CaseIterable { case kept, removed, forgotten, unlisted, queued, unqueued, watched, unwatched, hidden, liked }

    private(set) var now: Now?
    private var count = 0

    /// - Returns: its id, to end it with.
    @discardableResult mutating func say(_ titles: [Listed], _ what: What, canUndo: Bool = true) -> Int {
        count += 1
        now = Now(id: count, titles: titles, what: what, canUndo: canUndo)
        return count
    }

    /// Its time is over. Another one may have taken its place.
    mutating func end(_ id: Int) { if now?.id == id { now = nil } }

    /// What takes it back in the library, or `nil` where nothing was done to that, or not yet. The note goes with it, so that works only once.
    mutating func undo() -> CoreCommand? {
        guard let now else { return nil }
        self.now = nil
        return switch now.what {
        case .kept: .removeManyFromLibrary(ids: now.titles.map(\.id))
        case .removed: .keepTitles(titles: now.titles)
        case .forgotten, .unlisted, .queued, .unqueued, .watched, .unwatched, .hidden, .liked: nil
        }
    }
}

extension KeptNote.What {
    /// - Parameter count: of the titles that it was done with.
    func words(_ count: Int = 1) -> String {
        switch self {
        case .kept: tr("Added to your library")
        case .removed: count == 1 ? tr("Removed from your library") : tr("Removed \(count: count) titles")
        case .forgotten: tr("Starts from the beginning next time")
        case .unlisted: tr("Removed from Continue watching")
        case .queued: count == 1 ? tr("Added to your queue") : tr("Added \(count: count) films to your queue")
        case .unqueued: count == 1 ? tr("Removed from your queue") : tr("Removed \(count: count) films from your queue")
        case .watched: count == 1 ? tr("Marked as watched") : tr("Marked \(count: count) films as watched")
        case .unwatched: count == 1 ? tr("Marked as not watched") : tr("Marked \(count: count) films as not watched")
        case .hidden: tr("You won’t be suggested this again")
        case .liked: tr("You’ll see more like this")
        }
    }

    var icon: Icon {
        switch self {
        case .kept: .saved
        case .removed: .library
        case .forgotten: .turn
        case .unlisted: .close
        case .queued, .unqueued: .rows
        case .watched: .check
        case .unwatched, .hidden: .eyeoff
        case .liked: .thumbup
        }
    }
}

/// Puts titles into the library and takes them out, wherever that is asked for. The poster then flies to the library in the bar, and
/// a note says what happened, with a way back. Other things that a menu does with a title say it here too.
@MainActor @Observable
final class Keeping {
    static let shared = Keeping()

    struct Flight: Identifiable {
        let id = UUID()
        var title: TitleRef
        /// What it comes out of, in the window.
        var start: CGRect
        /// The library's button, in the window.
        var end: CGRect
    }

    private(set) var note = KeptNote()
    private(set) var flight: Flight?
    /// The titles whose place is forgotten once the note is gone. The core can't bring a place back, so until then it is only out of sight.
    private(set) var forgetting: Set<String> = []
    /// Those of them that count as watched by then.
    private(set) var marking: Set<String> = []
    /// How many arrived. The library's icon jumps for each.
    private(set) var arrivals = 0
    /// Where the bar has the library.
    @ObservationIgnored let library = CardPlace()
    @ObservationIgnored private var ending: Task<Void, Never>?
    @ObservationIgnored private var leaving: Task<Void, Never>?
    /// What the core does with `forgetting` once the note is gone.
    @ObservationIgnored private var waiting: CoreCommand?
    /// Takes back what the note says, where the core has no command for that.
    @ObservationIgnored private var back: (() -> Void)?

    /// - Parameters:
    ///   - area: the picture that it comes out of. Without one there is only the note.
    ///   - wait: until a menu is out of the way.
    ///   - command: does the same for the title that is open, of which the core knows more.
    func keep(_ title: Listed, from area: CGRect?, after wait: Duration = .zero, by command: CoreCommand? = nil, with core: Core) {
        core.send(command ?? .keepTitle(title: title))
        say([title], .kept, with: core)
        fly(title, from: area, after: wait)
    }

    func remove(_ title: Listed, by command: CoreCommand? = nil, with core: Core) {
        core.send(command ?? .removeFromLibrary(id: title.id))
        say([title], .removed, with: core)
    }

    /// Several at once.
    func remove(_ titles: [Listed], with core: Core) {
        core.send(.removeManyFromLibrary(ids: titles.map(\.id)))
        say(titles, .removed, with: core)
    }

    /// Films only: a series is marked by its episodes. The core forgets the place in a film that is marked, so one that was begun waits until
    /// the note is gone.
    func mark(_ films: [Listed], watched: Bool, with core: Core) {
        let changing = films.filter { core.watched.contains($0.id) != watched }
        guard !changing.isEmpty else { return }
        let begun = watched ? changing.filter { core.seen.contains($0.id) } : [], others = changing.filter { !begun.contains($0) }
        say(changing, watched ? .watched : .unwatched, with: core)
        if !others.isEmpty {
            core.send(.markFilms(titles: others, watched: watched))
            back = { core.send(.markFilms(titles: others, watched: !watched)) }
        }
        guard !begun.isEmpty else { return }
        waiting = .markFilms(titles: begun, watched: true)
        (forgetting, marking) = (Set(begun.map(\.id)), Set(begun.map(\.id)))
    }

    /// Puts films at the end of the queue. What is in there already stays where it is.
    func queue(_ films: [TitleRef], in queue: FilmQueue = .shared, with core: Core) {
        let new = films.filter { !queue.holds($0.id) }
        guard !new.isEmpty else { return }
        for film in new { queue.add(film) }
        say(new.map { Listed($0) }, .queued, with: core)
        back = { withAnimation(Self.leaves) { queue.remove(Set(new.map(\.id))) } }
    }

    /// Takes them out of the queue. The way back has them at their old places again.
    func unqueue(_ ids: Set<String>, in queue: FilmQueue = .shared, with core: Core) {
        let gone = Array(queue.films.enumerated()).filter { ids.contains($0.element.id) }
        guard !gone.isEmpty else { return }
        withAnimation(Self.leaves) { queue.remove(ids) }
        say(gone.map { Listed($0.element) }, .unqueued, with: core)
        back = { withAnimation(Self.leaves) { for (place, film) in gone { queue.insert(film, at: place) } } }
    }

    private static var leaves: Animation? { Motion.page(reduced: !Openings.isWanted) }

    /// The viewer wants to begin again.
    func forget(_ title: Listed, with core: Core) { letGo(of: title, .forgotten, with: core) }

    /// The viewer doesn't want to go on. A title is in "Continue watching" for as long as it has a place.
    func unlist(_ title: Listed, with core: Core) { letGo(of: title, .unlisted, with: core) }

    private func letGo(of title: Listed, _ what: KeptNote.What, with core: Core) {
        say([title], what, with: core)
        waiting = .forgetProgress(id: title.id)
        forgetting = [title.id]
    }

    /// Something else was done with it.
    /// - Parameter undo: takes that back. `nil` where nothing can.
    func tell(_ title: Listed, _ what: KeptNote.What, with core: Core, undo: (() -> Void)?) {
        say([title], what, canUndo: undo != nil, with: core)
        back = undo
    }

    /// Before anything is played, when the app is left, and when another note comes: what waits for its note to end is done now. There is no way
    /// back from that, so the note goes too.
    func settle(with core: Core) {
        guard let command = waiting else { return }
        if let now = note.now { note.end(now.id) }
        waiting = nil
        (forgetting, marking) = ([], [])
        core.send(command)
    }

    func undo(with core: Core) {
        ending?.cancel()
        leaving?.cancel()
        flight = nil
        waiting = nil
        (forgetting, marking) = ([], [])
        if let command = note.undo() { core.send(command) }
        back?()
        back = nil
    }

    func arrived(_ id: UUID) {
        guard flight?.id == id else { return }
        flight = nil
        arrivals += 1
    }

    private func say(_ titles: [Listed], _ what: KeptNote.What, canUndo: Bool = true, with core: Core) {
        settle(with: core)
        back = nil
        let id = note.say(titles, what, canUndo: canUndo), isHeard = Device.readsScreenAloud
        var words = AttributedString(what.words(titles.count))
        words.accessibilitySpeechAnnouncementPriority = .high
        ending?.cancel()
        ending = Task {
            // VoiceOver first reads the button's new name, and would drop this.
            if isHeard {
                do { try await Task.sleep(for: .milliseconds(600)) } catch { return }
                AccessibilityNotification.Announcement(words).post()
            }
            // Whoever hears it needs a while to get to its button.
            do { try await Task.sleep(for: .seconds(isHeard ? 20 : canUndo ? 6 : 4)) } catch { return }
            note.end(id)
            back = nil
            settle(with: core)
        }
    }

    private func fly(_ title: Listed, from area: CGRect?, after wait: Duration) {
        leaving?.cancel()
        flight = nil
        guard Openings.isWanted, let area else { return }
        let title = TitleRef(type: title.type, id: title.id, name: title.name, poster: title.poster)
        leaving = Task {
            do { try await Task.sleep(for: wait) } catch { return }
            if let end = library.area { flight = Flight(title: title, start: area, end: end) }
        }
    }
}

/// Over the lower edge of the page: what happened, and the way back.
struct KeptNoteLayer: View {
    @State private var keeping = Keeping.shared
    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @ViewersEyes private var eyes

    var body: some View {
        let now = keeping.note.now
        ZStack(alignment: .bottom) {
            if let now {
                card(now, eyes(look.theme(tint: look.tint)))
                    .id(now.id)
                    .transition(reducesMotion ? .fade : .scale(scale: 0.94, anchor: .bottom).combined(with: .opacity))
            }
        }
        .padding(.horizontal, measures.margin)
        .padding(.bottom, measures.hasTopBar ? 24 : Measures.bar + measures.barBelow + 12)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
        .ignoresSafeArea(.container)
        .animation(reducesMotion ? .easeOut(duration: 0.18) : .spring(duration: 0.28, bounce: 0.15), value: now?.id)
    }

    private func card(_ now: KeptNote.Now, _ theme: Theme) -> some View {
        let shape = RoundedRectangle(cornerRadius: min(theme.corner, 20))
        return HStack(spacing: 10) {
            IconView(now.what.icon, size: 21).foregroundStyle(theme.ink)
            Text(now.what.words(now.titles.count)).lettering(15, .semibold)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
            if now.what == .queued { WordButton(tr("Show"), size: 15) { places.openQueue() }.padding(.leading, 6) }
            if now.canUndo { WordButton(tr("Undo"), size: 15) { keeping.undo(with: core) }.padding(.leading, 6) }
        }
        .foregroundStyle(theme.text)
        // As high as with the button.
        .frame(minHeight: 44)
        .padding(.leading, 16).padding(.trailing, now.canUndo ? 10 : 18).padding(.vertical, 2)
        .background(theme.sheet, in: shape)
        .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
        .environment(\.theme, theme)
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .accessibilityElement(children: .contain)
    }
}
