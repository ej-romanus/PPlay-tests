import Foundation

/// What subtitles are made of, which decides what can be changed about them.
enum SubtitleKind {
    case plain
    /// ASS and SSA, with a look of their own.
    case styled
    case pictures

    /// - Parameter codec: as a player says it, or what a file's name ends with.
    static func of(_ codec: String) -> SubtitleKind {
        let codec = codec.lowercased()
        if codec.hasSuffix("ass") || codec.hasSuffix("ssa") { return .styled }
        return ["pgs", "sup", "vobsub", "dvd", "dvb"].contains(where: codec.contains) ? .pictures : .plain
    }

    /// What can't be changed about these.
    func words(_ look: SubtitleLook) -> String? {
        switch self {
        case .plain: nil
        case .styled where look.shapes(.styled): nil
        case .styled: tr("These have a look of their own. Only their size and height can change.")
        case .pictures: tr("These are pictures. Only their size and height can change.")
        }
    }
}

struct PlayerTrack: Identifiable, Equatable {
    /// Its place among the film's sound tracks or subtitles, from 1. After the film's own subtitles come the item's files
    /// and then the added ones, each in their order, also those that can't be read.
    /// Both players count this way, so a choice still fits when the other one takes over.
    var id: Int
    var name: String
    var selected: Bool
    /// The same in words that fit other films too.
    var label = TrackLabel()
    /// Shown below the selected subtitles, as a second language.
    var isSecond = false
    var kind = SubtitleKind.plain
    /// Only of a sound track.
    var sound = TrackSound()
    /// It is chosen, and its file isn't here yet.
    var isLoading = false
}

/// What the viewer has chosen. It goes along to whichever player has the film.
struct PlayerChoices: Equatable {
    var playing = true
    var speed = 1.0
    /// The film's own. On an iPhone or iPad only the M key changes it, because the device has buttons.
    var volume = 1.0
    var fills = false
    /// Nil leaves it to `TrackWishes`. For subtitles, 0 is off.
    var audio: Int?
    var subtitles: Int?
    /// A second language below the first. Nil leaves it to `TrackWishes`, and 0 is off.
    var secondSubtitles: Int?
    var subtitleDelay = 0.0
    /// How much longer than in their file everything takes, for one that was made for another frame rate.
    var subtitleRate = 1.0
    var subtitleLook = SubtitleLook()
    /// How much of the player's view the controls lie over, from below and in hundredths. Subtitles stand above that.
    var covered = 0
    var picture = PictureLook()
    var sound = SoundLook()
    /// At other speeds, voices stay as high as they are.
    var keepsVoices = true
    var addedSubtitles: [PlayerItem.Subtitle] = []
    /// Play even though the server can't prove who it is.
    var trustsServer = false
    /// The sound goes over AirPlay, so the picture may follow.
    var airPlays = false

    var subtitleTiming: SubtitleTiming {
        get { SubtitleTiming(delay: subtitleDelay, rate: subtitleRate) }
        set { (subtitleDelay, subtitleRate) = (newValue.delay, newValue.rate) }
    }
}

/// Picture in Picture.
enum SmallWindow {
    case unavailable, ready, open

    /// On the Mac it is a window of PPlay's own. It shows the picture of either player as it is, with its subtitles, and
    /// is there from the start.
    static var isOurs: Bool {
        #if os(macOS)
        true
        #else
        false
        #endif
    }
}

enum PlayerEvent {
    /// The film is open, and can be moved around in.
    case ready
    case paused(Bool)
    /// True while there is nothing to show yet: the download ran dry, or a seek has not landed.
    case waiting(Bool)
    /// The first picture after opening or seeking.
    case picture
    case time(TimeInterval, duration: TimeInterval, buffered: TimeInterval)
    case tracks(audio: [PlayerTrack], subtitles: [PlayerTrack])
    /// The subtitles with this number can't be fetched or read. The player shows nothing in their place.
    case missedSubtitles(Int, second: Bool)
    /// In order. Not every film has some, and they can come a while after `ready`.
    case chapters([Chapter])
    case smallWindow(SmallWindow)
    /// How wide the picture is for its height.
    case shape(Double)
    /// Whether the picture is on a television instead.
    case television(Bool)
    /// What became of the picture options.
    case pictureState(PictureState)
    /// Something to know that the player did by itself.
    case notice(String)
    /// What the viewer can do if they see or hear nothing there.
    case televisionWays(TelevisionWays)
    /// A television was chosen, but it can't reach the film from here.
    case staysHere
    /// The film was on its way to one, or there already, and comes back to this device.
    case leavesTelevision(TelevisionProblem)
    /// This device has no hardware for the film's format, so it gets warm and the battery lasts less long.
    case decodesSlowly
    case info([PlaybackInfo.Row])
    case ended
    case failed(String, unknownServer: Bool = false)
    /// This player can't show the film. The other one might.
    case handsOver
    /// It has shown the film before, and had to open it again. Now the link says nothing any more.
    case lostTouch
    /// The film's server has gone quiet, or is too slow. A new link may lead to another one, see `renew`.
    case wantsLink
}

protocol PlayerBackendDelegate: AnyObject {
    func backend(_ backend: PlayerBackend, _ event: PlayerEvent)
}

/// One of the two players. Called, and reports back, on the main thread only.
protocol PlayerBackend: AnyObject {
    var delegate: PlayerBackendDelegate? { get set }
    /// Where the picture is. It fits what is in it by itself.
    var view: PlatformView { get }

    /// While true, a film opens without showing or playing any of it, for when it isn't sure yet that this
    /// player gets it. Setting it to false goes on from there.
    var waits: Bool { get set }
    /// Says what to start with, for tracks that the viewer hasn't chosen.
    var wishes: TrackWishes? { get set }
    /// The film's tracks are known, so its link has answered this player.
    var knowsTracks: Bool { get }
    /// Also opens the same film again, or another one.
    func open(_ item: PlayerItem, at start: TimeInterval, with choices: PlayerChoices)
    func close()
    /// Whether it asks a silent server again by itself, so that opening the film anew would only throw away what is on its way.
    var asksAgain: Bool { get }
    /// The same film at an address of now. What plays goes on with it.
    func renew(_ item: PlayerItem)

    func play()
    func pause()
    /// Not exact means the nearest place that shows up soonest.
    func seek(to place: TimeInterval, exact: Bool)
    /// A few seconds on or back. A little too far matters less than for a place that somebody picked.
    func skip(to place: TimeInterval)
    /// Writes the film's picture to a file, as it is on screen but in the film's own size. Says whether it is there.
    func takePicture(to file: URL, _ done: @escaping (Bool) -> Void)
    /// One picture on, or back with -1. Only while it is paused.
    func step(_ way: Int)
    func setSpeed(_ speed: Double)
    /// Whether voices stay as high as they are at other speeds.
    func setKeepsVoices(_ on: Bool)
    func setVolume(_ volume: Double)
    /// How much of that is left, from 0 to 1. Only until another film opens.
    func fade(to part: Double)
    func setFills(_ fills: Bool)
    func selectAudio(_ id: Int)
    func selectSubtitles(_ id: Int)
    /// Puts them at the end of the list, without choosing one.
    func addSubtitles(_ subtitles: [PlayerItem.Subtitle])
    func setSubtitleTiming(_ timing: SubtitleTiming)
    /// Where lines of the shown file were put one by one, instead of by its timing. Another timing ends that.
    func setSubtitlePlaces(_ places: SubtitlePlaces)
    /// Whether it can tell when the lines of one of the film's own subtitles begin.
    func canLearnLines(of id: Int) -> Bool
    /// It knows them before they are said, and without disturbing the film.
    var knowsLinesAhead: Bool { get }
    /// Answers once with what it knows so far, in any order. Ask again for more.
    func learnLines(of id: Int, _ tell: @escaping ([Double]) -> Void)
    /// Nobody asks any more.
    func stopLearningLines()
    /// Whether it can listen to the film's sound on its way.
    var canHear: Bool { get }
    /// Answers once with how loud voices were so far, as `Speech` takes it. It listens from the first time it is asked, and only
    /// goes on while it is asked every few seconds.
    func learnSound(_ tell: @escaping (Heard) -> Void)
    /// Nobody asks any more. What was heard stays known.
    func stopLearningSound()
    func setSubtitleLook(_ look: SubtitleLook)
    /// Subtitles go above what the controls take of the view, in hundredths from below.
    func setCovered(_ part: Int)
    /// Below the others, as a second language. 0 for none.
    func selectSecondSubtitles(_ id: Int)
    /// While the viewer moves a line of ours to where they shall stand.
    func hideSubtitles(_ hidden: Bool)
    func setPicture(_ look: PictureLook)
    /// The film without shaders and colours, for as long as someone compares.
    func showOriginal(_ on: Bool)
    /// Whether the film without them can be shown beside the film with them.
    var canSplit: Bool { get }
    /// The film as it was made is left of that part of the view, or nowhere for `nil`.
    func setSplit(_ place: Double?)
    /// How hard the shaders work, where that is known.
    var pictureLoad: PictureLoad? { get }
    /// What it has of the film in memory, for the log.
    var held: String? { get }
    /// Something on the Picture page of Settings is different now.
    func pictureSettingsChanged()
    func setSound(_ look: SoundLook)
    /// Whether it can do that to the sound that plays.
    func canPlay(_ look: SoundLook) -> Bool
    /// What was read of the film before it opened. Only Apple's player has that.
    var film: Film? { get }
    /// Whether PPlay's network for anime is what enlarges the film now.
    var upscalesAnime: Bool { get }
    /// Whether pictures in between are left out for that, because there is no time for both.
    var leavesOutBetweens: Bool { get }
    /// What draws the picture now, for the log. `nil` while nothing does, or where nobody knows.
    var drawn: String? { get }
    /// Only for a small window that isn't ours.
    func setSmallWindow(open: Bool)
    /// Whether it can go on on a television without opening the film again.
    var reachesTelevision: Bool { get }
    /// If it can't, whether opening the film again helps.
    var reopensForTelevision: Bool { get }
    /// The sound goes over AirPlay from now on, or doesn't any more. It only opens the film again for this device, where that has the better picture.
    func setAirPlays(_ on: Bool)
    /// It goes to another television than before, without coming home in between.
    func changedTelevision()
    /// It gives a television the time to come for the film, so nobody else should open it again.
    var opensForTelevision: Bool { get }
    /// Gives it a version that asks less of it, or the full one again.
    func tryTelevision(simpler: Bool)
    /// Headphones or speakers came or went.
    func soundMoved()
    /// Answers once with `info`.
    func requestInfo()
}

extension PPEar {
    var heard: Heard { Heard(levels: Self.numbers(levels), voices: Self.numbers(voices)) }
    private static func numbers(_ data: Data) -> [Float] { data.withUnsafeBytes { Array($0.bindMemory(to: Float.self)) } }
}

extension PlayerBackend {
    func skip(to place: TimeInterval) { seek(to: place, exact: true) }
    var waits: Bool { get { false } set {} }
    var wishes: TrackWishes? { get { nil } set {} }
    var knowsTracks: Bool { false }
    var asksAgain: Bool { false }
    func renew(_ item: PlayerItem) {}
    var reachesTelevision: Bool { false }
    var reopensForTelevision: Bool { false }
    func setAirPlays(_ on: Bool) {}
    func changedTelevision() {}
    var opensForTelevision: Bool { false }
    func tryTelevision(simpler: Bool) {}
    func soundMoved() {}
    func canLearnLines(of id: Int) -> Bool { false }
    var knowsLinesAhead: Bool { false }
    func learnLines(of id: Int, _ tell: @escaping ([Double]) -> Void) { tell([]) }
    func stopLearningLines() {}
    var canHear: Bool { false }
    func learnSound(_ tell: @escaping (Heard) -> Void) { tell(Heard()) }
    func setSubtitlePlaces(_ places: SubtitlePlaces) {}
    func stopLearningSound() {}
    func setKeepsVoices(_ on: Bool) {}
    func takePicture(to file: URL, _ done: @escaping (Bool) -> Void) { done(false) }
    func setSubtitleLook(_ look: SubtitleLook) {}
    func setCovered(_ part: Int) {}
    func selectSecondSubtitles(_ id: Int) {}
    func hideSubtitles(_ hidden: Bool) {}
    func setPicture(_ look: PictureLook) {}
    func showOriginal(_ on: Bool) {}
    var canSplit: Bool { false }
    func setSplit(_ place: Double?) {}
    var pictureLoad: PictureLoad? { nil }
    var held: String? { nil }
    func pictureSettingsChanged() {}
    func setSound(_ look: SoundLook) {}
    func canPlay(_ look: SoundLook) -> Bool { true }
    var film: Film? { nil }
    var upscalesAnime: Bool { false }
    var leavesOutBetweens: Bool { false }
    var drawn: String? { nil }
}
