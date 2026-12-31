import SwiftUI

/// The notices of the open-source software in the app, from the texts that are built into it.
struct AcknowledgementsPage: View {
    let goBack: () -> Void
    @State private var licences: [Licence] = []
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        NamedPage(name: tr("Acknowledgements"), goBack: goBack) {
            Text("PPlay runs on stremio-core, the open-source core of Stremio. Copyright © 2019 SmartCode OOD, under the MIT License. PPlay isn’t made or endorsed by Stremio.")
                .lettering(16).lineSpacing(2).foregroundStyle(theme.muted)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, measures.margin)
            Text("Some posters of series and pictures of episodes come from [TVmaze](https://www.tvmaze.com), under the licence [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).")
                .lettering(16).lineSpacing(2).foregroundStyle(theme.muted).tint(theme.ink)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, measures.margin)
            Text("Who played in what, and which films belong together, comes from Wikidata. Pictures of actors come from [Wikimedia Commons](https://commons.wikimedia.org), by way of [Wikidata](https://www.wikidata.org). Each has its author and its licence there, under the actor’s name.")
                .lettering(16).lineSpacing(2).foregroundStyle(theme.muted).tint(theme.ink)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, measures.margin)
            Text("Suggestions go by the ratings that viewers left on [MovieLens](https://movielens.org), from the University of Minnesota, which has nothing to do with PPlay. Your taste is worked out on this device.")
                .lettering(16).lineSpacing(2).foregroundStyle(theme.muted).tint(theme.ink)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, measures.margin)
            // There are some hundred of them.
            LazyVStack(spacing: 0) {
                ForEach(licences) { licence in
                    if licence.id > 0 { Rule() }
                    NavigationLink(value: SettingsStep.licence(licence)) { Line(text: licence.name) }.buttonStyle(.press)
                }
            }
            .background(theme.surface, in: .rect(cornerRadius: theme.stillCorner))
            .padding(.horizontal, measures.margin)
        }
        .task { if licences.isEmpty { licences = await Self.read() } }
    }

    /// Lists of many libraries have a line of these between them.
    private nonisolated static let line = "\n" + String(repeating: "=", count: 64) + "\n"

    private nonisolated static func read() async -> [Licence] {
        let folder = (Bundle.main.resourceURL ?? Bundle.main.bundleURL).appending(path: "Licences")
        let software = (FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil)?.compactMap { $0 as? URL } ?? [])
            .filter { ["txt", "md"].contains($0.pathExtension) }
        let others = (Bundle.main.urls(forResourcesWithExtension: "txt", subdirectory: nil) ?? [])
            .filter { file in [" font", " icons", " ratings", " network"].contains { file.deletingPathExtension().lastPathComponent.hasSuffix($0) } }
        let parts = (software + others).flatMap { file -> [(name: String, text: String)] in
            guard let text = try? String(contentsOf: file, encoding: .utf8) else { return [] }
            let parts = text.components(separatedBy: line)
            guard parts.count > 1 else { return [(file.deletingPathExtension().lastPathComponent, text)] }
            return parts.dropFirst().map { (String($0.prefix { !$0.isNewline }), $0) }
        }
        return parts.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
            .enumerated().map { Licence(id: $0, name: $1.name, text: $1.text) }
    }
}

struct LicencePage: View {
    let licence: Licence
    let goBack: () -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        NamedPage(name: licence.name, goBack: goBack) {
            // In paragraphs, because some of these are very long.
            LazyVStack(alignment: .leading, spacing: 12) {
                ForEach(Array(licence.text.components(separatedBy: "\n\n").enumerated()), id: \.offset) { _, paragraph in
                    Text(paragraph).font(.footnote.monospaced()).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(.horizontal, measures.margin)
        }
    }
}
