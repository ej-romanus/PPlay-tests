import SwiftUI

/// The films that are lined up, to play them, move them and take them out.
struct QueuePage: View {
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(Stage.self) private var stage
    @Environment(\.measures) private var measures
    private let queue = FilmQueue.shared

    var body: some View {
        let films = queue.films
        NamedPage(name: tr("Queue"), goBack: { places.goBack() }, limit: 640) {
            if let first = films.first {
                if core.givesSources {
                    Button { stage.play(first, with: core) } label: { Caption(tr("Play"), .play) }
                        .buttonStyle(.theme(.main, height: 50, padding: 26))
                        .padding(.horizontal, measures.margin)
                }
                Card {
                    ForEach(Array(films.enumerated()), id: \.element.id) { place, film in
                        if place > 0 { Rule() }
                        QueuedFilm(film: film, place: place, count: films.count, queue: queue)
                    }
                }
                Remark(Device.isClicked ? tr("When a film ends, the next one here plays. Each leaves the queue once it starts. Drag a film to move it.")
                    : tr("When a film ends, the next one here plays. Each leaves the queue once it starts. Touch and hold a film, then drag it to move it."))
            } else {
                Notice(icon: .rows, title: tr("Nothing in your queue"),
                       text: Device.isClicked ? tr("Right-click any film and choose “Add to queue”. The films then play one after the other.")
                           : tr("Touch and hold any film and choose “Add to queue”. The films then play one after the other.")) {
                    Button("Find something") { places.show(.home) }.buttonStyle(.theme(.main, height: 50, fills: true))
                }
                .padding(.horizontal, 24)
                .padding(.top, 60)
            }
        }
    }
}

private struct QueuedFilm: View {
    let film: TitleRef
    let place: Int
    let count: Int
    let queue: FilmQueue
    @Environment(\.openTitle) private var openTitle
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        HStack(spacing: 0) {
            Menu {
                if place > 0 {
                    Button("Move to the top") { move(to: 0) }
                    Button("Move up") { move(to: place - 1) }
                }
                if place < count - 1 {
                    Button("Move down") { move(to: place + 1) }
                    Button("Move to the end") { move(to: count - 1) }
                }
            } label: {
                IconView(.grip, size: 20).foregroundStyle(theme.muted).frame(width: 50, height: 54).contentShape(Rectangle())
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.press)
            .disabled(count < 2)
            .accessibilityLabel(tr("Move \(film.name)"))
            Button { openTitle(film) } label: {
                HStack(spacing: 14) {
                    TitlePicture(title: film, size: CGSize(width: 48, height: 72), shape: .smallStill, writesName: false)
                    Text(film.name).lettering(16, .medium).foregroundStyle(theme.text).multilineTextAlignment(.leading).lineLimit(3)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.vertical, 8)
                .contentShape(Rectangle())
            }
            .buttonStyle(.press)
            IconButton(tr("Remove \(film.name) from the queue"), .close, size: 20) { withAnimation(Motion.page(reduced: reducesMotion)) { queue.remove(film.id) } }
                .foregroundStyle(theme.muted)
                .padding(.trailing, 4)
        }
        .contentShape(Rectangle())
        .draggable(film.id) { Text(film.name).lettering(16, .medium).padding(10) }
        .dropDestination(for: String.self) { dropped, _ in
            guard let moved = dropped.first, moved != film.id, queue.holds(moved) else { return false }
            withAnimation(Motion.page(reduced: reducesMotion)) { queue.move(moved, to: place) }
            return true
        }
    }

    private func move(to place: Int) { withAnimation(Motion.page(reduced: reducesMotion)) { queue.move(film.id, to: place) } }
}

/// The queue as a row of Home. By itself, so that a new film in it doesn't draw all of Home again.
struct QueueRow: View {
    @Environment(\.measures) private var measures

    var body: some View {
        let films = FilmQueue.shared.films
        if !films.isEmpty {
            HomeSection(name: tr("Your queue"), all: .queue) {
                Strip { ForEach(films, id: \.id) { film in TitleCard(Poster(film), size: measures.poster).titleMenu(Poster(film)) } }
            }
        }
    }
}
