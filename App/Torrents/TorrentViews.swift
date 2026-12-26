import SwiftUI

/// Under the spinner: how many people send the film, and how fast.
struct TorrentWait: View {
    let model: PlayerModel

    var body: some View {
        Text(model.activity?.words ?? TorrentStats.looking)
            .font(.callout.monospacedDigit())
            .foregroundStyle(.white)
            .task {
                while !Task.isCancelled {
                    await model.refreshActivity()
                    try? await Task.sleep(for: .seconds(1))
                }
            }
    }
}

/// For a torrent with several videos, such as a season.
struct VideoPicker: View {
    let model: PlayerModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List(model.videos) { video in
                Button { model.choose(video) } label: {
                    HStack {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(video.title)
                            Text(video.length.formatted(.byteCount(style: .file))).font(.footnote).foregroundStyle(.secondary)
                        }
                        Spacer()
                        if video.index == model.item.magnet?.file { Image(systemName: "checkmark").accessibilityLabel("Playing") }
                    }
                }
                .foregroundStyle(.primary)
            }
            .navigationTitle("Choose a video")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
        }
        .sheetSize(width: 480, height: 420)
    }
}
