import SwiftUI
import Testing
@testable import PPlay

/// An iPad and an iPhone give the app's main thread 1 MB for everything that is under way at once. A Mac gives 8, and goes on where they stop the app.
@MainActor @Suite(.serialized) struct StackTests {
    @Test(arguments: ["More", "Picture", "More for the picture", "Fine-tune the presets", "Buttons", "Sound options", "Letters and colours", "Second language", "Audio & subtitles", "Kept for this title",
                      "Find subtitles", "Episodes", "Queue", "Add films", "After a film", "Settings", "Settings, Picture", "Settings, Subtitles"])
    func opensWithinAnIPadsStack(_ name: String) throws {
        let renderer = ImageRenderer(content: AnyView(screen(name)).environment(Core.shared).environment(Look.shared).environment(Places()))
        renderer.proposedSize = ProposedViewSize(width: 1210, height: 834)
        var picture: CGImage?
        let used = try stack { picture = renderer.cgImage }
        #expect(picture != nil)
        print("\(name) takes \(used / 1024) KB of stack")
        // Half, because the player around it needs some too. Optimised, as people get it, the app takes less than here.
        #expect(used < 504 * 1024, "\(name) takes \(used / 1024) KB")
    }

    private func screen(_ name: String) -> any View {
        let model = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A"), mpv: { StandIn() })
        let layout = PlayerLayout(size: CGSize(width: 1210, height: 834), safe: .init(top: 24, bottom: 20)), open = Binding<PlayerPanel?>.constant(nil)
        switch name {
        case "More":
            return MorePanel(model: model, sleep: SleepTimer(), layout: layout, buttons: [], possible: [], open: open, showsStatistics: .constant(false),
                             sourceCount: 3, download: ("Download", {}), act: { _ in }, fromStart: {}, touch: {}, close: {})
        case "Picture": return PicturePanel(model: model, layout: layout, note: "Kept", open: open, touch: {}, close: {})
        case "More for the picture": return MorePicturePanel(model: model, layout: layout, note: "Kept", open: open, touch: {}, close: {})
        case "Fine-tune the presets": return StepsPanel(model: model, layout: layout, open: open, touch: {}, close: {})
        case "Buttons": return ButtonsPanel(layout: layout, close: {})
        case "Sound options": return SoundPanel(model: model, layout: layout, open: open, touch: {}, close: {})
        case "Letters and colours": return LettersPanel(model: model, layout: layout, open: open, touch: {}, close: {})
        case "Second language": return SecondSubtitlesPanel(model: model, layout: layout, open: open, touch: {}, close: {})
        case "Find subtitles":
            return FindSubtitlesPanel(model: model, search: SubtitleSearch(film: nil), layout: layout, file: "", isAsking: false, open: open,
                                      isWriting: .constant(false), touch: {}, close: {})
        case "Audio & subtitles":
            return TracksPanel(model: model, layout: layout, note: "Kept", found: nil, open: open, touch: {}, onAddFile: {}, onAddLink: {}, close: {})
        case "Kept for this title": return KeptPanel(model: model, layout: layout, open: open, touch: {}, close: {})
        case "Episodes":
            // Without any picture, so that all of them are drawn.
            let episodes = (1...6).map { Episode(id: "a:1:\($0)", title: "A", season: 1, episode: $0, watched: false, upcoming: false) }
            let details = Title.Details(name: "A", shape: .poster, genres: [], cast: [], directors: [], inLibrary: false, watched: false, progress: 0, videos: episodes)
            return EpisodesPanel(title: TitleRef(type: "series", id: "a", name: "A"), details: details, current: "a:1:2", layout: layout,
                                 isWriting: .constant(false), play: { _ in }, playNext: { _ in }, close: {})
        case "Queue", "Add films":
            let queue = FilmQueue(defaults: UserDefaults(suiteName: "StackTests")!), stage = Stage(waiting: queue)
            for number in 1...6 { queue.add(TitleRef(type: "movie", id: "\(number)", name: "A")) }
            stage.play(PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A"), onVideo: { _ in }, onProgress: { _, _ in })
            return name == "Queue" ? UpNextPanel(showing: stage.showing!, layout: layout, open: open, touch: {}, close: {})
                : AddFilmsPanel(showing: stage.showing!, layout: layout, open: open, isWriting: .constant(false), touch: {}, close: {})
        case "After a film":
            let films = (1...6).map { Poster(id: "\($0)", type: "movie", name: "A", shape: .poster) }
            return AfterPage(titles: films, showing: nil, layout: layout, again: {}, onStop: {})
        case "Settings, Picture": return PicturePage()
        case "Settings, Subtitles": return SubtitlesPage(goBack: {})
        default: return SettingsPage()
        }
    }

    /// How many bytes of the stack this needs at its deepest: what lies below is filled with a pattern first, and then looked through for the lowest change.
    private func stack(_ work: () -> Void) throws -> Int {
        var here = 0
        let place = withUnsafeMutablePointer(to: &here) { UInt(bitPattern: $0) }
        let end = UInt(bitPattern: pthread_get_stackaddr_np(pthread_self())) - UInt(pthread_get_stacksize_np(pthread_self()))
        // Not right up to the end, and not where `memset` itself stands.
        let low = end + 65536, high = place - 16384
        try #require(low < high)
        let room = try #require(UnsafeMutableRawPointer(bitPattern: low))
        memset(room, 0xA5, Int(high - low))
        work()
        var untouched = 0
        while untouched < Int(high - low), room.load(fromByteOffset: untouched, as: UInt8.self) == 0xA5 { untouched += 64 }
        return Int(place - low) - untouched
    }
}
