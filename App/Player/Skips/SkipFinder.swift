import Foundation

/// Asks the lists of skip times about one film or episode.
struct SkipFinder {
    /// What an address answers. Not finding anything is an answer too, so that is `nil` without a second try.
    typealias Ask = @Sendable (URL) async -> Data?

    var ask: Ask = { await SkipMemory.shared.ask($0, with: SkipFinder.askNetwork) }
    /// One slow list must not hold up an opening that another already knows.
    var patience = Duration.seconds(2.5)

    /// What is known so far, each time that a list has answered, and at the end once more.
    func parts(of video: VideoNumber, length: TimeInterval) -> AsyncStream<[SkipPart]> {
        AsyncStream { stream in
            let work = Task {
                await find(video, length) { stream.yield($0) }
                stream.finish()
            }
            stream.onTermination = { _ in work.cancel() }
        }
    }

    /// So that it is on the device by the time the film plays, or for when there is no connection.
    func learn(_ video: VideoNumber) async { for await _ in parts(of: video, length: 0) {} }

    private enum Step { case answer(SkipList.Answer), patienceEnds }

    private func find(_ video: VideoNumber, _ length: TimeInterval, tell: ([SkipPart]) -> Void) async {
        await withTaskGroup(of: Step.self) { group in
            let lists = SkipList.addresses(for: video, length: length)
            for (list, address) in lists { group.addTask { .answer(await read(list, address, video, length)) } }
            if video.isSeries, video.episode ?? 0 > 0 { group.addTask { .answer(await anime(video, length)) } }
            group.addTask {
                try? await Task.sleep(for: patience)
                return .patienceEnds
            }

            var waits = lists.count + (video.isSeries && video.episode ?? 0 > 0 ? 1 : 0)
            var found: [SkipPart] = [], hasNoOpening = false, isLate = false
            while waits > 0, let step = await group.next() {
                switch step {
                case .patienceEnds:
                    isLate = true
                    if found.isEmpty { continue }
                case .answer(let answer):
                    waits -= 1
                    found += answer.parts
                    hasNoOpening = hasNoOpening || answer.hasNoOpening
                    if answer.parts.isEmpty, !answer.hasNoOpening, waits > 0 { continue }
                }
                // Someone checked that there is no opening. The least reliable list alone doesn't outweigh that.
                let isWrong = hasNoOpening && !found.contains { $0.kind == .opening && $0.weight >= 0.89 }
                tell(SkipVote.settled(isWrong ? found.filter { $0.kind != .opening } : found, isFinal: isLate || waits == 0))
            }
            group.cancelAll()
        }
    }

    private func read(_ list: SkipList, _ address: URL, _ video: VideoNumber, _ length: TimeInterval) async -> SkipList.Answer {
        list.read(await json(address), for: video, length: length)
    }

    /// AniSkip knows anime best, by MyAnimeList's numbers. Those lists also say what it is called on IMDb.
    private func anime(_ video: VideoNumber, _ length: TimeInterval) async -> SkipList.Answer {
        guard let known = await AnimeNumbers(json: json).find(video) else { return SkipList.Answer() }
        async let own = aniSkip(known, video, length)
        var answer = SkipList.Answer()
        if let title = known.imdb {
            await withTaskGroup(of: SkipList.Answer.self) { group in
                for (list, address) in SkipList.addresses(for: title, length: length) {
                    // TheIntroDB already knows it by its number on TMDB.
                    if video.site == .tmdb, list == .theIntroDB { continue }
                    group.addTask { await read(list, address, title, length) }
                }
                for await more in group {
                    answer.parts += more.parts
                    answer.hasNoOpening = answer.hasNoOpening || more.hasNoOpening
                }
            }
        }
        answer.parts += await own.parts
        return answer
    }

    private func aniSkip(_ known: AnimeNumbers.Found, _ video: VideoNumber, _ length: TimeInterval) async -> SkipList.Answer {
        guard known.anime > 0, known.episode > 0, let address = SkipList.aniSkip(known.anime, episode: known.episode) else { return SkipList.Answer() }
        return await read(.aniSkip, address, video, length)
    }

    @Sendable private func json(_ address: URL) async -> Any? {
        guard let data = await ask(address) else { return nil }
        return try? JSONSerialization.jsonObject(with: data)
    }

    // MARK: The network

    private static let session: URLSession = {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 6
        configuration.timeoutIntervalForResource = 10
        return URLSession(configuration: configuration)
    }()

    /// A server that is busy is asked once more.
    @Sendable private static func askNetwork(_ address: URL) async -> Data? {
        #if DEBUG
        // The lists don't know the titles of the demo, and it has to work without internet.
        guard let address = CoreNetwork.isDemo ? CoreNetwork.demoServer.flatMap({ CoreNetwork.moved(address, to: $0) }) : address else { return nil }
        #endif
        for isAgain in [false, true] {
            if isAgain { try? await Task.sleep(for: .seconds(1.2)) }
            guard !Task.isCancelled else { return nil }
            guard let (data, response) = try? await session.data(from: address) else { continue }
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            if status == 429 || status >= 500 { continue }
            return (200...299).contains(status) ? data : nil
        }
        return nil
    }
}
