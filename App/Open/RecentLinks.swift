import Foundation
import Observation

struct RecentLink: Codable, Identifiable, Equatable {
    var url: URL
    var title: String
    var position: TimeInterval = 0
    var duration: TimeInterval = 0
    var opened: Date
    /// With the file that was played last. `url` is the same for every link to the same torrent.
    var magnet: Magnet?

    var id: URL { url }
}

/// The links opened lately, newest first, kept on this device. They are sealed, because a link can have the viewer's key in it.
@Observable
final class RecentLinks {
    static let limit = 30
    private(set) var links: [RecentLink] = []
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let seal: () throws -> Seal
    @ObservationIgnored private var hasLoaded = false
    private static let sealedKey = "RecentLinksSealed"
    /// Where they lie open: on a Mac, and from versions that didn't seal them.
    private static let openKey = "RecentLinks"

    init(defaults: UserDefaults = .standard, seal: @escaping () throws -> Seal = Seal.current) {
        (self.defaults, self.seal) = (defaults, seal)
        load()
    }

    /// Nothing is saved before this has worked. Before the first unlock the Keychain can't be read.
    private func load() {
        guard !hasLoaded, let seal = try? seal() else { return }
        hasLoaded = true
        let open = defaults.data(forKey: Self.openKey), example = RecentLink(url: URL(filePath: "/"), title: "", opened: .distantPast, magnet: .example)
        let kept = [open, defaults.data(forKey: Self.sealedKey).flatMap { seal.open($0, as: Self.sealedKey) }]
        // An older version of PPlay may have been back for a while, and has the newer ones then.
        for link in kept.flatMap({ Saved.list($0, like: example, needed: ["url", "magnet.hash"]).values }) where !links.contains(where: { $0.url == link.url }) {
            links.append(link)
        }
        links = Array(links.prefix(Self.limit))
        if open != nil, !seal.isOpen { store() }
    }

    /// Moves the link to the top, and says where it should start.
    func open(_ url: URL, magnet: Magnet? = nil, now: Date = Date()) -> PlayerItem {
        load()
        let title = magnet.map { LinkParser.tidy($0.title ?? tr("Magnet link")) } ?? LinkParser.title(for: url)
        var link = links.first { $0.url == url } ?? RecentLink(url: url, title: title, opened: now, magnet: magnet)
        link.opened = now
        if var magnet {
            if let earlier = link.magnet { magnet.add(earlier) }
            // The place belongs to the file it was kept for.
            if magnet.file != link.magnet?.file { (link.position, link.duration) = (0, 0) }
            link.magnet = magnet
        }
        links.removeAll { $0.url == url }
        links.insert(link, at: 0)
        links = Array(links.prefix(Self.limit))
        store()
        return PlayerItem(url: url, title: link.title, start: Resume.start(position: link.position, duration: link.duration), magnet: link.magnet)
    }

    func open(_ magnet: Magnet) -> PlayerItem { open(magnet.url, magnet: magnet) }

    /// The torrent's file that plays from now on.
    func plays(_ video: TorrentFile, from url: URL) {
        guard let index = links.firstIndex(where: { $0.url == url }) else { return }
        links[index].title = video.title
        if links[index].magnet?.file != video.index { (links[index].position, links[index].duration) = (0, 0) }
        links[index].magnet?.file = video.index
        store()
    }

    func progress(_ url: URL, position: TimeInterval, duration: TimeInterval) {
        guard let index = links.firstIndex(where: { $0.url == url }) else { return }
        links[index].position = position
        links[index].duration = duration
        store()
    }

    func remove(_ url: URL) {
        links.removeAll { $0.url == url }
        store()
    }

    func clear() {
        links = []
        store()
    }

    private func store() {
        guard hasLoaded, let seal = try? seal(), let data = try? JSONEncoder().encode(links), let closed = try? seal.close(data, as: Self.sealedKey) else { return }
        defaults.set(closed, forKey: seal.isOpen ? Self.openKey : Self.sealedKey)
        if !seal.isOpen { defaults.removeObject(forKey: Self.openKey) }
    }
}
