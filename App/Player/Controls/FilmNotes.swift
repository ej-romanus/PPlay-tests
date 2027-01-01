import Accessibility
import SwiftUI

/// The film waits for more of itself.
struct FilmWaiting: View {
    let model: PlayerModel
    let layout: PlayerLayout
    /// The play button is there, and turns by itself.
    let showsMiddle: Bool

    var body: some View {
        VStack(spacing: 12) {
            if !showsMiddle { FilmRing() }
            if model.item.magnet != nil { TorrentWait(model: model) }
            if model.waitsForInternet {
                Text("You’re offline. Playback goes on by itself once you’re connected.").lettering(14, .medium).multilineTextAlignment(.center)
                    .foregroundStyle(.white).shadow(color: .black.opacity(0.6), radius: 4).frame(maxWidth: 320)
            }
        }
        .position(x: layout.size.width / 2, y: showsMiddle ? layout.middle + layout.play / 2 + 40 : layout.middle)
        .allowsHitTesting(false)
    }
}

/// Something to know about this film, for a few seconds under the top bar.
struct FilmNote: View {
    let text: String
    let layout: PlayerLayout
    /// What the button says.
    let button: String
    /// Takes back what the text tells of, or does what it offers.
    var undo: (() -> Void)?
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        HStack(spacing: 0) {
            Text(text).lettering(14, .medium).lineSpacing(2)
                .multilineTextAlignment(undo == nil ? .center : .leading)
                .padding(.vertical, 10)
            if let undo {
                Button(action: undo) {
                    Text(button).lettering(14, .bold).underline().multilineTextAlignment(.center).padding(.horizontal, 14).frame(minHeight: 44).contentShape(Rectangle())
                }
                .buttonStyle(.press)
            }
        }
        .foregroundStyle(.white)
        .padding(.leading, 14).padding(.trailing, undo == nil ? 14 : 0)
        .background(.black.opacity(0.78), in: .rect(cornerRadius: theme.stillCorner))
        .frame(maxWidth: 440)
        .padding(.horizontal, layout.side)
        .padding(.top, layout.underLabels(typeSize))
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .allowsHitTesting(undo != nil)
        .onChange(of: text, initial: true) { AccessibilityNotification.Announcement(text).post() }
    }
}

/// The picture is on a television, and this screen works as its remote.
struct TelevisionNote: View {
    /// The television's own name, if it gave one.
    let name: String?
    let layout: PlayerLayout
    /// What can be done when nothing is seen or heard there, which no program notices.
    var ways = TelevisionWays()
    /// Takes true for a version that asks less of the television, and false for the full one.
    var tryAnother: (Bool) -> Void = { _ in }

    var body: some View {
        ZStack(alignment: layout.isTall ? .top : .bottom) {
            Color.black.opacity(0.62).allowsHitTesting(false)
            VStack(spacing: 6) {
                if ways == TelevisionWays() { words(isShort: false) } else if layout.panel == .wide {
                    // On an iPhone on its side the play button is right above.
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 14) { words(isShort: true); wayOut }
                        VStack(spacing: 0) { words(isShort: true); HStack(spacing: 0) { buttons } }
                    }
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                } else {
                    words(isShort: false)
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 0) { wayOut }
                        VStack(spacing: 0) { wayOut }
                    }
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                }
            }
            .multilineTextAlignment(.center)
            .foregroundStyle(.white)
            .padding(.horizontal, layout.side)
            .padding(.top, layout.isTall ? layout.size.height / 2 + layout.size.width * 9 / 32 + 16 : 0)
            .padding(.bottom, layout.isTall ? 0 : layout.dockTop + (layout.isBig ? 28 : 12))
        }
    }

    private func words(isShort: Bool) -> some View {
        VStack(spacing: 6) {
            HStack(spacing: 10) {
                IconView(.tv, size: 26)
                Text(name.map { tr("Playing on \($0)") } ?? tr("Playing on a television")).lettering(layout.isBig ? 24 : 19, .bold)
            }
            if !isShort { Text(tr("This \(device) is the remote now.")).lettering(15).foregroundStyle(Tone.filmMuted) }
        }
        .accessibilityElement(children: .combine)
        .allowsHitTesting(false)
    }

    @ViewBuilder private var wayOut: some View {
        // With both buttons there is no room for it, and whoever comes this far knows what they are for.
        if ways.simpler, !ways.full {
            Text(tr("No picture or sound there?")).lettering(14).foregroundStyle(Tone.filmMuted).allowsHitTesting(false).accessibilityHidden(true)
        }
        buttons
    }

    @ViewBuilder private var buttons: some View {
        if ways.simpler {
            button(tr("Try a simpler version")) { tryAnother(true) }.accessibilityHint(tr("For when the television shows or plays nothing."))
        }
        if ways.full { button(tr("Try the full version again")) { tryAnother(false) } }
    }

    private func button(_ words: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(words).lettering(14, .bold).underline().padding(.horizontal, 8).frame(minHeight: 44).contentShape(Rectangle())
        }
        .buttonStyle(.press)
    }

    private var device: String {
        #if os(iOS)
        UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone"
        #else
        "Mac"
        #endif
    }
}

/// What the player is doing right now. Read once a second, and only while it is on screen.
struct StatisticsCard: View {
    let model: PlayerModel
    let layout: PlayerLayout
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        Grid(alignment: .leading, horizontalSpacing: 20, verticalSpacing: 4) {
            ForEach(model.info?.rows ?? []) { row in
                GridRow {
                    Text(row.name).lettering(layout.isBig ? 15 : 14).foregroundStyle(Tone.filmMuted)
                    Text(row.value).lettering(layout.isBig ? 15 : 14, .semibold)
                }
            }
        }
        .monospacedDigit()
        .foregroundStyle(.white)
        .padding(.horizontal, 16).padding(.vertical, 12)
        .background(.black.opacity(0.78), in: .rect(cornerRadius: theme.stillCorner))
        .opacity(model.info == nil ? 0 : 1)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.leading, layout.side)
        .padding(.top, layout.underLabels(typeSize))
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .allowsHitTesting(false)
        .task {
            while !Task.isCancelled {
                model.refreshInfo()
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }
}

extension PlayerLayout {
    /// From the top to what stands below the title and its labels.
    func underLabels(_ size: DynamicTypeSize) -> Double {
        top + (isCompact ? 120 : 60) + (isCompact && size > .xLarge ? 16 : 0)
    }
}
