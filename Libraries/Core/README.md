# Core

Runs [stremio-core](https://github.com/Stremio/stremio-core), Stremio's open-source core, for PPlay: the account, add-ons, library, catalogues, sources and progress. It is MIT licensed, and `LICENSES.txt` holds its notice and those of everything it uses.

The app reaches it through seven C functions in `include/pplay_core.h`. `App/Core` wraps them, and nothing else in the app should call them.

- **Commands** go in: `src/command.rs`, mirrored by `App/Core/CoreCommand.swift`. They name things by the ids the views gave out.
- **Views** come out: `src/view.rs`, mirrored by `App/Core/CoreViews.swift`. Each is one part of a screen, so a change redraws only that part.
- **Notices** say what failed in the background: `src/notice.rs`.
- Requests go through the app's own network code, and `src/storage.rs` keeps one file per key. On iPhone and iPad those are sealed with a key from the Keychain (`App/Core/CoreKey.swift`), and a version from before that takes them for damaged: it asks to sign in again.

## Adding something for a screen

1. Look for the model in stremio-core's `src/models`. Downloads, for example, are in `Downloads`. If there is none, write one in `src/model.rs`, as `About` is. The core's list of actions can't grow, so such a model borrows one of them, and only its own field is told.
2. Add it as a field in `src/model.rs`. Every field costs a little time on every message, so leave out what no screen shows yet.
3. Add a `View` at the end of the list in `src/view.rs`, say in `View::showing` which field it shows, and write a small struct with only what the screen needs. If the view shows something from `ctx` as well, name it there too.
4. Add the commands, and a test in `tests/core.rs`.
5. Add the same to `App/Core`: the view's number, its struct and the command.

## Things to know

- Trakt is connected to the account, not to PPlay, and the account service hears what plays from `src/trakt.rs`. That is the only thing PPlay tells it about playback, and only for accounts with Trakt.

- stremio-core knows its surroundings only as a type, so there is one core per process.
- It thinks a server runs at `127.0.0.1:11470` and makes up addresses there for torrents and archives. Nothing listens there. PPlay reads the source itself in `playback`, plays links directly with their headers, and hands torrents to its own engine.
- A download needs a source's address without playing it, and has to play after the source is gone from the screen. `resolve` gives the address together with the core's own words for the source, and `playSaved` takes those back. The place is then kept as for any film, also offline, for titles that are in the library.
- `Action::Unload` without a field unloads every model. Always name the field.
- Progress reaches the account when the player pauses, skips or closes, and every three minutes in between. Only `played` counts as time watched, so skips have to be reported as `skipped`.
- A film counts as finished once it is closed in its last tenth, and only then does the core move on to the next episode. `App/Core/Watching.swift` closes it at the end for that reason, and opens it again if it plays on.
- Without a connection, progress and changed add-ons stay on the device. `refresh` sends them, and tries the rows that failed again. Until changed add-ons are sent, the account's own don't replace them.
- Its remote configuration, analytics and seek logs stay off.

## Tests

`cargo test` runs everything on a Mac or on Linux, against a stand-in for the account in `tests/fake`. Run `./licenses.sh` after changing what is in `Cargo.lock`.

## Moving to a newer stremio-core

Change `rev` in `Cargo.toml`, run `cargo update -p stremio-core`, then the tests and `./licenses.sh`. A newer core can raise its storage version, and an older PPlay then refuses to open what the newer one saved.
