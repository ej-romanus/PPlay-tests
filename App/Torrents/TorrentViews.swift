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
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                Text("Choose a video").lettering(23, .bold).tracking(-0.23).accessibilityAddTraits(.isHeader)
                    .frame(maxWidth: .infinity, alignment: .leading)
                IconButton(tr("Close"), .close, size: 22, disc: theme.surface) { dismiss() }.hears(.cancelAction) { dismiss() }
            }
            .padding(.horizontal, 24)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(model.videos) { video in
                        Button { model.choose(video) } label: { row(video) }
                            .buttonStyle(.press)
                            .accessibilityAddTraits(video.index == model.item.magnet?.file ? .isSelected : [])
                            .overlay(alignment: .top) { if video.id != model.videos.first?.id { Rule() } }
                    }
                }
                .padding(.horizontal, 24)
                .padding(.bottom, 34)
            }
            .scrollIndicators(.hidden)
        }
        .padding(.top, 22)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .foregroundStyle(theme.text)
        .presentationBackground(theme.sheet.color)
        .sheetSize(width: 480, height: 420)
    }

    private func row(_ video: TorrentFile) -> some View {
        let isPlaying = video.index == model.item.magnet?.file
        return HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 3) {
                Text(video.title).lettering(16, .medium).multilineTextAlignment(.leading)
                Text(video.length.formatted(.byteCount(style: .file))).lettering(14).foregroundStyle(theme.muted)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if isPlaying { IconView(.check, size: 22).foregroundStyle(theme.ink) }
        }
        .padding(.vertical, 12)
        .contentShape(Rectangle())
    }
}
