import Accessibility
import SwiftUI

/// What "Pick for me" picks from, and what runs past before it stops. Apart from the view, so that it can be tested.
struct Reel: Equatable {
    /// So many posters are in a run, with the one it stops on.
    static let length = 14

    /// The ones the viewer hasn't begun.
    let titles: [KeptTitle]

    init(_ titles: [KeptTitle]) { self.titles = titles.filter { $0.seen == .notStarted } }

    /// Any of them, but not the same one twice in a row.
    func winner(after last: String?, _ dice: inout some RandomNumberGenerator) -> KeptTitle? {
        titles.filter { $0.id != last }.randomElement(using: &dice) ?? titles.first
    }

    /// The posters from top to bottom. It runs down, so the winner is near the top, with one more above it for the moment in which it
    /// goes a little too far.
    /// - Parameters:
    ///   - ready: whose pictures are there. The others stay out of it. With fewer than two there is nothing to run.
    ///   - last: the one that is in the window, so the run begins with it.
    static func column(to winner: KeptTitle, from titles: [KeptTitle], ready: Set<String>, after last: KeptTitle? = nil,
                       _ dice: inout some RandomNumberGenerator) -> [KeptTitle] {
        let others = titles.filter { $0.id != winner.id && ready.contains($0.id) }.shuffled(using: &dice)
        guard others.count > 1 else { return [winner] }
        // A small library comes round again.
        var past = (0..<length - 1).map { others[$0 % others.count] }
        if let last {
            // Not the same one twice in a row.
            if past.last?.id == last.id { past.removeLast() }
            past.append(last)
        }
        return [past[0], winner] + past.dropFirst()
    }

    /// Where the winner is in it.
    static func place(in column: [KeptTitle]) -> Int { column.count > 1 ? 1 : 0 }
}

/// Over the library: its posters run down in one window and stop on a title for tonight. Nothing can make this take longer than two
/// seconds, and a tap ends it at once.
struct ReelPage: View {
    let reel: Reel
    let close: () -> Void

    private enum Step { case waiting, running, done }

    /// The last one, also after this page was closed.
    private static var last: String?
    /// How far it goes past the winner.
    private static let past = 8.0

    @State private var winner: KeptTitle?
    @State private var column: [KeptTitle] = []
    @State private var step = Step.waiting
    /// How far the column was moved down.
    @State private var offset = 0.0
    @State private var runs = 0
    /// The last run that began. The page appears again when one comes back from a title, and then stays as it was.
    @State private var begun = -1
    @State private var place = CardPlace()
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(Look.self) private var look
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.displayScale) private var scale
    @Environment(\.openTitle) private var openTitle
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private let gap = 10.0

    var body: some View {
        let isDone = step == .done, isLow = measures.pageHeight < 480
        let layout = isLow ? AnyLayout(HStackLayout(spacing: 28)) : AnyLayout(VStackLayout(spacing: 22))
        ZStack {
            theme.background.color.ignoresSafeArea()
                .contentShape(Rectangle())
                .onTapGesture { if isDone { close() } else { stop() } }
                .accessibilityHidden(true)
            layout {
                window
                VStack(spacing: 14) {
                    if let winner {
                        Text(tr("Tonight: \(winner.name)")).lettering(21, .bold).lineLimit(2, reservesSpace: !isLow).multilineTextAlignment(.center)
                            .accessibilityAddTraits(.isHeader)
                    }
                    buttons
                }
                .frame(maxWidth: 340)
                .opacity(isDone ? 1 : 0)
                .allowsHitTesting(isDone)
                .accessibilityHidden(!isDone)
                // They go at once, or the next one's name could be read before it runs.
                .animation(isDone ? .easeOut(duration: 0.2) : nil, value: isDone)
            }
            .padding(.horizontal, measures.margin)
            .padding(.bottom, measures.hasTopBar ? 0 : Measures.bar + measures.barBelow)
        }
        .overlay(alignment: .topTrailing) {
            IconButton(tr("Close"), .close, disc: theme.surface, action: close)
                .keyboardShortcut(.cancelAction)
                .padding(.trailing, measures.margin).padding(.top, 10)
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isModal)
        .task(id: runs) { await run() }
    }

    private var poster: CGSize {
        let room = measures.pageHeight - (measures.hasTopBar ? 0 : measures.safe.top + Measures.bar + measures.barBelow)
        let height = min(390 * measures.growth, max(140, measures.pageHeight < 480 ? room - 70 : room - 260)).rounded()
        return CGSize(width: (height / 1.5).rounded(), height: height)
    }

    /// One poster high. The column behind it is laid out once, and then only moves.
    private var window: some View {
        let poster = poster
        return Color.clear
            .frame(width: poster.width, height: poster.height)
            .overlay(alignment: .top) {
                VStack(spacing: gap) {
                    ForEach(Array(column.enumerated()), id: \.offset) { index, title in picture(title, poster) }
                }
                .fixedSize()
                .offset(y: offset)
                // The last one stays until the next run begins with it.
                .opacity(column.isEmpty ? 0 : 1)
                .id(runs)
            }
            .clipped()
            .tellsPlace()
            .environment(\.cardPlace, place)
            .contentShape(Rectangle())
            .onTapGesture { if step == .done { open() } else { stop() } }
            .accessibilityHidden(true)
    }

    private func picture(_ title: KeptTitle, _ size: CGSize) -> TitlePicture { TitlePicture(title: TitleRef(title), size: size, before: small(title)) }

    /// The poster that the library shows below this page. It stands in until the large one is there.
    private func small(_ title: KeptTitle) -> PageOrigin? {
        let title = TitleRef(title), size = PosterGrid(measures, theme).poster
        guard Pictures.shared.ready(TitlePictures.shared.search(for: .init(title, .poster)).address, Artwork.cut(size, .poster, scale: scale, theme)) != nil else { return nil }
        return PageOrigin(area: CGRect(origin: .zero, size: size), art: AnyView(TitlePicture(title: title, size: size)), corner: theme.posterCorner, poster: title.poster)
    }

    @ViewBuilder private var buttons: some View {
        let main = Button(action: play) { Caption(tr("Play"), .play) }, more = Button("See details", action: open)
        if core.givesSources {
            main.buttonStyle(.theme(.main, height: 50, fills: true)).keyboardShortcut(step == .done ? .defaultAction : nil)
        }
        HStack(spacing: 10) {
            more.buttonStyle(.theme(.quiet, height: 50, fills: true, padding: 10))
            Button("Pick again") { runs += 1 }.buttonStyle(.theme(.quiet, height: 50, fills: true, padding: 10))
        }
    }

    // MARK: The run

    private func run() async {
        guard begun != runs || step == .waiting else { return stop() }
        let isAgain = runs > 0
        begun = runs
        var dice = Dice(UUID().uuidString)
        guard let next = reel.winner(after: Self.last, &dice) else { return close() }
        Self.last = next.id
        step = .waiting
        if reducesMotion || Device.readsScreenAloud { return show(next) }

        // Those that can be shown at once come first.
        let size = poster, others = reel.titles.filter { $0.id != next.id }.shuffled(using: &dice), there = Set(others.filter { small($0) != nil }.map(\.id))
        let few = Array(([next] + others.filter { there.contains($0.id) } + others.filter { !there.contains($0.id) }).prefix(Reel.length))
        let ready = await pictures(of: few, size, atLeast: next.id)
        guard !Task.isCancelled else { return }
        let column = Reel.column(to: next, from: few, ready: ready, after: isAgain ? winner : nil, &dice), line = Double(size.height) + gap
        guard column.count > 1 else { return show(next) }
        let end = -Double(Reel.place(in: column)) * line
        (winner, self.column, offset) = (next, column, -Double(max(0, column.count - 1)) * line)
        // It has to be on screen in its first place before it can leave it.
        try? await Task.sleep(for: .milliseconds(30))
        guard !Task.isCancelled, step == .waiting else { return }
        step = .running
        let time = isAgain ? 0.7 : 1.3
        withAnimation(.timingCurve(0.12, 0.8, 0.2, 1, duration: time)) { offset = end + Self.past }
        do { try await Task.sleep(for: .seconds(time)) } catch { return }
        stop()
    }

    /// Also what a tap does while it runs.
    private func stop() {
        guard step == .running else { return }
        step = .done
        withAnimation(.spring(duration: 0.3, bounce: 0.25)) { offset = -Double(Reel.place(in: column)) * (Double(poster.height) + gap) }
        Feel.done.play()
    }

    /// Without a run.
    private func show(_ next: KeptTitle) {
        (winner, column, offset) = (next, [next], 0)
        withAnimation(.easeOut(duration: 0.2)) { step = .done }
        Task {
            // VoiceOver first reads that there is another page, and would drop this.
            try? await Task.sleep(for: .milliseconds(600))
            AccessibilityNotification.Announcement(tr("Tonight: \(next.name)")).post()
        }
    }

    /// Whose pictures are ready to be shown, large or small. It waits for them, but not long, and a little longer for the one it stops on.
    private func pictures(of titles: [KeptTitle], _ size: CGSize, atLeast winner: String) async -> Set<String> {
        let cut = Artwork.cut(size, .poster, scale: scale, theme)
        let wanted = titles.compactMap { title in TitlePictures.shared.search(for: .init(TitleRef(title), .poster)).address.map { (id: title.id, address: $0) } }
        let asking = wanted.map { title in Task { _ = await Pictures.shared.picture(title.address, cut) } }
        let known = Set(titles.filter { small($0) != nil }.map(\.id))
        func ready() -> Set<String> { known.union(wanted.filter { Pictures.shared.ready($0.address, cut) != nil }.map(\.id)) }
        for turn in 0..<35 {
            let there = ready()
            if there.count == wanted.count || Task.isCancelled || turn >= 15 && there.contains(winner) { break }
            try? await Task.sleep(for: .milliseconds(20))
        }
        asking.forEach { $0.cancel() }
        return ready()
    }

    // MARK: What can be done with it

    private func play() {
        guard let winner, step == .done else { return }
        stage.play(TitleRef(winner), with: core)
    }

    private func open() {
        guard let winner, step == .done else { return }
        let title = TitleRef(winner), size = poster
        openTitle(title, from: place.area.map {
            PageOrigin(area: $0, art: AnyView(picture(winner, size)), corner: theme.posterCorner, poster: title.poster, tint: PageOrigin.tint(of: title.poster, on: look))
        })
    }
}
