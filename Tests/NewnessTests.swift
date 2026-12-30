import Foundation
import Testing
@testable import PPlay

@MainActor
struct NewnessTests {
    @Test func aPosterSaysNewForSomeWeeks() throws {
        let now = try Date("2026-03-08T21:00:00Z", strategy: .iso8601), span = Newness.span(at: now)
        #expect(span.last == "2026-03-08")
        #expect(span.first == "2026-01-22")
        func isNew(_ day: String) -> Bool { Newness.isNew(day, first: span.first, last: span.last) }
        #expect(isNew("2026-03-08"))
        #expect(isNew("2026-01-22"))
        #expect(!isNew("2026-01-21"))
        #expect(!isNew("2026-03-09"), "it isn't out yet")
        #expect(!Newness.isNew(nil))
    }
}
