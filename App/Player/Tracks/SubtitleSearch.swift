import Foundation
import Observation

/// Looks for subtitles on the internet while a film plays: for that film as soon as someone opens the list, or for another title that they
/// name, when what plays is a file or a link that nobody knows. Only a title's number is sent, never the file's name.
@MainActor @Observable
final class SubtitleSearch {
    struct Subject: Equatable {
        var name: String
        var number: VideoNumber
    }

    struct Found: Equatable, Identifiable {
        var subtitle: OnlineSubtitle
        var match: SubtitleMatch
        var id: URL { subtitle.url }
    }

    /// The few that are the most likely to be right in that language, the best first. The others are left for the list.
    /// - Parameters:
    ///   - variant: as in `Spoken`.
    ///   - address: of the one that was picked for this film before.
    nonisolated static func best(of found: [Found], in language: String, variant: String?, forDeaf: Bool, address: String? = nil) -> [PlayerItem.Subtitle] {
        let there = found.filter { Spoken.code($0.subtitle.language) == language }.enumerated().map { place, one -> (rank: [Int], subtitle: PlayerItem.Subtitle) in
            let file = one.subtitle.forPlayer, kind = Spoken.variant(of: language, in: file.language)
            return ([address == one.id.absoluteString ? 1 : 0, kind == variant ? 2 : kind == nil || variant == nil ? 1 : 0, one.subtitle.isForDeaf == forDeaf ? 1 : 0,
                     one.match.rawValue, -place], file)
        }
        return there.sorted { $1.rank.lexicographicallyPrecedes($0.rank) }.prefix(3).map(\.subtitle)
    }

    enum State { case waiting, seeking, done, failed }

    /// The title that the viewer picked instead of what plays.
    private(set) var other: Subject?
    /// The best for this copy first, and otherwise as the site has them.
    private(set) var found: [Found] = []
    private(set) var state = State.waiting

    /// What plays. `nil` when only its file is known.
    @ObservationIgnored private let film: VideoNumber?
    @ObservationIgnored private let fetch: PublicList.Fetch
    @ObservationIgnored private var work: Task<Void, Never>?
    /// What the list is of now, or will be.
    @ObservationIgnored private var asked: VideoNumber?

    init(film: VideoNumber?, fetch: @escaping PublicList.Fetch = PublicList.live) { (self.film, self.fetch) = (film, fetch) }

    /// There is something to look for without asking the viewer.
    var knowsFilm: Bool { film != nil }

    /// - Parameter file: what the film's file is called, to put those first that were made for it.
    func look(for file: String) {
        guard let number = other?.number ?? film, number != asked || state == .failed else { return }
        work?.cancel()
        asked = number
        (found, state) = ([], .seeking)
        work = Task { [fetch] in
            let list = await Self.ask(for: number, fetch)
            let sorted = await Self.sort(list ?? [], for: file)
            guard !Task.isCancelled else { return }
            (found, state) = (sorted, list == nil ? .failed : .done)
        }
    }

    /// Another film or series. A series starts at the episode that plays, or at its first.
    func pick(_ title: TitleRef, season: Int? = nil, episode: Int? = nil, for file: String) {
        guard var number = VideoNumber(title: title, video: title.isSeries ? nil : title.id) else { return }
        if number.isSeries { (number.season, number.episode) = (season ?? film?.season ?? 1, episode ?? film?.episode ?? 1) }
        other = Subject(name: title.name, number: number)
        look(for: file)
    }

    /// Each step waits a moment, because someone who wants episode 12 taps many times.
    func step(season: Int = 0, episode: Int = 0, for file: String, after pause: Duration = .milliseconds(500)) {
        guard var subject = other, subject.number.isSeries else { return }
        let number = subject.number
        // Season 0 has the specials.
        subject.number.season = min(max(0, (number.season ?? 1) + season), 99)
        subject.number.episode = season == 0 ? min(max(1, (number.episode ?? 1) + episode), 9999) : 1
        guard subject != other else { return }
        other = subject
        work?.cancel()
        (asked, found, state) = (nil, [], .seeking)
        work = Task {
            do { try await Task.sleep(for: pause) } catch { return }
            look(for: file)
        }
    }

    /// Back to what plays.
    func forgetOther(for file: String) {
        guard other != nil else { return }
        work?.cancel()
        (other, asked, found, state) = (nil, nil, [], .waiting)
        look(for: file)
    }

    func close() { work?.cancel() }

    /// `nil` when nobody answered.
    private nonisolated static func ask(for video: VideoNumber, _ fetch: @escaping PublicList.Fetch) async -> [OnlineSubtitle]? {
        guard let known = await onIMDb(video, fetch), let address = OnlineSubtitle.address(for: known) else { return [] }
        guard let answer = try? await fetch(address) else { return nil }
        // Nothing for this title, says the site.
        if answer.status == 404 { return [] }
        return answer.status == 200 ? OnlineSubtitle.read(answer.answer) : nil
    }

    /// Sites for anime have numbers of their own, and OpenSubtitles only knows IMDb's.
    private nonisolated static func onIMDb(_ video: VideoNumber, _ fetch: @escaping PublicList.Fetch) async -> VideoNumber? {
        if video.site == .imdb { return video }
        let numbers = AnimeNumbers { address in
            guard let answer = try? await fetch(address), answer.status == 200 else { return nil }
            return try? JSONSerialization.jsonObject(with: answer.answer)
        }
        if video.isSeries { return await numbers.find(video)?.imdb }
        guard let imdb = await numbers.film(video) else { return nil }
        var film = video
        (film.site, film.number) = (.imdb, imdb)
        return film
    }

    private nonisolated static func sort(_ all: [OnlineSubtitle], for file: String) async -> [Found] {
        let film = ReleaseName(file)
        let found = all.map { Found(subtitle: $0, match: film.match($0)) }
        // Swift's own sorting may change the order of those that are alike.
        return found.enumerated().sorted { ($1.element.match.rawValue, $0.offset) < ($0.element.match.rawValue, $1.offset) }.map(\.element)
    }
}
