import Foundation
import Testing
@testable import PPlay

@MainActor struct FilmQueueTests {
    private func film(_ id: String) -> TitleRef { TitleRef(type: "movie", id: id, name: "Film \(id)", poster: URL(string: "https://films.example/\(id).jpg")) }

    private func withQueue(_ test: (FilmQueue, UserDefaults) throws -> Void) throws {
        let name = "FilmQueue-\(UUID())", defaults = try #require(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        try test(FilmQueue(defaults: defaults), defaults)
    }

    @Test func keepsItsOrderAfterARestart() throws {
        try withQueue { queue, defaults in
            for id in ["1", "2", "3", "1"] { queue.add(film(id)) }
            #expect(queue.films.map(\.id) == ["1", "2", "3"])
            queue.move("3", to: 0)
            #expect(FilmQueue(defaults: defaults).films == [film("3"), film("1"), film("2")])
            queue.toggle(film("1"))
            #expect(FilmQueue(defaults: defaults).films.map(\.id) == ["3", "2"])
            queue.toggle(film("1"))
            #expect(queue.films.map(\.id) == ["3", "2", "1"])
            for id in ["1", "2", "3"] { queue.remove(id) }
            #expect(defaults.data(forKey: FilmQueue.key) == nil)
        }
    }

    @Test func whatIsTakenOutGoesBackToItsPlace() throws {
        try withQueue { queue, _ in
            for id in ["1", "2", "3", "4"] { queue.add(film(id)) }
            queue.remove("2")
            queue.insert(film("2"), at: 1)
            #expect(queue.films.map(\.id) == ["1", "2", "3", "4"])
            queue.insert(film("2"), at: 0)
            #expect(queue.films.map(\.id) == ["1", "2", "3", "4"], "it is there already")
            queue.remove(["1", "3", "4"])
            queue.insert(film("4"), at: 9)
            #expect(queue.films.map(\.id) == ["2", "4"])
        }
    }

    @Test func onlyTakesFilms() throws {
        try withQueue { queue, _ in
            queue.add(TitleRef(type: "series", id: "s", name: "Series"))
            #expect(queue.films.isEmpty)
        }
    }

    @Test func theFilmThatPlaysIsNotNext() throws {
        try withQueue { queue, _ in
            queue.add(film("1"))
            #expect(queue.first(after: "1") == nil && queue.first(after: nil)?.id == "1")
            queue.add(film("2"))
            #expect(queue.first(after: "1")?.id == "2" && queue.first(after: "9")?.id == "1")
        }
    }

    @Test func movesAsTheListShowsIt() throws {
        try withQueue { queue, _ in
            for id in ["1", "2", "3", "4"] { queue.add(film(id)) }
            // The first one plays, so the list doesn't have it.
            queue.move(Array(queue.films.dropFirst()), from: [2], to: 0)
            #expect(queue.films.map(\.id) == ["4", "2", "3", "1"])
            queue.move("4", to: 99)
            #expect(queue.films.map(\.id) == ["2", "3", "1", "4"])
        }
    }

    @Test func whatItOffersToAdd() {
        func poster(_ id: String, _ type: String = "movie") -> Poster { Poster(id: id, type: type, name: id, shape: .poster) }
        let all = [poster("1"), poster("2", "series"), poster("3"), poster("1"), poster("4")]
        #expect(AddFilmsPanel.films(all, without: "3").map(\.id) == ["1", "4"])
    }
}
