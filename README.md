# PPlay

A native video app for iPhone, iPad and Mac. It brings in the add-ons, library and progress of a Stremio account, and plays their sources, any web or magnet link, or a film that is a file, with mpv or Apple's player. It skips openings, recaps and credits, goes on with the next episode, and starts every film in the viewer's languages. [What comes next](docs/roadmap.md).

- `App/` is the interface, in SwiftUI (iOS 17 or later, and macOS 14 or later on Apple silicon). `App/Core/` is how the screens reach the account, and `App/Home/`, `App/Title/`, `App/Search/`, `App/Library/`, `App/Calendar/`, `App/Downloads/`, `App/Addons/`, `App/Account/` and `App/Settings/` hold the screens, `App/Shell/` what is around them, `App/Letterboxd/` the viewer's profile, ratings and films there, `App/Taste/` what goes with what, for everything that PPlay suggests ([how it is made](scripts/taste/README.md)), `App/Look/` the themes, and `App/Pictures/` the artwork. `App/Player/` is the player: `Skips/` finds what can be left out, `Next/` the next episode, `Tracks/` the sound and subtitles to start with, and subtitles from OpenSubtitles, `Look/` how picture, sound and subtitles are to be, `Preview/` the pictures on the timeline, and `Sleep/` the sleep timer. `App/Platform/` holds what the devices do in different ways, and `App/Mac/` what only the Mac has: its window, menus, pointer and small window.
- `Widgets/` holds the widgets and the buttons for Control Centre, `WidgetShared/` what they and the app both need, and `Config/` the settings and rights that they are built with. The app leaves what they show in the keychain, because an app that is sideloaded has no folder it could share with them, and on the Mac in a folder that they may only read. `scripts/install.py` signs them with the app's own provisioning file, and installs PPlay without them on a device that doesn't take that.
- `Engine/` drives mpv, and `Engine/Apple/` prepares films for Apple's player, which shows Dolby Vision, HDR and Dolby Atmos. Both come from StremioMPV.
- `Libraries/` holds the three libraries that PPlay builds itself: `Torrents`, in Go, which plays magnet links; `Atmos`, in Rust, which decodes the height in Dolby TrueHD; and `Core`, in Rust, which runs Stremio's open-source core. `Libraries/THIRD_PARTY.md` says what is in them and under which licences.
- `Resources/mpv/mpv.conf` holds mpv's default settings, copied to the app's folder in Files on first launch, and on the Mac to `~/Library/Application Support/PPlay/mpv`.
- `Tests/` covers links, torrents, resuming, interruptions, recent links, choosing the player, the account, what counts as watched, skipping, the next episode, languages, the timeline, and what a television is given of a film.

mpv 0.42 and FFmpeg 9.1 come as one library from [streamyfin/MPVKit](https://github.com/streamyfin/MPVKit), an LGPL build that is kept up to date. It has no Mac part, so on the Mac the same versions come from [mpvkit/MPVKit](https://github.com/mpvkit/MPVKit). `Packages/MPV` says exactly which build, and holds its headers and licences. `scripts/mpv.sh check` says when there is a newer one, `scripts/mpv.sh update` moves to it after checking it, and `scripts/mpv.sh restore` brings back a copy of our own if theirs ever disappears.

## Text and languages

PPlay is written in English and shows itself in the language of the device. Write whole sentences: `tr("Because you watched \(title)")`, or plain ones where they are in SwiftUI's `Text("…")` and `Button("…")`. A number that the words depend on is `tr("\(count: n) seasons")`. Never put a sentence together from parts, because other languages have another order. Then run `scripts/words.py`, which adds what is new to `App/Languages/Localizable.xcstrings` and to the widgets’ own list in `Widgets/`, where `tr` isn’t to be had and SwiftUI’s own `Text` does it, and says what still needs a translation. Without one, that sentence stays in English and nothing fails. When git has a conflict in one of these, `scripts/words.py merge` puts both sides together.

## Build

Run `scripts/tools.sh` once. It downloads the Go and Rust that the libraries need, checks them, and puts them with everything else the builds keep in `~/Library/Caches/PPlay-tools`, which can be deleted at any time. Set `PPLAY_TOOLS` for another folder. The first build then takes a few minutes longer, and later ones skip the libraries unless they or the tools changed.

Then open `PPlay.xcodeproj` in Xcode 16 or later, or run `scripts/package.sh` for a file to sideload (`dist/PPlay.ipa`), or `scripts/package-mac.sh` for the Mac app (`dist/PPlay-mac.zip`).

`scripts/test-converter.sh` tests the C++ in `Engine/Apple/`, also on Linux. `scripts/fuzz.sh 600` hands it damaged films for ten minutes; run it after changing how films are read.

`cargo test` in `Libraries/Core` tests the account, add-ons, library and progress against a stand-in for Stremio's service, also on Linux. `NONSENSE=2000 cargo test --test nonsense` there has add-ons and the service answer much more nonsense than usual.

Tests: `xcodebuild test -project PPlay.xcodeproj -scheme PPlay -destination 'platform=iOS Simulator,name=iPhone 17'`, and the same with `-destination 'platform=macOS'`. On the Mac they run without showing a window. `Tests/MacFilmTests.swift` says how to have a real film played and photographed, and `Tests/MacPagesTests.swift` the same for every page.

`scripts/test.sh` runs all of these but the Mac's, in a simulated iPad of its own.

`scripts/test-libraries.sh` runs only what needs no Xcode, also on Linux. `scripts/cloud.sh start ipad mac` runs the app's tests on GitHub's Macs, and `scripts/cloud.sh result` says how they went. `scripts/cloud.sh start threads` has Swift check what several threads use at once, in the folders that `scripts/threads.sh` names. Run it after changing one of those. For that it puts the committed code, without its history, in the public repository PPlay-tests, because those Macs are free only for public code.

`scripts/turn.py <command>` waits until this Mac has room: two copies of PPlay build or test there at the same time, and the others wait. With `--alone`, for what measures speed, nothing runs beside it. `test.sh`, `package.sh` and `package-mac.sh` do that by themselves.

A debug build plays a link at launch with the argument `-open <link>`, which can also be a magnet link. Add `-silent YES` for tests, so that nothing is heard.

## On your own devices, by itself

This Mac can sign PPlay with your own certificate, and keep it up to date on your iPhone and iPad over Wi-Fi. The devices have to be in the provisioning file and paired with the Mac once, with Developer Mode on.

1. `scripts/install.py keep <file.p12> <file.mobileprovision>` puts the certificate in a keychain of its own on this Mac. It asks for the password once.
2. `scripts/update.py on` looks for changes on main every two minutes, runs `scripts/test.sh`, builds them quietly at the same time and installs them. What fails its tests is never installed. While the Mac sleeps or its lid is closed, a new version waits. PPlay is left alone until iOS has had it asleep for five minutes. That is looked at every two minutes, also while the next version is being tested. `scripts/update.py status` says what happened, and `scripts/update.py off` stops it.
3. `scripts/update.py back` puts the version before on your devices and stays with it, and the last three that a device had are kept for that. `scripts/update.py newest` goes on with the newest.

Every version that passed its tests also becomes a release on GitHub, with the app file and the pull requests that went into it. That file isn't signed, and the updater refuses to release one with a provisioning file or the name of the Mac's home folder in it. It uses `gh`, signed in on the Mac.

## On everybody's Mac, by itself

The Mac app looks every four hours on the public page [PPlay-mac](https://github.com/ej-romanus/PPlay-mac) for a newer version, loads it, and puts it in place when it quits or when the viewer chooses "Restart". [Sparkle](https://sparkle-project.org) does the work, from `Packages/Updates`, and `App/Mac/MacUpdates.swift` is what the viewer sees of it. The page holds the app and nothing of the project.

`scripts/update.py` fills that page, every six hours at most and once nothing new came for an hour: it runs `scripts/test-mac.sh`, builds with `scripts/package-mac.sh`, and refuses what doesn't start or has something private in it. `scripts/update.py mac` doesn't wait for the six hours. The versions for iPhone and iPad aren't put there by themselves: `scripts/update.py ipad <number>` does that with one that is kept on this Mac, and PPlay on friends' devices then says that it is there. PPlay draws in step with the screen, so the tests wait until the Mac's screen is on, and keep it on until they are done. What fails because it went off all the same doesn't count. Without Apple's paid certificate, PPlay's own key says whether a version is real. The public half is in `Info.plist`, and the other in `~/Library/Application Support/PPlay signing/updates-key` on this Mac. **Keep that file.** With another key, everybody would have to install PPlay by hand once more. `scripts/update.py copy <file>` makes a second one behind a password that you choose, for a password manager or a memory stick, and `scripts/update.py restore <file>` puts it back on this or another Mac. `scripts/update.py status` says so while there is none.

`scripts/test-mac-update.sh` has a copy of the app replace itself on this Mac, and `scripts/cloud.sh start update` does it on one of GitHub's.

## By hand

`scripts/install.py <file.ipa>` signs and installs one file by hand. `scripts/test-update.py` tests both scripts without a device, on any computer.

## Picture, sound and subtitles

`Resources/mpv/shaders` holds the shaders, unchanged, and `Packages/MPV/licenses/Shaders.txt` their notices. `App/Player/Look/PicturePlan.swift` decides which of them a film gets, from its size, its data rate, the screen and the chip, and `MPVEngine` takes one after the other away again when frames get lost. The viewer's own shaders lie beside them in the app's own folder `mpv/shaders`.

`Engine/Apple/PPSound.mm` works on the sound that both players hand to iOS and macOS. Dolby Atmos and other packed sound can't be changed there, so `SMPVRemux` offers Apple's player a second version of the track, unpacked, once something is on.

A subtitle file finds its own timing: `SubtitleFit` compares it with the film's own subtitles, or `Speech` with what two small networks hear in the film's sound ([how they were made](scripts/speech/README.md)). In a film that goes through the converter, each line then goes to where somebody begins to speak.

## What Apple's player gets

Apple's player opens MP4s and playlists by itself. Everything else is made into pieces that it knows while the film plays, and served to it on the device: `SMPVRemux` does that for MKV, and `FilmSource` has mpv's FFmpeg read all other kinds, such as TS, AVI, DASH and live streams. The picture and the sound stay as they are where Apple has a decoder. Where it has none, as for VP9 or MPEG-2, `Redraw` stores the picture again with the video chip, a few seconds ahead. That takes power and a little quality. So PPlay does it for those who chose Apple's player, and on Automatic for ordinary films of up to 1080p that get shaders, which are drawn over Apple's player. mpv still plays what neither way can open.

`Tests/EveryFormatTests.mm` plays a small film of each kind with Apple's player. `Tests/Films/make.sh` makes those films.

## What is sealed on the device

Links and the addresses of add-ons often have the viewer's own keys in them. On iPhone and iPad they are sealed with a key from the Keychain (`App/Core/CoreKey.swift`): the core does it for the account, the add-ons and the library, and `App/Platform/Seal.swift` for the list of downloads, stopped downloads and the links opened lately. In the list of downloads, what it takes to play a film that is complete is there in the open too, so a lost key or an older version of PPlay costs no film. Answers from add-ons are only kept on the disk if there is nothing of the viewer's in their address. On a Mac nothing is sealed, but only the Mac's own account can read it.

## What the player asks others

Where an opening, a recap or the credits are is read from the film's chapters first. If they don't say it, PPlay asks public lists, which get the title's number, season, episode and length and nothing else: no name, account or link. `App/Player/Skips/SkipLists.swift` has them all, and a part only counts as sure when it is marked in the film or lists agree. Subtitles come from the account's own add-ons.
