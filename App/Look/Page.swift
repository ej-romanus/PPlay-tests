import SwiftUI

/// A page with large artwork at the top, which goes under the clock. A solid strip appears there once the artwork has gone,
/// or as soon as its words get there, with the way back and the page's name. In a window with the bar at the top the page
/// begins below that, which has the way back.
struct HeroPage<Content: View>: View {
    /// How high the artwork is.
    let hero: Double
    /// The artwork is a card on the page and never goes under the clock.
    var isCard = false
    /// How much of the artwork the words at its foot take, on a page where they would go under the way back.
    var words = 0.0
    /// Joins the way back in the strip.
    var name: String?
    /// Nothing covers this page, so it decides how the clock looks.
    var isOnScreen = true
    /// `nil` for a page that nothing leads back from.
    var goBack: (() -> Void)?
    /// Escape belongs to something on it.
    var keepsKeys = false
    /// Comes back at the top as soon as the page is moved towards its top, from wherever it is.
    var returning: (() -> AnyView)?
    /// At the other end of the strip, once what it stands for has gone.
    var aside: AnyView?
    @ViewBuilder let content: Content

    @Environment(Look.self) private var look
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var isPast = false
    /// Hardly anything of the artwork's colour is left at the top.
    @State private var isPastGlow = false
    /// The page was last moved down, towards its top.
    @State private var isReturning = false
    @State private var last = LastStep()

    /// Doesn't draw the page again when it changes.
    private final class LastStep { var step = 0 }

    private var strip: Double { measures.top + (goBack == nil ? 0 : 52) }
    /// Where the page's top is when the strip appears. That is never at rest, however high the words are.
    private var edge: Double { isCard ? -8 : min(strip - hero + words, -8) }
    /// How far the artwork's colour goes down the page.
    private var glow: Double { hero + 220 }

    var body: some View {
        PageScroll(isFirst: goBack == nil) {
            VStack(alignment: .leading, spacing: 0) { content }
                .padding(.top, measures.hasTopBar ? measures.top : 0)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.bottom, measures.below)
                .showsRefreshMark(below: measures.top)
                .background(alignment: .top) { if measures.hasTopBar || isCard, theme.glow != theme.background { Glow(height: glow) } }
                .background(alignment: .top) {
                    // Only the answer changes the page, not every step of the scrolling.
                    Color.clear.frame(height: 1)
                        .onGeometryChange(for: Bool.self) { [edge] in $0.frame(in: .scrollView).minY < edge } action: { isPast = $0 }
                        // About a quarter of the colour is left there.
                        .onGeometryChange(for: Bool.self) { [glow] in $0.frame(in: .scrollView).minY < -glow * 0.72 } action: { isPastGlow = $0 }
                        .background { if returning != nil { turns } }
                }
        }
        .scrollIndicators(.never)
        .ignoresSafeArea(edges: measures.hasTopBar ? [] : .top)
        .background(theme.background, ignoresSafeAreaEdges: .all)
        .overlay(alignment: .top) { if !measures.hasTopBar { bar.ignoresSafeArea(edges: .top) } }
        .overlay(alignment: .top) {
            if let returning, isReturning {
                returning()
                    .padding(.top, measures.top)
                    .background { cardStrip }
                    .ignoresSafeArea(edges: .top)
                    .transition(reducesMotion ? .fade : .move(edge: .top).combined(with: .opacity))
            }
        }
        .escapes(goBack, isFree: isOnScreen && !keepsKeys)
        .animation(Motion.page(reduced: reducesMotion), value: isReturning)
        .animation(Motion.fade, value: isPast)
        .animation(Motion.fade, value: aside == nil)
        .onChange(of: isOnScreen ? isUnderClock : nil, initial: true) { _, isUnder in if let isUnder { look.isOverArtwork = isUnder } }
        // The next page says it for itself, so nothing is said when this one goes.
        .onChange(of: isOnScreen ? isPastGlow : nil, initial: true) { _, isPast in if let isPast { look.isPastGlow = isPast } }
    }

    /// In the colour that the page has there.
    private var cardStrip: some View {
        StripGround(tone: isPastGlow ? theme.background : theme.glow).animation(Motion.page(reduced: reducesMotion), value: isPastGlow)
    }

    /// In steps, so that a trembling finger doesn't count.
    private var turns: some View {
        Color.clear.onGeometryChange(for: Int.self) { Int(($0.frame(in: .scrollView).minY / 40).rounded()) } action: { step in
            let isUp = step > last.step
            if step != last.step { last.step = step }
            // Near the top, what comes back is there by itself.
            if isUp != isReturning || step > -4 { isReturning = isUp && step <= -4 }
        }
    }

    /// The bar at the top has the clock over its own colour.
    private var isUnderClock: Bool? { !isPast && !measures.hasTopBar && !isCard && hero > measures.top + 60 }

    private var bar: some View {
        HStack(spacing: 16) {
            if let goBack {
                // The disc is for the artwork. On the strip it would be a blot.
                IconButton(tr("Back"), .back, size: 26, disc: isPast ? nil : theme.veil(0.5), action: goBack)
                    .foregroundStyle(isPast ? theme.text : .white)
                    .keyboardShortcut("[", modifiers: .command)
                if measures.kind != .phone { title }
            }
            Spacer(minLength: 0)
            if let aside, isPast { aside.transition(reducesMotion ? .opacity : .scale(scale: 0.9).combined(with: .opacity)) }
        }
        .overlay { if measures.kind == .phone, goBack != nil { title.padding(.horizontal, 56) } }
        .padding(.horizontal, measures.kind == .phone ? max(14, measures.margin - 6) : measures.margin)
        .padding(.top, measures.top)
        .frame(height: strip, alignment: .center)
        .background { if isPast { if isCard { cardStrip } else { StripGround(tone: theme.background) } } }
        .allowsHitTesting(goBack != nil)
    }

    @ViewBuilder private var title: some View {
        // Larger words have no room in the strip.
        if isPast, let name { Text(name).lettering(17, .bold).lineLimit(1).dynamicTypeSize(...DynamicTypeSize.xxxLarge).accessibilityHidden(true) }
    }
}

/// The artwork's colour at the top of the page, going over into the page's own. It moves with the page, and goes on above it
/// for whoever pulls the page down.
private struct Glow: View {
    let height: Double
    @Environment(\.theme) private var theme

    var body: some View {
        let steps: [(Double, Double)] = [(1, 0), (0.9, 0.2), (0.62, 0.45), (0.28, 0.7), (0.08, 0.88), (0, 1)]
        VStack(spacing: 0) {
            theme.glow.color.frame(height: 1000)
            steps.map { Theme.Stop(tone: theme.background.mixed(with: theme.glow, by: $0.0), at: $0.1) }.gradient().frame(height: height)
        }
        .offset(y: -1000)
        .frame(height: 0, alignment: .top)
        .accessibilityHidden(true)
    }
}

/// Behind what stays at the top while the page moves away under it, with a soft lower edge.
private struct StripGround: View {
    let tone: Tone

    var body: some View {
        tone.color
            .overlay(alignment: .bottom) {
                LinearGradient(colors: [tone.color, tone.opacity(0).color], startPoint: .top, endPoint: .bottom)
                    .frame(height: 16).offset(y: 16)
            }
            .allowsHitTesting(false)
    }
}

/// What stands beside the name of a page about someone: their picture on its left, and who they are below it.
struct NameLead {
    var picture: AnyView?
    var width = 0.0
    var note: String?
}

/// A page with its name at the top, such as Library or Settings.
struct NamedPage<Content: View, Aside: View>: View {
    let name: String
    /// `nil` for a page that nothing leads back from.
    var goBack: (() -> Void)?
    /// How wide it gets. `nil` for text and lists, which are hard to read when they are wider than usual.
    var limit: Double?
    /// The top has the colour of the page's picture.
    var glows = false
    /// What stands beside the name begins right after it and has the rest of the line.
    var hasWideAside = false
    var lead: NameLead?
    /// Beside the name.
    @ViewBuilder let aside: Aside
    @ViewBuilder let content: Content

    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize
    @State private var isPast = false

    var body: some View {
        PageScroll(isFirst: goBack == nil) {
            VStack(alignment: .leading, spacing: 20) {
                head
                content
            }
            .frame(maxWidth: widest, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: measures.hasTopBar ? .center : .leading)
            .padding(.top, measures.kind == .phone ? 4 : measures.hasTopBar ? measures.top + 8 : 14)
            .padding(.bottom, measures.below)
            .showsRefreshMark(below: measures.hasTopBar ? measures.top : 0)
            .background(alignment: .top) { if glows, theme.glow != theme.background { Glow(height: 420) } }
            .background(alignment: .top) {
                Color.clear.frame(height: 1).onGeometryChange(for: Bool.self) { $0.frame(in: .scrollView).minY < 0 } action: { isPast = $0 }
            }
        }
        .scrollIndicators(.never)
        .background(theme.background, ignoresSafeAreaEdges: .all)
        .overlay(alignment: .top) {
            if isPast, !measures.hasTopBar { StripGround(tone: theme.background).frame(height: measures.top).ignoresSafeArea(edges: .top) }
        }
        .escapes(goBack)
    }

    @ViewBuilder private var head: some View {
        Group {
            if measures.kind == .phone, goBack != nil {
                VStack(alignment: .leading, spacing: 2) {
                    back
                    HStack { title; Spacer(minLength: 8); aside }
                }
            } else if measures.kind == .phone, textSize.isAccessibilitySize, Aside.self != EmptyView.self {
                VStack(alignment: .leading, spacing: 6) { title; aside }.frame(maxWidth: .infinity, alignment: .leading)
            } else if let lead {
                HStack(spacing: 4) { back; led(by: lead) }
            } else if hasWideAside {
                HStack(spacing: 16) { title.fixedSize(); aside.frame(maxWidth: .infinity, alignment: .leading) }.frame(minHeight: 46)
            } else {
                HStack(spacing: 4) { back; title; Spacer(minLength: 8); aside }.frame(minHeight: 46)
            }
        }
        .padding(.horizontal, measures.margin)
    }

    private func led(by lead: NameLead) -> some View {
        let beside = lead.picture == nil ? 0 : lead.width + 22
        return HStack(spacing: 22) {
            lead.picture
            VStack(alignment: .leading, spacing: 8) {
                BigTitle(text: name, size: 38, width: max(120, room - beside))
                if let note = lead.note {
                    Text(note).lettering(17).foregroundStyle(theme.muted).lineLimit(2).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    private var widest: Double { limit ?? (720 * measures.letters).rounded() }

    /// For the name.
    private var room: Double {
        let isBesideBack = goBack != nil && measures.kind != .phone && !measures.hasTopBar
        return min(widest, measures.page) - 2 * measures.margin - (isBesideBack ? 36 : 0)
    }

    /// A long name gets more lines, unless something stands beside it.
    @ViewBuilder private var title: some View {
        if Aside.self == EmptyView.self {
            BigTitle(text: name, size: 38, width: max(120, room))
        } else {
            Text(name).titleLettering(38, for: name).lineLimit(1).minimumScaleFactor(0.6).accessibilityAddTraits(.isHeader)
        }
    }

    @ViewBuilder private var back: some View {
        if let goBack, !measures.hasTopBar { IconButton(tr("Back"), .back, size: 26, action: goBack).padding(.leading, -12).keyboardShortcut("[", modifiers: .command) }
    }
}

extension NamedPage where Aside == EmptyView {
    init(name: String, goBack: (() -> Void)? = nil, limit: Double? = nil, glows: Bool = false, lead: NameLead? = nil, @ViewBuilder content: () -> Content) {
        self.init(name: name, goBack: goBack, limit: limit, glows: glows, lead: lead, aside: { EmptyView() }, content: content)
    }
}

extension View {
    /// VoiceOver's way back, two fingers that draw a Z, and a keyboard's: Escape.
    @ViewBuilder func escapes(_ goBack: (() -> Void)?, isFree: Bool = true) -> some View {
        if let goBack { accessibilityAction(.escape, goBack).background { EscapeKey(isFree: isFree, act: goBack) } } else { self }
    }

    /// Something on this page needs Return and Escape for itself.
    func takesKeys(_ takes: Bool) -> some View { preference(key: TakesKeys.self, value: takes) }
}

struct TakesKeys: PreferenceKey {
    static let defaultValue = false

    static func reduce(value: inout Bool, nextValue: () -> Bool) { value = value || nextValue() }
}

private struct EscapeKey: View {
    let isFree: Bool
    let act: () -> Void
    @Environment(\.isUnderFilm) private var isUnderFilm

    var body: some View {
        HiddenKey(.cancelAction, act: act).disabled(!isFree || isUnderFilm || Glances.shared.now != nil)
    }
}
