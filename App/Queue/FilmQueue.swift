import Foundation
import Observation
import SwiftUI

/// The films that the viewer has lined up. When a film is over, or a series has no episode left, the first of them plays. It leaves the queue once
/// it does. Saved on this device.
@MainActor @Observable
final class FilmQueue {
    static let shared = FilmQueue()

    static let key = "FilmQueue"

    /// In the order in which they play.
    private(set) var films: [TitleRef]
    @ObservationIgnored private let defaults: UserDefaults

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        films = Saved.list(defaults.data(forKey: Self.key), like: TitleRef(type: "movie", id: "", name: ""), needed: ["id"]).values
    }

    /// A series has an order of its own.
    nonisolated static func takes(type: String) -> Bool { type == "movie" }

    func holds(_ id: String) -> Bool { films.contains { $0.id == id } }

    /// The one to play after this title, which can be in here too.
    func first(after title: String?) -> TitleRef? { films.first { $0.id != title } }

    func add(_ film: TitleRef) {
        guard Self.takes(type: film.type), !holds(film.id) else { return }
        keep(films + [film])
    }

    func remove(_ id: String) {
        if holds(id) { keep(films.filter { $0.id != id }) }
    }

    /// In or out.
    func toggle(_ film: TitleRef) { if holds(film.id) { remove(film.id) } else { add(film) } }

    func move(_ id: String, to place: Int) {
        guard let at = films.firstIndex(where: { $0.id == id }) else { return }
        var next = films
        let film = next.remove(at: at)
        next.insert(film, at: min(max(0, place), next.count))
        keep(next)
    }

    /// As a list says it that the viewer has moved something in.
    /// - Parameter shown: what the list has. The one that plays isn't in it, and goes to the end.
    func move(_ shown: [TitleRef], from: IndexSet, to: Int) {
        var next = shown
        next.move(fromOffsets: from, toOffset: to)
        keep(next + films.filter { film in !shown.contains { $0.id == film.id } })
    }

    private func keep(_ next: [TitleRef]) {
        guard next != films else { return }
        films = next
        if next.isEmpty { defaults.removeObject(forKey: Self.key) } else { defaults.set(try? JSONEncoder().encode(next), forKey: Self.key) }
    }
}

extension Episode {
    /// A film in the place of an episode, for what comes next in the player.
    init(_ film: TitleRef) {
        self.init(id: film.playedID, title: film.name, thumbnail: film.background, watched: false, upcoming: false)
    }
}

extension Poster {
    init(_ film: TitleRef) { self.init(id: film.id, type: film.type, name: film.name, poster: film.poster, shape: .poster, background: film.background) }
}
