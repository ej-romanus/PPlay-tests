import Foundation
import Testing
@testable import PPlay

private func track(_ language: String, _ title: String = "", usual: Bool = false, forced: Bool = false, addon: String? = nil) -> TrackLabel {
    TrackLabel(language: language, title: title, isForced: forced, isUsual: usual, isAdded: addon != nil, addon: addon)
}

@Suite struct SpokenTests {
    @Test(arguments: [("eng", "en"), ("en-GB", "en"), ("English", "en"), ("ger", "de"), ("deu", "de"), ("fre", "fr"), ("dut", "nl"), ("pt-BR", "pt"),
                      ("pob", "pt"), ("jpn", "ja"), ("chi", "zh"), ("zh-Hans", "zh"), ("nob", "no"), ("Spanish (Latin America)", "es"),
                      ("Français", "fr"), ("Português (Brasil)", "pt"), ("中文", "zh"), ("한국어", "ko"), ("Tiếng Việt", "vi"), ("ไทย", "th"), ("Ελληνικά", "el"),
                      ("und", ""), ("", ""), ("xqz", "")])
    func everySpellingIsOneCode(_ written: String, _ code: String) { #expect(Spoken.code(written) == code) }

    @Test func aTitleCanTellTheLanguage() {
        #expect(track("und", "English (SDH)").language == "en")
        #expect(track("", "Full JPN").language == "ja")
        for (title, code) in [("Italiano", "it"), ("Deutsch (Voll)", "de"), ("中文(繁體)", "zh"), ("한국어 자막", "ko"), ("Phụ đề Tiếng Việt", "vi"), ("Bahasa Indonesia", "id")] {
            #expect(track("und", title).language == code, "\(title)")
        }
        #expect(track("pt-BR").variant == "br" && track("zh-Hant").variant == "hant" && track("yue").variant == "yue" && track("yue").language == "zh")
        #expect(track("und", "Português (Brasil)").variant == "br" && track("und", "中文(繁體)").variant == "hant")
        for title in ["Commentary with the cast", "Stereo", "Main", "Forced", "BluRay Remux", "SDH", "5.1 AC3"] { #expect(track("", title).language == "", "\(title)") }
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

    @Test(arguments: [("eng", "Director's Cut 5.1", .dialogue), ("eng", "Director’s Edition", .dialogue), ("eng", "Director and cast", .commentary),
                      ("ger", "Kommentar", .commentary), ("fre", "Commentaire du réalisateur", .commentary), ("eng", "Isolated Score", .commentary),
                      ("eng", "Music and Effects", .commentary), ("eng", "DVS", .described), ("ger", "Hörfilm", .described),
                      ("eng", "Non-forced", .dialogue), ("fre", "Forcés", .signs), ("fre", "Forcé", .signs), ("fre", "Force\u{301}s", .signs), ("fre", "Forces", .signs),
                      ("eng", "Forces", .dialogue), ("spa", "Forzados", .signs), ("ger", "Erzwungen", .signs), ("eng", "Foreign Parts Only", .signs),
                      ("eng", "HI", .deaf), ("hin", "HI", .dialogue), ("eng", "Hi there", .dialogue), ("fre", "Malentendants", .deaf), ("ger", "Hörgeschädigte", .deaf),
                      ("eng", "Closed Captions", .deaf), ("eng", "S&S", .signs), ("eng", "S & S", .signs), ("eng", "Full + S&S", .dialogue)] as [(String, String, TrackLabel.Kind)])
    func titlesAreReadInOtherLanguages(_ language: String, _ title: String, _ kind: TrackLabel.Kind) { #expect(track(language, title).kind == kind) }

    @Test func theFilesOwnMarksCountWhereTheTitleSaysNothing() {
        func kind(_ marked: TrackLabel.Kind, _ title: String = "", forced: Bool = false) -> TrackLabel.Kind {
            TrackLabel(language: "eng", title: title, isForced: forced, marked: marked).kind
        }
        #expect(kind(.commentary) == .commentary && kind(.described) == .described && kind(.deaf) == .deaf && kind(.deaf, "Signs") == .signs)
        #expect(kind(.deaf, forced: true) == .signs && kind(.commentary, forced: true) == .commentary)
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

    @Test func turningSubtitlesOffLeavesTheSoundAlone() {
        let german = [track("ger", usual: true), track("eng")], korean = [track("eng", usual: true), track("kor")]
        var wish = TrackWish(sound: "de", origins: ["en"])
        #expect(wish.sound(among: german) == 1)
        wish.kept.hidesSubtitles = true
        #expect(wish.sound(among: german) == 1)
        wish = TrackWish(sound: "en", origins: ["ko"])
        wish.kept.hidesSubtitles = true
        #expect(wish.sound(among: korean) == 1)
        wish.kept.sound = track("eng")
        #expect(wish.sound(among: korean) == 0, "chosen by hand")
        wish.kept.sound = nil
        wish.shows = .never
        #expect(wish.sound(among: korean) == 0, "they want dubs")
    }

    @Test func stereoDoesNotGoBeforeSurround() {
        func sound(_ channels: Int, _ title: String = "", usual: Bool = false) -> TrackLabel { TrackLabel(language: "eng", title: title, isUsual: usual, channels: channels) }
        #expect(english.sound(among: [sound(2), sound(8)]) == 1)
        #expect(english.sound(among: [sound(2, usual: true), sound(8, usual: true)]) == 1, "a mark that all have says nothing")
        #expect(english.sound(among: [sound(2, usual: true), sound(8)]) == 0)
        #expect(english.sound(among: [sound(6), sound(8)]) == 0)
        #expect(english.sound(among: [sound(8), sound(2, "Commentary")]) == 0)
        #expect(TrackWish().sound(among: [sound(2), sound(6)]) == 1)
    }

    @Test func theViewersKindOfALanguageGoesFirst() {
        func own(_ language: String, _ identifier: String, sound: Bool = false) -> String? { Spoken.ownVariant(of: language, isSound: sound, among: ["en-US", identifier]) }
        #expect(own("pt", "pt-BR") == "br" && own("pt", "pt-PT") == "pt" && own("pt", "pt") == nil && own("en", "pt-BR") == nil)
        #expect(own("es", "es-UY") == "419" && own("es", "es-419") == "419" && own("es", "es-ES") == "es" && own("es", "fr-FR") == nil)
        #expect(own("fr", "fr-CA") == "ca" && own("fr", "fr-BE") == "fr")
        #expect(own("zh", "zh-Hans-CN") == "hans" && own("zh", "zh-TW") == "hant" && own("zh", "zh-Hant") == "hant" && own("zh", "zh-Hans-HK") == "hans")
        #expect(own("zh", "zh-Hans", sound: true) == "cmn" && own("zh", "zh-Hant-HK", sound: true) == "yue")

        func wish(_ language: String, sound: String?, _ subtitles: String?) -> TrackWish { TrackWish(sound: language, subtitles: language, soundVariant: sound, subtitleVariant: subtitles) }
        let portuguese = [track("por", "Portugal", usual: true), track("por", "Brasil")]
        #expect(wish("pt", sound: "br", nil).sound(among: portuguese) == 1 && wish("pt", sound: nil, nil).sound(among: portuguese) == 0)
        #expect(wish("pt", sound: nil, "br").subtitles(among: [track("por", "Portugal"), track("pt-BR")], heard: "en") == 1)
        #expect(wish("zh", sound: nil, "hans").subtitles(among: [track("chi", "Traditional"), track("chi", "Simplified")], heard: "en") == 1)
        #expect(wish("es", sound: "419", nil).sound(among: [track("spa", "Castellano"), track("spa", "Latino")]) == 1)
        #expect(wish("fr", sound: "fr", nil).sound(among: [track("fre", "VFQ", usual: true), track("fre", "VFF")]) == 1)
        #expect(wish("fr", sound: "fr", nil).sound(among: [track("fre", "VFQ", usual: true), track("fre")]) == 1, "it may be theirs")
        #expect(wish("fr", sound: "fr", nil).sound(among: [track("eng"), track("fre", "VFQ")]) == 1, "better than none")
        #expect(wish("pt", sound: nil, "br").subtitles(among: [track("por", "Portugal"), track("pt-BR", addon: "Subs")], heard: "en") == 0, "the film's own fit its timing")
    }

    @Test func whoeverNeedsTheSoundsInWordsGetsThem() throws {
        var wish = english
        let both = [track("eng"), track("eng", "SDH")]
        #expect(wish.subtitles(among: both, heard: "en") == 0)
        wish.wantsSounds = true
        #expect(wish.subtitles(among: both, heard: "en") == 1 && wish.subtitles(among: [track("eng")], heard: "en") == 0)

        let name = "TrackWishTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { UserDefaults().removePersistentDomain(forName: name) }
        #expect(PlaybackSettings.wantsSounds(in: store) == PlaybackSettings.deviceWantsSounds)
        store.set(!PlaybackSettings.deviceWantsSounds, forKey: PlaybackSettings.Key.wantsSounds)
        #expect(PlaybackSettings.wantsSounds(in: store) != PlaybackSettings.deviceWantsSounds, "what they set here wins")
    }

    @Test func aFileCanSayWhatItsOriginalIs() {
        func sound(_ language: String, original: Bool = false) -> TrackLabel { TrackLabel(language: language, title: "", isUsual: language == "eng", isOriginal: original) }
        #expect(english.sound(among: [sound("eng"), sound("ger", original: true)]) == 1)
        #expect(TrackWish(sound: "en", origins: ["de"]).sound(among: [sound("ger"), sound("eng", original: true)]) == 1)
        #expect(TrackWish(sound: "en", origins: ["ko"]).sound(among: [sound("eng", original: true), sound("ger", original: true), sound("kor")]) == 2, "two marks say nothing")
    }

    /// Hardly any series is shot in English where nobody speaks it, but many files start with the dub.
    @Test func aSeriesPlaysInTheLanguageOfItsCountry() {
        let tracks = [track("eng", usual: true), track("ger"), track("fre")]
        func wish(_ origins: [String], isSeries: Bool = true, isDrawn: Bool? = nil) -> TrackWish {
            TrackWish(sound: "en", isDrawn: isDrawn, isSeries: isSeries, origins: origins)
        }
        #expect(wish(["de"]).sound(among: tracks) == 1 && wish(["de"], isSeries: false).sound(among: tracks) == 0)
        #expect(wish(["fr"], isDrawn: true).sound(among: tracks) == 0 && wish(["de", "en"]).sound(among: tracks) == 0)
        #expect(wish(["da"]).sound(among: tracks) == 0, "the original isn't there")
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
        #expect(KeptPanel.words(PictureLook(upscales: false)) == "Cartoon not upscaled")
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

@Suite struct TrackListTests {
    private func listed(_ id: Int, _ language: String, title: String = "", forced: Bool = false, kind: SubtitleKind = .plain, selected: Bool = false) -> PlayerTrack {
        PlayerTrack(id: id, name: TrackName.text(title: title, language: language, codec: "", number: id), selected: selected,
                    label: TrackLabel(language: language, title: title, isForced: forced), kind: kind)
    }

    @Test func tracksOfOneLanguageAreToldApart() {
        let told = ToldTrack.all([listed(1, "eng"), listed(2, "eng", forced: true), listed(3, "eng", title: "SDH"), listed(4, "eng", kind: .pictures),
                                  listed(5, "fre"), listed(6, "ger"), listed(7, "ger")])
        #expect(Set((1...4).compactMap { told[$0]?.words }).count == 4)
        #expect(told[2]?.note == tr("Only signs and other languages") && told[4]?.note == tr("As pictures"))
        #expect(told[3]?.note == "", "its title says so already")
        #expect(told[5]?.note == "" && told[5]?.name.contains("1") == false)
        #expect(told[6]?.name != told[7]?.name)
    }

    @Test func aLongListBeginsWithTheViewersLanguages() {
        let codes = ["ara", "bul", "cze", "dan", "ger", "eng", "fin", "fre", "eng", "spa"]
        let tracks = codes.enumerated().map { listed($0 + 1, $1) }
        let order = TrackOrder.shown(tracks, wanted: ["de", "", "en", "de"])
        #expect(Array(order.prefix(3)) == [5, 6, 9] && Set(order).count == codes.count)
        #expect(TrackOrder.shown(Array(tracks.prefix(5)), wanted: ["de"]) == [1, 2, 3, 4, 5], "a short one stays as it is")
        #expect(TrackOrder.sorted(tracks + [listed(11, "por")], by: order).map(\.id) == order + [11], "what comes later moves nothing")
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
        var audio = [PlayerTrack(id: 1, name: "Japanese", selected: true, label: TrackLabel(language: "ja"))]
        var shown: Int { tracks.first(where: \.selected)?.id ?? 0 }

        func tell(_ id: Int) {
            for place in tracks.indices { tracks[place].selected = tracks[place].id == id }
            say(.tracks(audio: audio, subtitles: tracks))
        }

        override func selectAudio(_ id: Int) {
            for place in audio.indices { audio[place].selected = audio[place].id == id }
            tell(shown)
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

    @Test func aMissingSecondLanguageIsReplacedOnce() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.offer([found("dut", 2), found("dut", 3), found("dut", 4)])
        model.selectSubtitles(1)
        #expect(model.secondFromAddons.map(\.id) == [2], "one line for the language")
        model.selectSecondSubtitles(2)
        player.say(.missedSubtitles(2, second: true))
        #expect(player.seconds.last == 3 && model.choices.secondSubtitles == 3 && model.notice == nil)
        player.say(.missedSubtitles(3, second: true))
        #expect(player.seconds.last == 0 && model.notice != nil)
    }

    private func online(_ language: String, _ number: Int, _ match: SubtitleMatch = .unknown) -> SubtitleSearch.Found {
        SubtitleSearch.Found(subtitle: OnlineSubtitle(url: URL(string: "https://subs.example/\(number)")!, language: language, name: "A.\(number)"), match: match)
    }

    /// Most files were made for another copy, and their lines come at the wrong time.
    @Test func theOneForThisCopyTakesOver() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        #expect(model.seeksSubtitles)
        model.offer([found("eng", 2), found("eng", 3), found("eng", 4)])
        #expect(player.shown == 2)
        model.knows([online("eng", 4, .same), online("eng", 9, .alike), online("eng", 2)])
        #expect(player.shown == 4 && model.choices.subtitles == nil)
        #expect(player.tracks.count == 4, "the file of the add-on is the same one")
    }

    @Test func aLateAnswerChangesNothing() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.offer([found("eng", 2), found("eng", 3)])
        player.say(.time(20, duration: 3600, buffered: 40))
        model.knows([online("eng", 3, .same)])
        #expect(player.shown == 2, "they read already")
    }

    @Test func withoutAddonsTheInternetFillsIn() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.knows([online("eng", 5, .same), online("dut", 6), online("eng", 7), online("eng", 8), online("eng", 9)])
        #expect(player.tracks.count == 4, "the best three")
        #expect(player.shown == 2 && model.file(of: player.tracks[1])?.url.lastPathComponent == "5")
        #expect(model.choices.subtitles == nil && model.wishes.now.kept == KeptTracks())
        player.say(.missedSubtitles(2, second: false))
        #expect(player.shown == 3)
    }

    @Test func whoeverHasTheirsAsksNobody() throws {
        let (model, _, name) = try playing([english], shown: 1)
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        #expect(!model.seeksSubtitles)
        model.selectSubtitles(0)
        #expect(!model.seeksSubtitles)
    }

    /// A Dutch file from the internet in the first episode: the second one has another, and the first has the same again.
    @Test func whatWasPickedFromTheInternetGoesOn() throws {
        let (model, player, name) = try playing([english], shown: 1)
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        model.add(online("dut", 7).subtitle.forPlayer)
        #expect(player.shown == 2)
        #expect(model.wishes.now.kept.subtitles?.address == "https://subs.example/7")
        let store = try #require(UserDefaults(suiteName: name))
        for (files, wanted) in [([online("dut", 21), online("dut", 22, .same)], "22"), ([online("dut", 6, .same), online("dut", 7)], "7")] {
            let next = Shows()
            let episode = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/b.mkv")!, title: "B"), mpv: { next }, wishes: TrackWishes(title: "tt1", store: store))
            defer { episode.close() }
            episode.start()
            next.say(.ready)
            next.tracks = [english]
            next.tell(1)
            #expect(episode.seeksSubtitles)
            episode.knows(files)
            #expect(next.tracks.first(where: \.selected).flatMap { episode.file(of: $0) }?.url.lastPathComponent == wanted)
        }
    }

    @Test func aFilmThatNobodyCanFollowOffersTheDub() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        try #require(UserDefaults(suiteName: name)).set("en", forKey: PlaybackSettings.Key.sound)
        player.audio.append(PlayerTrack(id: 2, name: "English", selected: false, label: TrackLabel(language: "en")))
        player.tell(0)
        player.say(.paused(false))
        player.say(.picture)
        model.tellOfMissingSubtitles {}
        #expect(model.notice != nil && !model.noticeButton.isEmpty)
        model.undo()
        #expect(player.audio[1].selected && model.wishes.now.kept == KeptTracks(), "for this film only")
        model.tellOfMissingSubtitles {}
        #expect(model.notice == nil, "said once")
    }

    @Test func subtitlesThatComeTakeTheNoteAway() throws {
        let (model, player, name) = try playing([french])
        defer { model.close(); UserDefaults().removePersistentDomain(forName: name) }
        player.say(.picture)
        var opened = false
        model.tellOfMissingSubtitles { opened = true }
        #expect(model.notice != nil)
        model.offer([found("eng", 2)])
        #expect(player.shown == 2 && model.notice == nil && !opened)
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
