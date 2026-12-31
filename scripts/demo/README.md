# The demo

A made-up account with made-up add-ons on this Mac, so that every screen can be looked at with the titles of the mock-ups. No real account, no internet, and nobody else's artwork. Only this Mac can reach the server.

## Start it

Run these in the repository's folder.

1. Make a film, once. It is silent, with a moving gradient, the time on it and five chapters. Without a number it lasts a minute, but one title of the demo carries on 88 minutes in, so 110 is better. After the first minute it has one picture a second, which keeps it small.

   ```
   swift scripts/demo/make-film.swift build/demo/films/film.mp4 110
   ```

2. Start the server. `<pictures>` is the folder with the mock-ups' artwork, `kestrel-station-poster.jpg` and so on.

   ```
   python3 scripts/demo/server.py --pictures <pictures>
   ```

   Without `--pictures` and `--films` it looks in `build/demo/pictures` and `build/demo/films`, which git leaves alone. It runs without pictures or a film too.

3. Start a debug build of the app with the argument `-demo http://127.0.0.1:7777`, in Xcode's scheme or with `xcrun simctl launch`. It signs in by itself.

| Argument of the app | |
| --- | --- |
| `-demo <address>` | Everything the core asks for goes to the demo server. The app keeps what it learns in `PPlay Debug/Demo` on a Mac or `PPlay/Demo` elsewhere, apart from the real account |
| `-demoReset YES` | Empties that folder first |
| `-Theme <name>` | `cinema`, `blackout`, `daylight`, `drivein` or `ticket` |
| `-silent YES` | Nothing is heard |
| `-letterboxd <address>` | A made-up Letterboxd profile, with the picture at that address, or with a letter for `none` |

| Option of the server | |
| --- | --- |
| `--guest` | Nobody is signed in and no add-on was added, as at the first launch |
| `--empty` | The library is empty |
| `--none` | No add-on finds a source |
| `--slow <seconds>` | Archive Direct takes this long to find sources |
| `--late <seconds>` | Every add-on takes this long for a row of Home, so that one sees what is there before |
| `--expires <seconds>` | Links stop working after this long, and the add-on gives a new one when it is asked again |
| `--full` | Every genre has all titles, so that the rows that Home makes by itself have enough |
| `--shapes` | "Something lighter" has wide pictures and "New at festivals" square ones, as add-ons for channels and videos do |
| `--tall` | Upright backgrounds, as the iPhone's mock-ups have them. Leave it out for an iPad or a Mac |
| `--bare` | Every other title has no picture anywhere, so that the app draws one |
| `--films <folder>` | Holds `film.mp4`, and `film.mkv` if you want mpv to get a real MKV. With one of them, it stands in for the other |
| `--port <number>` | Another one than 7777 |

After another option, start the app once with `-demoReset YES`.

## What is in it

- **Signing in** works with any email and any password except `wrong`, and with a code, which counts as approved after ten seconds. Signing in puts the library and the add-ons back as they were.
- **Kestrel Station** is `tt9000001`, a series with two seasons. The other 14 titles follow it in the order of `TITLES` in `server.py`. Nine Floors Down, a film, is `tt9000004`.
- **Missing pictures**: the second season of Kestrel Station has none at the add-on's addresses. The first comes from TVmaze, made up here too, and the background stands in for the second.
- **Lettering of their own** have Kestrel Station (wide), The Long Low Tide (too dark, so the app makes it white) and North of Nothing (as high as wide). Moth Season says it has some, but it is never found. `logos` holds them, drawn with the app's own open fonts.
- **The Origami War**, `tt9000006`, counts as anime. SeaDex, which is made up here too, calls Archive Direct's 1080p copy the best and lists Home Cloud's.
- **Clockwork Orchard** is there a second time, the way sites for anime list it: its seasons are the series `kitsu:990001` to `kitsu:990003`, with the episodes `kitsu:990001:1` and so on.
- **Public lists** come from MDBList, made up here too. Search for "lighthouse", or start the app with `-show list/9100`.
- **To add an add-on**, type `nightowl.example/manifest.json`, or choose it under Find add-ons. Any other address, such as `kestrel.example/about`, is not an add-on.
- **A guest's add-ons** are written into the core, so they have their real names there. The server answers for them.
- **To skip** there are a recap from 5 to 25 seconds, an opening from 40 to 100 seconds and credits after 108 minutes, in every episode.
- **Dates** count from today. The first episode of Kestrel Station's second season comes out today, and the next one in a week.

## Pictures of every page

```
xcrun simctl list devices booted
scripts/demo/shots.sh <simulator id> <folder>
```

This opens each page in each theme with `-show <page>`, and saves `<folder>/<theme>-<page>.png`. For one theme or one page, use `-t daylight` or `-p title/series/tt9000001`. `-l` is for very large text and `-w 8` waits longer. `-a "-turn landscape"` lays the device on its side, and `-a "-panel tracks"` or `-a "-pause YES"` shows more of the player.

For the first launch, start the server with `--guest` and run `shots.sh -p home`.
