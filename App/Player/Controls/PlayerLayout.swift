import Foundation

/// The sizes of the player's controls. They follow from the room the player has, not from the device.
struct PlayerLayout: Equatable {
    /// What the clock, the camera and the home bar take.
    struct Edges: Equatable {
        var top = 0.0, leading = 0.0, bottom = 0.0, trailing = 0.0
    }

    enum PanelShape { case wide, sheet, card }

    /// From edge to edge, with what is under the clock and the home bar.
    var size: CGSize
    var safe = Edges()

    /// An iPad, or a large window.
    var isBig: Bool { min(size.width, size.height) > 700 }
    var isTall: Bool { size.height > size.width }
    /// An iPhone held upright, or a window like it.
    var isCompact: Bool { isTall && !isBig }
    /// Room for words beside the icons.
    var hasWords: Bool { size.width > 700 }

    /// How many buttons go below the timeline.
    var mostButtons: Int { size.width >= 900 ? 11 : 6 }

    /// A card in the middle leaves the title and the dock free, unless the window is too low for that.
    var tallestCard: Double { min(size.height - 40, max(390, size.height - 2 * (dockTop + 10))) }

    /// From the edge to the controls, also beside a camera.
    var side: Double {
        let edge = max(safe.leading, safe.trailing)
        return isBig ? max(34, edge) : isTall ? max(14, edge) : max(edge, 16) + 4
    }

    var top: Double {
        if isTall { return isBig ? max(34, safe.top + 10) : max(16, safe.top + 5) }
        return isBig ? max(30, safe.top + 6) : max(16, safe.top + 4)
    }

    /// Between the dock and the lower edge.
    var dockGap: Double { isBig ? max(26, safe.bottom + 6) : isTall ? max(14, safe.bottom) : 16 }
    var dockHeight: Double { hasWords ? 96 : 106 }
    /// From the lower edge to the top of the dock.
    var dockTop: Double { dockGap + dockHeight }

    /// From the lower edge to what stands over the film without the controls.
    var alone: Double { max(34, safe.bottom + 6) }

    /// What says that the next episode comes.
    enum Card: Double { case pill = 50, box = 160 }

    /// From the lower edge to the bars that change something in the film.
    var barGap: Double { isBig ? dockTop + 78 : isCompact ? max(40, safe.bottom + 6) : 20 }

    /// How high the sheet with sound and subtitles is.
    var tracksHeight: Double { isBig ? min(520, size.height * 0.6) : isTall ? min(720, size.height * 0.78) : size.height - 24 }

    /// Beside that sheet there is room for subtitles. Elsewhere they would stand behind its words.
    var tracksLeaveSubtitles: Bool { isBig && !isTall }

    /// Between the dock and the row of speeds.
    var speedGap: Double { isBig ? 78 : isTall ? 16 : 10 }

    /// From the lower edge to the top of a bar that subtitles go above, with all the rows it can have.
    private func top(of bar: PlayerPanel) -> Double {
        switch bar {
        case .timing: barGap + 232
        case .moment, .colours: (isBig ? dockTop + 14 : barGap) + (isCompact ? 310 : 206)
        // Two rows of its own, and what a button did.
        case .glow: (isBig ? dockTop + 14 : barGap) + 180
        // On an iPad on its side they stand below it.
        case .speed: isBig && !isTall ? 0 : dockTop + speedGap + 62
        default: 0
        }
    }

    /// How much of the lower edge the controls lie over, in hundredths of the height. Subtitles go above it.
    func covered(byDock: Bool, bar: PlayerPanel? = nil, tracks: Bool = false, card: Card? = nil) -> Int {
        var top = byDock ? dockTop : 0
        if tracks, tracksLeaveSubtitles { top = max(top, tracksHeight) }
        if let bar { top = max(top, self.top(of: bar)) }
        if let card { top = max(top, (byDock ? dockTop + 14 : alone) + card.rawValue) }
        // The upper half is for the film, however small the window is.
        return size.height > 0 ? min(60, Int((top / size.height * 100).rounded(.up))) : 0
    }

    /// Where the middle of the big buttons is, from the top.
    var middle: Double { size.height * (isTall ? 0.5 : isBig ? 0.49 : 0.46) }
    var play: Double { isBig ? 88 : isTall ? 70 : 76 }
    var skip: Double { isBig ? 70 : 60 }
    /// The buttons beside it stand at 22 and 78 hundredths of the width, under the thumbs.
    var middleGap: Double { max(16, 0.28 * min(size.width, 1500) - (play + skip) / 2) }

    /// Where the middle of a skip button is, from the left. The same whether it stands beside the others or by itself.
    /// - Parameter way: 1 for forward, -1 for back.
    func skipPlace(_ way: Int) -> Double { size.width / 2 + Double(way) * ((play + skip) / 2 + middleGap) }

    var panel: PanelShape { isBig ? .card : isTall ? .sheet : .wide }
}
