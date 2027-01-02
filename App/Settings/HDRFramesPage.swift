import SwiftUI
import UniformTypeIdentifiers
#if os(macOS)
import AppKit
#endif

/// Collects matched 128x64 SDR and HDR10 frame pairs (.npz) from owned local files, web links, or PPlay sources.
struct HDRFramesPage: View {
    var goBack: (() -> Void)?

    private enum InputMode: String, CaseIterable {
        case files = "Files on this device"
        case links = "Web links"
    }

    private enum FilmKind: String, CaseIterable {
        case filmed = "Filmed"
        case drawn = "Drawn or animated"
    }

    private enum PickerSlot { case ordinary, hdr }

    private let collector = HDRFrameCollector.shared
    @AppStorage(HDRFrameCollector.showsTopBarButtonKey) private var showsTopBarButton = false
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    @State private var mode = InputMode.files
    @State private var ordinaryFile: URL?
    @State private var hdrFile: URL?
    @State private var ordinaryLink = ""
    @State private var hdrLink = ""
    @State private var filmName = ""
    @State private var kind = FilmKind.drawn
    @State private var pickerSlot: PickerSlot?
    @State private var asksClear = false
    @State private var animeBatchLimit = 25
    @State private var animeEpisodesPerSeries = 3

    private static let videoTypes: [UTType] = [.movie, .mpeg4Movie, .quickTimeMovie, .video, .data]

    private var canStart: Bool {
        guard !collector.isBusy else { return false }
        switch mode {
        case .files: return ordinaryFile != nil && hdrFile != nil
        case .links: return LinkParser.url(from: ordinaryLink) != nil && LinkParser.url(from: hdrLink) != nil
        }
    }

    var body: some View {
        NamedPage(name: "HDR training frames", goBack: goBack) {
            HDRFramesStatusSlot()
            Card {
                Toggle(isOn: Binding { collector.isWanted } set: { collector.isWanted = $0 }) {
                    LineWords(name: "Show it with films", note: "On their pages, in their menus and in the list of sources. Only for training PPlay’s HDR.")
                }
                .toggleStyle(SwitchLook())
            }
            if core.givesSources, collector.isWanted { pickModeSection }
            inputSection
            savedSection
            picturesSection
        }
        .scrollDismissesKeyboard(.interactively)
        .onAppear {
            collector.refresh()
            // Whoever got here once finds the way again, also after turning it off with the films.
            UserDefaults.standard.set(true, forKey: HDRFrameCollector.doorKey)
        }
        .fileImporter(isPresented: Binding(get: { pickerSlot != nil }, set: { if !$0 { pickerSlot = nil } }),
                      allowedContentTypes: Self.videoTypes) { result in
            let slot = pickerSlot
            pickerSlot = nil
            guard case .success(let url) = result else { return }
            if slot == .ordinary {
                ordinaryFile = url
                if filmName.isEmpty { filmName = url.deletingPathExtension().lastPathComponent }
            } else if slot == .hdr {
                hdrFile = url
                if filmName.isEmpty { filmName = url.deletingPathExtension().lastPathComponent }
            }
        }
        .confirmationDialog("Remove all saved frame files?", isPresented: $asksClear, titleVisibility: .visible) {
            Button("Remove all", role: .destructive) { collector.removeAll() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("This deletes \(collector.saved.count) .npz files (\(DownloadWords.size(collector.totalBytes))) from PPlay.")
        }
    }

    private var pickModeSection: some View {
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: "Quick collect from PPlay") {
                Card {
                    Toggle(isOn: $showsTopBarButton) {
                        LineWords(name: "Show HDR pick button in top bar", note: "Adds a quick toggle in the top-right corner.")
                    }
                    .toggleStyle(SwitchLook())
                    Rule()
                    Button {
                        collector.isPickMode = true
                        if places.hasTopBar { places.choose(only: .films) } else { places.choose(.home) }
                    } label: {
                        Caption("Pick movies to collect", .picture)
                    }
                    .buttonStyle(.theme(.main, fills: true))
                    .padding(14)
                }
            }
            Remark("Turns on HDR pick mode so clicking any movie poster queues it automatically — no need to open Sources. If a source fails to fetch or isn’t HDR10, PPlay automatically tries the next best file. You can also click HDR frames on any movie’s page or right-click any movie poster.")
        }
    }

    private var inputSection: some View {
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: "Collect a film") {
                Card {
                    ChoiceLine(text: "Source", choices: InputMode.allCases, value: $mode, name: \.rawValue)
                    Rule()
                    if mode == .files {
                        Button { pickerSlot = .ordinary } label: {
                            Line(text: "Ordinary copy", value: ordinaryFile?.lastPathComponent ?? "Choose", opens: false)
                        }
                        .buttonStyle(.press)
                        Rule()
                        Button { pickerSlot = .hdr } label: {
                            Line(text: "HDR10 copy", value: hdrFile?.lastPathComponent ?? "Choose", opens: false)
                        }
                        .buttonStyle(.press)
                    } else {
                        VStack(alignment: .leading, spacing: 10) {
                            TextField("", text: $ordinaryLink, prompt: Text("Ordinary copy (https://…)").foregroundStyle(theme.muted))
                                .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                                .boxed()
                            TextField("", text: $hdrLink, prompt: Text("HDR10 copy (https://…)").foregroundStyle(theme.muted))
                                .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                                .boxed()
                        }
                        .padding(14)
                    }
                    Rule()
                    VStack(alignment: .leading, spacing: 8) {
                        TextField("", text: $filmName, prompt: Text("Short name for this film").foregroundStyle(theme.muted))
                            .autocorrectionDisabled()
                            .boxed()
                    }
                    .padding(14)
                    Rule()
                    ChoiceLine(text: "Kind", choices: FilmKind.allCases, value: $kind, name: \.rawValue)
                    Rule()
                    Button { start() } label: { Caption("Collect frames", .picture) }
                        .buttonStyle(.theme(.main, fills: true))
                        .disabled(!canStart)
                        .padding(14)
                }
            }
            Remark("PPlay seeks straight to keyframes without downloading or storing the films. Each film becomes one small .npz file (up to 240 matched 128×64 pairs), matching frames.py. You can also pick two copies directly from any title’s Sources sheet.")
        }
    }

    private var savedSection: some View {
        VStack(alignment: .leading, spacing: 13) {
            let count = collector.saved.count
            let heading = count == 0
                ? "Collected films"
                : "Collected films · \(count) (\(collector.totalPairs) pairs, \(DownloadWords.size(collector.totalBytes)))"
            HomeSection(name: heading) {
                if collector.saved.isEmpty {
                    Card {
                        InfoLine(name: "No frames collected yet", value: "")
                    }
                } else {
                    Card {
                        ForEach(collector.saved) { item in
                            if item.id != collector.saved.first?.id { Rule() }
                            savedRow(item)
                        }
                    }
                }
            }
            #if os(macOS)
            Card {
                Button { openFolder(collector.folder) } label: { Line(text: "Show folder in Finder", icon: .doc, opens: false) }.buttonStyle(.press)
                if !collector.saved.isEmpty {
                    Rule()
                    Button { asksClear = true } label: { Line(text: "Remove all saved frames", icon: .close, opens: false) }.buttonStyle(.press)
                }
            }
            Remark("Saved in \(collector.folder.path(percentEncoded: false)). Compatible directly with frames.py.")
            #else
            if !collector.saved.isEmpty {
                Card {
                    Button { asksClear = true } label: { Line(text: "Remove all saved frames", icon: .close, opens: false) }.buttonStyle(.press)
                }
            }
            Remark("Saved in the Files app under On My \(UIDevice.current.model) → PPlay → HDR Frames. Compatible directly with frames.py.")
            #endif
        }
    }

    private var picturesSection: some View {
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: "Anime pictures") {
                Card {
                    let count = collector.savedPictures.count
                    let summary = count > 0 && collector.savedPicturesBytes > 0
                        ? "\(count) · \(DownloadWords.size(collector.savedPicturesBytes))"
                        : "\(count)"
                    InfoLine(name: "Episodes and films saved", value: summary)
                    if core.givesSources {
                        Rule()
                        ChoiceLine(text: "Titles per batch", choices: [10, 25, 50], value: $animeBatchLimit) { "\($0)" }
                        Rule()
                        ChoiceLine(text: "Episodes per series", choices: [1, 2, 3], value: $animeEpisodesPerSeries) { "\($0)" }
                        Rule()
                        Button {
                            collector.collectAnimeBatch(limit: animeBatchLimit, episodesPerSeries: animeEpisodesPerSeries, with: core)
                        } label: {
                            Caption(collector.isGatheringAnime ? "Looking for anime…" : "Grab anime pictures automatically", .picture)
                        }
                        .buttonStyle(.theme(.main, fills: true))
                        .disabled(collector.isGatheringAnime)
                        .padding(14)
                        Rule()
                        Button {
                            collector.pickMode = .anime
                            if places.hasTopBar { places.choose(only: nil) } else { places.choose(.home) }
                        } label: {
                            Line(text: "Pick titles for anime pictures", icon: .picture, opens: false)
                        }
                        .buttonStyle(.press)
                    }
                    #if os(macOS)
                    Rule()
                    Button { openFolder(collector.picturesFolder) } label: { Line(text: "Show folder in Finder", icon: .doc, opens: false) }.buttonStyle(.press)
                    #endif
                }
            }
            #if os(macOS)
            Remark("Grabs 24 full 1080p pictures per film or episode from anime in your library, Home catalogues and Discover, skipping titles already saved. Stored in \(collector.picturesFolder.path(percentEncoded: false)).")
            #else
            Remark("Grabs 24 full 1080p pictures per film or episode from anime in your library, Home catalogues and Discover, skipping titles already saved. Stored in the Files app under On My \(UIDevice.current.model) → PPlay → PPlay anime pictures.")
            #endif
        }
    }

    private func savedRow(_ item: HDRFrameCollector.Saved) -> some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 3) {
                Text(item.film).lettering(16, .medium)
                let matchPct = Int((item.meanLike * 100).rounded())
                let kindLabel = item.drawn ? "Drawn" : "Filmed"
                Text("\(kindLabel) · \(item.pairs) pairs · \(matchPct)% match · \(DownloadWords.size(item.bytes))")
                    .lettering(14).foregroundStyle(theme.muted).monospacedDigit()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            ShareLink(item: item.url) { IconView(.send, size: 18).foregroundStyle(theme.muted).padding(6) }
                .buttonStyle(.press)
                .accessibilityLabel("Share \(item.film)")
            IconButton("Remove \(item.film)", .close, size: 18) { collector.remove(item) }.foregroundStyle(theme.muted)
        }
        .padding(.horizontal, 14).padding(.vertical, 10)
        .frame(minHeight: 58)
    }

    private func start() {
        let drawn = kind == .drawn
        switch mode {
        case .files:
            guard let a = ordinaryFile, let b = hdrFile else { return }
            collector.collect(ordinary: a, hdr: b, name: filmName, drawn: drawn)
        case .links:
            guard let a = LinkParser.url(from: ordinaryLink), let b = LinkParser.url(from: hdrLink) else { return }
            collector.collect(ordinary: a, hdr: b, name: filmName, drawn: drawn)
        }
    }

    #if os(macOS)
    private func openFolder(_ folder: URL) {
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        NSWorkspace.shared.open(folder)
    }
    #endif
}

/// Isolated leaf view so 10 Hz progress ticks update only this banner without redrawing the rest of HDRFramesPage.
private struct HDRFramesStatusSlot: View {
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let collector = HDRFrameCollector.shared
        if let job = collector.job {
            HomeSection(name: "Collecting now") {
                Card {
                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(job.name).lettering(16, .bold)
                                if let sources = job.sources {
                                    Text(sources).lettering(13).foregroundStyle(theme.muted).lineLimit(1)
                                }
                                Text(job.summary).lettering(14).foregroundStyle(theme.muted).monospacedDigit()
                            }
                            Spacer(minLength: 8)
                            if !collector.queue.isEmpty {
                                Button { collector.skipCurrent() } label: { Caption("Skip", .next) }
                                    .buttonStyle(.theme(.quiet))
                            }
                            Button { collector.cancel() } label: { Caption(collector.queue.isEmpty ? "Stop" : "Stop all", .close) }
                                .buttonStyle(.theme(.quiet))
                        }
                        ProgressView(value: job.stage.hasDeterminateProgress ? job.progress : nil)
                            .tint(theme.accent)
                    }
                    .padding(14)
                }
            }
        }
        if !collector.queue.isEmpty {
            HomeSection(name: "Up next · \(collector.queue.count)") {
                Card {
                    ForEach(collector.queue) { item in
                        if item.id != collector.queue.first?.id { Rule() }
                        HStack(spacing: 8) {
                            Text(item.name).lettering(15, .medium).frame(maxWidth: .infinity, alignment: .leading)
                            IconButton("Remove \(item.name) from queue", .close, size: 16) {
                                collector.removeFromQueue(item.id)
                            }
                            .foregroundStyle(theme.muted)
                        }
                        .padding(.horizontal, 14).padding(.vertical, 10)
                    }
                    Rule()
                    Button { collector.clearQueue() } label: { Line(text: "Clear queue", icon: .close, opens: false) }
                        .buttonStyle(.press)
                }
            }
        }
        if let outcome = collector.outcome {
            HStack(alignment: .top, spacing: 8) {
                Message(icon: outcome.isError ? .info : .check, title: outcome.title, text: outcome.text)
                IconButton("Dismiss", .close, size: 18) { collector.dismissOutcome() }.foregroundStyle(theme.muted).padding(.top, 10)
            }
            .padding(.horizontal, measures.margin)
        }
    }
}
