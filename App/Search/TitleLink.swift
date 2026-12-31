import SwiftUI

extension NavigationLink where Destination == Never {
    /// Leads to a title's page from any page with titles. Their stacks hold steps, of which a title is one.
    init(value: TitleRef, @ViewBuilder label: () -> Label) {
        self.init(value: PageStep.title(value), label: label)
    }
}
