import Foundation
import Observation

/// What the library shows for its chips and its words. The page asks for it at each redraw, and it is only worked out when something changed.
@Observable
final class LibraryShown {
    private var names: [String: SearchName] = [:]
    @ObservationIgnored private var last: (filter: LibraryFilter, titles: [KeptTitle], names: Int, shown: [KeptTitle])?

    func of(_ titles: [KeptTitle], _ filter: LibraryFilter) -> [KeptTitle] {
        guard filter.isOn else { return titles }
        let names = names
        if let last, last.filter == filter, last.names == names.count, last.titles == titles { return last.shown }
        let shown = filter.of(titles, names: names)
        last = (filter, titles, names.count, shown)
        return shown
    }

    func prepare(_ titles: [KeptTitle]) async {
        let next = await LibraryFilter.names(titles.map(\.name), known: names)
        if !Task.isCancelled { names = next }
    }
}
