import Foundation

/// What stands in the search field.
enum Typed: Equatable {
    case nothing
    /// To ask the add-ons for.
    case words(String)
    /// The address of a public list, which opens as a page.
    case list(TitleList)
    /// A web address or a magnet link, which plays instead.
    case link(isMagnet: Bool)
    /// The address of an add-on, or a message with some in it.
    case addon(String)
    /// One that can't be opened, and why.
    case badLink(String)

    init(_ text: String) {
        let text = text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        if text.isEmpty {
            self = .nothing
        } else if AddonLinks.areIn(text) {
            self = .addon(text)
        } else if Magnet.isLink(text) {
            do {
                _ = try Magnet(text)
                self = .link(isMagnet: true)
            } catch { self = .badLink(error.localizedDescription) }
        } else if let list = ListWords.linked(text) {
            switch list {
            case .list(let list): self = .list(list)
            case .closed(let site): self = .badLink(tr("\(site) lets no other app read its lists. Import this one at mdblist.com and paste its address from there, or search for its name here."))
            }
        } else if ["http://", "https://"].contains(where: text.lowercased().hasPrefix) {
            self = LinkParser.url(from: text) == nil ? .badLink(tr("This web address isn’t complete.")) : .link(isMagnet: false)
        } else {
            self = .words(text)
        }
    }

    var words: String? { if case .words(let words) = self { words } else { nil } }
}
