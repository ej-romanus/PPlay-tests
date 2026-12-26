import SwiftUI

/// Close, what plays and when it ends, and what the screen can do with it.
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
    let onClose: () -> Void
    /// Buttons that the system draws, such as the one for AirPlay.
    @ViewBuilder let routes: Routes
    @AppStorage(PlayerButtons.key) private var kept = ""

    var body: some View {
        let shown = PlayerButtons(kept).shown
        HStack(alignment: layout.isCompact ? .top : .center, spacing: layout.isCompact ? 4 : 8) {
            FilmButton("Close", .close, layout, action: onClose)
            words.frame(maxWidth: .infinity, alignment: .leading)
            #if os(iOS)
            if shown.contains(.airplay) { routes }
            #else
            routes
            #endif
            if model.smallWindow != .unavailable, shown.contains(.window) {
                FilmButton(model.smallWindow == .open ? "Leave Picture in Picture" : "Picture in Picture", .pip, layout) {
                    model.toggleSmallWindow()
                    touch()
                }
            }
            #if os(iOS)
            if !layout.isTall, shown.contains(.fill) {
                FilmButton(model.choices.fills ? "Fit to screen" : "Fill screen", .fill, layout) {
                    model.setFills(!model.choices.fills)
                    touch()
                }
            }
            #endif
            if shown.contains(.turn) { FilmButton(PlayerButton.turn.name, .turn, layout) { act(.turn) } }
            FilmButton("More", .more, layout, action: onMore)
        }
        .foregroundStyle(.white)
        .clearOfWindowButtons()
        .padding(.horizontal, layout.side - 6)
        .padding(.top, layout.top)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(about.title).lettering(layout.isBig ? 19 : 17, .bold).lineLimit(1).accessibilityAddTraits(.isHeader)
            let small = layout.isCompact ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0)) : AnyLayout(HStackLayout(spacing: 16))
            small {
                if let detail = about.detail { Text(detail).lineLimit(1) }
                HStack(spacing: 14) {
                    EndsAt(model: model, touched: touched)
                    if let left = sleep.left {
                        HStack(spacing: 5) {
                            IconView(.moon, size: 15)
                            Text("\(left) min").lineLimit(1)
                        }
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel("Stops in \(left) minutes")
                    }
                    if !layout.isCompact { ChapterNow(model: model) }
                }
                .layoutPriority(1)
            }
            .lettering(14)
            .foregroundStyle(Tone.filmMuted)
            Labels(model: model, onTap: onMore).padding(.top, 5)
        }
    }
}

/// The chapter that plays, if it has a name. The time changes several times a second, and only this looks at it.
private struct ChapterNow: View {
    let model: PlayerModel
    @State private var name = ""

    var body: some View {
        Text(name).lineLimit(1)
            .onChange(of: model.chapters.at(model.time)?.title ?? "", initial: true) { name = $1 }
    }
}

/// "4K", "Dolby Vision" and "Atmos". A tap opens More, which says which player has the film and why.
private struct Labels: View {
    let model: PlayerModel
    let onTap: () -> Void
    @State private var words: [String] = []

    private struct Change: Equatable {
        var isReady, usesApple: Bool
        var sound: Int?
    }

    var body: some View {
        Button(action: onTap) {
            HStack(spacing: 12) {
                ForEach(words, id: \.self) { Text($0).lettering(13, .bold).lineLimit(1) }
            }
            .onFilm()
            .padding(.vertical, 4)
            // Room for a finger, below the words, that nothing else has to make way for.
            .frame(minHeight: 44, alignment: .top)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .padding(.bottom, -17)
        .opacity(words.isEmpty ? 0 : 1)
        .allowsHitTesting(!words.isEmpty)
        .accessibilityHidden(words.isEmpty)
        .accessibilityLabel(words.joined(separator: ", "))
        .accessibilityHint("Shows which player has the film")
        // The players only say what they do when they are asked. The sound can start a moment after the picture.
        .task(id: Change(isReady: model.showing, usesApple: model.usesApple, sound: model.audio.first(where: \.selected)?.id)) {
            guard model.showing else { return }
            for wait in [0.1, 1, 3] {
                try? await Task.sleep(for: .seconds(wait))
                guard !Task.isCancelled else { return }
                model.refreshInfo()
                try? await Task.sleep(for: .milliseconds(150))
                let now = FilmLabels.all(model.info?.rows ?? [])
                if !now.isEmpty, now != words { words = now }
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
                    words = end.map { "Ends at \($0.formatted(date: .omitted, time: .shortened))" } ?? ""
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
