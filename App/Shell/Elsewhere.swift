import Observation
import SwiftUI

/// Notices when the viewer went on with something on another device, so that this one can offer to take over from there.
///
/// Apple's own way of handing things over, Handoff, only works between apps that the same developer signed, and PPlay on a Mac and
/// on an iPad never are. The account knows where the viewer is in every film, whatever signed the app. Main thread only.
@MainActor @Observable
final class Elsewhere {
    static let shared = Elsewhere()

    /// What was watched there last. `nil` when that was here.
    private(set) var found: KeptTitle?

    @ObservationIgnored private let defaults: UserDefaults
    /// Whose list this device knows, and every place in it.
    @ObservationIgnored private var known: Known?
    /// What played here last, and until when its place still moves because of that.
    @ObservationIgnored private var own: (title: String, until: Date?)?

    /// Nothing in it says what was watched.
    private struct Known: Codable, Equatable {
        var owner: String
        var places: Set<String>
    }

    private static let key = "KnownPlaces", openKey = "OpenPlace"
    /// The last place is written down a moment after the film has closed.
    private static let settles: TimeInterval = 20

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        known = defaults.data(forKey: Self.key).flatMap { try? JSONDecoder().decode(Known.self, from: $0) }
        // Still there when PPlay ended in the middle of it. What was saved then is in the very first list, and what comes later is from elsewhere.
        if let title = defaults.string(forKey: Self.openKey) { own = (title, .distantPast) }
    }

    /// Something plays here, so what moves now moves because of that.
    func plays(_ title: String) {
        found = nil
        let title = Self.mark(title)
        own = (title, nil)
        defaults.set(title, forKey: Self.openKey)
    }

    /// Looks at what the viewer is in the middle of, the last one first. Not while something plays here.
    /// - Parameter owner: whose it is. `nil` for a guest, whose places no other device knows.
    func look(at kept: [KeptTitle], of owner: String?, now: Date = Date()) {
        guard let owner else {
            found = nil
            return keep(nil)
        }
        // An account that has just signed in, or its list is still on its way.
        guard let first = kept.first else { return }
        let before = known, isOwn = self.isOwn(first, now)
        keep(Known(owner: owner, places: Set(kept.map(Self.place))))
        guard let before, before.owner == owner, !isOwn else { return found = nil }
        // Whoever has only a new episode waiting, or finished one, isn't in the middle of anything.
        if HomeKept(title: first).hasStarted, !before.places.contains(Self.place(first)) {
            found = first
        } else if found?.id != first.id || found?.video != first.video { found = nil }
    }

    private func isOwn(_ title: KeptTitle, _ now: Date) -> Bool {
        guard let last = own else { return false }
        if last.until == nil {
            // It has just closed.
            own?.until = now.addingTimeInterval(Self.settles)
            defaults.removeObject(forKey: Self.openKey)
        } else if last.until == .distantPast {
            own = nil
            defaults.removeObject(forKey: Self.openKey)
        } else if let until = last.until, until < now {
            own = nil
            return false
        }
        return last.title == Self.mark(title.id)
    }

    /// The viewer doesn't want to go on with it here.
    func close() { found = nil }

    #if DEBUG
    func pretend(_ title: KeptTitle) { found = title }
    #endif

    private func keep(_ next: Known?) {
        guard next != known else { return }
        known = next
        if let next, let data = try? JSONEncoder().encode(next) { defaults.set(data, forKey: Self.key) } else { defaults.removeObject(forKey: Self.key) }
    }

    /// In thousandths, because the account counts a little differently than this device.
    private static func place(_ title: KeptTitle) -> String { mark("\(title.id) \(title.video ?? "") \(Int((title.progress * 1000).rounded()))") }

    /// Not Swift's own hash, which is another one at each start.
    private static func mark(_ text: String) -> String {
        String(text.utf8.reduce(UInt64(14_695_981_039_346_656_037)) { ($0 ^ UInt64($1)) &* 1_099_511_628_211 }, radix: 36)
    }
}

struct LooksElsewhere: ViewModifier {
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage

    private struct Turn: Equatable {
        var playing: String?
        var kept: [KeptTitle] = []
        var owner: String?
        var isReady = false
    }

    func body(content: Content) -> some View {
        content.onChange(of: turn, initial: true) { _, now in
            if let playing = now.playing { Elsewhere.shared.plays(playing) } else if now.isReady { Elsewhere.shared.look(at: now.kept, of: now.owner) }
        }
    }

    /// While something plays its place changes all the time, and that isn't even looked at.
    private var turn: Turn {
        if let showing = stage.showing { return Turn(playing: showing.title?.id ?? "") }
        guard core.phase == .ready, core.account.state != .signingIn else { return Turn() }
        return Turn(kept: core.continueWatching, owner: core.account.state == .signedIn ? HomeShown.owner(email: core.account.email) : nil, isReady: true)
    }
}

/// On Home: goes on where the other device stopped.
struct ElsewhereCard: View {
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage

    var body: some View {
        if let title = Elsewhere.shared.found {
            // As it is now, with what Home knows about it.
            let kept = HomeShelf.shared.part(nil).kept.first { $0.id == title.id } ?? HomeKept(title: title)
            ShortCard(icon: .play, title: tr("Go on with \(title.name)"), text: kept.detail.map { tr("\($0). You were watching it on another device.") } ?? tr("You were watching it on another device."),
                      act: (tr("Continue"), { stage.play(kept.next, about: kept.film, with: core) }), close: { Elsewhere.shared.close() })
        }
    }
}
