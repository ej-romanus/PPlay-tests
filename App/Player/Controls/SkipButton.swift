import Accessibility
import SwiftUI

/// Leaves out the opening, the recap or the credits. It is there with the controls and without them.
struct SkipButton: View {
    let companion: Companion
    let layout: PlayerLayout
    let showsControls: Bool
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        let skipper = companion.skipper, offer = showsControls || skipper.standsAlone ? skipper.offer : nil
        ZStack {
            if let offer {
                let words = Self.words(offer, of: skipper)
                Button(action: companion.skip) {
                    HStack(spacing: 10) {
                        if case .back = offer { IconView(.back, size: 21) }
                        Text(words).lettering(16, .bold).lineLimit(1)
                        if case .skip = offer { IconView(.next, size: 21) }
                    }
                    .filmWords()
                }
                .buttonStyle(.bareWords)
                .transition(.fade)
                .onAppear { AccessibilityNotification.Announcement(words).post() }
            }
        }
        .animation(Motion.quick(reduced: reducesMotion), value: offer)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.trailing, layout.side)
        .padding(.bottom, showsControls ? layout.dockTop + 14 : layout.alone)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
    }

    static func words(_ offer: Skipper.Offer, of skipper: Skipper) -> String {
        switch offer {
        case .skip where skipper.takesOpening: tr("Skip recap and intro")
        case .skip(let part): part.kind.skip
        case .back(let part): part.kind.goBack
        }
    }
}
