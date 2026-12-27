import Foundation

// The core has one list of Discover open. Whoever shows it opens it for themselves, and can tell by the owner whether what is
// there is still theirs.

extension Places {
    /// - Parameter trail: the choices that lead to the list. Empty for the first list there is.
    func openDiscover(_ trail: [String], for owner: UUID, _ core: Core) async {
        // Whoever had it before must not close it once it is this one's.
        if discoverOwner != owner { discoverOwner = nil }
        // A row that Home remembers from last time is only known once the core has the rows of today.
        for _ in 0..<20 where !trail.isEmpty && core.board.isEmpty { try? await Task.sleep(for: .milliseconds(50)) }
        await DiscoverTrail.follow(trail) { choice in
            do {
                try await core.run(.openDiscover(choice: choice))
                return true
            } catch { return false }
        }
        discoverOwner = owner
    }

    func closeDiscover(_ core: Core) {
        discoverOwner = nil
        core.send(.closeDiscover)
    }
}
