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

/// The links opened lately, newest first, kept on this device.
@Observable
final class RecentLinks {
    static let limit = 30
    private(set) var links: [RecentLink]
    @ObservationIgnored private let defaults: UserDefaults
    private static let key = "RecentLinks"

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        let example = RecentLink(url: URL(filePath: "/"), title: "", opened: .distantPast, magnet: .example)
        links = Saved.list(defaults.data(forKey: Self.key), like: example, needed: ["url", "magnet.hash"]).values
    }

    /// Moves the link to the top, and says where it should start.
    func open(_ url: URL, magnet: Magnet? = nil, now: Date = Date()) -> PlayerItem {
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

    private func store() {
        if let data = try? JSONEncoder().encode(links) { defaults.set(data, forKey: Self.key) }
    }
}
