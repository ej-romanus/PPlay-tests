import SwiftUI

/// The answer to a question: the first one large, and the others beside each other with their numbers.
struct AskedRows: View {
    let asking: Asking
    /// Another site than the one in the question.
    @Binding var rater: Rater?
    let onOpen: (String) -> Void
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures

    var body: some View {
        if let question = asking.question {
            VStack(alignment: .leading, spacing: measures.rowGap) {
                if question.order == .rating || asking.answer?.lack != nil {
                    VStack(alignment: .leading, spacing: 12) {
                        if question.order == .rating { raters(question) }
                        if let lack = asking.answer?.lack { self.lack(lack) }
                    }
                }
                if let answer = asking.answer {
                    ForEach(answer.parts) { part in AnswerRow(answer: answer, part: part, onOpen: onOpen) }.opacity(asking.isLooking ? 0.6 : 1)
                } else {
                    ForEach(question.types, id: \.self) { type in
                        HomeSection(name: AnswerWords.heading(question, nil), note: AnswerWords.about(question, type, person: nil)) { BlankStrip(size: measures.topPoster) }
                    }
                }
            }
        }
    }

    private func raters(_ question: Question) -> some View {
        ListMenu(what: tr("Rated by"), options: asking.raters, name: \.name, choice: Binding { question.rater ?? .imdb } set: { rater = $0 })
            .padding(.horizontal, measures.margin)
    }

    @ViewBuilder private func lack(_ lack: Answer.Lack) -> some View {
        switch lack {
        case .key(let rater): KeyLine(text: tr("\(rater.name)’s ratings come with a free key from MDBList."), button: tr("Add a key"))
        case .refused: KeyLine(text: tr("MDBList doesn’t accept your key"), button: tr("Open Ratings"))
        case .usedUp: Remark(tr("MDBList has no more answers for today"))
        }
    }
}

private struct AnswerRow: View {
    let answer: Answer
    let part: Answer.Part
    let onOpen: (String) -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        HomeSection(name: AnswerWords.heading(answer.question, part.rater), note: AnswerWords.about(answer.question, part.type, person: answer.person)) {
            VStack(alignment: .leading, spacing: 18) {
                if let first = part.entries.first { self.first(first).padding(.horizontal, measures.margin) }
                if part.entries.count > 1 { others }
            }
        }
    }

    private func first(_ entry: Answer.Entry) -> some View {
        let size = measures.topPoster, title = TitleRef(entry.poster), isLarge = textSize.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 12)) : AnyLayout(HStackLayout(alignment: .center, spacing: 18))
        return TitleCard(title: title, preview: entry.poster, onOpen: { onOpen(entry.poster.name) }, art: { TitlePicture(title: title, size: size) }) {
            layout {
                PosterView(title: title, size: size)
                VStack(alignment: .leading, spacing: 6) {
                    Text(entry.poster.name).titleLettering(measures.kind == .phone ? 28 : 36, for: entry.poster.name).foregroundStyle(theme.text)
                        .lineLimit(4).minimumScaleFactor(0.7)
                    if let value = entry.value { AnswerValue(value: value, rater: part.rater, size: 20) }
                    if let facts { Text(facts).lettering(15).foregroundStyle(theme.muted).lineLimit(2) }
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: 420, alignment: .leading)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel(AnswerWords.spoken(1, entry, part.rater))
        .titleMenu(entry.poster)
    }

    /// Of the first one.
    private var facts: String? {
        guard let poster = part.entries.first?.poster else { return nil }
        let facts = [poster.release.flatMap(HomeWords.year)].compactMap { $0 } + poster.genres.prefix(2).map { tr(known: $0) }
        return facts.isEmpty ? nil : facts.joined(separator: " · ")
    }

    private var others: some View {
        let size = measures.rankedPoster
        return Strip {
            ForEach(Array(part.entries.enumerated()).dropFirst(), id: \.element.id) { place, entry in
                let title = TitleRef(entry.poster)
                TitleCard(title: title, preview: entry.poster, onOpen: { onOpen(entry.poster.name) }, art: { TitlePicture(title: title, size: size) }) {
                    VStack(alignment: .trailing, spacing: 7) {
                        RankedPoster(number: place + 1, poster: entry.poster)
                        AnswerValue(value: entry.value ?? entry.poster.release ?? " ", rater: part.rater, size: 15).frame(width: size.width, alignment: .leading)
                    }
                }
                .accessibilityElement(children: .ignore)
                .accessibilityAddTraits(.isButton)
                .accessibilityLabel(AnswerWords.spoken(place + 1, entry, part.rater))
                .titleMenu(entry.poster)
            }
        }
        // Another answer begins at its left end again.
        .id(part.entries.first?.id)
    }
}

/// "97%" with the site's own mark, or a length, a year and so on.
private struct AnswerValue: View {
    let value: String
    let rater: Rater?
    let size: Double
    @Environment(\.theme) private var theme

    private var mark: String? {
        let site: Rating.Site? = switch rater { case .metacritic: .metacritic; case .tomatoes: .rottenTomatoes; case .letterboxd: .letterboxd; default: nil }
        return site.flatMap { Rating(site: $0, value: value).mark }
    }

    var body: some View {
        HStack(spacing: 6) {
            Text(value).lettering(size, .bold).foregroundStyle(theme.text)
            if let mark { Image(mark).resizable().scaledToFit().frame(height: rater == .letterboxd ? size * 0.7 : size) }
            else if let rater { Text(rater.name).lettering(size * 0.85, .semibold).foregroundStyle(theme.muted) }
        }
        .lineLimit(1)
        .minimumScaleFactor(0.7)
    }
}
