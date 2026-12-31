import SwiftUI

// Download on a title's page: how it stands, and what can be done about it.

/// The download of one film or episode, for its button or its line in a menu.
struct TitleDownload {
    /// With the film or episode in `video`.
    var title: TitleRef
    var about: FilmAbout
    var getter: DownloadGetter
    var core: Core
    /// Asks what to do with one that is there.
    var ask: (Download) -> Void

    @MainActor func act() {
        if let download { ask(download) } else { getter.get(title, about: about, with: core) }
    }

    @MainActor var download: Download? { Downloads.shared.find(title: title.id, video: title.video) }
}

/// Only this follows the store, which changes several times a second while something loads.
struct TitleDownloadReader<Content: View>: View {
    let source: TitleDownload
    /// Gets the words, the icon and whether there is a download.
    @ViewBuilder let content: (TitleAction) -> Content

    var body: some View {
        let download = source.download, isAsking = source.getter.isAsking(for: source.title)
        content(TitleAction(name: DownloadWords.action(download, isAsking: isAsking, hold: Downloads.shared.hold), icon: icon(download),
                            isOn: download != nil, hint: download == nil ? "" : tr("Asks what to do with it"), slot: 5,
                            percent: download?.state == .running && Downloads.shared.hold == nil ? download.flatMap(DownloadWords.percent) : nil, isOnItsWay: isAsking) { source.act() })
    }

    private func icon(_ download: Download?) -> Icon {
        switch download?.state {
        case .done: .check
        case .paused: .hold
        case .failed: .info
        case nil, .waiting, .running: .drop
        }
    }
}

extension View {
    /// What can be done with a download that is there, once one was asked about.
    func asksAbout(_ download: Binding<Download?>) -> some View { modifier(DownloadQuestion(asked: download)) }

    /// Says why a download didn't start.
    /// - Parameter isFree: nothing lies over this view, where a message could not be seen.
    func says(_ getter: DownloadGetter, isFree: Bool) -> some View {
        let shows = Binding { isFree && getter.holder == nil && getter.problem != nil } set: { if !$0 { getter.problem = nil } }
        return alert(getter.problem?.title ?? "", isPresented: shows, presenting: getter.problem) { _ in
            Button("OK", role: .cancel) {}
        } message: { Text($0.text) }
    }
}

private struct DownloadQuestion: ViewModifier {
    @Binding var asked: Download?

    func body(content: Content) -> some View {
        content.confirmationDialog(asked.map(title) ?? "", isPresented: Binding { asked != nil } set: { if !$0 { asked = nil } },
                                   titleVisibility: .visible, presenting: asked) { download in
            switch download.state {
            case .waiting, .running:
                Button("Pause") { Downloads.shared.pause(download.id) }
                if Downloads.shared.waitsBehind(download.id) { Button("Download this next") { Downloads.shared.putFirst(download.id) } }
            case .paused: Button("Carry on") { Downloads.shared.resume(download.id) }
            case .failed: Button("Try again") { Downloads.shared.resume(download.id) }
            case .done: EmptyView()
            }
            Button(download.state == .done ? tr("Remove download") : tr("Stop and remove"), role: .destructive) {
                Downloads.shared.remove(download.id)
            }
            Button("Cancel", role: .cancel) {}
        } message: { Text(message($0)) }
    }

    private func title(_ download: Download) -> String {
        switch download.state {
        case .waiting, .running: tr("This is still downloading")
        case .paused: tr("This download is paused")
        case .failed: tr("This download failed")
        case .done: tr("Remove this download?")
        }
    }

    private func message(_ download: Download) -> String {
        if case .failed = download.state { return DownloadWords.now(download) }
        guard download.state == .done else { return download.fullName }
        return tr("\(download.fullName) takes up \(DownloadWords.size(download.bytes)).")
    }
}
