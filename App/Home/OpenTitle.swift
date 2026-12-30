import SwiftUI

/// Opens a title's page, out of the picture that was tapped when there is one. The view that holds the NavigationStack's path sets it.
struct OpenTitle {
    var open: (TitleRef, PageOrigin?) -> Void = { _, _ in }

    func callAsFunction(_ title: TitleRef, from origin: PageOrigin? = nil) { open(title, origin) }
}

extension EnvironmentValues {
    @Entry var openTitle = OpenTitle()
}
