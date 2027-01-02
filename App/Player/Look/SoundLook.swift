import AVFoundation
#if os(macOS)
import CoreAudio
#endif

/// What is done to the sound.
struct SoundLook: Codable, Equatable {
    var clearsVoices = false
    /// Loud parts softer, quiet ones louder.
    var night = false
    /// Every film about as loud as the last.
    var evens = false
    var bass = false
    /// Surround mixed down here instead of by the system, with clearer voices.
    var stereo = false
    /// The system may spread stereo around someone who wears headphones that can.
    var spatial = true
    /// How many seconds later than the picture. Below 0 for sooner.
    var delay = 0.0
    /// How much louder than full volume, up to 1 for twice as loud. Peaks are held down, so nothing crackles.
    var boost = 0.0

    /// Dolby Atmos and DTS:X play as ordinary surround then, because only that can be changed.
    var changesSound: Bool { clearsVoices || night || evens || bass || stereo || delay != 0 || boost > 0 }

    static let furthest = 1.0

    static let switches: [(name: String, note: String, path: WritableKeyPath<SoundLook, Bool>)] = [
        (tr("Clearer speech"), tr("Brings voices forward and the rest back a little."), \.clearsVoices),
        (tr("Night mode"), tr("Loud scenes softer, quiet ones louder."), \.night),
        (tr("Even loudness"), tr("Every film about as loud as the last."), \.evens),
        (tr("More bass"), tr("Deep sounds a little stronger."), \.bass),
        (tr("Mix to stereo"), tr("Surround with clearer voices, for two speakers or headphones."), \.stereo),
    ]

    /// Steps add up without the crumbs that decimals leave.
    mutating func delay(by step: Double) {
        let next = ((delay + step) * 100).rounded() / 100
        delay = abs(next) < 0.001 ? 0 : min(Self.furthest, max(-Self.furthest, next))
    }

    mutating func boost(by step: Double) { boost = min(1, max(0, ((boost + step) * 100).rounded() / 100)) }

    var engine: PPSoundLook {
        PPSoundLook(voices: .init(clearsVoices), night: .init(night), level: .init(evens), bass: .init(bass), stereo: .init(stereo),
                    spatial: .init(spatial), boost: Float(1 + boost))
    }
}

/// What the sound comes out of. Each keeps its own settings.
enum SoundOutput: String, CaseIterable {
    case speakers, bluetooth, wired, screen

    var name: String {
        switch self {
        case .speakers: tr("Speakers")
        case .bluetooth: tr("Bluetooth")
        case .wired: tr("Wired")
        case .screen: tr("TV")
        }
    }

    #if os(iOS)
    static var current: SoundOutput { of(AVAudioSession.sharedInstance().currentRoute.outputs.first?.portType) }

    static func of(_ port: AVAudioSession.Port?) -> SoundOutput {
        switch port {
        case .bluetoothA2DP, .bluetoothLE, .bluetoothHFP: .bluetooth
        case .headphones, .usbAudio, .lineOut: .wired
        case .HDMI, .airPlay: .screen
        default: .speakers
        }
    }
    #else
    static var current: SoundOutput {
        var device = AudioDeviceID(0), kind = UInt32(0)
        guard read(kAudioHardwarePropertyDefaultOutputDevice, of: AudioObjectID(kAudioObjectSystemObject), into: &device),
              read(kAudioDevicePropertyTransportType, of: device, into: &kind) else { return .speakers }
        switch kind {
        case kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE: return .bluetooth
        case kAudioDeviceTransportTypeUSB: return .wired
        case kAudioDeviceTransportTypeHDMI, kAudioDeviceTransportTypeDisplayPort, kAudioDeviceTransportTypeAirPlay: return .screen
        default:
            // Headphones in the Mac's own socket are another source of the same device.
            var source = UInt32(0)
            let headphones = UInt32(0x6864_706E)        // 'hdpn'
            return read(kAudioDevicePropertyDataSource, of: device, scope: kAudioDevicePropertyScopeOutput, into: &source) && source == headphones
                ? .wired : .speakers
        }
    }

    /// Calls back on the main thread when the Mac's sound goes somewhere else, until what this returns is called.
    static func watch(_ changed: @escaping () -> Void) -> () -> Void {
        var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultOutputDevice, mScope: kAudioObjectPropertyScopeGlobal,
                                                 mElement: kAudioObjectPropertyElementMain)
        let system = AudioObjectID(kAudioObjectSystemObject), listener: AudioObjectPropertyListenerBlock = { _, _ in changed() }
        AudioObjectAddPropertyListenerBlock(system, &address, .main, listener)
        return { AudioObjectRemovePropertyListenerBlock(system, &address, .main, listener) }
    }

    private static func read<Value>(_ what: AudioObjectPropertySelector, of object: AudioObjectID,
                                    scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal, into value: inout Value) -> Bool {
        var address = AudioObjectPropertyAddress(mSelector: what, mScope: scope, mElement: kAudioObjectPropertyElementMain)
        var size = UInt32(MemoryLayout<Value>.size)
        return withUnsafeMutablePointer(to: &value) { AudioObjectGetPropertyData(object, &address, 0, nil, &size, $0) == noErr }
    }
    #endif
}

/// What the Sound page of Settings keeps.
enum SoundSettings {
    static let voicesKey = "NaturalVoices"
    /// At other speeds, whatever the sound comes out of.
    static var keepsVoices: Bool {
        get { UserDefaults.standard.object(forKey: voicesKey) as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: voicesKey) }
    }

    static func key(for output: SoundOutput) -> String { "SoundFor.\(output.rawValue)" }

    static func look(for output: SoundOutput, in store: UserDefaults = .standard) -> SoundLook {
        Saved.read(store.data(forKey: key(for: output)), like: SoundLook()) ?? SoundLook()
    }

    static func keep(_ look: SoundLook, for output: SoundOutput, in store: UserDefaults = .standard) {
        store.set(try? JSONEncoder().encode(look), forKey: key(for: output))
    }
}
