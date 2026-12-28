#if os(iOS)
import AVKit
import SwiftUI

/// Not on the Mac, whose own menu bar sends the sound or the whole screen to a television. iOS draws the button and the
/// list of televisions and speakers.
struct AirPlayButton: UIViewRepresentable {
    /// The list is on screen, and goes away if this button does.
    @Binding var isOpen: Bool
    /// It lies unseen over a line of a list, which says what it does.
    var isClear = false

    final class Watcher: NSObject, AVRoutePickerViewDelegate {
        var changed: (Bool) -> Void = { _ in }

        func routePickerViewWillBeginPresentingRoutes(_ routePickerView: AVRoutePickerView) { changed(true) }
        func routePickerViewDidEndPresentingRoutes(_ routePickerView: AVRoutePickerView) { changed(false) }
    }

    func makeCoordinator() -> Watcher { Watcher() }

    func makeUIView(context: Context) -> AVRoutePickerView {
        let view = AVRoutePickerView()
        view.prioritizesVideoDevices = true
        view.tintColor = isClear ? .clear : .white
        view.activeTintColor = isClear ? .clear : .white
        view.delegate = context.coordinator
        return view
    }

    func updateUIView(_ view: AVRoutePickerView, context: Context) { context.coordinator.changed = { isOpen = $0 } }
}
#endif
