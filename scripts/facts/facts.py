"""Makes facts.tsv, and what people.py needs: who is in which title. README.md says what the columns are."""
from details import *
from wikidata import write

GENRE = {letter: re.compile(words) for letter, words in {
    "A": "action(?!/)|superhero|martial arts|kung fu|ninja|samurai|vigilante|girls with guns|buddy cop|swashbuckler|sword-and|tokusatsu",
    "V": "adventure|treasure hunt|swashbuckler|pirate|sword and sorcery|isekai",
    "N": "animat|anime|cartoon", "B": "biograph", "C": "comed|sitcom|parody|satir|slapstick|mockumentary",
    "K": "crime|heist|gangster|noir|police|hood film|detective|buddy cop|giallo", "O": "(?<!pseudo-)documentary(?! drama)|rockumentary",
    "D": "drama(?!tur)|tragedy|telenovela|soap opera|coming-of-age|trial film|sageuk", "F": "family (film|telev)|children|fairy tale",
    "Y": "fantasy|fairy tale|magical girl|sword and sorcery|supernatural|vampire|werewolf|magic realis",
    "I": "(?<!alternate )histor|period drama|medieval|sword-and-sandal|sageuk", "H": "horror|slasher|zombie|splatter|satanic|giallo",
    "M": "music|rockumentary|concert|dance film", "Q": "mystery|detective|whodunit|giallo", "R": "roman(ce|tic)",
    "S": "science fiction|cyberpunk|dystopian|apocalyptic|space opera|time-travel|alien|mecha|kaiju|biopunk|steampunk",
    "P": "sport|boxing|football|basketball|baseball|wrestling", "T": "thriller|suspense|spy|espionage", "W": r"\bwar\b", "E": "western"}.items()}
MINUTES = {"Q7727": 1, "Q25235": 60, "Q11574": 1 / 60}
FORMER = {"Q713750": "DE", "Q15180": "SU", "Q16957": "DD", "Q33946": "CS", "Q36704": "YU", "Q83286": "YU", "Q8646": "HK", "Q865": "TW"}


def genres(item):
    words = " | ".join(GENRES[item]).lower()
    return "".join(letter for letter, form in GENRE.items() if form.search(words))


def year(item):
    """The first one. One date long before several others is a mistake."""
    if kind(item) == "S" and STARTS[item]:
        return min(int(date[:4]) for date in STARTS[item] if date[:4].isdigit())
    years = sorted(int(date[:4]) for date, exact, _ in DATES[item] if date[:4].isdigit() and int(exact) >= 9)
    if len(years) > 2 and years[1] - years[0] > 2 and years.count(years[1]) > 1:
        return years[1]
    return years[0] if years else ""


def minutes(item):
    """The shortest of several, as those of directors are longer, unless a lot was cut out of it."""
    found = [round(float(many) * MINUTES[unit]) for many, unit, _ in LENGTHS[item] if unit in MINUTES]
    found = [many for many in found if 1 <= many <= 900]
    return min(many for many in found if many >= 0.7 * max(found)) if found and kind(item) == "M" else ""


def countries(item):
    codes = {code or FORMER.get(country, "") for country, code in COUNTRIES[item]} - {""}
    return "".join(sorted(codes, key=lambda code: -COMMON[code])[:3])


def millions(item):
    most = max((float(value) for value in MONEY[item]), default=0) / 1e6
    return "" if not 0.05 <= most < 4000 else round(most) if most >= 10 else round(most, 1)


def won(item, form):
    """An Oscar once for each kind of it, and an Emmy once for each year too."""
    return {(SAME.sub(lambda same: same[1], name), date[:4]) for _, name, date in PRIZES[item] if re.match(form, name)}


# Some kinds of Oscar had several names, and a film can be listed with two of them for the same one.
SAME = re.compile("Best .*(Score|Effects|Art Direction|Costume Design|Cinematography)(, .*)?$")
COMMON = Counter(code or FORMER.get(country, "") for item in chosen for country, code in COUNTRIES[item])
MAKERS = {item: [one for one in (DIRECTORS if kind(item) == "M" else CREATORS)[item] if one.startswith("Q")] for item in chosen}
SEEN = Counter(one for item in chosen for one in {*CAST[item], *MAKERS[item]})
LEADS = {one for makers in MAKERS.values() for one in makers}
people = sorted(one for one, times in SEEN.items() if one.startswith("Q") and (times > 1 or one in LEADS))
# Who is worth finding: (titles here, Wikipedias) for those who make films and for those who are in them.
MAKER, ACTOR = [(2, 6), (1, 18)], [(3, 22)]
FAME = {one: int(count) for one, count in ask("fame", f"SELECT ?one (COUNT(?page) AS ?count) WHERE {{ {these('one', people)} {PAGES.format('one')} }} GROUP BY ?one")}


def best(ones, many, enough):
    ones = [one for one in ones if any(SEEN[one] >= titles and FAME.get(one, 0) >= wikis for titles, wikis in enough)]
    return sorted(ones, key=lambda one: (-FAME[one], one))[:many]


ROWS, USED = [], Counter()
for item in chosen:
    makers, cast = best(MAKERS[item], 3, MAKER), best(CAST[item], 6, ACTOR)
    USED.update({*makers, *cast})
    oscars = {prize for prize, _ in won(item, "Academy (Honorary )?Award|Special Achievement Academy")}
    emmys = won(item, ".*Emmy Award") if kind(item) == "S" else ()
    seasons = max((int(float(value)) for value in SEASONS[item] if re.fullmatch(r"[\d.]+", value)), default="") if kind(item) == "S" else ""
    ROWS.append([int(imdb[item][2:]), kind(item), NAMES.get(item, ""), year(item), minutes(item), countries(item), genres(item),
                 " ".join(one[1:] for one in makers), " ".join(one[1:] for one in cast), len(oscars) or "", "1" if "Academy Award for Best Picture" in oscars else "",
                 len(emmys) or "", metacritic.get(item, ""), tomatoes.get(item, ""), millions(item), seasons, pages.get(item, 0)])
ROWS = [row for row in ROWS if row[2] and row[3]]
if __name__ == "__main__":
    write("facts.tsv", ROWS)
