import SwiftUI

/// The design's icons, in Look.xcassets. They take the colour of the text around them.
enum Icon: String, CaseIterable {
    case airplay, back, bell, bolt, calendar, calm, camera, cards, chapters, check, clock, close, cloud, code, contrast, doc, down, drop, eye, eyeoff, film, fill, gear, globe, grain, grip, hold, home
    case info, library, link, list, lock, moon, more, motion, next, palette, pause, picture, pip, play, plus, puzzle, refresh, `repeat`, right, rows, saved, search, send
    case skipback, skipforward, sound, soundoff, speed, star, stats, subs, sun, thumbdown, thumbdownon, thumbsup, thumbsupon, thumbup, thumbupon, trophy, turn, tv, up, updown, user
}

struct IconView: View {
    let icon: Icon
    /// Grows with the text beside it.
    @ScaledMetric private var size: Double
    @Environment(\.letters) private var letters

    init(_ icon: Icon, size: Double = 24) {
        self.icon = icon
        _size = ScaledMetric(wrappedValue: size, relativeTo: .body)
    }

    var body: some View {
        // In whole points. Words beside it lose their last letters where the last digit of such a sum is off, which happens with a width like 16.4.
        let side = letters == 1 ? size : (size * letters).rounded()
        Image("icon-\(icon.rawValue)").resizable().scaledToFit().frame(width: side, height: side).accessibilityHidden(true)
    }
}

/// PPlay's mark: a P made of a stem and a play triangle, twice.
struct Mark: View {
    let height: Double
    var front: Tone
    var back: Tone

    var body: some View {
        ZStack {
            Image("icon-markback").resizable().foregroundStyle(back)
            Image("icon-markfront").resizable().foregroundStyle(front)
        }
        .frame(width: height * 1.18, height: height)
        .accessibilityHidden(true)
    }
}

/// The mark where it stands for the app. It has no name beside it, and only VoiceOver says one.
struct Logo: View {
    let height: Double
    var front: Tone
    var back: Tone

    var body: some View {
        Mark(height: height, front: front, back: back)
            .accessibilityElement()
            .accessibilityLabel("PPlay")
    }
}
