import SwiftUI

/// The numbers on the way to one, each closer to the next, as something that comes to rest.
enum CountSteps {
    /// - Parameter part: where it begins, 0 being nothing and 1 the number itself.
    /// - Returns: without the first one, and with the number at the end.
    static func to(_ number: Int, from part: Double, most: Int) -> [Int] {
        let start = first(number, from: part)
        guard number > start, most > 0 else { return [number] }
        let steps = (1...most).map { step in
            let left = 1 - Double(step) / Double(most)
            return step == most ? number : start + Int((Double(number - start) * (1 - left * left)).rounded())
        }
        // A small number has fewer.
        return steps.reduce(into: []) { found, next in if next != found.last ?? start { found.append(next) } }
    }

    static func first(_ number: Int, from part: Double) -> Int { Int((Double(number) * part).rounded(.down)) }
}

/// A large number that counts up once, and afterwards only rolls on when it changes. It has the room of the whole number from the start,
/// so nothing beside it moves.
struct CountedNumber: View {
    let number: Int
    /// Where it begins, from 0 to 1.
    var from = 0.0
    var seconds = 0.6
    var most = 10
    /// Before it begins, in seconds.
    var delay = 0.0
    /// It waits for this.
    var isWanted = true
    var alignment = Alignment.leading
    @State private var shown: Int?
    @State private var hasCounted = false
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private struct Wish: Equatable {
        var number: Int
        var isWanted: Bool
    }

    var body: some View {
        Text(number.formatted())
            .hidden()
            .overlay(alignment: alignment) {
                Text((reducesMotion ? number : shown ?? CountSteps.first(number, from: from)).formatted()).contentTransition(.numericText())
            }
            .accessibilityElement()
            .accessibilityLabel(number.formatted())
            .task(id: Wish(number: number, isWanted: isWanted)) { await count() }
    }

    private func count() async {
        guard isWanted, !reducesMotion else { return }
        guard !hasCounted else {
            if shown != number { withAnimation(.easeOut(duration: 0.3)) { shown = number } }
            return
        }
        let steps = CountSteps.to(number, from: from, most: most)
        // Whoever goes away meanwhile finds the whole number later.
        hasCounted = true
        do {
            try await Task.sleep(for: .seconds(delay))
            for step in steps {
                let time = seconds / Double(steps.count)
                withAnimation(.easeOut(duration: time * 1.5)) { shown = step }
                try await Task.sleep(for: .seconds(time))
            }
        } catch {}
    }
}
