import Accessibility
import Observation
import SwiftUI

/// What was just done with a title, such as putting it into the library, for as long as the note about it is there. Only the last one counts.
struct KeptNote: Equatable {
    struct Now: Equatable, Identifiable {
        let id: Int
        let title: Listed
        let what: What
        /// There is a way back.
        var canUndo = true
    }

    enum What: CaseIterable { case kept, removed, forgotten, unlisted, queued, unqueued, watched, unwatched, hidden, liked }

    private(set) var now: Now?
    private var count = 0

    /// - Returns: its id, to end it with.
    @discardableResult mutating func say(_ title: Listed, _ what: What, canUndo: Bool = true) -> Int {
        count += 1
        now = Now(id: count, title: title, what: what, canUndo: canUndo)
        return count
    }

    /// Its time is over. Another one may have taken its place.
    mutating func end(_ id: Int) { if now?.id == id { now = nil } }

    /// What takes it back in the library, or `nil` where nothing was done to that, or not yet. The note goes with it, so that works only once.
    mutating func undo() -> CoreCommand? {
        guard let now else { return nil }
        self.now = nil
        return switch now.what {
        case .kept: .removeFromLibrary(id: now.title.id)
        case .removed: .keepTitle(title: now.title)
        case .forgotten, .unlisted, .queued, .unqueued, .watched, .unwatched, .hidden, .liked: nil
        }
    }
}

extension KeptNote.What {
    var words: String {
        switch self {
        case .kept: tr("Added to your library")
        case .removed: tr("Removed from your library")
        case .forgotten: tr("Starts from the beginning next time")
        case .unlisted: tr("Removed from Continue watching")
        case .queued: tr("Added to your queue")
        case .unqueued: tr("Removed from your queue")
        case .watched: tr("Marked as watched")
        case .unwatched: tr("Marked as not watched")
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
    /// The title whose place is forgotten once the note is gone. The core can't bring a place back, so until then it is only out of sight.
    private(set) var forgetting: String?
    /// How many arrived. The library's icon jumps for each.
    private(set) var arrivals = 0
    /// Where the bar has the library.
    @ObservationIgnored let library = CardPlace()
    @ObservationIgnored private var ending: Task<Void, Never>?
    @ObservationIgnored private var leaving: Task<Void, Never>?
    /// Takes back what the note says, where the core has no command for that.
    @ObservationIgnored private var back: (() -> Void)?

    /// - Parameters:
    ///   - area: the picture that it comes out of. Without one there is only the note.
    ///   - wait: until a menu is out of the way.
    ///   - command: does the same for the title that is open, of which the core knows more.
    func keep(_ title: Listed, from area: CGRect?, after wait: Duration = .zero, by command: CoreCommand? = nil, with core: Core) {
        core.send(command ?? .keepTitle(title: title))
        say(title, .kept, with: core)
        fly(title, from: area, after: wait)
    }

    func remove(_ title: Listed, by command: CoreCommand? = nil, with core: Core) {
        core.send(command ?? .removeFromLibrary(id: title.id))
        say(title, .removed, with: core)
    }

    /// The viewer wants to begin again.
    func forget(_ title: Listed, with core: Core) { letGo(of: title, .forgotten, with: core) }

    /// The viewer doesn't want to go on. A title is in "Continue watching" for as long as it has a place.
    func unlist(_ title: Listed, with core: Core) { letGo(of: title, .unlisted, with: core) }

    private func letGo(of title: Listed, _ what: KeptNote.What, with core: Core) {
        say(title, what, with: core)
        forgetting = title.id
    }

    /// Something else was done with it.
    /// - Parameter undo: takes that back. `nil` where nothing can.
    func tell(_ title: Listed, _ what: KeptNote.What, with core: Core, undo: (() -> Void)?) {
        say(title, what, canUndo: undo != nil, with: core)
        back = undo
    }

    /// Before anything is played, and when another note comes: what waits for its note to end is done now.
    func settle(with core: Core) {
        guard let id = forgetting else { return }
        forgetting = nil
        core.send(.forgetProgress(id: id))
    }

    func undo(with core: Core) {
        ending?.cancel()
        leaving?.cancel()
        flight = nil
        forgetting = nil
        if let command = note.undo() { core.send(command) }
        back?()
        back = nil
    }

    func arrived(_ id: UUID) {
        guard flight?.id == id else { return }
        flight = nil
        arrivals += 1
    }

    private func say(_ title: Listed, _ what: KeptNote.What, canUndo: Bool = true, with core: Core) {
        settle(with: core)
        back = nil
        let id = note.say(title, what, canUndo: canUndo), isHeard = Device.readsScreenAloud
        var words = AttributedString(what.words)
        words.accessibilitySpeechAnnouncementPriority = .high
        ending?.cancel()
        ending = Task {
            // VoiceOver first reads the button's new name, and would drop this.
            if isHeard {
                do { try await Task.sleep(for: .milliseconds(600)) } catch { return }
                AccessibilityNotification.Announcement(words).post()
            }
            // Whoever hears it needs a while to get to its button.
            do { try await Task.sleep(for: .seconds(isHeard ? 20 : 4)) } catch { return }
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
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @ViewersEyes private var eyes

    var body: some View {
        let now = keeping.note.now
        ZStack(alignment: .bottom) {
            if let now {
                card(now, eyes(look.theme(tint: look.tint)))
                    .id(now.id)
                    .transition(reducesMotion ? .opacity : .scale(scale: 0.94, anchor: .bottom).combined(with: .opacity))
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
            Text(now.what.words).lettering(15, .semibold)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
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
