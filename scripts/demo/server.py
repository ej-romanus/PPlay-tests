#!/usr/bin/env python3
"""A made-up account and its add-ons, for looking at PPlay's screens. README.md beside this file says how to use it.

A debug build of the app that was started with "-demo http://127.0.0.1:7777" sends every request here instead, as
/<host it was for>/<path>. Every title, person and add-on is invented. Only this machine can reach the server.
"""
import argparse
import base64
import json
import random
import re
import threading
import time
import zlib
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlsplit

# Git leaves this folder alone.
KEPT = Path(__file__).resolve().parents[2] / "build" / "demo"
LOGOS = Path(__file__).resolve().parent / "logos"

# The titles with lettering of their own: wide, too dark for its artwork, as high as wide, and one that is never found.
WITH_LOGOS = ["kestrel-station", "the-long-low-tide", "north-of-nothing", "moth-season"]

# The titles. The number in an id is the place in this list.

TITLES = [
    # slug, name, type, minutes, year, genre, rating, line, about, director, cast
    ("kestrel-station", "Kestrel Station", "series", 50, "2026", "Science fiction", "8.7",
     "Nineteen years of calling out. Tonight, an answer.",
     "The last crew of a relay station on a frozen desert moon has sent the same message every night for nineteen years. "
     "Tonight something answers, and it is using their own voices.",
     "Ines Halvorsen", ["Marit Oduya", "Tobias Renn", "Safiya Lind"]),
    ("the-long-low-tide", "The Long Low Tide", "movie", 118, "2025", "Mystery", "7.9",
     "The sea went out and did not come back.",
     "When the sea leaves a harbour town and stays gone, a retired pilot walks out to the ship that has been missing for "
     "thirty years.",
     "Corin Ashdown", ["Hugh Varley", "Nell Ostrander"]),
    ("north-of-nothing", "North of Nothing", "movie", 131, "2024", "Adventure", "8.1",
     "One tent, one lamp, four months of night.",
     "A map-maker sets out alone to finish her father’s last survey, and finds the ice has already been drawn.",
     "Astrid Kvamme", ["Runa Selwyn", "Anders Pell"]),
    ("nine-floors-down", "Nine Floors Down", "movie", 94, "2026", "Thriller", "7.4",
     "The building has eight.",
     "A night caretaker answers a call from a floor that is not on the plans.",
     "Damir Kosta", ["Lena Marsh", "Oke Adeyemi-Hart"]),
    ("moth-season", "Moth Season", "series", 44, "2025", "Horror", "7.8",
     "Leave the light off.",
     "Every seventh summer the village turns out its lamps for a month. This year somebody forgot.",
     "Greta Wyn", ["Elsie Thorne", "Piers Calloway"]),
    ("the-origami-war", "The Origami War", "movie", 102, "2025", "Animation", "8.3",
     "Two armies. One sheet of paper.",
     "A paper crane folded by mistake has to stop two kingdoms from creasing the world flat.",
     "Haru Minamoto-Reyes", ["Aiko Fenn", "Jonas Bright"]),
    ("clockwork-orchard", "Clockwork Orchard", "series", 26, "2023", "Family", "8.0",
     "Everything ripens on the hour.",
     "Pip and her grandfather keep an orchard where the fruit has to be wound every morning.",
     "Bea Lockhart", ["Poppy Arden", "Walter Greaves"]),
    ("motel-andromeda", "Motel Andromeda", "movie", 109, "2026", "Comedy", "7.2",
     "Vacancies for all kinds.",
     "A failing motel gets its first good review, from a guest who parked a spacecraft in bay four.",
     "Rosa Delmar", ["Gus Trinidad", "Winnie Sato"]),
    ("dial-tone", "Dial Tone", "movie", 89, "2024", "Horror", "6.9",
     "It only rings when you are alone.",
     "A forest ranger is sent to remove the last telephone box in the county. It is still connected.",
     "Silas Crewe", ["Mara Whitlock"]),
    ("under-glass", "Under Glass", "movie", 87, "2024", "Documentary", "8.4",
     "A year inside a house made of light.",
     "Four seasons with the people who keep a hundred-and-fifty-year-old glasshouse alive.",
     "Imogen Farrow", ["Clement Oyelaran", "Judith Pike"]),
    ("the-last-warm-day", "The Last Warm Day", "movie", 104, "2025", "Drama", "7.6",
     "The pool closes at six.",
     "Five friends, one long afternoon, and the last day of the town’s swimming pool.",
     "Mateo Quill", ["Dani Prior", "Cass Ibarra", "Theo Lunn"]),
    ("the-glass-regent", "The Glass Regent", "movie", 144, "2023", "Drama", "8.2",
     "She was never meant to move.",
     "A queen in name only learns that the whole court has been playing around her, and starts to play back.",
     "Cecily Marchetti", ["Odile Fairfax", "Rupert Sayle"]),
    ("dust-choir", "Dust Choir", "movie", 126, "2026", "Western", "7.7",
     "The rocks sing before a storm.",
     "A travelling organ builder takes a job in a town that has forgotten why it needs music.",
     "Wade Tolliver", ["Ruth Amador", "Cal Hestridge"]),
    ("half-past-never", "Half Past Never", "movie", 98, "2025", "Romance", "7.1",
     "A date that will not end.",
     "Two strangers agree to one drink. The clock above the bar has other plans.",
     "Yasmin Coe", ["Freya Balint", "Milo Santoro"]),
    ("velocity-sundays", "Velocity Sundays", "series", 44, "2024", "Documentary", "8.5",
     "Six towns, one track, no prize money.",
     "The mechanics, bakers and schoolteachers who race every Sunday because their parents did.",
     "Noor Bakker", ["Hetty Vance", "Bram Ooijer"]),
]

# Real titles mostly have more than one, and "More like this" goes by all of them.
MORE_GENRES = {"the-long-low-tide": ["Drama"], "north-of-nothing": ["Drama"], "dust-choir": ["Drama"], "half-past-never": ["Drama"],
               "dial-tone": ["Mystery"], "nine-floors-down": ["Mystery"]}

# Episodes: the days from today to when each season began, and then a week for each episode.
SEASONS = {
    "kestrel-station": [(-300, [
        ("The Long Way Up", "A new operator arrives with the last supply run, and nobody remembers asking for one."),
        ("Night Shift", "The message goes out at midnight as it always does. This time the receiver is warm."),
        ("Weather from the East", "A dust front closes in, and something in it is walking against the wind."),
        ("Line of Sight", "Somebody has to climb the dish. Somebody already has."),
        ("Airlock", "Three knocks on the outer door, in the old call sign."),
    ]), (0, [
        ("Reply", "The station answers back."),
        ("Static", "The voices know what was said on the day the crew first landed."),
    ])],
    "moth-season": [(-21, [
        ("Lamp Oil", "The shutters go up a week early."),
        ("The Seventh Summer", "The village counts its windows, and gets a different number each time."),
        ("Wings on the Glass", "Something soft keeps landing on the schoolhouse roof."),
        ("Curtains", "One house on the green has its lights on."),
        ("Porch Light", "Nobody will say who lit it."),
    ])],
    "clockwork-orchard": [(-900, [
        ("Winding Day", "Pip gets a key of her own."),
        ("Slow Pears", "The pears are four minutes late."),
        ("A Spring in the Plum Tree", "Grandfather hears a rattle."),
    ]), (-500, [
        ("Rust", "It has rained for a week."),
        ("The Travelling Tinker", "A stranger offers to buy the oldest tree."),
        ("Midnight Cherries", "They only ripen while nobody is looking."),
    ]), (-35, [
        ("New Teeth", "The big wheel needs a new cog."),
        ("The Quiet Hour", "Every clock in the valley stops at once."),
        ("Half a Turn", "Pip winds the wrong way."),
        ("Bees and Bearings", "The hives have started to tick."),
        ("Lost Key", "It was in her pocket this morning."),
        ("The Winter Apple", "One apple is still going, deep in the snow."),
        ("Overwound", "There is such a thing as too much spring."),
    ])],
    "velocity-sundays": [(-33, [
        ("First Gear", "Hetty has a borrowed engine and four days."),
        ("The Baker’s Line", "The fastest way through turn three smells of bread."),
        ("Slipstream", "Two brothers share one car and do not speak."),
        ("Pit Wall", "The timekeeper has not missed a race in forty years."),
        ("Bald Tyres", "The money runs out before the season does."),
        ("Rain Tyres", "It is dry when they line up."),
    ])],
}

# The library, last watched first. Those with a video also stand under Continue watching: how much is seen, and how many
# minutes are left.
LIBRARY = [
    ("kestrel-station", "1:2", 0.39, 29), ("nine-floors-down", None, 0.56, 41), ("the-origami-war", None, 0.88, 12),
    ("velocity-sundays", "1:3", 0.82, 8), "the-long-low-tide", "under-glass", "the-glass-regent", "dial-tone",
    "clockwork-orchard", "dust-choir", "half-past-never", "north-of-nothing", "the-last-warm-day", "motel-andromeda",
    "moth-season",
]

# The rows.

POPULAR = ["the-long-low-tide", "motel-andromeda", "north-of-nothing", "the-glass-regent", "dust-choir", "nine-floors-down"]
LIGHTER = ["the-last-warm-day", "half-past-never", "the-origami-war", "clockwork-orchard", "velocity-sundays",
           "motel-andromeda"]
LATE = ["moth-season", "dial-tone", "nine-floors-down", "under-glass", "kestrel-station", "the-long-low-tide"]
FESTIVALS = ["dust-choir", "under-glass", "half-past-never", "the-origami-war", "the-glass-regent", "nine-floors-down"]
SERIES = [title[0] for title in TITLES if title[2] == "series"]

# The core has the names and addresses of what a guest gets built in, so those can't be changed here.
DETAILS = "v3-cinemeta.strem.io"

# host, name, version, about, resources, rows by type and id
ADDONS = [
    (DETAILS, "Film and series details", "1.2.0", "Fills every page with titles, pictures and episode lists.",
     ["catalog", "meta"], [("movie", "find", "Search"), ("series", "find", "Search"), ("series", "soon", "Calendar")]),
    ("homecloud.example", "Home Cloud", "2.4.0", "Finds the films and series kept on your own storage.", ["stream"], []),
    ("opencatalogue.example", "Open Catalogue", "1.9.3", "Adds rows of films in the public domain, and plays them.",
     ["catalog", "stream"], [("movie", "popular", "Popular films"), ("movie", "lighter", "Something lighter"),
                             ("movie", "late", "Late night")]),
    ("archivedirect.example", "Archive Direct", "0.8.1", "Finds copies in public archives.", ["stream"], []),
    ("opencaptions.example", "Open Captions", "3.0.2", "Finds subtitles in 60 languages.", ["subtitles"], []),
    ("festivalpicks.example", "Festival Picks", "1.0.4", "Adds a row of new festival films each week.",
     ["catalog"], [("movie", "festivals", "New at festivals")]),
]
# Lists that only answer when they are asked for something.
ONLY_FOR = {"find": "search", "soon": "calendarVideosIds"}

# Not added yet. Its address can be typed under Add an add-on.
NIGHT = ("nightowl.example", "Night Owl Films", "1.1.0", "Adds two rows of late-night films, and plays them.",
         ["catalog", "stream"], [("movie", "owls", "After midnight"), ("movie", "dawn", "Until it gets light")])

# Only in the list of add-ons. They answer that they have nothing.
SHOP = [
    ("tidewater.example", "Tidewater Subtitles", "0.4.0", "Subtitles made by volunteers in coastal towns, with notes on the songs.", ["subtitles"], []),
    ("slowtelevision.example", "Slow Television", "2.0.1", "Train rides, knitting and fireplaces that last for hours.", ["catalog", "stream"], []),
    ("shortfilms.example", "Short Films Only", "1.3.0", "A row of films below twenty minutes, changed every Monday.", ["catalog"], []),
    ("mirrorhouse.example", "Mirror House", "0.9.0", "Finds more copies of what your other add-ons find.", ["stream"], []),
]

ROWS = {
    (DETAILS, "movie", "top"): POPULAR, (DETAILS, "series", "top"): SERIES,
    (DETAILS, "movie", "imdbRating"): LIGHTER, (DETAILS, "series", "imdbRating"): SERIES[::-1],
    ("opencatalogue.example", "movie", "popular"): POPULAR,
    ("opencatalogue.example", "movie", "lighter"): LIGHTER,
    ("opencatalogue.example", "movie", "late"): LATE,
    ("festivalpicks.example", "movie", "festivals"): FESTIVALS,
    ("nightowl.example", "movie", "owls"): LATE,
    ("nightowl.example", "movie", "dawn"): POPULAR[::-1],
}

# With --shapes, these rows have what add-ons for channels and videos deliver.
SHAPED = {"lighter": "landscape", "festivals": "square"}

# Public lists on MDBList: name, whose it is, what it says about itself, how many like it, and what is in it.
LISTS = {
    9100: ("Lighthouse Films, Ranked", "saltandlamp", "Every film with a lamp that somebody has to keep burning, the best one first. Films in which the lamp only stands "
           "in the background don’t count, however good they are. The order changes whenever we have seen one of them again, which is most winters, "
           "and nobody has ever agreed with the last three places.", 412, [*POPULAR, *LATE[:4], *LIGHTER[:3]]),
    9101: ("Night Films Worth Losing Sleep Over", "marlow", "For after midnight.", 88, LATE),
    9102: ("Lighthouses in Series", "saltandlamp", None, 31, SERIES),
    9103: ("Quiet Science Fiction", "oduya", "Nobody shoots at anybody.", 207, [*SERIES, *LATE[1:4]]),
}

# As add-ons count, and the app too.
MB, GB = 2 ** 20, 2 ** 30

# Each add-on writes in a way of its own, as real ones do: file, name, description, size, and whether it tells the size apart.
SOURCES = {
    "homecloud.example": [
        ("film.mp4", "Home Cloud\n4K", "{file}\n💾 {size}  📁 Films", "2160p.WEB-DL.DV.HEVC.DDP5.1.Atmos", round(14.2 * GB), True),
        ("film.mkv", "Home Cloud\n1080p", "{file}\n💾 {size}  📁 Films", "1080p.WEB-DL.HEVC.DDP5.1", round(3.1 * GB), True),
    ],
    "opencatalogue.example": [
        ("film.mp4", "[OC] 2160p HDR10", "{title}\nHDR10 | HEVC 10-bit | {size}", "2160p.BluRay.HDR10.HEVC", round(9.8 * GB), False),
        ("film.mkv", "[OC] 1080p AV1", "{title}\nAV1 | Opus 2.0 | {size}", "1080p.WEBRip.AV1.Opus.2.0", round(1.9 * GB), False),
    ],
    "archivedirect.example": [
        ("film.mkv", "Archive Direct FHD", "{file}\nSize: {size}", "1080p.BluRay.x264", round(2.4 * GB), True),
        ("film.mkv", "Archive Direct HD", "{file}\nSize: {size}", "720p.WEB.x264", round(1.1 * GB), True),
        ("film.mp4", "Archive Direct SD", "{file}\nSize: {size}", "480p.DVDRip.x264", 640 * MB, True),
    ],
    "nightowl.example": [
        ("film.mkv", "Night Owl\n1080p", "{file}\n{size}", "1080p.WEB-DL.H.264.AAC", round(2.9 * GB), True),
    ],
}

# One film has them in every size, as well-known films do, so that the best quality and the best compatibility differ.
MANY_SIZES = "nine-floors-down"
SIZES = {
    "homecloud.example": [
        ("film.mkv", "Home Cloud\n4K", "{file}\n💾 {size}  📁 Films", "2160p.UHD.BluRay.REMUX.HDR10.HEVC.TrueHD.7.1.Atmos", 120 * GB, True),
        ("film.mkv", "Home Cloud\n4K", "{file}\n💾 {size}  📁 Films", "2160p.BluRay.DV.HEVC.TrueHD.7.1.Atmos", 47 * GB, True),
        ("film.mp4", "Home Cloud\n4K", "{file}\n💾 {size}  📁 Films", "2160p.WEB-DL.HDR10.HEVC.DDP5.1", 18 * GB, True),
        ("film.mkv", "Home Cloud\n1080p", "{file}\n💾 {size}  📁 Films", "1080p.BluRay.HEVC.DDP5.1", 9 * GB, True),
        ("film.mkv", "Home Cloud\n4K", "{file}\n💾 {size}  📁 Films", "2160p.UHD.BluRay.HDR10+.HEVC.DTS-X.7.1", 38 * GB, True),
        ("film.mkv", "Home Cloud\n1080p", "{file}\n💾 {size}  📁 Films", "1080p.BluRay.REMUX.AVC.DTS-HD.MA.5.1", 31 * GB, True),
        ("film.mkv", "Home Cloud\n1080p", "{file}\n💾 {size}  📁 Films", "1080p.WEBRip.x264.AAC.2.0", 4 * GB, True),
        ("film.mkv", "Home Cloud\n576p", "{file}\n💾 {size}  📁 Films", "576p.DVD.REMUX.MPEG2.FLAC.2.0", 5 * GB, True),
    ],
}

# The film that counts as anime, and what SeaDex thinks of its copies: who made it, whether it is the best, and its file.
ANIME = "the-origami-war"
GONE = "kestrel-station"
# Came out a few days ago.
NEW = ["dial-tone", "half-past-never", "clockwork-orchard"]
COMPARED = [("Foldwork", True, "The.Origami.War.2025.1080p.BluRay.x264.mkv"),
            ("Crease", False, "The.Origami.War.2025.1080p.WEB-DL.HEVC.DDP5.1.mkv")]

SUBTITLES = [("eng", None), ("eng", "For the hard of hearing"), ("jpn", None), ("spa", None), ("fra", None), ("nld", None)]
# On OpenSubtitles: which of those it is, its language, and the copy it was made for.
ONLINE = [(0, "eng", "1080p.BluRay.x264-LANTERN"), (0, "eng", "720p.HDTV.x264-GULL"), (1, "eng", "2160p.WEB-DL.SDH.H265-HARBOUR"), (0, "eng", "1080p.WEBRip.x264-TIDE"),
          (2, "jpn", "1080p.WEB-DL.x264-HARBOUR"), (3, "spa", "1080p.BluRay.x264-LANTERN"), (4, "fra", "1080p.WEBRip.x264-TIDE"), (5, "nld", "720p.WEB-DL.x264-GULL")]
LINES = {
    "eng": ["Kestrel to anyone. Are you there?", "Say again. You are very faint.", "That was my voice.",
            "Nobody has been out there\nfor nineteen years.", "Then who left the light on?"],
    "jpn": ["こちらケストレル。誰かいますか。", "もう一度。声が遠いです。", "今のは私の声だ。",
            "十九年間、誰もあそこには行っていない。", "じゃあ誰が明かりを？"],
    "spa": ["Kestrel a cualquiera. ¿Hay alguien?", "Repita. Le oigo muy lejos.", "Esa era mi voz.",
            "Nadie ha salido ahí fuera\nen diecinueve años.", "¿Y quién dejó la luz encendida?"],
    "fra": ["Ici Kestrel. Il y a quelqu’un ?", "Répétez. Je vous entends à peine.", "C’était ma voix.",
            "Personne n’est sorti là-bas\ndepuis dix-neuf ans.", "Alors qui a laissé la lumière allumée ?"],
    "nld": ["Hier Kestrel. Is daar iemand?", "Herhaal. U bent heel zwak.", "Dat was mijn stem.",
            "Daar is al negentien jaar\nniemand geweest.", "Wie heeft het licht dan aangelaten?"],
}


def title_id(slug):
    return f"tt{9000001 + [title[0] for title in TITLES].index(slug)}"


def chart(kind):
    """The ten that are watched most today, in an order that no add-on has."""
    ten = [title for title in TITLES if title[2] == kind][::-1][:10]
    return {"edges": [{"streamingChartInfo": {"rank": rank},
                       "node": {"content": {"title": title[1], "originalReleaseYear": int(title[4]), "externalIds": {"imdbId": title_id(title[0])}}}}
                      for rank, title in enumerate(ten, 1)]}


def genres_of(title):
    return [title[5], *MORE_GENRES.get(title[0], [])]


BY_ID = {title_id(title[0]): title for title in TITLES}
# With --bare these have no pictures.
BARE = tuple(title[0] for title in TITLES[::2])

# One series is there a second time, the way sites for anime list it: every season by itself, by Kitsu's numbers.
SPLIT = "clockwork-orchard"
FIRST_SEASON = 990001


def season_of(number):
    """The season that such a number stands for, or None."""
    site, _, season = number.partition(":")
    season = int(season) - FIRST_SEASON + 1 if site == "kitsu" and season.isdecimal() else 0
    return season if 1 <= season <= len(SEASONS[SPLIT]) else None


def parsed(number):
    """The title, season and episode of an id. The last two are None for a whole title."""
    parts = number.split(":")
    if parts[0] == "kitsu":
        season = season_of(":".join(parts[:2]))
        return (BY_ID[title_id(SPLIT)] if season else None, season, parts[2] if len(parts) > 2 else None)
    return (BY_ID.get(parts[0]), *[*parts[1:], None, None][:2])


COUNTRIES = {"the-origami-war": "Japan", "dust-choir": "United States", "half-past-never": "South Korea"}


def stamp(moment):
    return moment.strftime("%Y-%m-%dT%H:%M:%S.000Z")


class World:
    """What the account and the add-ons say. Signing in puts everything back as it was."""

    def __init__(self, options):
        self.options = options
        self.server = f"http://127.0.0.1:{options.port}"
        self.lock = threading.Lock()
        self.email = "viewer@example.com"
        self.reset()

    def reset(self):
        self.library = {} if self.options.guest or self.options.empty else {item["_id"]: item for item in self.kept()}
        self.addons = [self.descriptor(addon) for addon in (ADDONS[:1] if self.options.guest else ADDONS)]

    # Titles

    def picture(self, slug, kind):
        tall = "?shape=tall" if kind == "wide" and self.options.tall else ""
        return f"{self.server}/pictures/{slug}-{kind}.jpg{tall}"

    def shaped(self, title, shape):
        """Something wide or square in the place of a poster. Only a title's own lettering is as high as wide here."""
        return f"{self.server}/logos/north-of-nothing.png" if shape == "square" else title["background"]

    def preview(self, slug):
        title = BY_ID[title_id(slug)]
        _, name, kind, minutes, year, genre, rating, line, about, director, cast = title
        number, genres = title_id(slug), genres_of(title)
        links = [{"name": rating, "category": "imdb", "url": f"https://imdb.com/title/{number}"}]
        groups = [("Genres", genres), ("Cast", cast), ("Directors", [director])]
        links += [{"name": one, "category": group, "url": "stremio:///search?search=" + one.replace(" ", "%20")}
                  for group, names in groups for one in names]
        return {
            "id": number, "type": kind, "name": name, "poster": self.picture(slug, "poster"),
            "background": self.picture(slug, "wide"), "description": f"{line} {about}", "releaseInfo": year,
            **({"released": stamp(datetime.now(timezone.utc) - timedelta(days=9))} if slug in NEW else {}),
            "runtime": f"{minutes} min", "imdbRating": rating, "genres": genres, "links": links,
            "trailerStreams": [{"title": name, "ytId": f"demo{number[2:]}"}],
            "behaviorHints": {"defaultVideoId": None if kind == "series" else number, "hasScheduledVideos": kind == "series"},
            **({"logo": f"{self.server}/logos/{slug}.png"} if slug in WITH_LOGOS else {}),
            **({"country": COUNTRIES[slug]} if slug in COUNTRIES else {}),
        }

    def lists(self, path, query):
        """What MDBList says about public lists. Its pages are small here, so that there is a second one."""
        def told(number):
            name, owner, about, likes, slugs = LISTS[number]
            slugs = list(dict.fromkeys(slugs))
            films = sum(BY_ID[title_id(slug)][2] == "movie" for slug in slugs)
            return {"id": number, "user_name": owner, "name": name, "description": about, "mediatype": "", "items": len(slugs), "movies": films,
                    "shows": len(slugs) - films, "likes": likes, "poster": [f"https://images.metahub.space/poster/medium/{title_id(slug)}/img" for slug in slugs[:3]]}

        def rated(slug):
            place = [title[0] for title in TITLES].index(slug)
            return {"imdb": float(BY_ID[title_id(slug)][6]), "letterboxd": 2.6 + place * 7 % 19 / 10, "metacritic": 41 + place * 23 % 57, "tomatoes": 38 + place * 31 % 61,
                    "popcorn": 52 + place * 17 % 45}

        parts = path.strip("/").split("/")
        if parts[1:] in (["top"], ["curated"]):
            return [told(number) for number in list(LISTS)[parts[1] == "curated"::2]]
        if parts[1:] == ["search"]:
            words = query.get("query", [""])[0].lower().split()
            return [told(number) for number in LISTS if all(word in LISTS[number][0].lower() for word in words)]
        number = int(parts[1]) if parts[1].isdecimal() else 9100
        if number not in LISTS:
            return None
        if parts[-1] != "items":
            return told(number)
        slugs, kind = list(dict.fromkeys(LISTS[number][4])), query.get("mediatype", ["movie"])[0]
        slugs = [slug for slug in slugs if (BY_ID[title_id(slug)][2] == "movie") == (kind == "movie")]
        order = query.get("sort", [""])[0]
        source = {"imdbrating": "imdb", "letterrating": "letterboxd", "metacritic": "metacritic", "rtomatoes": "tomatoes", "rtaudience": "popcorn"}.get(order)
        if source:
            slugs.sort(key=lambda slug: -rated(slug)[source])
        elif order:
            place = {"released": 4, "runtime": 3}.get(order, 1)
            slugs.sort(key=lambda slug: str(BY_ID[title_id(slug)][place]), reverse=place != 1)
        begin = int(query.get("cursor", ["0"])[0])
        titles = [{"title": BY_ID[title_id(slug)][1], "imdb_id": title_id(slug), "mediatype": kind, "release_year": int(BY_ID[title_id(slug)][4]),
                   "ratings": [{"source": name, "value": value, "votes": 900} for name, value in rated(slug).items()]} for slug in slugs[begin:begin + 8]]
        more = begin + 8 < len(slugs)
        return {kind + "s": titles, "pagination": {"has_more": more, "next_cursor": str(begin + 8) if more else None}}

    def catalogue(self, path, query):
        """Everything MDBList knows, in the order of a site."""
        kind, wanted = path.strip("/").split("/")[-1], [word.replace("science-fiction", "science fiction") for word in query.get("genre", [])]
        ratings = {title[0]: {"imdb": float(title[6]), "letterboxd": 2.6 + place * 7 % 19 / 10, "metacritic": 41 + place * 23 % 57, "tomatoes": 38 + place * 31 % 61,
                              "popcorn": 52 + place * 17 % 45} for place, title in enumerate(TITLES)}
        found = [title for title in TITLES if (title[2] == "movie") == (kind == "movie") and all(word in title[5].lower() for word in wanted)]
        titles = [{"title": title[1], "imdb_id": title_id(title[0]), "mediatype": kind, "release_year": int(title[4]),
                   "ratings": [{"source": name, "value": value, "votes": 90_000} for name, value in ratings[title[0]].items()]} for title in found]
        return {kind + "s": titles, "pagination": {"has_more": False, "next_cursor": None}}

    def facts(self):
        """What App/Search/Facts.tsv has of the real ones: prizes, lengths and what they took."""
        letters = {"Science fiction": "p", "Mystery": "n", "Adventure": "b", "Thriller": "r", "Horror": "l", "Animation": "c", "Family": "i", "Comedy": "e", "Documentary": "g", "Drama": "h"}
        lines = []
        for place, title in enumerate(TITLES):
            isFilm = title[2] == "movie"
            lines.append("\t".join(str(part) for part in (
                title_id(title[0]), "M" if isFilm else "S", title[1], title[4], title[3] if isFilm else "", "US", letters.get(title[5], ""), "", "",
                place * 5 % 8 if isFilm else 0, 0 if isFilm else place * 3 % 7, 41 + place * 23 % 57, "", 95 + place * 211 % 1900 if isFilm else "", "" if isFilm else 1 + place % 5, 90 - place)))
        return "\n".join(lines).encode()

    def season(self, number):
        """One season as a series of its own."""
        season, name = season_of(number), BY_ID[title_id(SPLIT)][1]
        videos = [{**video, "id": f"{number}:{video['episode']}", "season": 1}
                  for video in self.episodes(SPLIT) if video["season"] == season]
        return {**self.preview(SPLIT), "id": number, "name": name if season == 1 else f"{name}, Season {season}", "videos": videos}

    def episodes(self, slug):
        today = datetime.now(timezone.utc).replace(hour=0, minute=0, second=0, microsecond=0)
        found = []
        for season, (begins, names) in enumerate(SEASONS.get(slug, []), 1):
            for episode, (name, overview) in enumerate(names, 1):
                still = f"ep{episode if season == 1 else 5 - episode}" if slug == "kestrel-station" else "wide"
                found.append({
                    "id": f"{title_id(slug)}:{season}:{episode}", "title": name, "season": season, "episode": episode,
                    "released": stamp(today + timedelta(days=begins + 7 * (episode - 1))), "overview": overview,
                    # Its second season has none where it should be. TVmaze has the first of them.
                    "thumbnail": f"{self.server}/pictures/{'gone' if slug == GONE and season == 2 else f'{slug}-{still}'}.jpg",
                })
        return found

    def listed(self):
        """What TVmaze would say of that series."""
        return [{"name": it["title"], "season": it["season"], "number": it["episode"], "airstamp": it["released"],
                 "image": {"original": f"{self.server}/pictures/{GONE}-ep4.jpg"} if it["season"] == 2 and it["episode"] == 1 else None}
                for it in self.episodes(GONE)]

    def faces(self, question):
        """The people are made up and have no pictures, so a poster stands in for each of them."""
        found = next((title for number, title in BY_ID.items() if number in question), None)
        people = [*found[10], found[9]] if found else []
        return [{"person": {"value": f"http://www.wikidata.org/entity/Q{900 + place}"}, "name": {"value": name},
                 "about": {"value": "made-up actor (born 1984)"},
                 "picture": {"value": f"http://commons.wikimedia.org/wiki/Special:FilePath/{TITLES[place][0]}-poster.jpg"}}
                for place, name in enumerate(people)]

    def works(self):
        """What anyone here played in and directed, newest first and with the best known ones among them."""
        return [{"imdb": {"value": title_id(title[0])}, "type": {"value": title[2]}, "job": {"value": "directed" if place % 6 == 5 else "played"},
                 "called": {"value": title[1]}, "first": {"value": f"{title[4][:4]}-01-01T00:00:00Z"}, "fame": {"value": str(place * 7 % 23)}}
                for place, title in enumerate(TITLES)]

    def together(self, question):
        """The first films, as if they told one story."""
        films = [title for title in TITLES if title[2] == "movie"][:5]
        if not any(title_id(title[0]) in question for title in films):
            return []
        return [{"group": {"value": "http://www.wikidata.org/entity/Q800"}, "imdb": {"value": title_id(title[0])}, "called": {"value": title[1]},
                 "first": {"value": f"{2010 + 3 * place}-01-01T00:00:00Z"}} for place, title in enumerate(films)]

    # The account

    def kept(self):
        now = datetime.now(timezone.utc)
        for place, entry in enumerate(LIBRARY):
            slug, video, seen, left = entry if isinstance(entry, tuple) else (entry, None, 0, 0)
            number = title_id(slug)
            left *= 60_000
            length = round(left / (1 - seen)) if left else 0
            at = length - left
            if left:
                video = f"{number}:{video}" if video else number
            changed = stamp(now - timedelta(hours=1 + 7 * place))
            times, total = 0, at
            if self.options.watched:
                changed = stamp(now - timedelta(days=1 + 11 * place))
                times, total = 1 + place % 3, (90 + (place * 397) % 1300) * 60_000
            yield {
                "_id": number, "name": BY_ID[number][1], "type": BY_ID[number][2], "poster": self.picture(slug, "poster"),
                "posterShape": "poster", "removed": False, "temp": False, "_ctime": stamp(now - timedelta(days=60 + place)),
                "_mtime": stamp(now) if self.options.watched else changed,
                "state": {
                    "lastWatched": changed, "timeWatched": at, "timeOffset": at, "overallTimeWatched": total, "timesWatched": times,
                    "flaggedWatched": 0, "duration": length, "video_id": video, "watched": self.watched(slug, video),
                    "noNotif": False,
                },
                "behaviorHints": {"defaultVideoId": None if BY_ID[number][2] == "series" else number},
            }

    def watched(self, slug, video):
        """Every episode before this one. The core writes them as the last one's id, its place, and a bit for each."""
        ids = [episode["id"] for episode in self.episodes(slug)]
        if video not in ids or ids.index(video) == 0:
            return None
        before = ids.index(video)
        bits = ((1 << before) - 1).to_bytes((len(ids) + 7) // 8, "little")
        return f"{ids[before - 1]}:{before}:{base64.b64encode(zlib.compress(bits)).decode()}"

    def user(self):
        return {
            "_id": "demo", "email": self.email, "lastModified": "2026-01-01T00:00:00Z", "dateRegistered": "2025-01-01T00:00:00Z",
            "premium_expire": None, "gdpr_consent": {"tos": True, "privacy": True, "marketing": False, "from": None},
        }

    def account(self, endpoint, body):
        good = {"success": True}
        with self.lock:
            if endpoint == "register" and body.get("email") == "taken@example.com":
                return {"error": {"message": "Email already registered", "code": 26}}
            if endpoint in ("login", "register"):
                if body.get("password") == "wrong":
                    return {"error": {"message": "Wrong password", "code": 3}}
                self.email = str(body.get("email") or self.email)
            if endpoint in ("login", "register", "loginWithToken"):
                self.reset()
                return {"result": {"authKey": "demo-key", "user": self.user()}}
            if endpoint == "getUser":
                return {"result": self.user()}
            if endpoint == "addonCollectionGet":
                return {"result": {"addons": self.addons, "lastModified": "2026-01-01T00:00:00Z"}}
            if endpoint == "addonCollectionSet":
                self.addons = body.get("addons", self.addons)
            elif endpoint == "datastoreMeta":
                return {"result": [[number, milliseconds(item["_mtime"])] for number, item in self.library.items()]}
            elif endpoint == "datastoreGet":
                wanted = self.library if body.get("all") else body.get("ids", [])
                return {"result": [self.library[number] for number in wanted if number in self.library]}
            elif endpoint == "datastorePut":
                self.library.update({item["_id"]: item for item in body.get("changes", [])})
            return {"result": good}

    # Add-ons

    def manifest(self, addon):
        host, name, version, about, resources, rows = addon
        return {
            "id": "demo." + host.split(".")[0], "version": version, "name": name, "description": about,
            "types": ["movie", "series"], "resources": resources, "idPrefixes": ["tt", "kitsu:"],
            "catalogs": [{"type": kind, "id": row, "name": label, "extra": self.extra(row)} for kind, row, label in rows],
            "addonCatalogs": [{"type": "all", "id": "official"}, {"type": "all", "id": "community"}] if host == DETAILS else [],
        }

    @staticmethod
    def extra(row):
        """A list with only a required one never shows as a row."""
        if row in ONLY_FOR:
            return [{"name": ONLY_FOR[row], "isRequired": True}]
        return [{"name": "genre", "options": sorted({title[5] for title in TITLES})}, {"name": "skip"}]

    def everything(self, kind, name):
        """All titles as if they were of this kind, in an order of its own for each name. There aren't enough for full rows otherwise."""
        titles = random.Random(name).sample(TITLES, len(TITLES))
        return [{**self.preview(title[0]), "type": kind} for title in titles]

    def narrowed(self, kind, extra):
        """A genre, a search, a next page or the calendar."""
        extra, _, more = extra.partition("&skip=")
        name, _, value = extra.partition("=")
        if more:
            return {"metas": []}
        if name == "calendarVideosIds":
            found = [BY_ID[number] for number in value.split(",") if number in BY_ID]
            return {"metasDetailed": [{**self.preview(title[0]), "videos": self.episodes(title[0])} for title in found]}
        if name == "genre" and self.options.full:
            return {"metas": [{**one, "awards": "Won 1 Oscar and 1 Emmy. 12 wins total", "popularities": {"trakt": 900 - 40 * place}}
                              for place, one in enumerate(self.everything(kind, value))]}
        words = value.lower()
        found = [title for title in TITLES if title[2] == kind and (
            name == "genre" and value in genres_of(title)
            or name == "search" and any(words in one.lower() for one in [title[1], title[5], *title[8:10], *title[10]]))]
        return {"metas": [self.preview(title[0]) for title in found]}

    def descriptor(self, addon):
        built_in = addon[0] == DETAILS
        return {"transportUrl": f"https://{addon[0]}/manifest.json", "flags": {"official": built_in, "protected": built_in},
                "manifest": self.manifest(addon)}

    def ask(self, host, path):
        """An add-on's answer, or None if it has none. The path is its parts, already decoded."""
        if host == "caching.stremio.net":
            # One of a guest's own add-ons, a folder deeper than the others.
            path = path[1:]
        if path == ["manifest.json"]:
            return next((self.manifest(addon) for addon in [*ADDONS, NIGHT, *SHOP] if addon[0] == host), None)
        if len(path) not in (3, 4) or not path[-1].endswith(".json"):
            return None
        path = [*path[:-1], path[-1][:-len(".json")]]
        what, kind, number = path[:3]
        if what == "catalog":
            if len(path) == 4:
                return self.narrowed(kind, path[3])
            row = [self.preview(slug) for slug in ROWS.get((host, kind, number), [])]
            if self.options.full and number == "popular":
                row += [one for one in self.everything(kind, number) if one["id"] not in {title["id"] for title in row}]
            if self.options.shapes and number in SHAPED:
                row = [{**one, "posterShape": SHAPED[number], "poster": self.shaped(one, SHAPED[number])} for one in row]
            time.sleep(self.options.late)
            return {"metas": row}
        if what == "addon_catalog" and host == DETAILS:
            return {"addons": [self.descriptor(addon) for addon in (ADDONS[:3] if number == "official" else [*ADDONS[1:], NIGHT, *SHOP])]}
        title = parsed(number)[0]
        if title is None or title[2] != kind:
            return None
        if what == "meta" and host == DETAILS and season_of(number):
            return {"meta": self.season(number)}
        if what == "meta" and host == DETAILS:
            return {"meta": {**self.preview(title[0]), "videos": self.episodes(title[0])}}
        if what == "stream":
            if host == "archivedirect.example":
                time.sleep(self.options.slow)
            return {"streams": [] if self.options.none else self.streams(host, title, number)}
        if what == "subtitles" and host == "opencaptions.example":
            return {"subtitles": [
                {"id": f"{number}-{place}", "lang": language, "url": f"{self.server}/subtitles/{place}-{language}.srt",
                 **({"label": label} if label else {})}
                for place, (language, label) in enumerate(SUBTITLES)]}
        # The others a guest has built in know nothing here.
        return {"streams": []} if what == "stream" else {"subtitles": []} if what == "subtitles" else None

    def online(self, path):
        """OpenSubtitles' own list, which also says what the files are called. The first one an add-on has too."""
        found = re.fullmatch(r"subtitles/(movie|series)/([^/]+)\.json", path)
        title, season, episode = parsed(found[2]) if found else (None, None, None)
        if title is None or title[2] != found[1] or (found[1] == "series") != (episode is not None):
            return None
        name = f"{title[1].replace(' ', '.')}.{f'S{int(season):02}E{int(episode):02}' if episode else title[4]}"
        return {"subtitles": [
            {"id": str(number), "lang": language, "m": "i", "g": "1", "SubEncoding": "UTF-8", "subtitleFileName": f"{name}.{copy}.srt",
             "releaseGroup": copy.split("-")[-1], "url": f"{self.server}/subtitles/{place}-{language}.srt{f'?file={found[2]}-{number}' if number else ''}"}
            for number, (place, language, copy) in enumerate(ONLINE)]}

    def streams(self, host, title, number):
        _, season, episode = parsed(number)
        key = f"&until={int(time.time()) + self.options.expires}" if self.options.expires else ""
        name, which = title[1], f"S{int(season):02}E{int(episode):02}" if episode else title[4]
        sources = SIZES if title[0] == MANY_SIZES else SOURCES
        found = []
        for place, (film, label, text, quality, size, tells_size) in enumerate(sources.get(host, [])):
            file = f"{name.replace(' ', '.')}.{which}.{quality}{Path(film).suffix}"
            hints = {"filename": file, "bingeGroup": f"{host}-{place}"}
            if tells_size:
                hints["videoSize"] = size
            found.append({
                "name": label, "title": text.format(file=file, title=f"{name} {which}", size=told(size)), "behaviorHints": hints,
                "url": f"{self.server}/{film}?of={number}&from={host.split('.')[0]}-{place}{key}",
            })
        return found


def told(size):
    return f"{size / GB:.1f} GB" if size >= GB else f"{size // MB} MB"


def milliseconds(text):
    """Python 3.9 doesn't know the Z, nor nine digits after the dot, which is what the core writes."""
    whole, _, part = text.rstrip("Z").partition(".")
    whole = datetime.strptime(whole, "%Y-%m-%dT%H:%M:%S").replace(tzinfo=timezone.utc)
    return int(whole.timestamp()) * 1000 + int((part + "000")[:3])


def skips(query):
    """Where a recap, an opening and the credits are. The film doesn't show them, but the player offers to skip them."""
    if "season" not in query:
        return {"type": "movie"}
    return {"type": "tv", "recap": [{"start_ms": 5_000, "end_ms": 25_000}], "intro": [{"start_ms": 40_000, "end_ms": 100_000}],
            "credits": [{"start_ms": 108 * 60_000, "end_ms": None}]}


def subtitles(place, language):
    """Two hours of the same few lines."""
    def clock(seconds):
        return f"{seconds // 3600:02}:{seconds // 60 % 60:02}:{seconds % 60:02},000"

    lines = LINES[language]
    if SUBTITLES[place][1]:
        lines = ["[wind against metal]", *lines[:3], "[a door closes, far away]", *lines[3:]]
    cues = (f"{number + 1}\n{clock(number * 5 + 1)} --> {clock(number * 5 + 5)}\n{lines[number % len(lines)]}\n"
            for number in range(2 * 3600 // 5))
    return "\n".join(cues).encode()


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    world = None

    def do_GET(self):
        self.answer()

    def do_HEAD(self):
        self.answer()

    def do_POST(self):
        self.answer()

    def answer(self):
        try:
            body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
            self.route(body)
        except (BrokenPipeError, ConnectionResetError):
            # A player closes a film in the middle all the time.
            self.close_connection = True

    def route(self, body):
        address = urlsplit(self.path)
        first, _, rest = address.path.lstrip("/").partition("/")
        options = self.world.options
        if not rest and first in ("film.mp4", "film.mkv"):
            if int(parse_qs(address.query).get("until", ["99999999999"])[0]) < time.time():
                return self.send(403, "text/plain", b"This link has run out")
            return self.film(first)
        if first == "pictures":
            return self.picture(rest, parse_qs(address.query))
        if first == "logos":
            file = LOGOS / rest
            is_there = re.fullmatch(r"[a-z-]+\.png", rest) and file.is_file()
            return self.send(200, "image/png", file.read_bytes()) if is_there else self.missing()
        if first == "subtitles":
            found = re.fullmatch(r"(\d)-([a-z]{3})\.srt", rest)
            if found and int(found[1]) < len(SUBTITLES) and SUBTITLES[int(found[1])][0] == found[2]:
                return self.send(200, "application/x-subrip; charset=utf-8", subtitles(int(found[1]), found[2]))
            return self.missing()
        if first == "demo.json":
            # How the app signs in by itself. A guest doesn't.
            return self.json({} if options.guest else {"email": "viewer@example.com", "password": "demo"})
        if first == "facts.tsv":
            return self.send(200, "text/tab-separated-values; charset=utf-8", self.world.facts())
        if first == "api.strem.io":
            try:
                sent = json.loads(body or b"{}")
            except ValueError:
                sent = None
            if not isinstance(sent, dict):
                return self.missing()
            return self.json(self.world.account(rest.rpartition("/")[2], sent))
        if first == "link.stremio.com":
            return self.code(rest)
        if first == "likes.stremio.com":
            return self.json({"status": None})
        if first == "apis.justwatch.com":
            return self.json({"data": {"films": chart("movie"), "series": chart("series")}})
        if first == "arm.haglund.dev":
            is_there = parse_qs(address.query).get("id") == [title_id(ANIME)]
            return self.json([{"anilist": 9006, "imdb": title_id(ANIME), "media": "MOVIE"}] if is_there else None)
        if first == "api.tvmaze.com":
            if rest == "lookup/shows" and parse_qs(address.query).get("imdb") == [title_id(GONE)]:
                return self.json({"id": 1})
            return self.json(self.world.listed()) if rest == "shows/1/episodes" else self.missing()
        if first == "kitsu.io":
            season = season_of("kitsu:" + rest.split("/")[3])
            after = str(FIRST_SEASON + season) if season and season < len(SEASONS[SPLIT]) else None
            return self.json({"data": [], "included": [{"id": after, "type": "anime", "attributes": {"subtype": "TV"}}] if after else []})
        if first == "seadex.moe":
            return self.json({"items": [{"alID": 9006, "expand": {"trs": [
                {"infoHash": "<redacted>", "releaseGroup": group, "isBest": is_best, "tags": [], "files": [{"name": name, "length": 1}]}
                for group, is_best, name in COMPARED]}}]})
        if first == "api.mdblist.com" and rest.startswith("lists/"):
            found = self.world.lists(rest, parse_qs(address.query))
            return self.missing() if found is None else self.json(found)
        if first == "api.mdblist.com" and rest.startswith("catalog/"):
            return self.json(self.world.catalogue(rest, parse_qs(address.query)))
        if first == "api.mdblist.com":
            # Metacritic's is left out, so that it comes from the open list below.
            number = re.search(r"tt9(\d+)", rest)
            good = number is None or int(number[1]) % 2 == 1
            return self.json({"ratings": [{"source": "tomatoes", "value": 94 if good else 41, "votes": 90},
                                          {"source": "letterboxd", "value": 4.2 if good else 2.3, "votes": 900}]})
        if first == "images.metahub.space":
            title = BY_ID.get(rest.split("/")[2]) if rest.count("/") > 2 else None
            return self.picture(f"{title[0]}-poster.jpg", {}) if title else self.missing()
        if first == "commons.wikimedia.org":
            return self.picture(rest.rpartition("/")[2], parse_qs(address.query))
        if first == "query.wikidata.org":
            question = unquote(address.query.replace("+", " "))
            for sign, answer in (("P170 wd:", lambda _: self.world.works()), ("P179", self.world.together), ("P161", self.world.faces)):
                if sign in question:
                    return self.json({"results": {"bindings": answer(question) if options.faces else []}})
            # Metacritic's scores. Not every title has one.
            number = re.search(r"tt9(\d+)", unquote(address.query.replace("+", " ")))
            scores = {1: "84/100", 3: "100/100", 5: "38/100", 6: "71/100"}
            score = scores.get(int(number[1])) if number else None
            return self.json({"results": {"bindings": [{"score": {"type": "literal", "value": score}}] if score else []}})
        if first == "opensubtitles-v3.strem.io":
            found = self.world.online(unquote(rest))
            return self.missing() if found is None else self.json(found)
        if first == "api.theintrodb.org":
            return self.json(skips(parse_qs(address.query)))
        found = self.world.ask(first, [unquote(part) for part in rest.split("/")])
        return self.missing() if found is None else self.json(found)

    def code(self, path):
        """The code is approved about ten seconds after it was asked for."""
        world = self.world
        if path.endswith("create"):
            world.code_at = time.monotonic()
            return self.json({"result": {"code": "KSTL", "link": "https://link.example/?code=KSTL", "qrcode": ""}})
        if time.monotonic() - getattr(world, "code_at", time.monotonic()) > 10:
            return self.json({"result": {"authKey": "demo-code-key"}})
        return self.json({"error": {"message": "Not approved yet", "code": 101}})

    def picture(self, name, query):
        if not re.fullmatch(r"[a-z0-9-]+\.jpg", name) or self.world.options.bare and name.startswith(BARE):
            return self.missing()
        if query.get("shape") == ["tall"]:
            name = name.replace("-wide.", "-key.")
        file = self.world.options.pictures / name
        return self.send(200, "image/jpeg", file.read_bytes()) if file.is_file() else self.missing()

    def film(self, name):
        """The one that is asked for, or else the other: players look at what is in a film, not at its name."""
        folder = self.world.options.films
        file = next((folder / one for one in (name, "film.mp4", "film.mkv") if (folder / one).is_file()), None)
        if file is None:
            return self.missing()
        size = file.stat().st_size
        first, last, status = 0, size - 1, 200
        wanted = re.fullmatch(r"bytes=(\d*)-(\d*)", self.headers.get("Range") or "")
        if wanted and (wanted[1] or wanted[2]):
            status = 206
            if wanted[1]:
                first, last = int(wanted[1]), min(int(wanted[2] or last), last)
            else:
                first = max(0, size - int(wanted[2]))
            if first > last:
                self.send_response(416)
                self.send_header("Content-Range", f"bytes */{size}")
                self.send_header("Content-Length", "0")
                return self.end_headers()
        self.send_response(status)
        self.send_header("Content-Type", "video/mp4" if file.suffix == ".mp4" else "video/x-matroska")
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(last - first + 1))
        if status == 206:
            self.send_header("Content-Range", f"bytes {first}-{last}/{size}")
        self.end_headers()
        if self.command == "HEAD":
            return
        with file.open("rb") as film:
            film.seek(first)
            left = last - first + 1
            while left > 0:
                part = film.read(min(left, 256 * 1024))
                if not part:
                    # The file shrank, so what was promised can't be kept.
                    self.close_connection = True
                    return
                self.wfile.write(part)
                left -= len(part)

    def json(self, value):
        self.send(200, "application/json; charset=utf-8", json.dumps(value, ensure_ascii=False).encode())

    def missing(self):
        self.send(404, "text/html; charset=utf-8", b"<html>Not here</html>")

    def send(self, status, kind, body):
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def log_message(self, *_):
        """Silent: somebody may type a real add-on's address, and that can hold a key."""


def main():
    options = argparse.ArgumentParser(description="A made-up account and add-ons for PPlay's screens.")
    options.add_argument("--pictures", type=Path, default=KEPT / "pictures", help="the folder with <title>-poster.jpg and so on")
    options.add_argument("--films", type=Path, default=KEPT / "films", help="the folder with film.mp4, and film.mkv if there is one")
    options.add_argument("--port", type=int, default=7777)
    options.add_argument("--tall", action="store_true", help="upright backgrounds, as the iPhone's mock-ups have them")
    options.add_argument("--full", action="store_true", help="every genre has all titles, films and series alike, so that Home's own rows and its Top 10 have enough")
    options.add_argument("--guest", action="store_true", help="nobody is signed in, and no add-on was added yet")
    options.add_argument("--slow", type=float, default=0, metavar="SECONDS", help="how long Archive Direct takes to find sources")
    options.add_argument("--late", type=float, default=0, metavar="SECONDS", help="how long every add-on takes for a row of Home")
    options.add_argument("--expires", type=int, default=0, metavar="SECONDS", help="links stop working after this long")
    options.add_argument("--none", action="store_true", help="no add-on finds a source")
    options.add_argument("--empty", action="store_true", help="the account's library is empty")
    options.add_argument("--watched", action="store_true", help="everything in the library was watched, over the last half year")
    options.add_argument("--bare", action="store_true", help="every other title has no picture anywhere, so that the app draws one")
    options.add_argument("--shapes", action="store_true", help="one row has wide pictures and one has square ones")
    options.add_argument("--faces", action="store_true", help="the cast has pictures, for which posters stand in, and pages of their own, and some films belong together")
    options = options.parse_args()
    for what, folder, sample in (("pictures", options.pictures, "kestrel-station-poster.jpg"), ("films", options.films, "film.mp4")):
        if not (folder / sample).is_file():
            print(f"There is no {sample} in {folder}, so the app will miss its {what}. README.md says where they come from.")
    Handler.world = World(options)
    ThreadingHTTPServer.daemon_threads = True
    # The app asks for forty things at once when it starts, and more than five would be turned away.
    ThreadingHTTPServer.request_queue_size = 128
    server = ThreadingHTTPServer(("127.0.0.1", options.port), Handler)
    print(f"Ready. Start the app with -demo http://127.0.0.1:{options.port}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        server.server_close()


if __name__ == "__main__":
    main()
