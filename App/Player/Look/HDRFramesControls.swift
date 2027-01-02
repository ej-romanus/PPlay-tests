import SwiftUI

// One-click HDR frame collection UI: TitlePage button, top-bar Pick Mode toggle, poster badges, and global status bar.

/// Action context for collecting HDR frames directly from a movie's TitlePage.
struct TitleHDRFrames {
    var title: TitleRef
    var video: String?
    var name: String
    var year: String?
    var drawn: Bool
    var core: Core
    var onActiveTap: () -> Void
    var onSavedTap: (HDRFrameCollector.Saved) -> Void

    @MainActor func act() {
        let collector = HDRFrameCollector.shared
        if collector.isCollecting(title.id) {
            onActiveTap()
        } else if collector.isQueued(title.id) {
            collector.removeQueued(titleID: title.id)
        } else if let existing = collector.savedItem(for: name, year: year) {
            onSavedTap(existing)
        } else {
            collector.collect(title: title, video: video, name: name, year: year, drawn: drawn, with: core)
        }
    }
}

/// Isolated reader so TitlePage buttons react only to status changes (not 10 Hz frame progress).
struct TitleHDRFramesReader<Content: View>: View {
    let source: TitleHDRFrames
    @ViewBuilder let content: (TitleAction) -> Content

    var body: some View {
        let collector = HDRFrameCollector.shared
        let collecting = collector.isCollecting(source.title.id)
        let queued = collector.isQueued(source.title.id)
        let saved = collector.savedItem(for: source.name, year: source.year)

        let label: String
        let icon: Icon
        let isOn: Bool
        let hint: String

        if collecting {
            label = "Collecting"
            icon = .picture
            isOn = true
            hint = "Asks whether to stop collecting HDR frames"
        } else if queued {
            label = "Queued"
            icon = .clock
            isOn = true
            hint = "Removes this film from the HDR frames queue"
        } else if saved != nil {
            label = "HDR saved"
            icon = .check
            isOn = true
            hint = "Already collected. Tap to re-collect or view saved frames"
        } else {
            label = "HDR frames"
            icon = .picture
            isOn = false
            hint = "Automatically finds SDR and HDR10 sources and collects training frames"
        }

        return content(TitleAction(name: label, icon: icon, isOn: isOn, hint: hint, slot: 4) { source.act() })
    }
}

/// "Save pictures for training", in the menu of an episode or a film.
struct HDRPicturesButton: View {
    let title: TitleRef
    /// The episode's, or the film's own.
    let id: String
    let name: String
    let core: Core

    var body: some View {
        let collector = HDRFrameCollector.shared
        if collector.activePictures == id {
            MenuButton("Saving pictures", .clock) {}.disabled(true)
        } else if collector.isPicturesQueued(id) {
            MenuButton("Don’t save pictures", .close) { collector.removeQueued(pictures: id) }
        } else if collector.hasPictures(id) {
            MenuButton("Pictures saved", .check) {}.disabled(true)
        } else {
            MenuButton("Save pictures for training", .picture) { save() }
        }
    }

    func save() {
        guard !HDRFrameCollector.shared.hasPictures(id) else { return }
        HDRFrameCollector.shared.collectPictures(title: title, id: id, name: name, with: core)
    }
}

/// Top-bar toggle for one-click movie poster HDR collection mode (only shown when enabled in Settings).
struct HDRPickTopButton: View {
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @AppStorage(HDRFrameCollector.showsTopBarButtonKey) private var showsButton = false

    var body: some View {
        let collector = HDRFrameCollector.shared
        if showsButton, collector.isWanted, core.givesSources {
            let isOn = collector.isPickMode
            let hasWork = collector.isBusy || !collector.queue.isEmpty
            Button {
                collector.isPickMode.toggle()
            } label: {
                HStack(spacing: 6) {
                    IconView(.picture, size: 18)
                    if isOn {
                        Text("HDR pick").font(theme.fixedFont(13, .semibold)).lineLimit(1)
                    }
                }
                .foregroundStyle(isOn ? theme.background : theme.text)
                .padding(.horizontal, isOn ? 12 : 9)
                .frame(minWidth: 36, minHeight: 36)
                .background(
                    Capsule().fill(isOn ? theme.text : (hasWork ? theme.accent.opacity(0.22) : theme.text.opacity(0.12)))
                )
                .overlay(alignment: .topTrailing) {
                    if !isOn && hasWork {
                        Circle()
                            .fill(theme.accent)
                            .frame(width: 8, height: 8)
                            .offset(x: 1, y: -1)
                    }
                }
            }
            .buttonStyle(.press)
            #if os(macOS)
            .help(isOn ? "Turn off HDR movie pick mode" : "Click movies to collect HDR training frames")
            #endif
            .accessibilityLabel(isOn ? "Exit HDR movie pick mode" : "Pick movies for HDR frames")
            .accessibilityAddTraits(isOn ? .isSelected : [])
        }
    }
}

/// Poster badge shown only while HDR or Anime pick mode is active. Reads no 10 Hz fields.
struct HDRPickPosterBadge: View {
    let title: TitleRef
    @Environment(\.theme) private var theme

    var body: some View {
        let collector = HDRFrameCollector.shared
        if collector.pickMode == .hdr, title.type == "movie" {
            let collecting = collector.isCollecting(title.id)
            let queued = collector.isQueued(title.id)
            let saved = !collecting && !queued && collector.savedItem(for: title.name) != nil
            badge(collecting: collecting, queued: queued, saved: saved)
        } else if collector.pickMode == .anime {
            let collecting = collector.isCollectingPictures(titleID: title.id)
            let queued = collector.isPicturesTitleQueued(title.id)
            let saved = !collecting && !queued && collector.hasTitlePictures(title.id)
            badge(collecting: collecting, queued: queued, saved: saved)
        }
    }

    @ViewBuilder
    private func badge(collecting: Bool, queued: Bool, saved: Bool) -> some View {
        if collecting || queued || saved {
            HStack(spacing: 4) {
                IconView(saved ? .check : (queued ? .clock : .picture), size: 12)
                Text(collecting ? "Collecting" : (queued ? "Queued" : "Saved"))
                    .font(theme.fixedFont(11, .bold))
                    .lineLimit(1)
            }
            .foregroundStyle(Color.white)
            .padding(.horizontal, 7)
            .padding(.vertical, 4)
            .background(
                Capsule().fill(collecting ? theme.accent.color : (saved ? Color.green.opacity(0.88) : Color.black.opacity(0.76)))
            )
            .padding(6)
            .allowsHitTesting(false)
        }
    }
}

/// Isolated global floating bar for Pick Mode and live HDR frame collection progress / queue / outcomes.
struct HDRFramesFloatingBar: View {
    @Environment(Places.self) private var places
    @Environment(Stage.self) private var stage
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures

    var body: some View {
        let collector = HDRFrameCollector.shared
        let visible = !stage.covers && (collector.pickMode != .off || collector.job != nil || !collector.queue.isEmpty || collector.outcome != nil)
        if visible {
            let theme = look.theme(tint: look.tint)
            let bottomPad = measures.hasTopBar ? 18.0 : (Measures.bar + measures.barBelow + 12.0)
            VStack(spacing: 8) {
                if collector.pickMode != .off {
                    pickModeRow(collector, theme: theme)
                }
                if let job = collector.job {
                    jobRow(job, collector: collector, theme: theme)
                } else if let outcome = collector.outcome {
                    outcomeRow(outcome, collector: collector, theme: theme)
                }
            }
            .padding(12)
            .frame(maxWidth: 520)
            .background(theme.sheet.color, in: .rect(cornerRadius: theme.panelCorner))
            .overlay(
                RoundedRectangle(cornerRadius: theme.panelCorner)
                    .strokeBorder(theme.line.color, lineWidth: 1)
            )
            .shadow(color: .black.opacity(0.28), radius: 16, y: 6)
            .environment(\.theme, theme)
            .padding(.horizontal, measures.margin)
            .padding(.bottom, bottomPad)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
            .transition(.move(edge: .bottom).combined(with: .opacity))
        }
    }

    private func pickModeRow(_ collector: HDRFrameCollector, theme: Theme) -> some View {
        let isAnime = collector.pickMode == .anime
        return HStack(spacing: 10) {
            IconView(.picture, size: 17).foregroundStyle(theme.accent)
            VStack(alignment: .leading, spacing: 1) {
                Text(isAnime ? "Anime pick mode" : "HDR pick mode").lettering(13, .bold).foregroundStyle(theme.text)
                Text(isAnime ? "Click any anime or cartoon to save training pictures" : "Click any movie to collect or queue HDR frames")
                    .lettering(12).foregroundStyle(theme.muted).lineLimit(1)
            }
            Spacer(minLength: 6)
            Button { places.open(.hdrFrames) } label: {
                Text("Saved (\(isAnime ? collector.savedPictures.count : collector.saved.count))")
                    .lettering(12, .semibold)
                    .foregroundStyle(theme.text)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(theme.surface, in: Capsule())
            }
            .buttonStyle(.press)
            Button { collector.pickMode = .off } label: {
                Text("Done")
                    .lettering(12, .bold)
                    .foregroundStyle(theme.background)
                    .padding(.horizontal, 11)
                    .padding(.vertical, 5)
                    .background(theme.text, in: Capsule())
            }
            .buttonStyle(.press)
        }
    }

    private func jobRow(_ job: HDRFrameCollector.Job, collector: HDRFrameCollector, theme: Theme) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack(alignment: .center, spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(job.name).lettering(14, .bold).foregroundStyle(theme.text).lineLimit(1)
                        if !collector.queue.isEmpty {
                            Text("+\(collector.queue.count) queued")
                                .lettering(11, .semibold)
                                .foregroundStyle(theme.text)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(theme.surface, in: Capsule())
                        }
                    }
                    if let sources = job.sources {
                        Text(sources).lettering(12).foregroundStyle(theme.muted).lineLimit(1)
                    }
                    Text(job.summary).lettering(12).foregroundStyle(theme.muted).monospacedDigit().lineLimit(1)
                }
                Spacer(minLength: 6)
                if !collector.queue.isEmpty {
                    WordButton("Skip", size: 13) { collector.skipCurrent() }
                    WordButton("Stop all", size: 13) { collector.cancel() }
                } else {
                    WordButton("Stop", size: 13) { collector.cancel() }
                }
                IconButton("Open HDR frames", .right, size: 16) { places.open(.hdrFrames) }
                    .foregroundStyle(theme.muted)
            }
            ProgressView(value: job.stage.hasDeterminateProgress ? job.progress : nil)
                .tint(theme.accent)
        }
    }

    private func outcomeRow(_ outcome: HDRFrameCollector.Outcome, collector: HDRFrameCollector, theme: Theme) -> some View {
        HStack(spacing: 10) {
            IconView(outcome.isError ? .info : .check, size: 18)
                .foregroundStyle(outcome.isError ? theme.muted : theme.accent)
            VStack(alignment: .leading, spacing: 1) {
                Text(outcome.title).lettering(13, .bold).foregroundStyle(theme.text).lineLimit(1)
                Text(outcome.text).lettering(12).foregroundStyle(theme.muted).lineLimit(2)
            }
            Spacer(minLength: 6)
            WordButton("Frames", size: 13) {
                collector.dismissOutcome()
                places.open(.hdrFrames)
            }
            IconButton("Dismiss", .close, size: 16) { collector.dismissOutcome() }
                .foregroundStyle(theme.muted)
        }
    }
}
