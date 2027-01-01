import Foundation
import Observation

/// Finds the answer to a question in the search field, and keeps it until something else is asked.
@MainActor @Observable
final class Asking {
    struct Wish: Equatable {
        var words: String
        /// Another site than the one in the question.
        var rater: Rater?
        /// Whoever comes back from Settings may have a key by now.
        var isHere: Bool
    }

    /// Of the words in the field, or `nil` when they aren't a question or nobody knows the answer.
    private(set) var question: Question?
    /// It stays while the next one is looked up.
    private(set) var answer: Answer?
    private(set) var isLooking = false
    private(set) var hasKey = false
    @ObservationIgnored private var done: Wish?
    @ObservationIgnored private let answers: Answers

    init(answers: Answers = Answers()) { self.answers = answers }

    /// These sites can be asked now.
    var raters: [Rater] {
        let all: [Rater] = hasKey ? Rater.allCases : [.imdb, .metacritic]
        guard let own = question?.rater, !all.contains(own) else { return all }
        return all + [own]
    }

    /// - Parameter pause: the viewer may still be typing.
    func look(_ wish: Wish, pause: Duration?) async {
        guard wish.isHere else { return }
        guard var next = Question(wish.words, year: Calendar.viewers.component(.year, from: .now)) else { return (question, answer, isLooking, done) = (nil, nil, false, nil) }
        if let rater = wish.rater { next.rater = rater }
        let key = await Task.detached { MDBList.shared.hasKey }.value
        guard !Task.isCancelled else { return }
        if done == wish, key == hasKey, question != nil { return }
        if question != next { answer = answer?.question.isAlmost(next) == true ? answer : nil }
        (question, hasKey, isLooking) = (next, key, true)
        if let pause { do { try await Task.sleep(for: pause) } catch { return } }
        let day = Date.now.formatted(.iso8601.year().month().day()), asked = next
        let found = await Task.detached(priority: .userInitiated) { [answers] in await answers.answer(asked, day: day) }.value
        guard !Task.isCancelled else { return }
        (answer, isLooking, done) = (found, false, wish)
        if found == nil { question = nil }
    }
}

extension Question {
    /// Only whose rating it goes by is another one.
    fileprivate func isAlmost(_ other: Question) -> Bool {
        var one = self
        one.rater = other.rater
        return one == other
    }
}

/// What stands above an answer.
enum AnswerWords {
    static func heading(_ question: Question, _ rater: Rater?) -> String {
        switch question.order {
        case .rating:
            let site = (rater ?? question.rater ?? .imdb).name
            return question.isHighest ? tr("Highest on \(site)") : tr("Lowest on \(site)")
        case .length: return question.isHighest ? tr("Longest") : tr("Shortest")
        case .day: return question.isHighest ? tr("Newest first") : tr("Oldest first")
        case .oscars: return tr("Most Oscars")
        case .bestPicture: return tr("Oscar for Best Picture")
        case .emmys: return tr("Most Emmys")
        case .money: return tr("Highest grossing")
        case .fame: return tr("Most popular")
        }
    }

    /// "Films · Thriller · South Korea · 1990–1999"
    static func about(_ question: Question, _ type: String, person: String?) -> String {
        let findings = question.findings
        let places = FactTable.codes(findings.countries).prefix(2).compactMap { Locale.current.localizedString(forRegionCode: $0) }
        let years = findings.years.map { $0.lowerBound == $0.upperBound ? "\($0.lowerBound)" : "\($0.lowerBound)–\($0.upperBound)" }
        return ([TypeName.of(type), person].compactMap { $0 } + findings.genres.map { tr(known: $0) } + places + [years].compactMap { $0 }).joined(separator: " · ")
    }

    static func spoken(_ number: Int, _ entry: Answer.Entry, _ rater: Rater?) -> String {
        [tr("Number \(number), \(entry.poster.name)"), entry.poster.release, entry.value.map { value in rater.map { "\($0.name) \(value)" } ?? value }].compactMap { $0 }.joined(separator: ", ")
    }
}
