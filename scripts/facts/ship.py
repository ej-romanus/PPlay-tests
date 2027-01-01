"""Writes the app's own tables out of facts.tsv, people.tsv and names.tsv: App/Search/Facts.tsv, App/People/People.tsv and the fourth column
of App/Search/SearchNames.tsv. Those three only live in the app, so they aren't kept twice."""
from pathlib import Path
from urllib.parse import unquote

here = Path(__file__).parent
app = here.parent.parent / "App"
GENRES = "AVNBCKODFYIHMQRSPTWE"        # as README.md has them, in the order of Facts.genres
YEARS = {11228748: "2020"}            # where Wikidata is plainly wrong


def rows(name):
    return [line.split("\t") for line in (here / name).read_text(encoding="utf-8").splitlines() if line]


def title(number):
    return "tt" + number.rjust(7, "0")


facts, used = [], set()
for number, kind, name, year, minutes, places, genres, makers, cast, oscars, best, emmys, meta, tomatoes, money, seasons, fame in rows("facts.tsv"):
    used.update((makers + " " + cast).split())
    facts.append("\t".join([
        title(number), kind, name, YEARS.get(int(number), year), minutes, ",".join(places[at:at + 2] for at in range(0, len(places), 2)),
        "".join(chr(97 + GENRES.index(each)) for each in genres), ",".join(makers.split()), ",".join(cast.split()),
        oscars + ("*" if best else ""), emmys, meta, tomatoes, money, seasons, fame]))
(app / "Search/Facts.tsv").write_text("\n".join(facts) + "\n", encoding="utf-8")

people = [(number, name, unquote(picture), words) for number, name, picture, words, _ in rows("people.tsv") if number in used]
(app / "People/People.tsv").write_text("\n".join("\t".join(("Q" + each[0],) + each[1:]) for each in people) + "\n", encoding="utf-8")

file = app / "Search/SearchNames.tsv"
known = [line.split("\t")[:3] for line in file.read_text(encoding="utf-8").splitlines() if line]
known = {each[0]: each + [""] * (3 - len(each)) for each in known if any(each[1:])}
for number, names in rows("names.tsv"):
    known.setdefault(title(number), [title(number), "", ""]).append(names)
file.write_text("\n".join("\t".join(each).rstrip("\t") for each in known.values()) + "\n", encoding="utf-8")
print(len(facts), "titles,", len(people), "people,", len(known), "names")
