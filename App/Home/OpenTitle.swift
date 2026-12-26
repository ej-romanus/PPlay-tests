import SwiftUI

/// Opens a title's page from a menu, where links don't work. The view that holds the NavigationStack's path sets it.
struct OpenTitle {
    var open: (TitleRef) -> Void = { _ in }

    func callAsFunction(_ title: TitleRef) { open(title) }
}

extension EnvironmentValues {
    @Entry var openTitle = OpenTitle()
}
