import Foundation
import Network
import Observation

/// The most that Play takes by itself where data is dear. Any source can still be picked by hand.
enum DataLimit: String, CaseIterable {
    case none, p1080, p720

    static let key = "MobileDataLimit"
    static let usual = DataLimit.p1080
    static var saved: DataLimit { UserDefaults.standard.string(forKey: key).flatMap(DataLimit.init(rawValue:)) ?? usual }

    var name: String {
        switch self {
        case .none: tr("No limit")
        case .p1080: tr("1080p, up to 8 GB")
        case .p720: tr("720p, up to 3 GB")
        }
    }

    private var most: (quality: SourceFacts.Quality, gigabytes: Int64)? {
        switch self {
        case .none: nil
        case .p1080: (.p1080, 8)
        case .p720: (.p720, 3)
        }
    }

    /// The best there is under it, so that nobody has to wait for more.
    var quality: SourceFacts.Quality { most?.quality ?? .p4K }

    /// 0 for a source that keeps to it, and otherwise more the more data it takes.
    func excess(_ facts: SourceFacts) -> Int {
        guard let most else { return 0 }
        // What is untouched is never small, also when nobody says how large it is.
        if facts.size ?? 0 == 0, facts.making?.isUntouched == true { return 1 + (facts.quality > .p1080 ? 60 : 30) }
        guard facts.quality > most.quality || facts.size ?? 0 > most.gigabytes << 30 else { return 0 }
        // Without a size, what is usual for that much picture.
        return 1 + (facts.size.map { Int($0 >> 30) } ?? (facts.quality > .p1080 ? 20 : 8))
    }
}

/// Whether what is played costs the viewer something: mobile data, a hotspot, or Low Data Mode. Main thread only.
@MainActor @Observable
final class DearData {
    static let shared = DearData()

    private(set) var isOn = false
    @ObservationIgnored private let monitor = NWPathMonitor()

    private init() {
        // To look at it where there is only Wi-Fi: -mobileData YES
        if UserDefaults.standard.bool(forKey: "mobileData") {
            isOn = true
            return
        }
        monitor.pathUpdateHandler = { [weak self] path in
            MainActor.assumeIsolated {
                let isDear = path.isExpensive || path.isConstrained
                if let self, self.isOn != isDear { self.isOn = isDear }
            }
        }
        monitor.start(queue: .main)
    }

    /// What holds now.
    var limit: DataLimit { isOn ? .saved : .none }
}
