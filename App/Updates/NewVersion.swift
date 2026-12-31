import Observation
import SwiftUI

/// The newest version for iPhone and iPad on PPlay's public page. An app from outside the App Store hears from nobody that there is
/// a newer one, so it looks there itself, once a day at most. GitHub is asked for a list of names, and hears nothing of the viewer.
///
/// Whoever gets PPlay from its maker's own Mac always has a newer one than that page. Macs update themselves, see MacUpdates.
@MainActor @Observable
final class NewVersion {
    static let shared = NewVersion()

    /// The one that was there when this was written, for when nobody has looked yet.
    nonisolated static let first = 1397
    static let names = URL(string: "https://api.github.com/repos/ej-romanus/PPlay-mac/git/matching-refs/tags/ipad-")!

    /// The number of the newest one.
    private(set) var number: Int
    /// The viewer has seen that there is this one.
    private(set) var dismissed: Int
    /// Where the file is, and how to put it on an iPhone or iPad.
    var page: URL { Self.page(number) }

    nonisolated static func page(_ number: Int) -> URL { Invitation.macPage.appending(path: "releases/tag/ipad-\(number)") }

    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private var own: Int
    @ObservationIgnored private let fetch: (URL) async throws -> Data

    private static let key = "NewestVersion", dismissedKey = "DismissedVersion", lookedKey = "LookedForVersion"
    private static let pause: TimeInterval = 24 * 60 * 60

    init(defaults: UserDefaults = .standard, own: Int = Int(VersionPage.number) ?? 0, fetch: @escaping (URL) async throws -> Data = NewVersion.live) {
        (self.defaults, self.own, self.fetch) = (defaults, own, fetch)
        number = max(Self.first, defaults.integer(forKey: Self.key))
        dismissed = defaults.integer(forKey: Self.dismissedKey)
    }

    var isNewer: Bool { own > 0 && number > own }
    var isNews: Bool { isNewer && number > dismissed }

    enum Outcome { case newer, none, failed }

    /// - Parameter again: the viewer asks for it.
    @discardableResult func look(again: Bool = false, now: Date = Date()) async -> Outcome {
        // A clock that was set back shouldn't keep it from looking for years.
        let last = defaults.double(forKey: Self.lookedKey), age = now.timeIntervalSince1970 - last
        guard again || age < 0 || age > Self.pause else { return isNewer ? .newer : .none }
        guard let data = try? await fetch(Self.names), let newest = Self.newest(in: data) else { return .failed }
        defaults.set(now.timeIntervalSince1970, forKey: Self.lookedKey)
        // One that was taken back is no longer offered.
        number = max(Self.first, newest)
        defaults.set(number, forKey: Self.key)
        return isNewer ? .newer : .none
    }

    func dismiss() {
        dismissed = number
        defaults.set(number, forKey: Self.dismissedKey)
    }

    #if DEBUG
    /// Only as long as the app runs.
    func pretend(_ number: Int) { (self.number, own) = (number, number - 1) }
    #endif

    /// `nil` for an answer that makes no sense, and 0 when there is none.
    nonisolated static func newest(in data: Data) -> Int? {
        struct Name: Decodable { var ref: String }
        guard let names = try? JSONDecoder().decode([Name].self, from: data) else { return nil }
        return names.compactMap { name in name.ref.hasPrefix("refs/tags/ipad-") ? Int(name.ref.dropFirst("refs/tags/ipad-".count)) : nil }.max() ?? 0
    }

    nonisolated static func live(_ address: URL) async throws -> Data {
        var request = URLRequest(url: address, timeoutInterval: 15)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        let (data, response) = try await URLSession.shared.data(for: request)
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.badServerResponse) }
        return data
    }
}

struct LooksForNewVersion: ViewModifier {
    @Environment(\.scenePhase) private var scene

    func body(content: Content) -> some View {
        content.task(id: scene) {
            guard scene == .active, !Device.isTesting else { return }
            #if DEBUG
            if CoreNetwork.isDemo { return }
            #endif
            // Home comes first.
            do { try await Task.sleep(for: .seconds(5)) } catch { return }
            await NewVersion.shared.look()
        }
    }
}

/// On Home, once a newer version is there.
struct NewVersionCard: View {
    private let news = NewVersion.shared
    @Environment(\.openURL) private var openURL

    var body: some View {
        if news.isNews {
            ShortCard(icon: .refresh, title: tr("A newer PPlay is there"), text: tr("Get version \(news.number) and install it over this one. Nothing gets lost."),
                      act: (tr("Get it"), { openURL(news.page) }), close: { news.dismiss() })
        }
    }
}

/// On the page of this version.
struct NewVersionLine: View {
    private let news = NewVersion.shared
    @State private var isLooking = false
    @State private var outcome: NewVersion.Outcome?
    @Environment(\.openURL) private var openURL

    var body: some View {
        Card {
            Button(action: act) {
                if news.isNewer { Line(text: tr("Get the newest version"), icon: .refresh, value: String(news.number)) } else {
                    Line(text: tr("Check for updates"), icon: .refresh, value: isLooking ? tr("Looking…") : outcome == NewVersion.Outcome.none ? tr("You have the newest one") : "", opens: false)
                }
            }
            .buttonStyle(.press)
        }
        if news.isNewer { Remark(tr("Install it over this one, with the app that you signed this one with. Nothing of yours gets lost.")) }
        else if outcome == .failed, !isLooking { Remark(tr("PPlay couldn’t look. Check your connection and try again.")) }
    }

    private func act() {
        if news.isNewer { return openURL(news.page) }
        guard !isLooking else { return }
        isLooking = true
        Task {
            outcome = await news.look(again: true)
            isLooking = false
        }
    }
}
