import Foundation

/// What stands in the search field.
enum Typed: Equatable {
    case nothing
    /// To ask the add-ons for.
    case words(String)
    /// A web address or a magnet link, which plays instead.
    case link(isMagnet: Bool)
    /// One that can't be opened, and why.
    case badLink(String)

    init(_ text: String) {
        let text = text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        if text.isEmpty {
            self = .nothing
        } else if Magnet.isLink(text) {
            do {
                _ = try Magnet(text)
                self = .link(isMagnet: true)
            } catch { self = .badLink(error.localizedDescription) }
        } else if ["http://", "https://"].contains(where: text.lowercased().hasPrefix) {
            self = LinkParser.url(from: text) == nil ? .badLink(tr("This web address isn’t complete.")) : .link(isMagnet: false)
        } else {
            self = .words(text)
        }
    }

    var words: String? { if case .words(let words) = self { words } else { nil } }
}
