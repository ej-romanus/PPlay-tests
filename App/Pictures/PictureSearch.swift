import SwiftUI

/// How far the search for one picture is.
struct PictureSearch<Way: Equatable>: Equatable {
    /// The picture to show. `nil` while the next place is asked, and when there is none anywhere.
    var address: URL?
    /// The places that weren't tried yet.
    var left: [Way]

    var isOver: Bool { address == nil && left.isEmpty }
    var isAsking: Bool { address == nil && !left.isEmpty }
}

/// Looks for pictures in one place after the other.
@MainActor
protocol PictureFinder: AnyObject {
    associatedtype Wanted: Hashable
    associatedtype Way: Equatable

    /// Where the search is now, without asking anyone.
    func search(for wanted: Wanted) -> PictureSearch<Way>
    /// Goes on to the next place that has a picture. Call it when there is no address, or when nothing was there.
    func next(after search: PictureSearch<Way>, for wanted: Wanted) async -> PictureSearch<Way>
}

/// Goes on with the search until a picture is there, or no place is left.
struct SearchedPicture<Finder: PictureFinder, Content: View>: View {
    let finder: Finder
    let wanted: Finder.Wanted
    /// Gets how far the search is, and what to call when nothing was at the address.
    @ViewBuilder let content: (PictureSearch<Finder.Way>, @escaping () -> Void) -> Content

    /// Another title can take this one's place.
    @State private var found: (wanted: Finder.Wanted, search: PictureSearch<Finder.Way>)?

    private struct Asking: Equatable {
        var wanted: Finder.Wanted
        var isAsking: Bool
    }

    var body: some View {
        let search = found.flatMap { $0.wanted == wanted ? $0.search : nil } ?? finder.search(for: wanted)
        // One view, whichever the content is, so that the search goes on when that changes.
        ZStack {
            content(search) {
                guard !search.isOver else { return }
                let rest = PictureSearch<Finder.Way>(left: search.left)
                found = (wanted, rest)
                // Nowhere is left to ask, which is worth knowing the next time too.
                if rest.left.isEmpty { Task { _ = await finder.next(after: rest, for: wanted) } }
            }
        }
        .task(id: Asking(wanted: wanted, isAsking: search.isAsking)) {
            guard search.isAsking else { return }
            let next = await finder.next(after: search, for: wanted)
            if !Task.isCancelled { found = (wanted, next) }
        }
    }
}
