import SwiftUI

/// How bold PPlay's network for anime makes lines, for all that it enlarges.
struct AnimeLinesSlider: View {
    var changed: () -> Void = {}
    @AppStorage(PictureSettings.Key.animeLines) private var lines = AnimeLines.natural
    @State private var waiting: Task<Void, Never>?

    var body: some View {
        let all = AnimeLines.allCases.map { Double($0.rawValue) }
        LetterSlider(name: tr("Lines"), value: Double(lines.rawValue), range: all[0]...all[all.count - 1], words: lines.name, step: 1) { place in
            guard let next = AnimeLines(rawValue: Int(place.rounded())), next != lines else { return }
            lines = next
            // Each place has a network of its own, and those that a finger only passes needn't be loaded.
            waiting?.cancel()
            waiting = Task {
                try? await Task.sleep(for: .seconds(0.3))
                if !Task.isCancelled { changed() }
            }
        }
    }
}
