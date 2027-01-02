import ImageIO
import SwiftUI
import WidgetKit

/// The stock and its pictures, as one moment of a widget needs them.
struct WidgetShown {
    /// `nil` until PPlay was open once, and where the widgets can't see what it left for them.
    var stock: WidgetStock?
    var pictures: [String: CGImage] = [:]
    var now = Date()

    /// The system took its background away, and what is behind it now is dark.
    var isBare = false

    var colours: WidgetStock.Colours { isBare ? .init(background: "#000000", surface: "#262626", text: "#FFFFFF", muted: "#B3B3B3", progress: "#FFFFFF") : stock?.colours ?? .init() }

    func bare(_ isBare: Bool) -> WidgetShown {
        var shown = self
        shown.isBare = isBare
        return shown
    }

    func picture(_ name: String?) -> Image? { name.flatMap { pictures[$0] }.map { Image(decorative: $0, scale: 1) } }
}

extension WidgetShown {
    /// With only the pictures that are to be seen, because a widget gets little memory.
    init(from drawer: WidgetDrawer, now: Date = Date(), pictures wanted: (WidgetStock) -> [String?]) {
        let stock = drawer.readStock()
        var pictures: [String: CGImage] = [:]
        for case let name? in stock.map(wanted) ?? [] where pictures[name] == nil {
            guard let data = drawer.read(name), let source = CGImageSourceCreateWithData(data as CFData, nil) else { continue }
            pictures[name] = CGImageSourceCreateImageAtIndex(source, 0, nil)
        }
        self.init(stock: stock, pictures: pictures, now: now)
    }
}

extension Color {
    init(widget hex: String) {
        let value = UInt32(hex.dropFirst(), radix: 16) ?? 0
        self.init(.sRGB, red: Double(value >> 16 & 255) / 255, green: Double(value >> 8 & 255) / 255, blue: Double(value & 255) / 255)
    }
}

extension WidgetStock.Colours {
    /// A theme with a light page has a dark colour here, which is lost on the dark foot of a picture.
    var progressOverPicture: Color { isDark(progress) ? .white : Color(widget: progress) }

    func isDark(_ hex: String) -> Bool {
        let value = UInt32(hex.dropFirst(), radix: 16) ?? 0
        return 0.299 * Double(value >> 16 & 255) + 0.587 * Double(value >> 8 & 255) + 0.114 * Double(value & 255) < 128
    }
}

// MARK: Continue watching

struct ContinueWidgetView: View {
    let shown: WidgetShown
    let family: WidgetFamily

    var body: some View {
        if let kept = shown.stock?.kept, let first = kept.first {
            switch family {
            #if os(iOS)
            case .accessoryCircular: circle(first)
            case .accessoryRectangular: rectangle(first)
            case .accessoryInline: Label([first.name, first.detail].compactMap { $0 }.joined(separator: ", "), systemImage: "play.fill").widgetURL(link(first))
            #endif
            case .systemSmall: small(first)
            case .systemMedium: medium(first, Array(kept.dropFirst().prefix(3)))
            default: large(first, Array(kept.dropFirst().prefix(4)))
            }
        } else {
            WidgetNothing(shown: shown, family: family, symbol: "play.fill", isKnown: shown.stock != nil, text: Text("What you start watching waits here"))
        }
    }

    private func link(_ kept: WidgetStock.Kept) -> URL { WidgetLink.goOn(type: kept.type, id: kept.id).url }

    /// Its picture is the whole background, see `ContinueWidgetBackground`.
    private func small(_ kept: WidgetStock.Kept) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Image(systemName: "play.fill").font(.caption).widgetAccentable()
            Spacer(minLength: 0)
            words(kept, name: .subheadline)
            WidgetBar(shown: shown, part: kept.progress, isOverPicture: true)
        }
        .foregroundStyle(.white)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(spoken(kept))
        .widgetURL(link(kept))
    }

    private func medium(_ first: WidgetStock.Kept, _ rest: [WidgetStock.Kept]) -> some View {
        HStack(spacing: 14) {
            lead(first)
            if !rest.isEmpty {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(rest) { kept in
                        if kept.id != rest[0].id { Spacer(minLength: 4) }
                        line(kept, hasPicture: false)
                    }
                    if rest.count < 3 { Spacer(minLength: 0) }
                }
                .frame(maxWidth: .infinity)
            }
        }
    }

    private func large(_ first: WidgetStock.Kept, _ rest: [WidgetStock.Kept]) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            lead(first)
            VStack(alignment: .leading, spacing: 8) { ForEach(rest) { line($0, hasPicture: true) } }
        }
        .frame(maxHeight: .infinity, alignment: .top)
    }

    private func lead(_ kept: WidgetStock.Kept) -> some View {
        Link(destination: link(kept)) {
            VStack(alignment: .leading, spacing: 4) {
                Spacer(minLength: 0)
                words(kept, name: .subheadline)
                WidgetBar(shown: shown, part: kept.progress, isOverPicture: true)
            }
            .foregroundStyle(.white)
            .padding(10)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .background { WidgetArt(picture: shown.picture(kept.wide ?? kept.poster), colours: shown.colours) }
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
        .accessibilityLabel(spoken(kept))
    }

    private func line(_ kept: WidgetStock.Kept, hasPicture: Bool) -> some View {
        Link(destination: link(kept)) {
            HStack(spacing: 10) {
                if hasPicture { WidgetPoster(picture: shown.picture(kept.poster), colours: shown.colours, width: 28) }
                VStack(alignment: .leading, spacing: 2) {
                    Text(kept.name).font(.caption.weight(.semibold)).foregroundStyle(Color(widget: shown.colours.text))
                    if let detail = kept.detail { Text(detail).font(.caption2).foregroundStyle(Color(widget: shown.colours.muted)) }
                    WidgetBar(shown: shown, part: kept.progress)
                }
                .lineLimit(1)
                .minimumScaleFactor(0.75)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .accessibilityLabel(spoken(kept))
    }

    private func words(_ kept: WidgetStock.Kept, name: Font) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(kept.name).font(name.weight(.semibold)).lineLimit(2).minimumScaleFactor(0.8)
            if let detail = kept.detail { Text(detail).font(.caption2).opacity(0.85).lineLimit(1).minimumScaleFactor(0.75) }
        }
    }

    private func spoken(_ kept: WidgetStock.Kept) -> Text { Text("Continue \([kept.name, kept.detail].compactMap { $0 }.joined(separator: ", "))") }

    #if os(iOS)
    private func circle(_ kept: WidgetStock.Kept) -> some View {
        Gauge(value: min(1, max(0, kept.progress ?? 0))) { Image(systemName: "play.fill") } currentValueLabel: { Image(systemName: "play.fill") }
            .gaugeStyle(.accessoryCircularCapacity)
            .widgetAccentable()
            .accessibilityLabel(spoken(kept))
            .widgetURL(link(kept))
    }

    private func rectangle(_ kept: WidgetStock.Kept) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Label(kept.name, systemImage: "play.fill").font(.headline).widgetAccentable()
            if let detail = kept.detail { Text(detail).font(.caption).foregroundStyle(.secondary) }
            if let progress = kept.progress { ProgressView(value: min(1, max(0, progress))) }
        }
        .lineLimit(1)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(spoken(kept))
        .widgetURL(link(kept))
    }
    #endif
}

struct ContinueWidgetBackground: View {
    let shown: WidgetShown
    let family: WidgetFamily

    var body: some View {
        if family == .systemSmall, let first = shown.stock?.kept.first {
            WidgetArt(picture: shown.picture(first.wide ?? first.poster), colours: shown.colours)
        } else { Color(widget: shown.colours.background) }
    }
}

// MARK: New episodes

struct ComingWidgetView: View {
    let shown: WidgetShown
    let family: WidgetFamily

    var body: some View {
        let next = shown.stock?.next(now: shown.now) ?? []
        if next.isEmpty {
            WidgetNothing(shown: shown, family: family, symbol: "calendar", isKnown: shown.stock != nil, text: Text("No new episodes soon"))
        } else {
            switch family {
            #if os(iOS)
            case .accessoryRectangular: rectangle(next[0])
            case .accessoryInline: Label { Text(verbatim: "\(next[0].name), \(when(next[0]))") } icon: { Image(systemName: "calendar") }.widgetURL(link(next[0]))
            #endif
            case .systemSmall:
                if shown.art(of: next[0]) != nil { small(next[0], more: next.count - 1) } else { list(Array(next.prefix(3)), hasPictures: false).widgetURL(WidgetLink.calendar.url) }
            case .systemMedium:
                if next.count < 3 { pair(next) } else { posters(Array(next.prefix(4))) }
            default: list(Array(next.prefix(6)), hasPictures: true)
            }
        }
    }

    private func link(_ coming: WidgetStock.Coming) -> URL { WidgetLink.title(type: coming.type, id: coming.title).url }
    private func when(_ coming: WidgetStock.Coming) -> String { coming.when(now: shown.now) }
    private func spoken(_ coming: WidgetStock.Coming) -> Text { Text(verbatim: "\(coming.name), \(coming.what), \(when(coming))") }

    private var head: some View {
        Label("New episodes", systemImage: "calendar")
            .font(.caption2.weight(.semibold))
            .foregroundStyle(Color(widget: shown.colours.progress))
            .lineLimit(1)
            .minimumScaleFactor(0.75)
            .widgetAccentable()
    }

    private func list(_ next: [WidgetStock.Coming], hasPictures: Bool) -> some View {
        VStack(alignment: .leading, spacing: hasPictures ? 9 : 7) {
            head
            ForEach(next) { coming in
                // A small widget is one button.
                if hasPictures { Link(destination: link(coming)) { line(coming, hasPicture: true, isLarge: next.count < 3) } } else { line(coming, hasPicture: false) }
            }
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    /// Its poster is the whole background, see `ComingWidgetBackground`.
    private func small(_ coming: WidgetStock.Coming, more: Int) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(alignment: .top, spacing: 4) {
                Image(systemName: "calendar").widgetAccentable()
                Spacer(minLength: 0)
                if more > 0 { Text(verbatim: "+\(more)").fontWeight(.semibold) }
            }
            .font(.caption)
            Spacer(minLength: 0)
            Text(when(coming)).font(.caption2.weight(.semibold)).lineLimit(1)
            Text(coming.name).font(.subheadline.weight(.semibold)).lineLimit(2).minimumScaleFactor(0.8)
            Text(coming.what).font(.caption2).opacity(0.85).lineLimit(1).minimumScaleFactor(0.75)
        }
        .foregroundStyle(.white)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(spoken(coming))
        .widgetURL(more > 0 ? WidgetLink.calendar.url : link(coming))
    }

    /// One or two, with room for their posters.
    private func pair(_ next: [WidgetStock.Coming]) -> some View {
        HStack(spacing: 14) {
            ForEach(next) { coming in
                Link(destination: link(coming)) {
                    HStack(spacing: 12) {
                        WidgetPoster(picture: shown.picture(coming.large ?? coming.poster), colours: shown.colours, name: coming.name)
                        VStack(alignment: .leading, spacing: 3) {
                            if next.count == 1 { head.padding(.bottom, 2) }
                            Text(coming.name).font(next.count == 1 ? .headline : .caption.weight(.semibold)).lineLimit(next.count == 1 ? 2 : 3).minimumScaleFactor(0.8)
                                .foregroundStyle(Color(widget: shown.colours.text))
                            Text(when(coming)).font(.caption2.weight(.semibold)).foregroundStyle(Color(widget: shown.colours.text)).lineLimit(1).minimumScaleFactor(0.75)
                            Text(coming.what).font(.caption2).foregroundStyle(Color(widget: shown.colours.muted)).lineLimit(1).minimumScaleFactor(0.75)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(spoken(coming))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    }

    private func line(_ coming: WidgetStock.Coming, hasPicture: Bool, isLarge: Bool = false) -> some View {
        HStack(spacing: isLarge ? 14 : 10) {
            if hasPicture { WidgetPoster(picture: shown.picture(isLarge ? coming.large ?? coming.poster : coming.poster), colours: shown.colours, width: isLarge ? 80 : 28) }
            VStack(alignment: .leading, spacing: isLarge ? 3 : 1) {
                Text(coming.name).font(isLarge ? .headline : .caption.weight(.semibold)).foregroundStyle(Color(widget: shown.colours.text))
                Text(verbatim: "\(when(coming)), \(coming.what)").font(isLarge ? .caption : .caption2).foregroundStyle(Color(widget: shown.colours.muted))
            }
            .lineLimit(1)
            .minimumScaleFactor(0.75)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(spoken(coming))
    }

    private func posters(_ next: [WidgetStock.Coming]) -> some View {
        HStack(alignment: .top, spacing: 12) {
            ForEach(next) { coming in
                Link(destination: link(coming)) {
                    VStack(spacing: 4) {
                        WidgetPoster(picture: shown.picture(coming.poster), colours: shown.colours, name: coming.name)
                        VStack(spacing: 0) {
                            Text(when(coming)).font(.caption2.weight(.semibold)).foregroundStyle(Color(widget: shown.colours.text))
                            Text(coming.what).font(.caption2).foregroundStyle(Color(widget: shown.colours.muted))
                        }
                        .lineLimit(1)
                        .minimumScaleFactor(0.7)
                    }
                }
                .accessibilityLabel(spoken(coming))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    #if os(iOS)
    private func rectangle(_ coming: WidgetStock.Coming) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Label(when(coming), systemImage: "calendar").font(.caption.weight(.semibold)).widgetAccentable()
            Text(coming.name).font(.headline)
            Text(coming.what).font(.caption).foregroundStyle(.secondary)
        }
        .lineLimit(1)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(spoken(coming))
        .widgetURL(link(coming))
    }
    #endif
}

struct ComingWidgetBackground: View {
    let shown: WidgetShown
    let family: WidgetFamily

    var body: some View {
        if family == .systemSmall, let first = shown.stock?.next(now: shown.now).first, let art = shown.art(of: first) {
            // Its foot has the title's own lettering, which would be read twice.
            WidgetArt(picture: art, colours: shown.colours, showsTop: true)
        } else { Color(widget: shown.colours.background) }
    }
}

private extension WidgetShown {
    func art(of coming: WidgetStock.Coming) -> Image? { picture(coming.large) ?? picture(coming.poster) }
}

// MARK: Parts

/// How far someone is.
private struct WidgetBar: View {
    let shown: WidgetShown
    let part: Double?
    var isOverPicture = false

    var body: some View {
        if let part {
            GeometryReader { room in
                Capsule().fill(isOverPicture ? Color.white.opacity(0.35) : Color(widget: shown.colours.muted).opacity(0.35))
                Capsule().fill(isOverPicture ? shown.colours.progressOverPicture : Color(widget: shown.colours.progress)).frame(width: max(3, room.size.width * min(1, max(0, part)))).widgetAccentable()
            }
            .frame(height: 3)
            .accessibilityHidden(true)
        }
    }
}

/// A wide picture that white words can be read on.
struct WidgetArt: View {
    let picture: Image?
    let colours: WidgetStock.Colours
    /// Of a picture that is too high, not its middle.
    var showsTop = false

    var body: some View {
        Color(widget: colours.surface)
            .overlay(alignment: showsTop ? .top : .center) { picture?.keepsItsColours().scaledToFill() }
            .overlay {
                LinearGradient(stops: [.init(color: .black.opacity(0.25), location: 0), .init(color: .black.opacity(0.2), location: 0.35),
                                       .init(color: .black.opacity(0.85), location: 1)], startPoint: .top, endPoint: .bottom)
            }
            .clipped()
            .accessibilityHidden(true)
    }
}

private struct WidgetPoster: View {
    let picture: Image?
    let colours: WidgetStock.Colours
    /// `nil` for as wide as there is room.
    var width: CGFloat?
    /// Stands in for a picture that isn't there.
    var name: String?

    var body: some View {
        Color(widget: colours.surface)
            .aspectRatio(2 / 3, contentMode: .fit)
            .overlay {
                if let picture { picture.keepsItsColours().scaledToFill() } else if let name {
                    Text(name).font(.caption2.weight(.semibold)).foregroundStyle(Color(widget: colours.text)).multilineTextAlignment(.center).padding(4)
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: width == nil ? 8 : 4, style: .continuous))
            .frame(width: width)
            .accessibilityHidden(true)
    }
}

private struct WidgetNothing: View {
    let shown: WidgetShown
    let family: WidgetFamily
    let symbol: String
    let isKnown: Bool
    let text: Text

    var body: some View {
        switch family {
        #if os(iOS)
        case .accessoryCircular: ZStack { AccessoryWidgetBackground(); Image(systemName: symbol).font(.title2) }
        case .accessoryInline: Label("PPlay", systemImage: symbol)
        #endif
        default:
            VStack(spacing: 6) {
                Image(systemName: symbol).font(.title3).foregroundStyle(Color(widget: shown.colours.progress)).widgetAccentable()
                // Also where the one who signed PPlay keeps the two apart. The widget then still opens it.
                (isKnown ? text : Text("Open PPlay")).font(.caption).foregroundStyle(Color(widget: shown.colours.text)).multilineTextAlignment(.center)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

private extension Image {
    /// On a Home Screen in one colour, posters stay as they are.
    @ViewBuilder func keepsItsColours() -> some View {
        #if os(iOS)
        if #available(iOS 18.0, *) { resizable().widgetAccentedRenderingMode(.fullColor) } else { resizable() }
        #else
        resizable()
        #endif
    }
}
