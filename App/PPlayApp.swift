#if os(iOS)
import SwiftUI

@main
struct PPlayApp: App {
    @UIApplicationDelegateAdaptor private var life: PhoneLife
    @Environment(\.scenePhase) private var scene
    @State private var core = Core.shared

    /// The tests start cores of their own, and there can be only one at a time.
    init() {
        if Device.isTesting { return }
        Device.readCaptions()
        Core.shared.start()
        NoteTaps.shared.listen()
        Reports.shared.listen()
        Awake.keepNoting()
    }

    var body: some Scene {
        WindowGroup { StartView().environment(core) }
            .commands { PadCommands() }
            .onChange(of: scene) {
                if Device.isTesting { return }
                switch scene {
                case .active:
                    Today.shared.look()
                    Device.readCaptions()
                    core.returned()
                    Downloads.shared.wake()
                case .background: save()
                default: break
                }
            }
            .backgroundTask(.urlSession(LinkFetcher.Way.wifi.rawValue)) { await Downloads.shared.catchUp(.wifi) }
            .backgroundTask(.urlSession(LinkFetcher.Way.any.rawValue)) { await Downloads.shared.catchUp(.any) }
    }

    /// iOS puts the app to sleep soon after it is left, and the last position still has to reach the account.
    private func save() {
        let app = UIApplication.shared
        var task = UIBackgroundTaskIdentifier.invalid
        func end() {
            app.endBackgroundTask(task)
            task = .invalid
        }
        task = app.beginBackgroundTask(withName: "Save progress") { end() }
        guard task != .invalid else { return }
        Task {
            // The player pauses in the same moment, and that has to come first.
            try? await Task.sleep(for: .milliseconds(500))
            if UIApplication.shared.applicationState == .background { Watching.current?.left() }
            Keeping.shared.settle(with: core)
            await core.save(within: .seconds(15))
            end()
        }
    }
}
#endif
