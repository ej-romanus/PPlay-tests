import SwiftUI

// What a title's page is put together from, apart from its episodes.

// MARK: Play and where it plays from

struct TitlePlayButton: View {
    /// With the film or episode that it plays.
    let title: TitleRef
    let sources: TitleSources
    let label: String
    /// The same in full words.
    let spoken: String
    let isOverHero: Bool
    let play: () -> Void
    let findAddon: () -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        // Where nothing can play without another add-on, that is the thing to do.
        let isHere = Downloads.shared.items.finished(title) != nil, lacks = sources.lacksAddons && !isHere, label = lacks ? tr("Find an add-on") : label
        Button(action: lacks ? findAddon : play) { Caption(label, lacks ? .plus : .play) }
            .accessibilityLabel(lacks ? label : spoken)
            // Whoever taps by voice says what stands there.
            .accessibilityInputLabels(lacks ? [label] : [label, spoken])
            // The same as on Home.
            .buttonStyle(.theme(isOverHero ? .heroMain : .main, height: 54, fills: !isOverHero, padding: isOverHero ? 26 : 14, isPill: measures.hasTopBar))
            // The words stay on one line, and beyond this they would be cut.
            .dynamicTypeSize(...DynamicTypeSize.accessibility3)
            .disabled(sources.isHopeless && !isHere && !lacks)
    }
}

/// How far the viewer is in what Continue plays.
struct TitlePlaceLine: View {
    /// What plays, so that the line knows where it was.
    let id: String
    let part: Double
    /// "29 min left"
    let words: String
    /// The same in full words.
    let spoken: String
    let isOverHero: Bool
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        // Very large letters need the whole width.
        let isLarge = textSize.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            GeometryReader { area in
                ZStack(alignment: .leading) {
                    Capsule().fill(isOverHero ? theme.rest : theme.line)
                    MovingLine(id: id, part: part) { FilledPart(part: $0, width: area.size.width, tone: isOverHero ? theme.heroPlay : theme.progress) }
                }
            }
            .frame(height: 4)
            .frame(minWidth: 70, maxWidth: isOverHero ? 170 : .infinity)
            if !words.isEmpty {
                Text(words).lettering(15, .semibold).foregroundStyle(isOverHero ? theme.heroMuted : theme.muted).lineLimit(isLarge ? 2 : 1).layoutPriority(1)
            }
        }
        .frame(maxWidth: isOverHero ? 440 : .infinity, alignment: .leading)
        .accessibilityElement()
        .accessibilityLabel(words.isEmpty ? tr("\(part.formatted(.percent.precision(.fractionLength(0)))) watched") : spoken)
    }
}

/// "Ends at 10:41 PM", if it is started now. It is only worked out when the clock goes to the next minute.
struct EndsLine: View {
    let seconds: Double
    @State private var words: String
    @Environment(\.scenePhase) private var phase

    private struct Now: Equatable {
        var seconds: Double
        var isActive: Bool
    }

    init(seconds: Double) {
        self.seconds = seconds
        // Its length decides whether something stands beside it, so it has its words from the start.
        _words = State(initialValue: Self.words(seconds))
    }

    private static func words(_ seconds: Double) -> String {
        tr("Ends at \(Date.now.addingTimeInterval(seconds).formatted(date: .omitted, time: .shortened))")
    }

    var body: some View {
        Text(words).lettering(14, .medium).lineLimit(1)
            .task(id: Now(seconds: seconds, isActive: phase == .active)) {
                while !Task.isCancelled {
                    words = Self.words(seconds)
                    try? await Task.sleep(for: .seconds(60 - Calendar.current.component(.second, from: .now)))
                }
            }
    }
}

/// Which source Play starts, and the way to another one.
struct TitleSourceLine: View {
    let title: TitleRef
    let sources: TitleSources
    /// "S1 E2"
    let episode: String?
    /// The same in full words.
    let spoken: String?
    /// "Comes out on March 14", for a film that nobody can have yet.
    var coming: String?
    let isOverHero: Bool
    let choose: () -> Void
    let askAgain: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize

    private struct Words {
        var small, large: String
        /// `small` in full words, where it isn't said as it is written.
        var spoken: String?
        /// How many add-ons `small` speaks of.
        var count: Int?
        /// Shown with its badges instead of `large`.
        var choice: SourceChoice?
        var action: String?
        var act: () -> Void = {}
    }

    var body: some View {
        let words = words
        Button(action: words.act) {
            if isOverHero { inOneLine(words) } else { inABox(words) }
        }
        .buttonStyle(.press)
        .disabled(words.action == nil)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel([words.spoken ?? words.small, words.large].joined(separator: ", "))
        .accessibilityHint(words.action ?? "")
        .accessibilityAddTraits(words.action == nil ? [] : .isButton)
        .accessibilityAction { if words.action != nil { words.act() } }
        .showsBadgeNames(standsOutside: true)
    }

    private var words: Words {
        let name = episode.map { tr("Source for \($0)") } ?? tr("Source"), full = spoken.map { tr("Source for \($0)") }
        // Play starts that one, unless another is picked from the add-ons.
        if Downloads.shared.items.finished(title) != nil {
            if case .found = sources.step { return Words(small: name, large: tr("Downloaded"), spoken: full, action: tr("Change"), act: choose) }
            return Words(small: name, large: tr("Downloaded"), spoken: full)
        }
        return switch sources.step {
        case .asking(let count): Words(small: count == 0 ? tr("Asking your add-ons") : tr("Asking \(TitleWords.addons(count))"), large: tr("Looking for a source"), count: count == 0 ? nil : count)
        case .found(let choice): Words(small: DearData.shared.limit == .none ? name : tr("\(name) on mobile data"), large: choice.short, spoken: DearData.shared.limit == .none ? full : full.map { tr("\($0) on mobile data") }, choice: choice, action: tr("Change"), act: choose)
        case .elsewhere(let count): Words(small: tr("Asked \(TitleWords.addons(count))"), large: tr("Only in the browser"), count: count, action: tr("Show"), act: choose)
        // None of them is for a title of this type.
        case .nothing(0): coming == nil ? Words(small: name, large: tr("No source found"), spoken: full, action: tr("Try again"), act: askAgain)
            : Words(small: name, large: tr("Not out yet"), spoken: full)
        // Asking again brings nothing before the day.
        case .nothing(let count) where coming != nil: Words(small: tr("Asked \(TitleWords.addons(count))"), large: tr("Not out yet"), count: count)
        case .nothing(let count): Words(small: tr("Asked \(TitleWords.addons(count))"), large: tr("No source found"), count: count, action: tr("Try again"), act: askAgain)
        // The button above has the way on.
        case .noAddons(let hasPages): hasPages ? Words(small: tr("No add-on has sources yet"), large: tr("Only in the browser"), action: tr("Show"), act: choose)
            : Words(small: name, large: tr("No add-on has sources yet"), spoken: full)
        }
    }

    private func inABox(_ words: Words) -> some View {
        let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 12))
        return layout {
            VStack(alignment: .leading, spacing: 1) {
                Text(words.small).lettering(13).foregroundStyle(theme.muted).rolls(words.count)
                if let choice = words.choice { ChosenSource(choice: choice, muted: theme.muted) } else { Text(words.large).lettering(15, .semibold) }
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            if let action = words.action { Text(action).lettering(15, .semibold).foregroundStyle(theme.ink).multilineTextAlignment(.trailing) }
        }
        .foregroundStyle(theme.text)
        .padding(.horizontal, 15).padding(.vertical, 8)
        .frame(minHeight: 56)
        .background(theme.surface, in: .rect(cornerRadius: min(theme.corner, 28)))
    }

    private func inOneLine(_ words: Words) -> some View {
        HStack(spacing: 8) {
            Text(words.small).foregroundStyle(theme.heroMuted).rolls(words.count)
            if let choice = words.choice {
                // As much of it as there is room for.
                ViewThatFits(in: .horizontal) {
                    ChosenSource(choice: choice, muted: theme.heroMuted).fixedSize()
                    Text(words.large).lettering(15, .semibold)
                }
            } else { Text(words.large).lettering(15, .semibold) }
            // Without a word of its own the small arrow says that there is a list.
            if words.action == tr("Change") { IconView(.down, size: 17) }
            else if let action = words.action { Text(action).lettering(15, .bold).underline().padding(.leading, 6) }
        }
        .lettering(15)
        .lineLimit(1)
        .foregroundStyle(theme.heroText)
        .frame(minHeight: 44)
    }
}

/// What Play would start: "4K", how it was compressed, its picture, its sound and its size.
private struct ChosenSource: View {
    let choice: SourceChoice
    let muted: Tone

    var body: some View {
        Wrap(gap: 9, lineGap: 3) {
            if choice.facts.quality != .unknown { Text(choice.facts.qualityName).lettering(15, .bold) }
            ForEach(Array(choice.facts.badges.enumerated()), id: \.offset) { _, badge in FormatBadgeView(badge, size: 15) }
            if let size = choice.sizeName { Text(size).lettering(15, .semibold) }
            if choice.isForeign, let spoken = choice.spoken { Text(spoken).lettering(15).foregroundStyle(muted) }
        }
    }
}

// MARK: What it is about

/// The description, and a way to the rest of a long one.
struct Synopsis: View {
    let text: String
    let size: Double
    let lines: Int
    /// A tap on it opens the rest beside it, because there is no room to grow over artwork, and none for a line more.
    let opensAside: Bool
    @State private var isOpen = false
    /// How high it is with so many lines, and with all of them.
    @State private var short = 0.0
    @State private var whole = 0.0
    @Environment(\.theme) private var theme

    /// One line more takes no more room than the way to it.
    static func fits(_ whole: Double, short: Double, lines: Int) -> Bool { whole <= short * Double(lines + 1) / Double(lines) + 4 }

    var body: some View {
        let isShort = whole > short + 1 && (opensAside || !Self.fits(whole, short: short, lines: lines))
        VStack(alignment: .leading, spacing: 0) {
            Group {
                if !opensAside { words.lineLimit(isOpen && isShort ? nil : isShort ? lines : lines + 1) }
                else if isShort { aside }
                else { words.lineLimit(lines) }
            }
                .background(alignment: .top) {
                    measured(nil) { whole = $0 }
                    measured(lines) { short = $0 }
                }
            if isShort, !opensAside { more }
        }
    }

    private func measured(_ lines: Int?, _ tell: @escaping (Double) -> Void) -> some View {
        words.lineLimit(lines).fixedSize(horizontal: false, vertical: true).hidden().accessibilityHidden(true)
            .onGeometryChange(for: Double.self) { Double($0.size.height) } action: { tell($0) }
    }

    private var words: some View {
        Text(text).lettering(size).lineSpacing((size * 0.15).rounded()).multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
    }

    private var more: some View {
        Button { isOpen.toggle() } label: {
            Text(isOpen ? tr("Less") : tr("More", "story")).lettering(size - 1, .bold).foregroundStyle(theme.ink)
                .frame(minWidth: 44, minHeight: 44, alignment: .leading)
        }
        .buttonStyle(.press)
        .accessibilityLabel(isOpen ? tr("Show less of the description") : tr("Show the whole description"))
    }

    private var aside: some View {
        Button { isOpen = true } label: { words.lineLimit(lines) }
            .buttonStyle(.press)
            .accessibilityLabel(text)
            .accessibilityHint(tr("Show the whole description"))
            .popover(isPresented: $isOpen) {
                ScrollView { words.padding(20) }
                    .scrollBounceBehavior(.basedOnSize)
                    .frame(width: 420)
                    .frame(maxHeight: 420)
                    .foregroundStyle(theme.text)
                    .environment(\.theme, theme)
                    .presentationBackground(theme.sheet.color)
            }
    }
}

/// When a series goes on, and the way to be told of it.
struct ComingLine: View {
    enum Offer { case ask, told }

    let text: String
    /// Not where it stands beside other things.
    var hasMargin = true
    /// Keeps the series in the library, whose new episodes are told. `nil` for a film.
    var keep: (() -> Void)?
    private let notices = Notices.shared
    /// The viewer asked for it here.
    @State private var isTold = false
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    /// `nil` where there is nothing to turn on, or where that was done before.
    static func offer(isSeries: Bool, wanted: Set<Notices.Subject>, isTold: Bool) -> Offer? {
        guard isSeries else { return nil }
        return !wanted.contains(.episodes) ? .ask : isTold ? .told : nil
    }

    var body: some View {
        let line = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0)) : AnyLayout(HStackLayout(spacing: 16))
        line {
            HStack(spacing: 9) {
                IconView(.calendar, size: 20).foregroundStyle(theme.ink)
                Text(text).lettering(16, .semibold)
            }
            .accessibilityElement(children: .combine)
            switch Self.offer(isSeries: keep != nil, wanted: notices.wanted, isTold: isTold) {
            case .ask:
                Button(action: ask) { Caption(tr("Tell me"), .bell, size: 18).lettering(16, .semibold).foregroundStyle(theme.ink).frame(minHeight: 44) }
                    .buttonStyle(.press)
                    .accessibilityHint("Turns on notifications for new episodes of the series in your library")
            case .told: Caption(tr("You’ll be told"), .check, size: 18).lettering(16, .semibold).foregroundStyle(theme.muted).frame(minHeight: 44)
            case nil: EmptyView()
            }
        }
        .feels(.done, when: isTold)
        .padding(.horizontal, hasMargin ? measures.margin : 0)
    }

    private func ask() {
        keep?()
        isTold = true
        Task {
            await notices.set(.episodes, true)
            guard notices.isRefused else { return }
            isTold = false
            // Its page says how to allow it.
            places.open(.notices)
        }
    }
}

// MARK: Library, trailer, watched

struct TitleAction: Identifiable {
    let name: String
    let icon: Icon
    var isOn = false
    var hint = ""
    /// The same for what takes the other's place, such as "Add to library" and "In library".
    var slot = 0
    /// In its name, such as how much of a download is here.
    var percent: Int?
    /// It was asked for, and isn't there yet.
    var isOnItsWay = false
    let act: () -> Void

    var id: Int { slot }

    /// Two are always there, as they help to decide. The others wait in the menu until they say something about the title: that it was
    /// watched, is in the queue or is downloaded.
    var isInMenu: Bool { slot > 1 && !isOn && !isOnItsWay }
}

/// Everything else one can do with a title.
private struct TitleMoreMenu<Face: View>: View {
    let actions: [TitleAction]
    var download: TitleDownload?
    var hdrFrames: TitleHDRFrames?
    let share: TitleRef
    @ViewBuilder let face: Face

    var body: some View {
        let others = actions.filter { $0.slot > 1 }
        Menu {
            ForEach(others.filter(\.isInMenu)) { line($0) }
            if let download { TitleDownloadReader(source: download) { if $0.isInMenu { line($0) } } }
            if let hdrFrames {
                TitleHDRFramesReader(source: hdrFrames) { if $0.isInMenu { line($0) } }
                HDRPicturesButton(title: hdrFrames.title, id: hdrFrames.title.id, name: hdrFrames.name, core: hdrFrames.core)
            }
            if let page = share.page {
                ShareLink(item: page, subject: Text(share.name)) { Label { Text("Share") } icon: { Image("icon-\(Icon.link.rawValue)") } }
            }
        } label: {
            face
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .accessibilityLabel("More")
        // Its button comes out of the menu, and hasn't been there to feel the change itself.
        .onChange(of: others.filter(\.isOn).count) { old, new in if new > old { Feel.done.play() } }
    }

    private func line(_ action: TitleAction) -> some View { MenuButton(action.name, action.icon, act: action.act) }
}

/// What a film that was watched to its end changes, one sees once its page is back.
@MainActor private func changing(_ icon: Icon, size: Double) -> some View {
    CatchesUp(value: icon, motion: .spring(duration: 0.34, bounce: 0.5), content: { ChangingIcon($0, size: size) })
}

/// An icon above a word, side by side. Very large text gets a line for each.
struct TitleActionRow: View {
    let actions: [TitleAction]
    /// `nil` for a series, whose episodes have it in their menus.
    var download: TitleDownload?
    /// `nil` for a series or when no add-on provides sources.
    var hdrFrames: TitleHDRFrames?
    let share: TitleRef
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let isLarge = textSize.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .top, spacing: 0))
        layout {
            ForEach(actions.filter { !$0.isInMenu }) { button($0, isLarge) }
            // Always there, as this is what one takes along.
            if let download { TitleDownloadReader(source: download) { button($0, isLarge) } }
            if let hdrFrames { TitleHDRFramesReader(source: hdrFrames) { if !$0.isInMenu { button($0, isLarge) } } }
            TitleMoreMenu(actions: actions, hdrFrames: hdrFrames, share: share) { face(TitleAction(name: tr("More"), icon: .more) {}, isLarge) }.buttonStyle(.press)
        }
    }

    private func button(_ action: TitleAction, _ isLarge: Bool) -> some View {
        Button(action: action.act) { face(action, isLarge) }
            .buttonStyle(.press)
            .feelsDone(action.isOn)
            .accessibilityHint(action.hint)
    }

    private func face(_ action: TitleAction, _ isLarge: Bool) -> some View {
        let layout = isLarge ? AnyLayout(HStackLayout(spacing: 12)) : AnyLayout(VStackLayout(spacing: 6))
        return layout {
            changing(action.icon, size: 25).frame(height: isLarge ? nil : 28).foregroundStyle(action.isOn ? theme.ink : theme.text)
            // One long word gets smaller instead of a break in its middle.
            Text(action.name).lettering(13, .semibold).lineLimit(action.name.contains(" ") ? 2 : 1).minimumScaleFactor(0.7).multilineTextAlignment(isLarge ? .leading : .center)
                .fixedSize(horizontal: false, vertical: !isLarge).rolls(action.percent)
        }
        .foregroundStyle(theme.text)
        .padding(.horizontal, isLarge ? 8 : 2)
        // From the top, or an icon would stand higher as soon as its name takes two lines.
        .padding(.top, isLarge ? 0 : 4)
        .frame(maxWidth: .infinity, minHeight: 58, alignment: isLarge ? .leading : .top)
        .contentShape(Rectangle())
    }
}

/// The same over artwork, beside Play.
struct TitleActionButtons: View {
    let actions: [TitleAction]
    var download: TitleDownload?
    var hdrFrames: TitleHDRFrames?
    let share: TitleRef
    let hasNames: Bool
    @Environment(\.measures) private var measures

    var body: some View {
        ForEach(actions.filter { !$0.isInMenu }) { button($0) }
        if let download { TitleDownloadReader(source: download) { if !$0.isInMenu { button($0) } } }
        if let hdrFrames { TitleHDRFramesReader(source: hdrFrames) { if !$0.isInMenu { button($0) } } }
        TitleMoreMenu(actions: actions, download: download, hdrFrames: hdrFrames, share: share) { IconView(.more, size: 23) }
            .buttonStyle(style)
            .fixedSize()
    }

    /// The same shape as on Home.
    private var style: ThemeButtonStyle { ThemeButtonStyle(look: .hero, height: 54, padding: 16, isPill: measures.hasTopBar) }

    /// As `Caption` has it.
    private func caption(_ action: TitleAction) -> some View {
        HStack(spacing: 9) {
            changing(action.icon, size: 23)
            Text(action.name).rolls(action.percent)
        }
    }

    private func button(_ action: TitleAction) -> some View {
        Button(action: action.act) {
            if hasNames { caption(action).monospacedDigit() } else { changing(action.icon, size: 23) }
        }
        .buttonStyle(style)
        .feelsDone(action.isOn)
        .accessibilityLabel(action.name)
        .accessibilityHint(action.hint)
        .helped(hasNames ? "" : action.name)
    }
}

// MARK: While it loads

/// In the place of something that is still on its way, and as large.
struct TitleBlank: View {
    var width: Double?
    let height: Double
    @Environment(\.theme) private var theme

    var body: some View {
        RoundedRectangle(cornerRadius: min(theme.smallCorner, height / 2)).fill(theme.surface)
            .frame(maxWidth: width ?? .infinity)
            .frame(height: height)
            .accessibilityHidden(true)
    }
}

/// Four lines of text.
struct TitleBlankText: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            ForEach(0..<3, id: \.self) { _ in TitleBlank(height: 14) }
            TitleBlank(width: 180, height: 14)
        }
        .breathes()
        .padding(.vertical, 4)
    }
}

/// In the place of a placeholder when an add-on takes long, and as high.
struct SlowLine: View {
    var height = 44.0
    let askAgain: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 14) {
            Text(tr("This is taking longer than usual.")).lettering(15).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
            WordButton(tr("Try again"), size: 15, action: askAgain).fixedSize()
        }
        .frame(minHeight: height)
        .transition(.opacity)
        .onAppear { AccessibilityNotification.Announcement(tr("This is taking longer than usual.")).post() }
    }
}
