import SwiftUI

/// The film's chapters, to go to one.
struct ChaptersPanel: View {
    let model: PlayerModel
    let skipper: Skipper
    let layout: PlayerLayout
    let touch: () -> Void
    let close: () -> Void
    @Environment(\.theme) private var theme
    /// Looked up once, or the list would be made anew several times a second.
    @State private var now: Int?

    var body: some View {
        PanelShell(name: "Chapters", layout: layout, hasRule: false, isWhole: true, tallest: 560, close: close) {
            PanelHead("Chapters")
            ScrollViewReader { list in
                ScrollView {
                    LazyVStack(spacing: 0) {
                        ForEach(Array(model.chapters.enumerated()), id: \.offset) { place, chapter in line(place, chapter) }
                    }
                }
                .scrollBounceBehavior(.basedOnSize)
                .frame(height: layout.panel == .sheet ? min(Double(model.chapters.count) * 48, layout.size.height * 0.5) : nil)
                .task {
                    let at = model.chapters.lastIndex { $0.start <= model.time }
                    now = at
                    await Task.yield()
                    if let at { list.scrollTo(at, anchor: .center) }
                }
            }
        }
    }

    private func line(_ place: Int, _ chapter: Chapter) -> some View {
        let isNow = place == now, name = Self.name(chapter, at: place, parts: skipper.parts)
        return Button {
            model.seek(to: chapter.start)
            close()
        } label: {
            HStack(spacing: 14) {
                Text(Clock.text(chapter.start)).lettering(15, .medium).monospacedDigit().foregroundStyle(theme.muted)
                    .frame(minWidth: 62, alignment: .leading)
                Text(name).lettering(16, isNow ? .bold : .medium).foregroundStyle(isNow ? theme.ink : theme.text)
                    .multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
                if isNow { IconView(.play, size: 19).foregroundStyle(theme.ink) }
            }
            .padding(.vertical, 4)
            .frame(minHeight: 48)
        }
        .buttonStyle(.press)
        .accessibilityLabel(name)
        .accessibilityValue(TimelinePlace.spoken(chapter.start))
        .accessibilityAddTraits(isNow ? .isSelected : [])
    }

    /// One without a name says what it is, if the skip times know it.
    static func name(_ chapter: Chapter, at place: Int, parts: [SkipPart]) -> String {
        if !chapter.title.isEmpty { return chapter.title }
        let part = parts.first { abs($0.start - chapter.start) < 3 && abs($0.end - chapter.end) < 6 }
        return part?.kind.name ?? "Chapter \(place + 1)"
    }
}
