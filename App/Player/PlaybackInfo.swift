import SwiftUI

/// What the player is doing right now, in words. For checking speed on a real device.
struct PlaybackInfo {
    struct Row: Identifiable, Equatable {
        let name, value: String
        var id: String { name }
    }

    let rows: [Row]

    /// What the player knows, and then what is the same for both players.
    init(rows: [Row], opened: TimeInterval?, skipped: TimeInterval?, battery: String? = nil) {
        var rows = rows
        if let opened { rows.append(Row(name: tr("First picture"), value: Self.time(opened))) }
        if let skipped { rows.append(Row(name: tr("Last skip"), value: Self.time(skipped))) }
        if let memory = Self.memory() { rows.append(Row(name: tr("Memory"), value: tr("\(memory / 1_048_576) MB"))) }
        if let battery { rows.append(Row(name: tr("Battery"), value: battery)) }
        rows.append(Row(name: tr("Device"), value: Self.heat(ProcessInfo.processInfo.thermalState)))
        self.rows = rows
    }

    static func rows(for stats: MPVStatsSnapshot) -> [Row] {
        let codec = stats.videoCodec.split(separator: " ").first.map { $0.uppercased() } ?? ""
        var rows = [Row(name: tr("Player"), value: "mpv")]
        rows += picture(codec, stats.videoWidth, stats.videoHeight, stats.fps, range: stats.sourceHDR.isEmpty ? "SDR" : stats.sourceHDR)
        rows += [
            Row(name: tr("Decoding"), value: decoder(stats.hwdec)),
            Row(name: tr("Picture"), value: output(stats.activeVO)),
            Row(name: tr("Sound"), value: sound(stats.audioCodec, stats.audioChannels)),
            Row(name: tr("Dropped frames"), value: "\(stats.droppedFrames)"),
        ]
        if stats.totalGPUPassMs > 0, stats.fps > 0 {
            rows.append(Row(name: tr("Drawing"), value: tr("\(number(stats.totalGPUPassMs)) of \(number(1000 / stats.fps)) ms per frame")))
        }
        rows.append(Row(name: tr("Downloaded ahead"), value: time(stats.cacheSeconds)))
        return rows
    }

    static func picture(_ codec: String, _ width: Int, _ height: Int, _ fps: Double, range: String) -> [Row] {
        let started = width > 0
        return [
            Row(name: tr("Video"), value: started ? "\(codec) \(width)×\(height)" : tr("Not started")),
            Row(name: tr("Frame rate"), value: started ? tr("\(number(fps, 3)) fps") : tr("Not started")),
            Row(name: tr("Range"), value: started ? range : tr("Not started")),
        ]
    }

    /// mpv's name for the decoder in use.
    static func decoder(_ name: String) -> String {
        switch name {
        case "videotoolbox": tr("Hardware")
        case "videotoolbox-copy": tr("Hardware, with a copy")
        case "", "—": tr("Not started")
        default: tr("Software")
        }
    }

    /// mpv's name for the output in use.
    static func output(_ name: String) -> String {
        switch name {
        case "avfoundation": tr("Straight from the decoder")
        case "", "—": tr("Not started")
        default: tr("Drawn by mpv")
        }
    }

    /// "TRUEHD 7.1". mpv plays the height of Dolby Atmos and DTS:X as ordinary surround, so it doesn't say those.
    static func sound(_ codec: String, _ channels: Int) -> String {
        let name = codec.split(separator: " ").first.map { $0.uppercased() } ?? ""
        guard !name.isEmpty, name != "—" else { return tr("None") }
        let shape: String? = switch channels {
        case 1: tr("Mono")
        case 2: tr("Stereo")
        case 6: "5.1"
        case 7: "6.1"
        case 8: "7.1"
        default: nil
        }
        return [name, shape].compactMap { $0 }.joined(separator: " ")
    }

    static func heat(_ state: ProcessInfo.ThermalState) -> String {
        switch state {
        case .nominal: tr("Cool")
        case .fair: tr("Warm")
        case .serious: tr("Hot")
        default: tr("Too hot")
        }
    }

    static func time(_ seconds: TimeInterval) -> String { "\(number(seconds)) s" }

    private static func number(_ value: Double, _ digits: Int = 1) -> String {
        value.formatted(.number.precision(.fractionLength(0...digits)))
    }

    /// The figure iOS judges the app by.
    private static func memory() -> UInt64? {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let result = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
            }
        }
        return result == KERN_SUCCESS ? info.phys_footprint : nil
    }
}
