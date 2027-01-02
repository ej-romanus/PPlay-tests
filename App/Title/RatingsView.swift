import SwiftUI

/// What the sites think, beside each other: the number as people know it with the site's own mark, and the site's name under it.
struct TitleRatings: View {
    let ratings: [Rating]
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        if textSize.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 10) { ForEach(ratings) { RatingView(rating: $0) } }
        } else {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .top, spacing: 20) { ForEach(ratings) { RatingView(rating: $0) } }
                Grid(alignment: .topLeading, horizontalSpacing: 28, verticalSpacing: 10) {
                    ForEach(Array(stride(from: 0, to: ratings.count, by: 2)), id: \.self) { first in
                        GridRow { ForEach(ratings[first..<min(first + 2, ratings.count)]) { RatingView(rating: $0) } }
                    }
                }
            }
        }
    }
}

private struct RatingView: View {
    let rating: Rating
    @Environment(\.theme) private var theme
    @ScaledMetric(relativeTo: .body) private var height = 17.0

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: height * 0.35) {
                Text(rating.value).lettering(17, .bold).foregroundStyle(theme.text)
                if let mark = rating.mark { Image(mark).resizable().scaledToFit().frame(height: rating.site == .letterboxd ? height * 0.72 : height) }
            }
            Text(rating.site.name).lettering(13).foregroundStyle(theme.muted)
        }
        .lineLimit(1)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(rating.site.name), \(rating.value)")
    }
}

/// The page of Settings where the viewer's own key for MDBList goes.
struct RatingsPage: View {
    let goBack: () -> Void

    private enum Step: Equatable { case resting, checking, refused, unreachable, notSaved }

    /// `nil` until it was looked for.
    @State private var hasKey: Bool?
    @State private var key = ""
    @State private var step = Step.resting
    @State private var asksToRemove = false
    @FocusState private var isTyping: Bool
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.openURL) private var openURL

    var body: some View {
        NamedPage(name: tr("Ratings"), goBack: goBack, limit: 640) {
            words(tr("IMDb’s and Metacritic’s scores stand beside a title’s year. Metacritic’s is there for most films and a few series. With a free key from MDBList it is there for more of them, and Rotten Tomatoes and Letterboxd come with it. Search then also answers questions such as “highest rated film on Letterboxd”, and finds the lists that people keep."))
            if hasKey == true { saved } else if hasKey == false { field }
            words(tr("PPlay asks Wikidata, an open list, for Metacritic’s score, and MDBList only with your key. Both get the IMDb ids of the titles you open and of the one at the top of Home. MDBList also gets what you ask Search for when it is a question or a list. The key stays on this device."), isSmall: true)
        }
        .task { hasKey = RatingsKey.saved != nil }
    }

    private func words(_ text: String, isSmall: Bool = false) -> some View {
        Text(text).lettering(isSmall ? 14 : 16).lineSpacing(2)
            .foregroundStyle(isSmall ? theme.muted : theme.text)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, measures.margin)
    }

    private var saved: some View {
        VStack(alignment: .leading, spacing: 14) {
            Card {
                HStack(spacing: 13) {
                    IconView(.check, size: 22).foregroundStyle(theme.ink)
                    Text("Your MDBList key is saved").lettering(16, .medium)
                }
                .padding(.horizontal, 14).padding(.vertical, 10)
                .frame(minHeight: 54)
                .accessibilityElement(children: .combine)
            }
            Button("Remove the key") { asksToRemove = true }
                .buttonStyle(.theme(.quiet, height: 50, fills: true))
                .padding(.horizontal, measures.margin)
        }
        .confirmationDialog("Remove the key?", isPresented: $asksToRemove, titleVisibility: .visible) {
            Button("Remove the key", role: .destructive, action: remove)
            Button("Cancel", role: .cancel) {}
        } message: { Text("Titles then show only what needs no key.") }
    }

    private var field: some View {
        VStack(alignment: .leading, spacing: 14) {
            SecureField("", text: $key, prompt: Text("Paste your MDBList key").foregroundStyle(theme.muted.color))
                .focused($isTyping)
                .autocorrectionDisabled()
                #if os(iOS)
                .textInputAutocapitalization(.never)
                #endif
                .submitLabel(.done)
                .onSubmit(check)
                .boxed()
                .accessibilityLabel("MDBList key")
                .disabled(step == .checking)
            if let problem { Text(problem).lettering(15, .medium).fixedSize(horizontal: false, vertical: true) }
            Button(step == .checking ? tr("Checking the key") : tr("Save the key"), action: check)
                .buttonStyle(.theme(.main, height: 50, fills: true))
                .disabled(typed.isEmpty || step == .checking)
            Button("Get a key at mdblist.com") { if let page = URL(string: "https://mdblist.com/preferences/") { openURL(page) } }
                .buttonStyle(.theme(.quiet, height: 50, fills: true))
        }
        .padding(.horizontal, measures.margin)
        .onChange(of: key) { if step != .checking { step = .resting } }
    }

    private var problem: String? {
        switch step {
        case .resting, .checking: nil
        case .refused: tr("MDBList doesn’t accept this key. Copy it again from your page there.")
        case .unreachable: tr("MDBList didn’t answer. Check your connection, then try again.")
        case .notSaved: tr("The key works, but it couldn’t be kept on this device. Try again.")
        }
    }

    private var typed: String { key.trimmingCharacters(in: .whitespacesAndNewlines) }

    private func check() {
        let typed = typed
        guard !typed.isEmpty, step != .checking else { return }
        isTyping = false
        step = .checking
        Task {
            switch await RatingsLibrary.shared.check(typed) {
            case .works:
                guard RatingsKey.save(typed) else { return step = .notSaved }
                (key, step, hasKey) = ("", .resting, true)
            case .refused: step = .refused
            case .unreachable: step = .unreachable
            }
        }
    }

    private func remove() {
        guard RatingsKey.remove() else { return }
        hasKey = false
        Task {
            await RatingsLibrary.shared.forget()
            await MDBList.shared.forget()
        }
    }
}
