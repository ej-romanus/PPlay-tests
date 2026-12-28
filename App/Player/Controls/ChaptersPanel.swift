import SwiftUI

/// The film's chapters, to go to one.
struct ChaptersPanel: View {
    let model: PlayerModel
    let skipper: Skipper
    let previews: Previews
    let layout: PlayerLayout
    let touch: () -> Void
    let close: () -> Void
    @Environment(\.theme) private var theme
    /// Looked up once, or the list would be made anew several times a second.
    @State private var now: Int?
    /// The lines that can be seen.
    @State private var seen: Set<Int> = []

    /// A torrent or a channel has no pictures to give, and a film can turn out to have none.
    private var hasPictures: Bool { FilmPictures.has(model.item) && !(previews.isOff && previews.pictures.isEmpty) }
    private var high: Double { hasPictures ? 76 : 48 }

    var body: some View {
        PanelShell(name: tr("Chapters"), layout: layout, isWhole: true, tallest: 640, close: close) {
            PanelHead(tr("Chapters"))
            ScrollViewReader { list in
                ScrollView {
                    LazyVStack(spacing: 0) {
                        ForEach(Array(model.chapters.enumerated()), id: \.offset) { place, chapter in
                            line(place, chapter)
                                .onAppear { seen.insert(place) }
                                .onDisappear { seen.remove(place) }
                        }
                    }
                }
                .scrollBounceBehavior(.basedOnSize)
                .frame(height: layout.panel == .sheet ? min(Double(model.chapters.count) * high, layout.size.height * 0.5) : nil)
                .frame(maxHeight: layout.panel == .card ? Double(model.chapters.count) * high : nil)
                .task {
                    let at = model.chapters.lastIndex { $0.start <= model.time }
                    now = at
                    await Task.yield()
                    if let at { list.scrollTo(at, anchor: .center) }
                }
            }
        }
        // Not for every line that flies past.
        .task(id: seen) {
            guard hasPictures else { return }
            try? await Task.sleep(for: .milliseconds(150))
            guard !Task.isCancelled else { return }
            previews.want(seen.sorted().compactMap { model.chapters.indices.contains($0) ? Self.picture(of: model.chapters[$0]) : nil })
        }
        .onDisappear { previews.want([]) }
    }

    /// Chapters often begin in the dark, so this looks a little further on.
    static func picture(of chapter: Chapter) -> Int { Int(chapter.start + min(4, max(0, chapter.length / 2))) }

    private func line(_ place: Int, _ chapter: Chapter) -> some View {
        let isNow = place == now, name = Self.name(chapter, at: place, parts: skipper.parts)
        return Button {
            model.seek(to: chapter.start)
            close()
        } label: {
            HStack(spacing: 14) {
                if hasPictures {
                    PreviewPicture(picture: previews.pictures[Self.picture(of: chapter)], width: 112, border: isNow ? 2 : 0)
                    VStack(alignment: .leading, spacing: 2) {
                        words(name, isNow)
                        time(chapter)
                    }
                } else {
                    time(chapter).frame(minWidth: 62, alignment: .leading)
                    words(name, isNow)
                }
                if isNow { IconView(.play, size: 19).foregroundStyle(theme.ink) }
            }
            .padding(.vertical, hasPictures ? 6 : 4)
            .frame(minHeight: high)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityLabel(name)
        .accessibilityValue(TimelinePlace.spoken(chapter.start))
        .accessibilityAddTraits(isNow ? .isSelected : [])
    }

    private func words(_ name: String, _ isNow: Bool) -> some View {
        Text(name).lettering(16, isNow ? .bold : .medium).foregroundStyle(isNow ? theme.ink : theme.text)
            .multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
    }

    private func time(_ chapter: Chapter) -> some View {
        Text(Clock.text(chapter.start)).lettering(15, .medium).monospacedDigit().foregroundStyle(theme.muted)
    }

    /// One without a name says what it is, if the skip times know it.
    static func name(_ chapter: Chapter, at place: Int, parts: [SkipPart]) -> String {
        if !chapter.title.isEmpty { return chapter.title }
        let part = parts.first { abs($0.start - chapter.start) < 3 && abs($0.end - chapter.end) < 6 }
        return part?.kind.name ?? tr("Chapter \(place + 1)")
    }
}
