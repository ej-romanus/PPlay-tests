import SwiftUI

/// Plays a web address or a magnet link, and keeps the last ones.
struct OpenLinkPage: View {
    let goBack: () -> Void
    @Environment(RecentLinks.self) private var recents
    @Environment(Stage.self) private var stage
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @State private var text = ""
    @State private var picks = false

    private var isAddon: Bool { AddonLinks.areIn(text) }
    private var canOpen: Bool { isAddon || LinkParser.url(from: text) != nil || (try? Magnet(text)) != nil }

    private var note: String? {
        guard !text.isEmpty else { return nil }
        if isAddon { return tr("This is an add-on. PPlay looks at it first, and adds it when you say so.") }
        guard Magnet.isLink(text) else { return canOpen ? nil : tr("Enter a web address that starts with http or https, or a magnet link.") }
        do {
            _ = try Magnet(text)
            return tr("This film comes from other people who have it. They can see your internet address while you watch.")
        } catch { return error.localizedDescription }
    }

    var body: some View {
        NamedPage(name: tr("Open a link or file"), goBack: goBack) {
            VStack(alignment: .leading, spacing: 12) {
                TextField("", text: $text, prompt: Text("https://").foregroundStyle(theme.muted))
                    .keyboardType(.URL)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.go)
                    .onSubmit { open(text) }
                    .accessibilityLabel("Video link")
                    .boxed()
                if let note { Text(note).lettering(14).lineSpacing(2).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true) }
                Button { open(text) } label: { if isAddon { Text("Look at it") } else { Caption(tr("Play"), .play) } }
                    .buttonStyle(.theme(.main, fills: true))
                    .disabled(!canOpen)
            }
            .padding(.horizontal, measures.margin)
            Card { Button { picks = true } label: { Line(text: Device.isMac ? tr("Choose a film on this Mac") : tr("Choose a film in Files"), icon: .film) }.buttonStyle(.press) }
            if !recents.links.isEmpty {
                RowHead(tr("Recent")).padding(.top, 10)
                Card {
                    ForEach(recents.links) { link in
                        if link.id != recents.links.first?.id { Rule() }
                        RecentLine(link: link) { stage.play(link, from: recents) } remove: { recents.remove(link.url) }
                    }
                }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .fileImporter(isPresented: $picks, allowedContentTypes: FilmFile.types) { result in
            if case .success(let file) = result { stage.play(file: file, recents) }
        }
        .onChange(of: places.badLink, initial: true) {
            guard let link = places.badLink else { return }
            places.badLink = nil
            text = link
        }
    }

    /// What can't be opened stays in the field, where the note under it says why.
    private func open(_ link: String) {
        if isAddon {
            text = ""
            return places.addAddon(link)
        }
        guard let item = recents.item(for: link) else { return }
        text = ""
        stage.play(item, from: recents)
    }
}

private struct RecentLine: View {
    let link: RecentLink
    let play: () -> Void
    let remove: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 0) {
            Button(action: play) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(link.title).lettering(16, .medium).foregroundStyle(theme.text).lineLimit(2)
                    Text(detail).lettering(14).foregroundStyle(theme.muted).lineLimit(2).monospacedDigit()
                }
                .multilineTextAlignment(.leading)
                .padding(.leading, 14).padding(.vertical, 10)
                .frame(maxWidth: .infinity, minHeight: 62, alignment: .leading)
            }
            .buttonStyle(.press)
            IconButton(tr("Remove \(link.title)"), .close, size: 18, action: remove).foregroundStyle(theme.muted).padding(.trailing, 4)
        }
    }

    private var detail: String {
        let source = link.magnet != nil ? tr("Magnet link") : link.url.isFileURL ? tr("On this Mac") : link.url.host() ?? ""
        guard link.duration > 0 else { return source }
        return tr("\(source), \(Clock.text(link.position)) of \(Clock.text(link.duration))")
    }
}

extension RecentLinks {
    /// What to play for a link that was typed in or came from another app. `nil` for one that can't be opened.
    func item(for link: String) -> PlayerItem? {
        if let magnet = try? Magnet(link) { return open(magnet) }
        return LinkParser.url(from: link).map { open($0) }
    }
}

extension Stage {
    /// Plays one of the links, and keeps the place in it.
    func play(_ item: PlayerItem, from recents: RecentLinks) {
        play(item, onVideo: { recents.plays($0, from: item.url) }, onProgress: { recents.progress(item.url, position: $0, duration: $1) })
    }

    func play(_ link: RecentLink, from recents: RecentLinks) {
        if link.url.isFileURL { play(file: link.url, recents) } else { play(recents.open(link.url, magnet: link.magnet), from: recents) }
    }
}
