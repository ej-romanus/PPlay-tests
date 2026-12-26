#if os(iOS)
import SwiftUI
import Testing
@testable import PPlay

@Suite(.serialized) @MainActor struct KeepShots {
    @Test(arguments: [("ipad", 1194.0, 834.0), ("phone", 393.0, 852.0), ("side", 852.0, 393.0)], ["note", "stays", "steps"])
    func shot(_ screen: (String, Double, Double), _ what: String) async throws {
        let before = PictureSettings.easesOff
        PictureSettings.easesOff = what != "stays"
        defer { PictureSettings.easesOff = before }
        let store = try #require(UserDefaults(suiteName: "KeepShots-\(UUID().uuidString)"))
        let reader = StandInReader(), apple = StandIn()
        apple.film = Film(codec: .hevc, width: 1920, height: 1080)
        let model = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A"), mpv: { StandIn() }, reader: { reader },
                                wishes: TrackWishes(title: "tt1", store: store))
        model.start()
        reader.say(.apple(apple))
        apple.say(.ready)
        model.setPicture(PictureLook(preset: .film))
        apple.say(.pictureState(what == "stays" ? .working(["ArtCNN_C4F32.glsl"]) : .tooMuch))
        defer { model.close() }
        let size = CGSize(width: screen.1, height: screen.2), layout = PlayerLayout(size: size)
        let view = ZStack {
            Color(white: 0.35)
            if what == "steps" { StepsPanel(model: model, layout: layout, open: .constant(.steps), touch: {}, close: {}) }
            else { PicturePanel(model: model, layout: layout, note: nil, open: .constant(.picture), touch: {}, close: {}) }
        }
        .ignoresSafeArea().themed().environment(Look.shared).environment(Core.shared)
        let window = UIWindow(windowScene: try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first))
        window.frame = CGRect(origin: .zero, size: size)
        window.rootViewController = UIHostingController(rootView: view)
        window.isHidden = false
        try await Task.sleep(for: .seconds(2))
        let format = UIGraphicsImageRendererFormat()
        format.scale = 2
        let image = UIGraphicsImageRenderer(size: size, format: format).image { _ in window.drawHierarchy(in: window.bounds, afterScreenUpdates: true) }
        window.isHidden = true
        try FileManager.default.createDirectory(atPath: "/tmp/keep", withIntermediateDirectories: true)
        try #require(image.jpegData(compressionQuality: 0.6)).write(to: URL(filePath: "/tmp/keep/\(screen.0)-\(what).jpg"))
    }
}
#endif
