import SwiftUI

/// What the screen can do with the film, what plays and when it ends in the middle, and the way out.
struct TopBar<Routes: View>: View {
    let model: PlayerModel
    let sleep: SleepTimer
    let about: FilmAbout
    let layout: PlayerLayout
    /// Changes with everything the viewer does.
    let touched: Date
    let touch: () -> Void
    let act: (PlayerButton) -> Void
    let onMore: () -> Void
    let onLabels: () -> Void
    let onClose: () -> Void
    /// Buttons that the system draws, such as the one for AirPlay.
    @ViewBuilder let routes: Routes
    @AppStorage(PlayerButtons.key) private var kept = ""

    var body: some View {
        let shown = PlayerButtons(kept).shown
        Group {
            if layout.isCompact {
                VStack(spacing: 2) {
                    buttons(shown)
                    words
                }
            } else {
                buttons(shown).overlay { words.padding(.horizontal, Double(max(2, count(shown))) * 54) }
            }
        }
        .foregroundStyle(.white)
        .clearOfWindowButtons()
        .padding(.horizontal, layout.side - 6)
        .padding(.top, layout.top)
    }

    private var hasWindow: Bool { model.smallWindow != .unavailable }

    /// How many stand on the left. The title is in the middle of the bar, so it needs the same room on both sides.
    private func count(_ shown: Set<PlayerButton>) -> Int {
        #if os(iOS)
        PlayerButton.top.filter { shown.contains($0) && ($0 != .window || hasWindow) && ($0 != .fill || !layout.isTall) }.count + (Sideways.shared.isHeld ? 1 : 0)
        #else
        1 + (hasWindow && shown.contains(.window) ? 1 : 0) + (shown.contains(.turn) ? 1 : 0)
        #endif
    }

    private func buttons(_ shown: Set<PlayerButton>) -> some View {
        HStack(spacing: layout.isCompact ? 4 : 8) {
            #if os(iOS)
            if shown.contains(.airplay) { routes }
            #else
            routes
            #endif
            if hasWindow, shown.contains(.window) {
                FilmButton(model.smallWindow == .open ? tr("Leave Picture in Picture") : tr("Picture in Picture"), .pip, layout) {
                    model.toggleSmallWindow()
                    touch()
                }
            }
            #if os(iOS)
            if layout.isCompact, !Device.canHavePointer, shown.contains(.fill) {
                FilmButton(tr("Watch sideways"), .fill, layout) { Sideways.shared.turn(); touch() }
            }
            if Sideways.shared.isHeld { FilmButton(tr("Watch upright"), .turn, layout) { Sideways.shared.turnBack(); touch() } }
            if !layout.isTall, shown.contains(.fill) {
                FilmButton(model.choices.fills ? tr("Fit to screen") : tr("Fill screen"), .fill, layout) {
                    model.setFills(!model.choices.fills)
                    touch()
                }
            }
            #endif
            if shown.contains(.turn) { FilmButton(PlayerButton.turn.name, .turn, layout) { act(.turn) } }
            Spacer(minLength: 0)
            FilmButton(tr("More"), .more, layout, action: onMore)
            FilmButton(tr("Close"), .close, layout, action: onClose)
        }
    }

    /// An upright iPhone has more room below than beside.
    @ViewBuilder private var title: some View {
        if !layout.isCompact {
            Text([about.title, about.detail.map(PlayerWords.episode)].compactMap { $0 }.joined(separator: "  ")).lettering(layout.isBig ? 18 : 16, .bold).lineLimit(1)
        } else if let detail = about.detail {
            VStack(spacing: 1) {
                Text(about.title).lettering(16, .bold)
                Text(PlayerWords.episode(detail)).lettering(15, .semibold)
            }
            .lineLimit(1)
        } else {
            Text(about.title).lettering(16, .bold).lineLimit(2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
        }
    }

    private var words: some View {
        VStack(spacing: 1) {
            title
                .minimumScaleFactor(0.85)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel([about.title, about.detail].compactMap { $0 }.joined(separator: ", "))
                .accessibilityAddTraits(.isHeader)
            HStack(spacing: 8) {
                EndsAt(model: model, touched: touched)
                if let left = sleep.left {
                    HStack(spacing: 5) {
                        IconView(.moon, size: 14)
                        Text(tr("\(left) min")).lineLimit(1)
                    }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(tr("Stops in \(count: left) minutes"))
                }
                Labels(model: model, isFirst: model.duration <= 0 && sleep.left == nil, onTap: onLabels)
            }
            .lettering(13, .medium)
            .fixedSize()
        }
        .onFilm()
    }
}

/// "4K", Dolby's mark with "Vision", and the same mark with "Atmos". A tap opens More, which says which player has the film and why.
private struct Labels: View {
    let model: PlayerModel
    /// Nothing stands before them on their line.
    let isFirst: Bool
    let onTap: () -> Void
    @State private var labels: [FormatBadge] = []

    private struct Change: Equatable {
        var isReady, usesApple: Bool
        var sound: Int?
    }

    var body: some View {
        Button(action: onTap) {
            HStack(spacing: 8) {
                ForEach(Array(labels.enumerated()), id: \.element.words) { place, label in
                    if place > 0 || !isFirst { Dot() }
                    FormatBadgeView(label, size: 13).lineLimit(1)
                }
            }
            // Room for a finger, that nothing else has to make way for.
            .padding(.vertical, 13)
            .contentShape(Rectangle())
        }
        .buttonStyle(.bareWords)
        .padding(.vertical, -13)
        .opacity(labels.isEmpty ? 0 : 1)
        .allowsHitTesting(!labels.isEmpty)
        .accessibilityHidden(labels.isEmpty)
        .accessibilityLabel(labels.map(\.words).joined(separator: ", "))
        .accessibilityHint("Shows which player has the film")
        .showsBadgeNames()
        // The players only say what they do when they are asked. The sound can start a moment after the picture.
        .task(id: Change(isReady: model.showing, usesApple: model.usesApple, sound: model.audio.first(where: \.selected)?.id)) {
            guard model.showing else { return }
            for wait in [0.1, 1, 3] {
                try? await Task.sleep(for: .seconds(wait))
                guard !Task.isCancelled else { return }
                model.refreshInfo()
                try? await Task.sleep(for: .milliseconds(150))
                let now = FilmLabels.all(model.info?.rows ?? [], track: model.audio.first(where: \.selected)?.sound)
                if !now.isEmpty, now != labels { labels = now }
            }
        }
    }
}

/// Worked out again once a minute and whenever something changes, not each time the film moves on.
private struct EndsAt: View {
    let model: PlayerModel
    let touched: Date
    @State private var words = ""

    private struct Change: Equatable {
        var duration, speed: Double
        var paused: Bool
        var touched: Date
    }

    var body: some View {
        Text(words).lineLimit(1)
            .task(id: Change(duration: model.duration, speed: model.choices.speed, paused: model.paused, touched: touched)) {
                while !Task.isCancelled {
                    let end = TimelinePlace.end(from: .now, time: model.time, duration: model.duration, speed: model.choices.speed)
                    words = end.map { tr("Ends at \($0.formatted(date: .omitted, time: .shortened))") } ?? ""
                    try? await Task.sleep(for: .seconds(60))
                }
            }
    }
}

private extension View {
    /// An iPad's windows can have buttons of their own in the top corner.
    @ViewBuilder func clearOfWindowButtons() -> some View {
        #if os(iOS)
        if #available(iOS 26.0, *), UIDevice.current.userInterfaceIdiom == .pad {
            containerCornerOffset(.leading, sizeToFit: true)
        } else {
            self
        }
        #else
        self
        #endif
    }
}
