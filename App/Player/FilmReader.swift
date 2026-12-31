import Foundation

enum FilmAnswer {
    /// Apple's player, which already has what was read.
    case apple(PlayerBackend)
    case mpv
    /// The film couldn't be read. mpv says why.
    case unknown
    /// Nothing came from the link at all.
    case silent
}

/// Reads the start of a film to choose its player.
protocol FilmReader: AnyObject {
    /// Answers once on the main thread, and never after `stop()`.
    func read(_ item: PlayerItem, at start: TimeInterval, pick: PlayerPick, answer: @escaping (FilmAnswer) -> Void)
    /// Only the second connection got an answer, and the first is still silent.
    var firstHangs: Bool { get }
    /// Something came from the link.
    var hasAnswered: Bool { get }
    /// Set it before reading.
    var wish: FilmWish { get set }
    /// The viewer takes the film from a server that can't prove who it is. Set it before reading.
    var trusts: Bool { get set }
    /// The link has said nothing for a while, so a new one may help, see `renew`. Set it before reading. Can be called more than once.
    var onSilence: (() -> Void)? { get set }
    /// The same film at an address of now. Whichever of the two answers is read.
    func renew(_ item: PlayerItem)
    func stop()
}

extension FilmReader {
    var hasAnswered: Bool { true }
    var wish: FilmWish { get { FilmWish() } set {} }
    var trusts: Bool { get { false } set {} }
    var onSilence: (() -> Void)? { get { nil } set {} }
    func renew(_ item: PlayerItem) {}
}

final class AppleFilmReader: FilmReader {
    private var item: PlayerItem?
    private var start: TimeInterval = 0
    private var pick = PlayerPick.automatic
    var wish = FilmWish()
    var trusts = false
    var onSilence: (() -> Void)?
    private var isRenewed = false
    private var answer: ((FilmAnswer) -> Void)?
    /// Usually one, which asks a silent link again by itself. If that doesn't help either, a second one starts over beside it.
    private var remuxes: [PPRemux] = []
    private var hasSecond = false
    private(set) var firstHangs = false
    private var waits: [DispatchWorkItem] = []
    private var last: DispatchWorkItem?
    private let patience, limit: TimeInterval

    /// - Parameters:
    ///   - patience: how long a link may stay silent before it is asked once more. The first time some links are asked,
    ///     they take long or hang, and answer at once the second time.
    ///   - limit: how long all of it may take.
    init(patience: TimeInterval = 5, limit: TimeInterval = 15) { (self.patience, self.limit) = (patience, limit) }

    func read(_ item: PlayerItem, at start: TimeInterval, pick: PlayerPick, answer: @escaping (FilmAnswer) -> Void) {
        stop()
        (firstHangs, isRenewed) = (false, false)
        (self.item, self.start, self.pick, self.answer) = (item, start, pick, answer)
        // A torrent is silent until somebody sends it. RTMP and RTSP say nothing before the film is known, and some of their
        // servers take only one viewer.
        hasSecond = item.magnet != nil || !["http", "https"].contains(item.url.scheme?.lowercased())
        ask()
        if !hasSecond {
            wait(patience) { [weak self] in self?.askAgain() }
            for time in stride(from: patience, to: limit, by: patience / 2) { wait(time) { [weak self] in self?.listen() } }
        }
        // mpv has to wait for the same part of a torrent, so there is nothing to gain by giving up on it soon.
        last = wait(item.magnet == nil ? limit : 90) { [weak self] in self?.giveUp() }
    }

    /// Nothing has come at all, or no more.
    private func listen() {
        if remuxes.allSatisfy({ !$0.answered || $0.silent >= patience }) { onSilence?() }
    }

    func renew(_ item: PlayerItem) {
        guard answer != nil else { return }
        self.item = item
        isRenewed = true
        remuxes.forEach { $0.renew(item.url, headers: item.headers) }
        // The new one gets nearly as long as the first had.
        last?.cancel()
        last = wait(limit * 2 / 3) { [weak self] in self?.giveUp() }
    }

    @discardableResult private func wait(_ seconds: TimeInterval, _ then: @escaping () -> Void) -> DispatchWorkItem {
        let wait = DispatchWorkItem(block: then)
        waits.append(wait)
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds, execute: wait)
        return wait
    }

    private func ask() {
        guard let item else { return }
        let remux = PPRemux(url: item.url, headers: item.headers)
        remuxes.append(remux)
        remux.near = start
        remux.warms = true
        remux.trusts = trusts
        var known: Screen?
        remux.inspect(wanting: { [pick, wish, trusts] film in
            if film.playlist, trusts { return false }       // Apple's player would have to ask that server itself
            let read = Film(film)
            var screen = known ?? .quick
            known = screen
            if read.isDeepH264 { screen.decodesDeepH264 = PPRemux.decodesDeepH264 }     // no other film has to wait for this
            return PlayerChooser.usesApple(read, on: screen, pick: pick, wish: wish)
        }, completion: { [weak self] wanted in self?.hear(remux, wanted) })
    }

    private func askAgain() {
        guard !hasSecond, !remuxes.contains(where: \.answered) else { return }
        hasSecond = true
        ask()
    }

    private func hear(_ remux: PPRemux, _ wanted: Bool) {
        guard let place = remuxes.firstIndex(where: { $0 === remux }) else { return }
        firstHangs = place > 0 && !remuxes[0].answered || remux.hung > 0 || isRenewed
        if wanted {
            remuxes.remove(at: place)       // it goes along, so that nothing is fetched twice
            finish(.apple(AppleBackend(remux: remux, patient: pick == .apple)))
        } else if remux.film.codec != .other || remux.film.redrawn {
            finish(.mpv)
        } else if remux.answered {
            finish(.unknown)
        } else {
            // It was refused or cut off before anything came. The other one may still get through.
            explain([remuxes.remove(at: place)])
            askAgain()
            if remuxes.isEmpty { giveUp() }
        }
    }

    private func giveUp() {
        let answered = hasAnswered, asked = remuxes
        remuxes = []
        explain(asked)
        finish(answered ? .unknown : .silent)
    }

    /// Sometimes no film at all comes in for minutes. Whether that is the server, the connection or this app shows in how far the requests
    /// had come. Closes them.
    private func explain(_ asked: [PPRemux]) {
        guard item?.magnet == nil, item?.url.isFileURL == false else { return asked.forEach { $0.close() } }
        let state = "\(isRenewed ? "also at a new link" : "no new link"), \(OpenFiles.words)"
        for remux in asked {
            let came = remux.answered ? "It stopped coming" : "Nothing came"
            remux.explain { words in
                PlayerLog.note("\(came): \(words.isEmpty ? "no request ended" : words), \(state)")
                remux.close()
            }
        }
    }

    var hasAnswered: Bool { item.map { $0.magnet != nil || $0.url.isFileURL } ?? true || remuxes.contains(where: \.answered) }

    private func finish(_ found: FilmAnswer) {
        let answer = self.answer
        stop()
        answer?(found)
    }

    func stop() {
        waits.forEach { $0.cancel() }
        waits = []
        remuxes.forEach { $0.close() }
        remuxes = []
        answer = nil
    }
}

/// What this app has open, connections included. Once it is as many as the system allows, nothing can be opened any more.
enum OpenFiles {
    static var words: String {
        var limit = rlimit()
        guard getrlimit(RLIMIT_NOFILE, &limit) == 0 else { return "" }
        let open = (0..<Int32(min(limit.rlim_cur, 10_000))).count { fcntl($0, F_GETFD) != -1 }
        return "\(open) of \(min(limit.rlim_cur, 1_000_000)) files open"
    }
}
