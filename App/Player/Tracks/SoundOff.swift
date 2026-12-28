import AVFAudio
import SwiftUI

extension View {
    /// Tells whether anything of the film can be heard, now and whenever that changes.
    func onSoundOff(of model: PlayerModel, _ tell: @escaping (Bool) -> Void) -> some View { modifier(SoundOff(model: model, tell: tell)) }
}

private struct SoundOff: ViewModifier {
    let model: PlayerModel
    let tell: (Bool) -> Void

    #if os(macOS)
    func body(content: Content) -> some View { content.onChange(of: model.choices.volume == 0, initial: true) { tell($1) } }
    #else
    @State private var watcher: NSKeyValueObservation?
    @State private var deviceIsOff = false

    /// The device's own volume, or the film's with the M key.
    func body(content: Content) -> some View {
        content.onAppear {
            watcher = AVAudioSession.sharedInstance().observe(\.outputVolume, options: [.initial, .new]) { session, _ in
                let isOff = session.outputVolume == 0
                DispatchQueue.main.async { deviceIsOff = isOff }
            }
        }
        .onChange(of: deviceIsOff || model.choices.volume == 0, initial: true) { tell($1) }
    }
    #endif
}
