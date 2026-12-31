import SwiftUI

/// Beside the month's name: the way to any other day.
struct CalendarButtons: View {
    @Binding var day: Date
    let today: Date
    let found: ComingDays
    let calendar: Calendar
    /// Beside seven columns there is room for arrows.
    let movesByWeek: Bool
    let isOnScreen: Bool
    @State private var isChoosing = false
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let isAway = !calendar.week(of: day).days.contains(today)
        HStack(spacing: 6) {
            if isAway { WordButton(tr("Today")) { day = today }.transition(.opacity) }
            if movesByWeek {
                IconButton(tr("The week before"), .back) { day = calendar.day(day, plus: -7) }
                IconButton(tr("The week after"), .right) { day = calendar.day(day, plus: 7) }
            }
            Button { isChoosing = true } label: {
                IconView(.calendar)
                    .frame(minWidth: 46, minHeight: 46)
                    .background(theme.surface, in: .rect(cornerRadius: min(theme.corner, 23)))
            }
            .buttonStyle(.press)
            .accessibilityLabel("Choose a month")
            .popover(isPresented: $isChoosing) {
                MonthPicker(day: $day, today: today, found: found, calendar: calendar) { isChoosing = false }
                    .foregroundStyle(theme.text)
                    .environment(\.theme, theme)
                    .environment(\.measures, measures)
                    .presentationBackground(theme.sheet.color)
            }
        }
        .foregroundStyle(theme.text)
        .animation(.easeOut(duration: 0.18), value: isAway)
        .background { keys }
    }

    private var keys: some View {
        HStack {
            Button { day = calendar.day(day, plus: -7) } label: { Color.clear }.keyboardShortcut(.leftArrow, modifiers: [])
            Button { day = calendar.day(day, plus: 7) } label: { Color.clear }.keyboardShortcut(.rightArrow, modifiers: [])
            Button { day = today } label: { Color.clear }.keyboardShortcut("t", modifiers: [])
        }
        .buttonStyle(.plain)
        .frame(width: 1, height: 1)
        .opacity(0)
        .disabled(!isOnScreen || isChoosing)
        .accessibilityHidden(true)
    }
}

/// A whole month, with a mark on the days that have episodes. On an iPhone it is a sheet.
private struct MonthPicker: View {
    @Binding var day: Date
    let today: Date
    let found: ComingDays
    let calendar: Calendar
    let close: () -> Void
    @State private var height = 440.0
    @Environment(\.theme) private var theme

    /// No month has more weeks, and the page doesn't jump when one has fewer.
    private static let rows = 6

    var body: some View {
        let month = MonthOfYear(day, calendar), weeks = calendar.weeks(of: month)
        ScrollView {
            VStack(spacing: 8) {
                head(month)
                HStack(spacing: 0) {
                    ForEach(weeks.first?.days ?? [], id: \.self) { day in
                        Text(CalendarWords.weekday(day, calendar)).lettering(13, .medium).lineLimit(1).minimumScaleFactor(0.6)
                            .foregroundStyle(theme.muted).frame(maxWidth: .infinity)
                    }
                }
                .dynamicTypeSize(...DynamicTypeSize.accessibility1)
                .accessibilityHidden(true)
                ForEach(weeks) { week in
                    HStack(spacing: 0) { ForEach(week.days, id: \.self) { button($0, month) } }
                }
                ForEach(weeks.count..<max(weeks.count, Self.rows), id: \.self) { _ in
                    Color.clear.frame(height: 46).accessibilityHidden(true)
                }
                Button("Go to today") {
                    day = today
                    close()
                }
                .buttonStyle(.theme(.tinted, height: 46, fills: true))
                .padding(.top, 4)
            }
            .padding(16)
            .padding(.top, 6)
            .onGeometryChange(for: Double.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(minWidth: 300, idealWidth: 370, idealHeight: height)
        .presentationDetents([.height(height), .large])
    }

    private func head(_ month: MonthOfYear) -> some View {
        HStack(spacing: 0) {
            IconButton(tr("The month before"), .back) { go(to: month.moved(by: -1)) }
            Text(CalendarWords.month(month, today: today, calendar).asHeading).lettering(19, .bold).lineLimit(1).minimumScaleFactor(0.6)
                .frame(maxWidth: .infinity)
                .accessibilityAddTraits(.isHeader)
            IconButton(tr("The month after"), .right) { go(to: month.moved(by: 1)) }
        }
    }

    /// In this month today is chosen, and in another one its first day.
    private func go(to month: MonthOfYear) {
        day = month == MonthOfYear(today, calendar) ? today : month.first(calendar)
    }

    private func button(_ day: Date, _ month: MonthOfYear) -> some View {
        let isChosen = day == self.day, episodes = found.on(day).count
        return Button {
            self.day = day
            close()
        } label: {
            DayFace(day: day, isChosen: isChosen, isToday: day == today, hasEpisodes: episodes > 0,
                    isOutside: MonthOfYear(day, calendar) != month, calendar: calendar, showsWeekday: false)
                .frame(maxWidth: 46, minHeight: 46)
                .background { if isChosen { ChosenBack() } }
                .frame(maxWidth: .infinity)
        }
        .buttonStyle(.press)
        .saysDay(day, today: today, episodes: episodes, isChosen: isChosen, calendar)
    }
}
