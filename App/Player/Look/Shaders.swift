import Foundation

/// The shader files that the viewer can pick from: those that come with PPlay and their own. All of them are in the folder that
/// mpv reads, which the Files app shows too. Apple's player gets translations of them.
enum Shaders {
    enum Problem: LocalizedError, Equatable {
        case notShader, notThere, nameTaken

        var errorDescription: String? {
            switch self {
            case .notShader: tr("That isn’t a shader for mpv. Those are text files with lines that start with //!HOOK.")
            case .notThere: tr("Nothing could be loaded from that link.")
            case .nameTaken: tr("There is a shader with that name already.")
            }
        }
    }

    /// Not a shader, but it goes in the same list: pictures made between those of the film. Only over Apple's player.
    static let betweenPictures = "In-between frames"
    /// PPlay's own way to take noise off (PPQuiet.h). mpv has one of Anime4K's instead.
    static let lessNoise = SMPVQuietShader
    /// PPlay's own network for anime.
    static let forAnime = "ArtCNN_C4F16_Anime.glsl"

    /// The one that makes lines so bold, or the natural one where the app lacks it.
    static func forAnime(_ lines: AnimeLines) -> String {
        let file = shader(for: lines)
        return isThere(file) ? file : forAnime
    }

    private static func shader(for lines: AnimeLines) -> String {
        switch lines {
        case .asDrawn: "ArtCNN_C4F16_Anime_S2.glsl"
        case .softer: "ArtCNN_C4F16_Anime_S1.glsl"
        case .natural: forAnime
        case .bolder: "ArtCNN_C4F16_Anime_B1.glsl"
        case .boldest: "ArtCNN_C4F16_Anime_B2.glsl"
        }
    }

    private static let allForAnime = Set(AnimeLines.allCases.map { shader(for: $0) })

    /// One of those five, and not a file of the viewer's with a name like theirs.
    static func isForAnime(_ file: String) -> Bool { allForAnime.contains(file) }

    /// Whether that network is in the app and can enlarge this film here: an ordinary one below 4K, on a neural engine.
    static func canUpscaleAnime(_ film: Film) -> Bool {
        PicturePlan.mayTouch(film) && isThere(forAnime)
            && SMPVFrameStage.can("Neural engine " + (forAnime as NSString).deletingPathExtension, width: Int32(film.width), height: Int32(film.height), bits: Int32(film.bits))
    }

    /// Whether that network would ever do so on this screen. A phone shows 1080p at almost its own size.
    /// - Parameter screen: in its own dots, the long side first.
    static func mayUpscaleAnime(_ film: Film, on screen: CGSize) -> Bool {
        PicturePlan.enlarges(.init(width: film.width, height: film.height), .init(width: screen.width, height: screen.height)) > PicturePlan.animeBegins && canUpscaleAnime(film)
    }

    /// Whoever asks first puts ours there. mpv does that too, but after a new install a film can open in Apple's player first.
    static let folder: URL = {
        MPVConfigManager.shared().ensureDirectoryStructureAndSeedDefaults()
        return URL(filePath: MPVConfigManager.shared().shadersDirectory, directoryHint: .isDirectory)
    }()
    private static let ours = Set((try? FileManager.default.contentsOfDirectory(atPath: (Bundle.main.resourcePath ?? "") + "/mpv/shaders")) ?? [])

    /// In reading order.
    static func all() -> [String] {
        MPVConfigManager.shared().ensureDirectoryStructureAndSeedDefaults()
        let found = (try? FileManager.default.contentsOfDirectory(atPath: folder.path(percentEncoded: false))) ?? []
        // Those beside the natural one are behind a slider.
        return found.filter { isShader(name: $0) && (!isForAnime($0) || $0 == forAnime) }.sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }

    static func isThere(_ file: String) -> Bool { FileManager.default.fileExists(atPath: path(file)) }
    static func path(_ file: String) -> String { folder.appending(path: file).path(percentEncoded: false) }
    /// The viewer added it, so they can rename and delete it.
    static func isOwn(_ file: String) -> Bool { !ours.contains(file) }

    /// "Anime4K Restore CNN M" from "Anime4K_Restore_CNN_M.glsl".
    static func name(_ file: String) -> String {
        if file == betweenPictures { return tr("Smoother motion") }
        if file == lessNoise { return tr("Less noise") }
        if isForAnime(file) { return tr("Upscale anime") }
        return isShader(name: file) ? (file as NSString).deletingPathExtension.replacingOccurrences(of: "_", with: " ") : file
    }

    // MARK: What they are

    enum Group: Int, CaseIterable {
        case yours, sharper, restore, lines, colour, smaller, more

        var name: String {
            switch self {
            case .yours: tr("Yours")
            case .sharper: tr("Enlarge")
            case .restore: tr("Restore and clean")
            case .lines: tr("Lines and edges")
            case .colour: tr("Colour detail")
            case .smaller: tr("Make smaller")
            case .more: tr("Other")
            }
        }
    }

    /// The first that a name begins with counts.
    private static let known: [(start: String, group: Group, about: String, cost: Double)] = [
        ("Anime4K_AutoDownscalePre", .smaller, tr("Keeps the next Anime4K step from doing too much"), 0.2),
        ("Anime4K_Clamp_Highlights", .restore, tr("Keeps other Anime4K steps from adding bright edges"), 0.3),
        ("Anime4K_Darken", .lines, tr("Darker lines in anime"), 0.8),
        ("Anime4K_Thin", .lines, tr("Thinner lines in anime"), 1),
        ("Anime4K_Deblur", .lines, tr("Takes blur off lines"), 0.5),
        ("Anime4K_Denoise", .restore, tr("Takes off noise and keeps edges"), 1),
        ("Anime4K_Restore_CNN_Soft", .restore, tr("Restores blurred anime, with softer lines"), 3),
        ("Anime4K_Restore", .restore, tr("Restores blurred or compressed anime"), 3),
        ("Anime4K_Upscale_Denoise", .sharper, tr("Enlarges anime and takes off noise"), 3),
        ("Anime4K_Upscale", .sharper, tr("Enlarges anime with bold lines"), 2.9),
        ("ArtCNN_C4F32_Chroma", .colour, tr("The most accurate colour for anime"), 33),
        ("ArtCNN_C4F16_Film", .sharper, tr("Enlarges streamed films and series"), 9),
        ("ArtCNN_C4F16_Anime", .sharper, tr("Enlarges anime, with lines as if they had just been drawn"), 9),
        ("ArtCNN_C4F16", .sharper, tr("Enlarges drawings"), 9), ("ArtCNN_C4F32", .sharper, tr("Enlarges drawings, with more detail"), 17),
        ("CuNNy-4x16", .sharper, tr("Enlarges anime from poor streams"), 8), ("CuNNy", .sharper, tr("Enlarges anime from poor streams, with more detail"), 58),
        ("FSRCNNX", .sharper, tr("Enlarges films and series, the closest to the original"), 8),
        ("nnedi3-nns128", .sharper, tr("Enlarges without halos"), 17), ("nnedi3", .sharper, tr("Enlarges without halos"), 9),
        ("ravu", .sharper, tr("Enlarges films with next to no work"), 0.8), ("SSimSuperRes", .sharper, tr("Brings back sharpness after enlarging"), 1.8),
        ("SSimDownscaler", .smaller, tr("Keeps texture when a film is larger than the screen"), 3.2), ("CAS", .sharper, tr("Enlarges and sharpens"), 0.4),
        ("CfL", .colour, tr("Finds colour edges in the brightness"), 1.2), ("Krig", .colour, tr("Clean colour edges"), 1.2),
        ("adaptive-sharpen", .lines, tr("Crisper edges, further from the original"), 3.2),
        ("Apple upscaler", .sharper, "", 0), ("MetalFX", .sharper, "", 0), ("Neural", .sharper, "", 40),
    ]

    static func group(of file: String) -> Group {
        known.first { file.hasPrefix($0.start) }?.group ?? (isShader(name: file) && isOwn(file) ? .yours : .more)
    }

    static func about(_ file: String) -> String { known.first { file.hasPrefix($0.start) }?.about ?? "" }

    enum Weight: Int, Comparable {
        case light, medium, heavy

        static func < (one: Self, other: Self) -> Bool { one.rawValue < other.rawValue }

        var words: String {
            switch self {
            case .light: tr("Light")
            case .medium: tr("Some work")
            case .heavy: tr("Heavy")
            }
        }
    }

    /// How much it asks of this device for a film in HD, or `nil` for a file nobody measured.
    static func weight(_ files: [String], speed: Double) -> Weight? {
        guard !files.isEmpty else { return nil }
        var time = 0.0
        for file in files {
            guard let one = known.first(where: { file.hasPrefix($0.start) }) else { return nil }
            let name = (file as NSString).deletingPathExtension
            // The four sizes of Anime4K's networks.
            let size = one.cost > 2 && name.hasPrefix("Anime4K") ? [("_S", 0.7), ("_UL", 6), ("_VL", 3), ("_L", 1.2)].first { name.hasSuffix($0.0) }?.1 ?? 1 : 1
            time += one.cost * size * 2.07
        }
        time /= max(0.05, speed)
        return time < 14 ? .light : time < 29 ? .medium : .heavy
    }

    /// Why a file won't work, in words for the viewer.
    /// - Returns: the reason that Apple's player can't draw it, and whether mpv can.
    static func problem(_ file: String) -> (words: String, needsMPV: Bool)? {
        guard isShader(name: file) else { return nil }
        var needsMPV: ObjCBool = false
        guard let words = SMPVMetalGraph.quickProblem(with: path(file), directory: SMPVEnhancedHDR.directory(), needsMPV: &needsMPV) else { return nil }
        return (words, needsMPV.boolValue)
    }

    static func needMPV(_ files: [String]) -> Bool { files.contains { problem($0)?.needsMPV == true } }

    /// A short name for all that is on, or `nil` for nothing.
    /// - Parameter isAnime: for a cartoon, the switch for PPlay's network has another name.
    static func title(_ files: [String], isAnime: Bool = true) -> String? {
        if let set = ShaderSet.all().first(where: { $0.files == files }) { return set.name }
        let main = files.filter { !$0.hasPrefix("Deband") && $0 != betweenPictures }
        guard !main.isEmpty else { return files.contains(betweenPictures) ? tr("Smoother motion") : files.isEmpty ? nil : tr("Smooth colours") }
        if main.contains(where: isForAnime) { return isAnime ? name(forAnime) : tr("Upscale cartoon") }
        if main.count == 1, isOwn(main[0]) { return name(main[0]) }
        let names = [("Anime4K", "Anime4K"), ("ArtCNN", "ArtCNN"), ("FSRCNNX", "FSRCNNX"), ("CuNNy", "CuNNy"), ("nnedi3", "NNEDI3"), ("ravu", "RAVU"),
                     ("SSim", tr("Sharper")), ("Apple", tr("Apple’s upscaler")), ("MetalFX", "MetalFX"), ("Neural", "Core ML")]
        for (start, name) in names where main.contains(where: { $0.hasPrefix(start) && !$0.hasSuffix("_Chroma.glsl") }) { return name }
        return main.count == 1 ? name(main[0]) : tr("\(count: main.count) shaders")
    }

    // MARK: The viewer's own

    /// - Returns: the file's name in the folder.
    static func add(from file: URL) throws -> String {
        let allowed = file.startAccessingSecurityScopedResource()
        defer { if allowed { file.stopAccessingSecurityScopedResource() } }
        return try add(Data(contentsOf: file), as: file.lastPathComponent)
    }

    /// One with a name that is taken, but with something else in it, gets a number.
    static func add(_ text: Data, as name: String) throws -> String {
        guard text.count < 32 << 20, isShader(text) else { throw Problem.notShader }
        MPVConfigManager.shared().ensureDirectoryStructureAndSeedDefaults()
        let clean = name.replacingOccurrences(of: "/", with: "-"), start = (clean as NSString).deletingPathExtension
        let end = isShader(name: clean) ? (clean as NSString).pathExtension : "glsl"
        var next = "\(start).\(end)", number = 2
        while let there = try? Data(contentsOf: folder.appending(path: next)) {
            if there == text { return next }
            next = "\(start) \(number).\(end)"
            number += 1
        }
        try text.write(to: folder.appending(path: next), options: .atomic)
        return next
    }

    /// The file itself from a link to its page on GitHub.
    static func link(from text: String) -> URL? {
        guard let url = LinkParser.url(from: text) else { return nil }
        let parts = url.pathComponents
        guard url.host() == "github.com", parts.count > 5, parts[3] == "blob" || parts[3] == "raw" else { return url }
        return URL(address: "https://raw.githubusercontent.com/" + ([parts[1], parts[2]] + parts[4...]).joined(separator: "/"))
    }

    static func add(fromLink text: String) async throws -> String {
        guard let link = link(from: text) else { throw Problem.notThere }
        guard let (data, answer) = try? await URLSession.shared.data(from: link), (answer as? HTTPURLResponse)?.statusCode ?? 200 == 200 else { throw Problem.notThere }
        return try add(data, as: link.lastPathComponent)
    }

    /// - Returns: its new name.
    static func rename(_ file: String, to name: String) throws -> String {
        let clean = name.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "/", with: "-")
        guard !clean.isEmpty, isOwn(file) else { return file }
        let next = clean + "." + (file as NSString).pathExtension
        guard next != file else { return file }
        guard !isThere(next) else { throw Problem.nameTaken }
        try FileManager.default.moveItem(at: folder.appending(path: file), to: folder.appending(path: next))
        replace(file, with: next)
        return next
    }

    static func delete(_ file: String) {
        guard isOwn(file) else { return }
        try? FileManager.default.removeItem(at: folder.appending(path: file))
        replace(file, with: nil)
    }

    /// In what is kept.
    private static func replace(_ file: String, with next: String?) {
        func changed(_ files: [String]) -> [String] { files.compactMap { $0 == file ? next : $0 } }
        PictureSettings.shaders = changed(PictureSettings.shaders)
        ShaderSet.saved = ShaderSet.saved.map { ShaderSet(id: $0.id, name: $0.name, files: changed($0.files)) }.filter { !$0.files.isEmpty }
    }

    static func isShader(_ data: Data) -> Bool { data.range(of: Data("//!HOOK".utf8)) != nil }
    static func isShader(name: String) -> Bool { ["glsl", "hook"].contains((name as NSString).pathExtension.lowercased()) }
}

/// Shaders that belong together, in the order they run.
struct ShaderSet: Codable, Equatable, Identifiable {
    var id: String
    var name: String
    var files: [String]
    var isOwn: Bool { !id.hasPrefix("pplay.") }

    /// The second network enlarges what the first restored. The largest of that kind takes twice the time of the one below it, for
    /// a picture that is the same to the eye and no closer to the original, so Max only has the largest of the first.
    /// - Parameter size: from 0 to 3, each with more detail and more work.
    static func anime4K(size: Int, soft: Bool = false) -> [String] {
        let size = min(3, max(0, size)), letters = ["M", "L", "VL", "UL"][size]
        return ["Anime4K_Clamp_Highlights.glsl", "Anime4K_Restore_CNN_\(soft ? "Soft_" : "")\(letters).glsl", "Anime4K_Upscale_CNN_x2_\(size == 3 ? "VL" : letters).glsl",
                "Anime4K_AutoDownscalePre_x2.glsl", "Anime4K_AutoDownscalePre_x4.glsl"]
            + (size < 2 ? ["Anime4K_Upscale_CNN_x2_\(size == 1 ? "M" : "S").glsl"] : [])
    }

    /// What was kept when Max had both of the largest networks is Max still.
    static func today(_ files: [String]) -> [String] {
        let max = files.map { $0 == "Anime4K_Upscale_CNN_x2_UL.glsl" ? "Anime4K_Upscale_CNN_x2_VL.glsl" : $0 }
        return [false, true].contains { anime4K(size: 3, soft: $0) == max } ? max : files
    }

    static let sizes = [tr("Fast"), tr("Fine"), tr("Detail"), tr("Max")]

    static let ready: [ShaderSet] = [
        ShaderSet(id: "pplay.film", name: tr("Films, sharp"), files: ["FSRCNNX_x2_16-0-4-1.glsl"]),
        ShaderSet(id: "pplay.light", name: tr("Films, with little work"), files: ["ravu-zoom-ar-r3.glsl"]),
        ShaderSet(id: "pplay.anime", name: tr("Anime, true to the original"), files: ["ArtCNN_C4F16_DS.glsl", "CfL_Prediction.glsl"]),
    ] + sizes.indices.flatMap { size in
        [false, true].map { soft in
            ShaderSet(id: "pplay.anime4k.\(size)\(soft ? ".soft" : "")", name: soft ? tr("Anime4K \(sizes[size]), softer lines") : "Anime4K \(sizes[size])", files: anime4K(size: size, soft: soft))
        }
    }

    private static let key = "ShaderSets"

    /// The viewer's.
    static var saved: [ShaderSet] {
        get { Saved.list(UserDefaults.standard.data(forKey: key), like: ShaderSet(id: "", name: "", files: []), needed: ["id", "files"]).values }
        set { UserDefaults.standard.set(try? JSONEncoder().encode(newValue), forKey: key) }
    }

    static func all() -> [ShaderSet] { saved + ready }

    static func save(_ files: [String], as name: String) {
        let clean = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty, !files.isEmpty else { return }
        saved = saved.filter { $0.name != clean } + [ShaderSet(id: UUID().uuidString, name: clean, files: files)]
    }

    /// The same shaders with less work, the lightest first and these last, for a player that falls back when it has no time.
    static func ladder(_ files: [String]) -> [[String]] {
        for soft in [false, true] {
            if let size = sizes.indices.first(where: { anime4K(size: $0, soft: soft) == files }) { return (0...size).map { anime4K(size: $0, soft: soft) } }
        }
        let lighter = files.map { file in
            for (heavy, light) in [("ArtCNN_C4F32", "ArtCNN_C4F16"), ("CuNNy-8x32", "CuNNy-4x16"), ("nns128", "nns64")] where file.contains(heavy) && !file.contains("_Chroma") {
                return file.replacingOccurrences(of: heavy, with: light)
            }
            return file
        }
        return lighter == files ? [files] : [lighter, files]
    }
}
