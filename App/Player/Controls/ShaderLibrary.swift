import SwiftUI
import UniformTypeIdentifiers

/// The shaders in use and all others to pick from. The same in the player, for one film, and in Settings, for all of them.
struct ShaderLibrary: View {
    @Binding var picked: [String]
    /// For the film that plays, or `nil` in Settings.
    var isHDR: Bool?
    /// The viewer writes, so keys are letters and not the player's.
    var isWriting: Binding<Bool> = .constant(false)
    /// Tries the sizes of Anime4K with the film that plays.
    var onTest: (() -> Void)?
    @State private var files: [String] = []
    @State private var problems: [String: (words: String, needsMPV: Bool)] = [:]
    @State private var sets: [ShaderSet] = []
    @State private var search = ""
    @State private var isSoft = false
    @State private var imports = false
    @State private var asksForLink = false
    @State private var link = ""
    @State private var isLoading = false
    @State private var asksForName = false
    @State private var name = ""
    @State private var renames: String?
    @State private var deletes: String?
    @State private var note: String?
    @FocusState private var isSearching: Bool
    @Environment(\.theme) private var theme

    private let speed = PictureDisplay.now.speed

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            // What a search finds has to show above the keyboard.
            if !picked.isEmpty, search.isEmpty, !isSearching { inUse }
            adding
            if search.isEmpty {
                ready
                if isHDR != false { forHDR }
            }
            ForEach(Shaders.Group.allCases, id: \.self) { group in
                let found = files.filter { Shaders.group(of: $0) == group && matches($0) }
                if !found.isEmpty {
                    part(group.name) { ForEach(found, id: \.self) { line($0) } }
                }
            }
            if !search.isEmpty, !files.contains(where: matches) {
                Text("No shader has that in its name.").lettering(15).foregroundStyle(theme.muted)
            }
        }
        .task { await load() }
        .onChange(of: isSearching) { isWriting.wrappedValue = isSearching }
        .onDisappear { isWriting.wrappedValue = false }
        .fileImporter(isPresented: $imports, allowedContentTypes: [.data, .plainText], allowsMultipleSelection: true) { result in
            do {
                for file in try result.get() { added(try Shaders.add(from: file)) }
            } catch { note = error.localizedDescription }
        }
        .alert("Shader from a link", isPresented: $asksForLink) {
            TextField("https://github.com/…", text: $link).autocorrectionDisabled()
                #if os(iOS)
                .keyboardType(.URL).textInputAutocapitalization(.never)
                #endif
            Button("Add") { fetch(link) }
            Button("Cancel", role: .cancel) { link = "" }
        } message: { Text("A link to a .glsl or .hook file. Its page on GitHub works too.") }
        .alert("Save as a set", isPresented: $asksForName) {
            TextField("Name", text: $name)
            Button("Save") {
                ShaderSet.save(picked, as: name)
                (sets, name) = (ShaderSet.saved, "")
            }
            Button("Cancel", role: .cancel) { name = "" }
        }
        .alert("Another name", isPresented: Binding(get: { renames != nil }, set: { if !$0 { renames = nil } })) {
            TextField("Name", text: $name)
            Button("Rename") { rename() }
            Button("Cancel", role: .cancel) { renames = nil }
        }
        .confirmationDialog(tr("Delete \(deletes.map(Shaders.name) ?? "")?"), isPresented: Binding(get: { deletes != nil }, set: { if !$0 { deletes = nil } }), titleVisibility: .visible) {
            Button("Delete", role: .destructive) { delete() }
        } message: { Text("It is also taken out of your sets.") }
        .alert(note ?? "", isPresented: Binding(get: { note != nil }, set: { if !$0 { note = nil } })) { Button("OK", role: .cancel) {} }
    }

    // MARK: Parts

    private var inUse: some View {
        part(tr("In use")) {
            ForEach(Array(picked.enumerated()), id: \.element) { place, file in
                HStack(spacing: 10) {
                    Text("\(place + 1)").lettering(15, .bold).monospacedDigit().foregroundStyle(theme.muted).frame(minWidth: 18)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(Shaders.name(file)).lettering(16, .medium)
                        if let problem = problems[file] { Text(problem.words).lettering(13).foregroundStyle(theme.muted) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    if picked.count > 1 { IconView(.grip, size: 20).foregroundStyle(theme.muted) }
                    IconButton(tr("Take out \(Shaders.name(file))"), .close, size: 18) { picked.removeAll { $0 == file } }.foregroundStyle(theme.muted)
                }
                .frame(minHeight: 44)
                .contentShape(Rectangle())
                .draggable(file) { Text(Shaders.name(file)).lettering(16, .medium).padding(10) }
                .dropDestination(for: String.self) { dropped, _ in
                    guard let moved = dropped.first, moved != file, picked.contains(moved) else { return false }
                    move(moved, to: place)
                    return true
                }
                .contextMenu { if picked.count > 1 { moves(file, place) } }
                .accessibilityElement(children: .combine)
                .accessibilityActions { moves(file, place) }
            }
            if picked.count > 1 { words(Device.isClicked ? tr("They run in this order. Drag one to move it.") : tr("They run in this order. Touch and hold one, then drag it to move it.")) }
            HStack(spacing: 8) {
                if !sets.contains(where: { $0.files == picked }), !ShaderSet.ready.contains(where: { $0.files == picked }) {
                    Button("Save as a set") { asksForName = true }.buttonStyle(.theme(.quiet, height: 40, padding: 14))
                }
                Button("Take all out") { picked = [] }.buttonStyle(.theme(.quiet, height: 40, padding: 14))
            }
            .padding(.top, 6)
        }
    }

    @ViewBuilder private func moves(_ file: String, _ place: Int) -> some View {
        if place > 0 { Button("Move up") { move(file, to: place - 1) } }
        if place < picked.count - 1 { Button("Move down") { move(file, to: place + 1) } }
    }

    private var adding: some View {
        HStack(spacing: 8) {
            HStack(spacing: 8) {
                IconView(.search, size: 19).foregroundStyle(theme.muted)
                TextField("", text: $search, prompt: Text("Search").foregroundStyle(theme.muted))
                    .textFieldStyle(.plain).lettering(16).focused($isSearching).autocorrectionDisabled()
                    .accessibilityLabel("Search shaders")
                if !search.isEmpty { IconButton(tr("Clear"), .close, size: 16) { search = "" }.foregroundStyle(theme.muted) }
            }
            .padding(.leading, 12)
            .frame(minHeight: 44)
            .background(theme.surface, in: .rect(cornerRadius: min(theme.corner, 22)))
            .onTapGesture { isSearching = true }
            Menu {
                Button("From Files") { imports = true }
                Button("From a link") { asksForLink = true }
            } label: {
                HStack(spacing: 7) {
                    if isLoading { ProgressView().controlSize(.small) } else { IconView(.plus, size: 18) }
                    Text("Add").lettering(15, .bold)
                }
                .foregroundStyle(theme.text)
                .padding(.horizontal, 14)
                .frame(minHeight: 44)
                .background(theme.surface, in: .rect(cornerRadius: min(theme.corner, 22)))
            }
            .menuStyle(.button).menuIndicator(.hidden).buttonStyle(.press)
            .accessibilityLabel("Add a shader")
        }
    }

    @ViewBuilder private var ready: some View {
        if !sets.isEmpty {
            part(tr("Your sets")) {
                ForEach(sets) { set in
                    row(set.name, about: set.files.map(Shaders.name).joined(separator: ", "), files: set.files, isOn: picked == set.files) { use(set.files) }
                        .contextMenu {
                            Button("Delete", role: .destructive) {
                                ShaderSet.saved.removeAll { $0.id == set.id }
                                sets = ShaderSet.saved
                            }
                        }
                }
            }
        }
        part(tr("Ready to use")) {
            ForEach(ShaderSet.ready.filter { !$0.id.hasPrefix("pplay.anime4k") }) { set in
                row(set.name, about: set.files.map(Shaders.name).joined(separator: ", "), files: set.files, isOn: picked == set.files) { use(set.files) }
            }
            VStack(alignment: .leading, spacing: 8) {
                VStack(alignment: .leading, spacing: 1) {
                    Text("Anime4K").lettering(16, .medium)
                    words(tr("Bold, restored lines for anime. Each size has more detail and more work."))
                }
                HStack(spacing: 6) {
                    ForEach(ShaderSet.sizes.indices, id: \.self) { size in
                        let files = ShaderSet.anime4K(size: size, soft: isSoft)
                        Chip(text: ShaderSet.sizes[size], isOn: picked == files) { use(files) }
                    }
                }
                PanelSwitch(text: tr("Softer lines"), isOn: isSoft) { on in
                    let size = ShaderSet.sizes.indices.first { ShaderSet.anime4K(size: $0, soft: isSoft) == picked }
                    isSoft = on
                    if let size { picked = ShaderSet.anime4K(size: size, soft: on) }
                }
                if let last = ShaderTrial.last { words(tr("\(ShaderSet.sizes[last]) was the most this device kept up with when you tested it.")) }
                if let onTest {
                    Button("Find the best size for this device", action: onTest).buttonStyle(.theme(.quiet, height: 44, padding: 16))
                } else {
                    words(tr("In the player you can test which size this device keeps up with: Picture, then My shaders."))
                }
            }
            .padding(.top, 8)
        }
    }

    private var forHDR: some View {
        part(tr("Only for HDR")) {
            ForEach(SMPVEnhancedHDR.effects() ?? [], id: \.self) { effect in
                row(effect, about: Self.effects[effect] ?? "", files: [], isOn: picked.contains(effect)) { use([effect]) }
            }
        }
    }

    private static let effects = ["Fine detail": tr("Brings out fine texture"), "Strong detail": tr("The same, twice as strong"), "Smooth grain": tr("Softens grain and noise")]

    private func line(_ file: String) -> some View {
        let problem = problems[file]
        return row(Shaders.name(file), about: problem.map { $0.needsMPV ? tr("Only in mpv. \($0.words)") : $0.words } ?? Shaders.about(file), files: [file], isOn: picked.contains(file)) {
            if let place = picked.firstIndex(of: file) { picked.remove(at: place) } else { picked = without(Self.effects.keys) + [file] }
        }
        .contextMenu {
            if Shaders.isOwn(file) {
                Button("Rename") { (name, renames) = ((file as NSString).deletingPathExtension, file) }
                Button("Delete", role: .destructive) { deletes = file }
            }
            ShareLink(item: Shaders.folder.appending(path: file))
        }
    }

    private func row(_ name: String, about: String, files: [String], isOn: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(name).lettering(16, isOn ? .bold : .medium).foregroundStyle(isOn ? theme.ink : theme.text)
                    if !about.isEmpty { Text(about).lettering(13).foregroundStyle(theme.muted).lineLimit(2) }
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                if let weight = Shaders.weight(files, speed: speed) {
                    Text(weight.words).lettering(13, weight == .heavy ? .bold : .medium).foregroundStyle(weight == .heavy ? theme.text : theme.muted)
                }
                if isOn { IconView(.check, size: 21).foregroundStyle(theme.ink) }
            }
            .padding(.vertical, 5)
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private func part(_ name: String, @ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(name).lettering(14, .bold).foregroundStyle(theme.muted).padding(.bottom, 2).accessibilityAddTraits(.isHeader)
            content()
        }
    }

    private func words(_ text: String) -> some View {
        Text(text).lettering(13).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
    }

    // MARK: What happens

    private func matches(_ file: String) -> Bool {
        search.isEmpty || Shaders.name(file).localizedCaseInsensitiveContains(search) || Shaders.about(file).localizedCaseInsensitiveContains(search)
    }

    private func use(_ files: [String]) { picked = picked == files ? [] : files }

    private func without(_ names: some Sequence<String>) -> [String] {
        let names = Set(names)
        return picked.filter { !names.contains($0) }
    }

    private func move(_ file: String, to place: Int) {
        var next = picked.filter { $0 != file }
        next.insert(file, at: min(place, next.count))
        withAnimation(.snappy(duration: 0.2)) { picked = next }
    }

    private func load() async {
        files = Shaders.all()
        sets = ShaderSet.saved
        isSoft = picked.contains { $0.contains("_Soft_") }
        // Only their own can have problems, and reading many takes a moment.
        let own = files.filter(Shaders.isOwn)
        problems = await Task.detached { own.reduce(into: [:]) { $0[$1] = Shaders.problem($1) } }.value
    }

    private func added(_ file: String) {
        files = Shaders.all()
        problems[file] = Shaders.problem(file)
        // One that no player can use would only be in the way.
        if let problem = problems[file], !problem.needsMPV { note = tr("\(Shaders.name(file)) can’t be used. \(problem.words)") }
        else if !picked.contains(file) { picked = without(Self.effects.keys) + [file] }
    }

    private func fetch(_ text: String) {
        link = ""
        isLoading = true
        Task { @MainActor in
            defer { isLoading = false }
            do { added(try await Shaders.add(fromLink: text)) } catch { note = error.localizedDescription }
        }
    }

    private func rename() {
        guard let file = renames else { return }
        do {
            let next = try Shaders.rename(file, to: name)
            picked = picked.map { $0 == file ? next : $0 }
            (files, sets) = (Shaders.all(), ShaderSet.saved)
            problems[next] = Shaders.problem(next)
        } catch { note = error.localizedDescription }
    }

    private func delete() {
        guard let file = deletes else { return }
        picked.removeAll { $0 == file }
        Shaders.delete(file)
        (files, sets) = (Shaders.all(), ShaderSet.saved)
    }
}
