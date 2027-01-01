import SwiftUI

/// What comes out from the chosen day on.
struct ComingList: View {
    let day: Date
    let today: Date
    let found: ComingDays
    let calendar: Calendar
    let isWide: Bool
    @Environment(\.measures) private var measures

    var body: some View {
        // To the end of the month, and near that a little into the next one.
        let monthEnd = MonthOfYear(day, calendar).moved(by: 1).first(calendar), soon = calendar.day(day, plus: 14)
        // `max` would compare the dates in a way that the beta of iOS 27.2 can't.
        let end = monthEnd < soon ? soon : monthEnd
        if isWide {
            let week = calendar.week(of: day), next = calendar.day(week.id, plus: 7), after = calendar.day(week.id, plus: 14)
            strip(week.days.contains(today) ? tr("Next week") : tr("The week after"), found.between(next, after))
            if after < end { strip(tr("Later"), found.between(after, end)) }
        } else if !found.between(MonthOfYear(day, calendar).first(calendar), end).isEmpty {
            LazyVStack(alignment: .leading, spacing: 26) {
                DayList(name: CalendarWords.day(day, today: today, calendar), episodes: found.on(day))
                ForEach(found.between(calendar.day(day, plus: 1), end)) { day in
                    DayList(name: CalendarWords.day(day.date, today: today, calendar), episodes: day.episodes)
                }
            }
        }
    }

    @ViewBuilder private func strip(_ name: String, _ days: [ComingDays.Day]) -> some View {
        if !days.isEmpty {
            HomeSection(name: name) {
                Strip {
                    ForEach(days) { day in
                        ForEach(ComingGroup.all(of: day.episodes)) { group in
                            ComingCard(coming: group, size: measures.grown(252, 142),
                                       day: CalendarWords.day(day.date, today: today, calendar))
                        }
                    }
                }
            }
            .padding(.top, 6)
        }
    }
}

private struct DayList: View {
    let name: String
    let episodes: [CalendarMonth.Coming]
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            Text(name).lettering(18, .bold).accessibilityAddTraits(.isHeader)
            if episodes.isEmpty { Text("No new episodes").lettering(15).foregroundStyle(theme.muted) }
            ForEach(ComingGroup.all(of: episodes)) { ComingRow(coming: $0) }
        }
        .padding(.horizontal, measures.margin)
    }
}

extension CalendarMonth.Coming {
    var ref: TitleRef { TitleRef(type: type, id: title, name: name, poster: poster, video: id) }
    /// Its series, for the menu that opens where it is held.
    var card: Poster { Poster(id: title, type: type, name: name, poster: poster, shape: .poster) }
}

/// An episode on a line of its own.
private struct ComingRow: View {
    let coming: ComingGroup
    /// Read by `CalendarWords`. Here it makes the names come and go with the setting.
    @AppStorage(PlaybackSettings.Key.hidesSpoilers) private var hidesSpoilers = false
    @Environment(\.openTitle) private var openTitle
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10))
            : AnyLayout(HStackLayout(spacing: 14))
        let episode = coming.first
        Button { openTitle(episode.ref) } label: {
            layout {
                TitlePicture(title: episode.ref, kind: .wide, size: CGSize(width: 132, height: 75), shape: .smallStill, anchor: UnitPoint(x: 0.5, y: 0.3),
                             writesName: false)
                VStack(alignment: .leading, spacing: 3) {
                    Text(episode.name).lettering(16, .semibold).foregroundStyle(theme.text)
                    Text(CalendarWords.detail(coming)).lettering(14).foregroundStyle(theme.muted)
                }
                .multilineTextAlignment(.leading)
            }
            .frame(maxWidth: .infinity, minHeight: 75, alignment: .leading)
        }
        .buttonStyle(.press)
        .answersPointer(in: .rect(cornerRadius: 12))
        .accessibilityLabel(CalendarWords.spoken(coming))
        .titleMenu(episode.card, showsMore: false)
    }
}

/// An episode with its picture above it.
struct ComingCard: View {
    let coming: ComingGroup
    let size: CGSize
    /// Only where nothing else says it.
    var day: String?
    /// Read by `CalendarWords`. Here it makes the names come and go with the setting.
    @AppStorage(PlaybackSettings.Key.hidesSpoilers) private var hidesSpoilers = false
    @Environment(\.openTitle) private var openTitle
    @Environment(\.theme) private var theme

    var body: some View {
        let episode = coming.first
        Button { openTitle(episode.ref) } label: {
            VStack(alignment: .leading, spacing: 8) {
                TitlePicture(title: episode.ref, kind: .wide, size: size, shape: .smallStill, anchor: UnitPoint(x: 0.5, y: 0.3), writesName: false)
                VStack(alignment: .leading, spacing: 2) {
                    Text(episode.name).lettering(15, .semibold).foregroundStyle(theme.text)
                    Group {
                        Text(CalendarWords.detail(coming))
                        if let day { Text(day) }
                    }
                    .lettering(13).foregroundStyle(theme.muted)
                }
                .lineLimit(3)
            }
            .multilineTextAlignment(.leading)
            .frame(width: size.width, alignment: .leading)
        }
        .buttonStyle(.lift)
        .accessibilityLabel([CalendarWords.spoken(coming), day].compactMap { $0 }.joined(separator: ", "))
        .titleMenu(episode.card, showsMore: false)
    }
}

/// In the place of the episodes until they are here.
struct ComingBlanks: View {
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            TitleBlank(width: 90, height: 20)
            ForEach(0..<3, id: \.self) { _ in
                HStack(spacing: 14) {
                    TitleBlank(width: 132, height: 75)
                    VStack(alignment: .leading, spacing: 8) {
                        TitleBlank(width: 150, height: 15)
                        TitleBlank(width: 90, height: 13)
                    }
                    Spacer(minLength: 0)
                }
            }
        }
        .padding(.horizontal, measures.margin)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Loading")
    }
}
