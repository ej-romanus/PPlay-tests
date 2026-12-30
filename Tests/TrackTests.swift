import Foundation
import Testing
@testable import PPlay

private func track(_ language: String, _ title: String = "", usual: Bool = false, forced: Bool = false, addon: String? = nil) -> TrackLabel {
    TrackLabel(language: language, title: title, isForced: forced, isUsual: usual, isAdded: addon != nil, addon: addon)
}

@Suite struct SpokenTests {
    @Test(arguments: [("eng", "en"), ("en-GB", "en"), ("English", "en"), ("ger", "de"), ("deu", "de"), ("fre", "fr"), ("dut", "nl"), ("pt-BR", "pt"),
                      ("pob", "pt"), ("jpn", "ja"), ("chi", "zh"), ("zh-Hans", "zh"), ("nob", "no"), ("Spanish (Latin America)", "es"),
                      ("und", ""), ("", ""), ("xqz", "")])
    func everySpellingIsOneCode(_ written: String, _ code: String) { #expect(Spoken.code(written) == code) }

    @Test func aTitleCanTellTheLanguage() {
        #expect(track("und", "English (SDH)").language == "en")
        #expect(track("", "Full JPN").language == "ja")
        #expect(track("", "Commentary with the cast").language == "")
    }

    @Test func thereIsAChoiceOfLanguages() {
        #expect(Spoken.choices.count > 40)
        #expect(Set(Spoken.choices).count == Spoken.choices.count)
        #expect(Spoken.choices.first == Spoken.own)
        #expect(Spoken.choices.allSatisfy { Spoken.name($0) != nil })
    }
}

@Suite struct TrackLabelTests {
    @Test func titlesTellWhatATrackIsFor() {
        #expect(track("eng").kind == .dialogue)
        #expect(track("eng", "SDH").kind == .deaf)
        #expect(track("eng", "Signs & Songs").kind == .signs)
        #expect(track("eng", "Full Dialogue, Signs & Songs").kind == .dialogue)
        #expect(track("eng", "Director's commentary").kind == .commentary)
        #expect(track("eng", "Audio Description").kind == .described)
        #expect(track("eng", forced: true).kind == .signs)
        #expect(track("eng", "Full subtitles", forced: true).kind == .dialogue)
    }

    @Test func aChoiceFitsAnotherFile() {
        let chosen = track("eng", "SDH")
        #expect(chosen.fit(track("en", "SDH")) > chosen.fit(track("en")))
        #expect(chosen.fit(track("en")) > 0)
        #expect(chosen.fit(track("en", "Signs")) == 0)
        #expect(chosen.fit(track("fr", "SDH")) == 0)
        #expect(track("", "Fansub").fit(track("", "fansub")) > 0)
        #expect(track("").fit(track("")) == 0)
    }

    @Test func someLanguagesAreOfMoreThanOneKind() {
        #expect(track("pt-BR").variant == "br" && track("por", "Brazilian Portuguese").variant == "br" && track("pob").variant == "br")
        #expect(track("por", "Portuguese (Portugal)").variant == "pt" && track("por").variant == nil)
        #expect(track("spa", "Español (Latinoamérica)").variant == "419" && track("es-419").variant == "419" && track("spa", "Español (España)").variant == "es")
        #expect(track("chi", "Traditional").variant == "hant" && track("zh-Hans").variant == "hans" && track("chi", "Cantonese").variant == "yue")
        #expect(track("fre", "VFQ").variant == "ca" && track("eng", "Brazil").variant == nil)
        #expect(track("por", "Brazil").best(in: [track("por", "Portugal"), track("pt-BR")]) == 1)
        #expect(track("por", "Brazil").best(in: [track("por", "Portugal")]) == 0, "better than none")
    }

    @Test func tracksThatLookTheSameAreFoundByTheirPlace() {
        let two = [track("eng", "Commentary"), track("eng"), track("eng")]
        #expect(two[2].chosen(at: 2, in: two).best(in: two) == 2 && two[1].chosen(at: 1, in: two).best(in: two) == 1)
        #expect(two[2].chosen(at: 2, in: two).best(in: [track("fre"), track("eng"), track("fre"), track("eng")]) == 3)
        #expect(two[2].chosen(at: 2, in: two).best(in: [track("eng")]) == 0)
        let silent = [track(""), track("")]
        #expect(silent[1].chosen(at: 1, in: silent).best(in: silent) == 1, "the file says nothing about them")
        #expect(silent[1].chosen(at: 1, in: silent).best(in: [track("eng"), track("jpn")]) == nil)
    }

    @Test func aChoiceIsFoundByWhatElseIsKnown() {
        func sound(_ channels: Int, _ title: String = "") -> TrackLabel { TrackLabel(language: "eng", title: title, channels: channels) }
        #expect(sound(2).best(in: [sound(8), sound(6), sound(2)]) == 2)
        #expect(sound(6).best(in: [sound(2), sound(8)]) == 1)
        #expect(track("eng", "Full subtitles [Moon]").best(in: [track("eng", "Dialogue [Sun]"), track("eng", "Full subs [Moon]")]) == 1)
        let addons = [track("eng", addon: "A"), track("eng", addon: "B")]
        #expect(addons[1].best(in: [track("eng")] + addons) == 2)
        #expect(track("eng", "SDH").best(in: [track("eng"), track("eng", "SDH", addon: "A")]) == 0, "the film's own fit its timing")
    }
}

@Suite struct TrackWishTests {
    private let english = TrackWish(sound: "en")

    @Test func filmsStartInTheViewersLanguage() {
        #expect(english.sound(among: [track("rus", usual: true), track("eng", "Commentary"), track("eng"), track("eng", "Stereo")]) == 2)
        #expect(english.sound(among: [track("eng"), track("eng", usual: true)]) == 1)
        #expect(english.sound(among: [track("kor"), track("fre", usual: true)]) == 1)
        #expect(TrackWish().sound(among: [track("eng"), track("rus", usual: true)]) == 1, "the film's own")
        #expect(TrackWish().sound(among: [track("eng", "Commentary"), track("eng")]) == 1)
        #expect(english.sound(among: []) == nil)
    }

    @Test func animeStartsInJapanese() {
        let tracks = [track("eng", usual: true), track("jpn")]
        var wish = english
        wish.isAnime = true
        #expect(wish.sound(among: tracks) == 1)
        #expect(wish.sound(among: [track("fre"), track("eng")]) == 1, "not every file has it")
        wish.wantsJapaneseAnime = false
        #expect(wish.sound(among: tracks) == 0)
        wish.wantsJapaneseAnime = true
        wish.isAnime = false
        #expect(wish.sound(among: tracks) == 0)
    }

    @Test func theTracksTellWhileNobodyKnowsWhatIsAnime() {
        var wish = english
        #expect(wish.sound(among: [track("jpn", usual: true), track("eng")]) == 0)
        #expect(wish.sound(among: [track("eng", usual: true), track("jpn")]) == 0)
        wish.isDrawn = true
        #expect(wish.sound(among: [track("eng", usual: true), track("jpn")]) == 1)
        #expect(wish.sound(among: ["eng", "jpn", "fre", "ger", "spa"].map { track($0) }) == 0, "a film dubbed for the whole world")
        wish.isDrawn = false
        #expect(wish.sound(among: [track("jpn", usual: true), track("eng")]) == 0, "a film from Japan")
        wish.prefersOriginal = false
        #expect(wish.sound(among: [track("jpn", usual: true), track("eng")]) == 1)
    }

    private func made(in countries: String...) -> TrackWish {
        TrackWish(sound: "en", origins: Origin.languages(of: countries))
    }

    @Test func aFilmPlaysInTheLanguageItWasMadeIn() {
        let dubbed = [track("eng", usual: true), track("kor")]
        #expect(made(in: "South Korea").sound(among: dubbed) == 1)
        #expect(made(in: "United States", "South Korea").sound(among: dubbed) == 0)
        #expect(made(in: "Taiwan", "United States").sound(among: [track("eng"), track("chi", usual: true)]) == 1, "the file tells which of them")
        #expect(made(in: "France").sound(among: [track("fre", usual: true), track("eng")]) == 0)
        #expect(made(in: "France").sound(among: [track("eng", usual: true), track("fre")]) == 0, "many are shot in English")
        #expect(made(in: "Denmark").sound(among: [track("rus", usual: true), track("eng")]) == 1, "the original isn't there")
        #expect(english.sound(among: [track("kor", usual: true), track("eng")]) == 0, "hardly ever a dub, also when nobody says where it is from")
        var german = made(in: "USA")
        german.sound = "de"
        #expect(german.sound(among: [track("ger", usual: true), track("eng")]) == 1)
    }

    @Test func aDubStaysForThoseWhoWantIt() {
        let tracks = [track("eng", usual: true), track("kor")]
        var wish = made(in: "South Korea")
        wish.shows = .never
        #expect(wish.sound(among: tracks) == 0, "without subtitles they wouldn't understand it")
        wish.shows = .foreign
        #expect(wish.sound(among: tracks) == 1)
        wish.kept.sound = track("eng")
        #expect(wish.sound(among: tracks) == 0, "chosen by hand")
        wish.kept.sound = nil
        wish.prefersOriginal = false
        #expect(wish.sound(among: tracks) == 0)
        var anime = made(in: "Japan")
        (anime.isAnime, anime.wantsJapaneseAnime) = (true, false)
        #expect(anime.sound(among: [track("jpn", usual: true), track("eng")]) == 1, "that has a setting of its own")
    }

    @Test func countriesTellTheLanguage() {
        #expect(Origin.languages(of: ["South Korea", " France "]) == ["ko", "fr"])
        #expect(Origin.languages(of: ["KR", "gb", "USA", "UK"]) == ["ko", "en"])
        #expect(Origin.languages(of: ["Belgium", "France"]) == ["fr", "nl"])
        #expect(Origin.languages(of: ["Atlantis", "", "ZZ"]) == [])
        // Every one of them is written the way tracks are.
        #expect(Origin.languages(of: ["Norway", "Hong Kong SAR China"]).allSatisfy { Spoken.code($0) == $0 })
    }

    @Test func subtitlesAreInTheViewersLanguage() {
        let tracks = [track("fre", usual: true), track("eng", forced: true), track("eng", "SDH"), track("eng")]
        #expect(english.subtitles(among: tracks, heard: "ja") == 3)
        #expect(english.subtitles(among: tracks, heard: "en") == 3)
        #expect(english.subtitles(among: Array(tracks.prefix(3)), heard: "ja") == 2)
        #expect(english.subtitles(among: Array(tracks.prefix(2)), heard: "ja") == 1)
        #expect(english.subtitles(among: [track("fre", usual: true)], heard: "ja") == nil)
        #expect(english.subtitles(among: [track("fre"), track("")], heard: "ja") == 1, "most likely theirs")
    }

    @Test func subtitlesCanBeForOtherLanguagesOnly() {
        var wish = english
        wish.shows = .foreign
        let tracks = [track("eng"), track("eng", "Signs & Songs")]
        #expect(wish.subtitles(among: tracks, heard: "ja") == 0)
        #expect(wish.subtitles(among: tracks, heard: "en") == 1)
        #expect(wish.subtitles(among: [track("eng")], heard: "en") == nil)
    }

    @Test func offLeavesOnlyWhatTheFilmForces() {
        var wish = english
        wish.shows = .never
        #expect(wish.subtitles(among: [track("eng"), track("eng", forced: true)], heard: "en") == 1)
        #expect(wish.subtitles(among: [track("eng"), track("eng", forced: true)], heard: "ja") == nil, "also for anime")
        #expect(wish.subtitles(among: [track("eng"), track("eng", "Signs")], heard: "en") == nil)
        #expect(wish.help(among: [track("fre"), track("eng")], heard: "ja") == 1, "they can still be needed for a moment")
    }

    @Test func addonsFillInForWhatIsMissing() {
        var wish = english
        let found = [track("fre"), track("fre", addon: "Subs"), track("eng", addon: "Subs")]
        #expect(wish.subtitles(among: found, heard: "ja") == 2)
        #expect(wish.subtitles(among: [track("eng")] + found, heard: "ja") == 0)
        wish.findsMissing = false
        #expect(wish.subtitles(among: found, heard: "ja") == nil)
    }

    @Test func aChoiceByHandWins() {
        var wish = english
        wish.isAnime = true
        wish.kept.sound = track("eng")
        #expect(wish.sound(among: [track("jpn", usual: true), track("eng")]) == 1)
        #expect(wish.sound(among: [track("jpn", usual: true), track("fre")]) == 0)
        wish.kept.subtitles = track("fre")
        #expect(wish.subtitles(among: [track("eng"), track("fre")], heard: "en") == 1)
        wish.shows = .never
        #expect(wish.subtitles(among: [track("eng"), track("fre", addon: "Subs")], heard: "en") == 1)
        #expect(wish.subtitles(among: [track("eng")], heard: "en") == 0, "they want to read, so the usual language is next")
        wish.kept.hidesSubtitles = true
        #expect(wish.subtitles(among: [track("eng"), track("fre")], heard: "ja") == nil)
    }
}

@Suite struct KeptTracksTests {
    @Test func theNextSeasonStartsWithTheSameChoices() throws {
        let name = "KeptTracksTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        let first = TrackWishes(title: "kitsu:1", store: store)
        first.learn(isAnime: true, isDrawn: true)
        first.keep(sound: track("eng"))
        #expect(first.handed(to: "kitsu:2").now == first.now)
        first.keep(sound: track("jpn"))
        let second = first.handed(to: "kitsu:2")
        #expect(second.now.kept.sound?.language == "ja", "it hasn't begun, so the newest counts")
        second.keepWhatWasHanded()
        #expect(TrackWishes(title: "kitsu:2", store: store).now.kept.sound?.language == "ja")
        first.keep(sound: track("eng"))
        #expect(first.handed(to: "kitsu:2").now.kept.sound?.language == "ja", "what is kept there already stays")
        let third = first.handed(to: "kitsu:3")
        third.forget { $0 = KeptTracks() }
        #expect(third.now.kept == KeptTracks(), "what is forgotten doesn't come back")
    }

    /// Sites for anime count each season as a series, and others have one number for all.
    @Test func everySeasonSharesTheChoices() throws {
        let name = "KeptTracksTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        func opens(_ title: String) -> TrackWishes {
            let wishes = TrackWishes(title: title, store: store)
            wishes.learn(imdb: "tt7")
            return wishes
        }
        opens("kitsu:1").keep(sound: track("eng"))
        opens("kitsu:1").keep(subtitles: nil)
        #expect(opens("kitsu:2").now.kept == opens("kitsu:1").now.kept && opens("tt7").now.kept.hidesSubtitles)
        #expect(opens("kitsu:2").now.kept.sound?.language == "en")
        opens("tt7").keep(sound: track("jpn"))
        #expect(opens("kitsu:1").now.kept.sound?.language == "ja" && opens("kitsu:1").now.kept.hidesSubtitles, "the last choice counts")
        #expect(TrackWishes(title: "kitsu:9", store: store).now.kept == KeptTracks())
    }

    @Test func oneThingCanBeForgotten() throws {
        let name = "KeptTracksTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { UserDefaults().removePersistentDomain(forName: name) }
        let wishes = TrackWishes(title: "tt1", store: store)
        wishes.keep(sound: track("jpn"))
        wishes.keep(picture: PictureLook(preset: .cinema, reducesNoise: true))
        wishes.forget { $0.sound = nil }
        #expect(wishes.now.kept == KeptTracks(picture: PictureLook(preset: .cinema, reducesNoise: true)))
        #expect(KeptPanel.words(PictureLook(preset: .cinema, reducesNoise: true)) == "Cinema, Less noise")
        #expect(KeptPanel.words(PictureLook(lift: .natural)) == "In HDR, natural" && KeptPanel.words(PictureLook(lift: .off)) == "Not in HDR")
        #expect(KeptPanel.words(track("jpn")) == TrackName.text(title: "", language: "ja", codec: "", number: 1))
    }

    @Test func choicesStayWithTheirTitle() throws {
        let name = "KeptTracksTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        store.set("fr", forKey: PlaybackSettings.Key.sound)
        store.set("never", forKey: PlaybackSettings.Key.showsSubtitles)
        let wishes = TrackWishes(title: "tt1", store: store)
        var calls = 0
        wishes.onKeep = { calls += 1 }
        #expect(wishes.now.sound == "fr")
        #expect(wishes.now.shows == .never)
        wishes.keep(sound: track("jpn"))
        wishes.keep(subtitles: track("eng", "SDH"))
        #expect(calls == 2)
        #expect(TrackWishes(title: "tt1", store: store).now.kept == KeptTracks(sound: track("jpn"), subtitles: track("eng", "SDH")))
        #expect(TrackWishes(title: "tt2", store: store).now.kept == KeptTracks())
        wishes.keep(subtitles: nil)
        #expect(wishes.now.kept.hidesSubtitles)
        TrackWishes(store: store).keep(sound: track("eng"))        // a link has no title to keep it for
        #expect(wishes.now.kept.sound?.language == "ja")
        wishes.learn(isAnime: nil, isDrawn: true)
        wishes.learn(isAnime: true, isDrawn: nil)
        #expect(wishes.now.isAnime == true && wishes.now.isDrawn == true)
    }

    @Test func theOldestMakeRoom() throws {
        let name = "KeptTracksTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        for number in 0...300 { KeptTracks.keep(KeptTracks(sound: track("eng")), for: "\(number)", in: store) }
        #expect(KeptTracks.of("0", in: store) == KeptTracks())
        #expect(KeptTracks.of("1", in: store).sound?.language == "en")
        #expect(KeptTracks.of("300", in: store).sound?.language == "en")
    }
}

@Suite struct FoundListTests {
    @Test func theyAreGroupedByLanguageAndAddon() {
        func found(_ id: Int, _ language: String, _ addon: String?, _ name: String) -> PlayerTrack {
            PlayerTrack(id: id, name: name, selected: false, label: track(language, addon: addon))
        }
        let list = FoundList([found(1, "eng", nil, "English"), found(2, "fre", "A", "French"), found(3, "eng", "A", "English"), found(4, "eng", "B", "English"),
                              found(5, "eng", "A", "English"), found(6, "eng", "A", "English, SDH"), found(7, "", "B", "Track 7")], mine: "en")
        #expect(list.count == 6)
        #expect(list.languages.map(\.id) == ["en", "fr", ""])
        #expect(list.languages.map(\.count) == [4, 1, 1])
        #expect(list.groups(in: "en").map(\.addon) == ["A", "B"])
        #expect(list.groups(in: "en").first?.lines.map(\.name) == ["English, 1", "English, 2", "English, SDH"])
        #expect(list.groups(in: "en").first?.lines.map(\.id) == [.track(3), .track(5), .track(6)])
        #expect(list.groups(in: nil).flatMap(\.lines).count == 6)
    }
}

@Suite(.serialized) @MainActor struct FoundSubtitlesTests {
    private func playing(_ subtitles: [PlayerTrack], shown: Int = 0) throws -> (PlayerModel, Shows, String) {
        let name = "FoundSubtitlesTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        store.set("en", forKey: PlaybackSettings.Key.subtitles)
        let player = Shows()
        let model = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A"), mpv: { player },
                                wishes: TrackWishes(title: "tt1", store: store))
        model.start()
        player.say(.ready)
        player.tracks = subtitles
        player.tell(shown)
        return (model, player, name)
    }

    /// Shows what it is told to, like a real player.
    private final class Shows: StandIn {
        var tracks: [PlayerTrack] = []
        var shown: Int { tracks.first(where: \.selected)?.id ?? 0 }

        func tell(_ id: Int) {
            for place in tracks.indices { tracks[place].selected = tracks[place].id == id }
            say(.tracks(audio: [PlayerTrack(id: 1, name: "Japanese", selected: true, label: TrackLabel(language: "ja"))], subtitles: tracks))
        }

        override func selectSubtitles(_ id: Int) {
            super.selectSubtitles(id)
            tell(id)
        }

        override func addSubtitles(_ subtitles: [PlayerItem.Subtitle]) {
            for one in subtitles { tracks.append(PlayerTrack(id: tracks.count + 1, name: one.title, selected: false, label: one.label)) }
            tell(shown)
        }
    }

    private let french = PlayerTrack(id: 1, name: "French", selected: false, label: TrackLabel(language: "fr"))
    private let english = PlayerTrack(id: 1, name: "English", selected: false, label: TrackLabel(language: "en"))

    private func found(_ language: String, _ number: Int) -> PlayerItem.Subtitle {
        PlayerItem.Subtitle(url: URL(string: "https://subs.example/\(number)")!, title: "", language: language, addon: "Subs")
    }

    @Test func theFirstThatFitsIsShownIfTheFilmHasNone() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.offer([found("dut", 1)])
        #expect(player.shown == 0)
        model.offer([found("dut", 1), found("eng", 2), found("eng", 3)])
        #expect(player.tracks.count == 4, "each only once")
        #expect(player.shown == 3)
        #expect(model.choices.subtitles == nil, "it isn't the viewer's choice")
        #expect(model.wishes.now.kept == KeptTracks())
    }

    /// Add-ons list files that are gone. Another in the same language does as well.
    @Test func theNextTakesOverIfAFileIsMissing() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.offer([found("eng", 2), found("dut", 3), found("eng", 4)])
        #expect(player.shown == 2)
        player.say(.missedSubtitles(2, second: false))
        #expect(player.shown == 4)
        #expect(model.notice == nil, "PPlay chose the first by itself, so there is nothing to tell")
        #expect(model.choices.subtitles == nil)
        player.say(.missedSubtitles(4, second: false))
        #expect(player.shown == 0)
        #expect(model.notice != nil)
    }

    @Test func aMissingFileOfTheViewersChoiceIsTold() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.offer([found("dut", 2), found("eng", 3), found("dut", 4)])
        model.selectSubtitles(2)
        player.say(.missedSubtitles(2, second: false))
        #expect(player.shown == 4 && model.choices.subtitles == 4)
        #expect(model.notice != nil)
        #expect(model.wishes.now.kept.subtitles?.language == "nl")
    }

    /// A server that is down has none of them.
    @Test func afterThreeMissingFilesItStopsTrying() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.offer((2...9).map { found("eng", $0) })
        for id in 2...4 {
            #expect(player.shown == id)
            player.say(.missedSubtitles(id, second: false))
        }
        #expect(player.shown == 0)
    }

    @Test func aMissingSecondLanguageLeavesTheFirst() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.offer([found("dut", 2)])
        model.selectSubtitles(1)
        model.selectSecondSubtitles(2)
        player.say(.missedSubtitles(2, second: true))
        #expect(player.shown == 1 && player.seconds.last == 0)
        #expect(model.choices.secondSubtitles == 0 && model.notice != nil)
    }

    @Test func whatTheViewerChoseStays() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.selectSubtitles(0)
        model.offer([found("eng", 2)])
        #expect(player.shown == 0)
        #expect(model.wishes.now.kept.hidesSubtitles)
    }

    @Test func theFilmsOwnStay() throws {
        let (model, player, name) = try playing([english], shown: 1)
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.offer([found("eng", 2)])
        #expect(player.shown == 1)
    }

    /// The film's own are there first, and add-ons answer a moment later.
    @Test func thoseOfAnAddonGoOnInTheNextEpisode() throws {
        let (model, player, name) = try playing([english], shown: 1)
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.offer([found("eng", 2), found("dut", 3)])
        #expect(player.shown == 1)
        for (chosen, language) in [(3, "nl"), (2, "en")] {
            model.selectSubtitles(chosen)
            #expect(model.wishes.now.kept.subtitles?.language == language)
            let next = Shows(), store = try #require(UserDefaults(suiteName: name))
            let episode = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/b.mkv")!, title: "B"), mpv: { next }, wishes: TrackWishes(title: "tt1", store: store))
            defer { episode.close() }
            episode.start()
            next.say(.ready)
            next.tracks = [english]
            next.tell(1)
            episode.offer([found("fre", 4)])
            #expect(next.shown == 1, "not what they chose")
            episode.offer([found("eng", 5), found("dut", 6)])
            #expect(next.shown == (language == "nl" ? 4 : 3))
            let shown = next.shown
            episode.offer([PlayerItem.Subtitle(url: URL(string: "https://subs.example/7")!, title: "", language: language, addon: "Others")])
            #expect(next.shown == shown, "no change while they read")
        }
    }

    @Test func skippingBackLeavesSubtitlesOff() throws {
        let (model, player, name) = try playing([english])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        let help = SubtitleHelp(model: model, store: try #require(UserDefaults(suiteName: name)))
        help.skipped(-10)
        #expect(player.shown == 0 && !help.isShort)
    }

    @Test func skippingBackShowsSubtitlesForAWhileIfAskedTo() async throws {
        let (model, player, name) = try playing([english])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        let store = try #require(UserDefaults(suiteName: name))
        store.set(true, forKey: PlaybackSettings.Key.subtitlesAfterSkip)
        let help = SubtitleHelp(model: model, length: .milliseconds(100), store: store)
        help.skipped(10)
        #expect(player.shown == 0)
        help.skipped(-10)
        #expect(player.shown == 1 && help.isShort)
        for _ in 0..<100 where help.isShort { try await Task.sleep(for: .milliseconds(20)) }
        #expect(player.shown == 0 && !help.isShort)
        #expect(model.choices.subtitles == nil)
    }

    @Test func theViewerSetsHowLongTheyStay() throws {
        let (model, player, name) = try playing([english])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        let store = try #require(UserDefaults(suiteName: name))
        #expect(PlaybackSettings.subtitleSeconds(in: store) == 10)
        store.set(7, forKey: PlaybackSettings.Key.subtitleSeconds)
        #expect(PlaybackSettings.subtitleSeconds(in: store) == 10, "it isn't among the choices")
        store.set(true, forKey: PlaybackSettings.Key.subtitlesAfterSkip)
        store.set(30, forKey: PlaybackSettings.Key.subtitleSeconds)
        let help = SubtitleHelp(model: model, store: store)
        defer { help.stop() }
        help.skipped(-10)
        #expect(player.shown == 1 && help.isShort && help.seconds == 30)
    }

    @Test func withoutSoundThereAreSubtitles() throws {
        let (model, player, name) = try playing([english])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        let help = SubtitleHelp(model: model)
        help.soundIs(off: true)
        #expect(player.shown == 1)
        help.skipped(-10)
        #expect(!help.isShort, "they stay anyway")
        help.soundIs(off: false)
        #expect(player.shown == 0)
        help.soundIs(off: true)
        model.selectSubtitles(1)
        help.soundIs(off: false)
        #expect(player.shown == 1, "the viewer chose them in the meantime")
    }
}
