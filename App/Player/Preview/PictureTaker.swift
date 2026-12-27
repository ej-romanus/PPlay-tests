import CoreGraphics
import Foundation

/// Makes small pictures of a film.
protocol PictureTaker: AnyObject {
    /// `nil` if there is none of this place.
    func picture(at second: Int) async -> CGImage?
    func stop()
}

/// The usual one: a second mpv, away from the main thread.
final class FilmPictures: PictureTaker {
    private let decoder: PreviewDecoder
    private let queue = DispatchQueue(label: "timeline pictures", qos: .userInitiated)

    private init(_ item: PlayerItem, trustsServer: Bool) {
        decoder = PreviewDecoder(url: item.url, headers: item.headers, trustsServer: trustsServer)
    }

    /// Not for a torrent, where a second reader takes from the first, nor for a list of parts, which can be a channel.
    static func of(_ item: PlayerItem, trustsServer: Bool) -> FilmPictures? { has(item) ? FilmPictures(item, trustsServer: trustsServer) : nil }

    static func has(_ item: PlayerItem) -> Bool {
        PlaybackSettings.showsPictures && item.magnet == nil && ["http", "https", "file"].contains(item.url.scheme?.lowercased())
            && !["m3u8", "mpd"].contains(item.url.pathExtension.lowercased())
    }

    func picture(at second: Int) async -> CGImage? {
        await withCheckedContinuation { answer in
            queue.async { [decoder] in answer.resume(returning: decoder.picture(at: Double(second))) }
        }
    }

    func stop() { decoder.stop() }
}
