"""Which films and series are in, and what Wikidata says about each. facts.py makes the table out of it."""
from collections import Counter, defaultdict
from wikidata import ask, these
import re

# So many Wikipedias have to write about a title that has no Metacritic score.
FILM, SERIES = 21, 16
TITLE = '?item wdt:P345 ?imdb . FILTER(STRSTARTS(?imdb, "tt")) '
PAGES = '?page schema:about ?{0} . ?page schema:isPartOf ?wiki . ?wiki wikibase:wikiGroup "wikipedia" '
NOT_WRONG = "?s wikibase:rank ?rank . FILTER(?rank != wikibase:DeprecatedRank) "
METACRITIC, TOMATOES, TOMATOMETER = "Q150248", "Q105584", "Q108403393"

scores = ask("scores", f"SELECT ?item ?rater ?score ?date ?how WHERE {{ {TITLE} VALUES ?rater {{ wd:{METACRITIC} wd:{TOMATOES} }} "
             f"?item p:P444 ?s . ?s ps:P444 ?score . ?s pq:P447 ?rater . {NOT_WRONG} OPTIONAL {{ ?s pq:P585 ?date }} OPTIONAL {{ ?s pq:P459 ?how }} }}")


def newest(rater, form, how=None):
    """82/100 or a bare 82 for Metacritic, and 82% for the tomatometer. The newest of several."""
    found = defaultdict(list)
    for item, who, score, date, way in scores:
        match = re.fullmatch(form, score)
        if who == rater and match and int(match[1]) <= 100 and way in (how, "", None if how else way):
            found[item].append((date, int(match[1])))
    return {item: max(several)[1] for item, several in found.items()}


metacritic = newest(METACRITIC, r"(\d{1,3}(?=/100)|\d{2,3}$)(?:/100.*)?")
tomatoes = newest(TOMATOES, r"(\d{1,3}) ?%", TOMATOMETER)

pages = {item: int(count) for item, count in ask("pages", f"SELECT ?item (COUNT(?page) AS ?count) WHERE {{ {TITLE} "
         f"?item wikibase:sitelinks ?links . FILTER(?links >= 8) {PAGES.format('item')} }} GROUP BY ?item")}
known = sorted({item for item, count in pages.items() if count >= min(FILM, SERIES)} | set(metacritic))
kinds, imdb = defaultdict(set), {}
for item, address, root in ask("kinds", f"SELECT DISTINCT ?item ?imdb ?root WHERE {{ {these('item', known)} {TITLE} "
                               "VALUES ?root { wd:Q11424 wd:Q5398426 wd:Q21191270 wd:Q3464665 } ?item wdt:P31/wdt:P279* ?root }"):
    kinds[item].add(root)
    imdb[item] = min(imdb.get(item, address), address)


def kind(item):
    """Not an episode or a season, and what is both a film and a series is a series."""
    if kinds[item] & {"Q21191270", "Q3464665"}:
        return None
    return "S" if "Q5398426" in kinds[item] else "M" if "Q11424" in kinds[item] else None


chosen, taken = [], set()
for item in sorted(known, key=lambda item: -pages.get(item, 0)):
    enough = pages.get(item, 0) >= {"M": FILM, "S": SERIES}.get(kind(item), 999)
    if kind(item) and (enough or item in metacritic) and imdb[item] not in taken:
        taken.add(imdb[item])
        chosen.append(item)
ALL = these("item", sorted(chosen))


def about(name, what, columns="?value", lists=True):
    """What is said of every chosen title: {item: [value]} or {item: [(value, …)]}."""
    found = defaultdict(list)
    for item, *values in ask(name, f"SELECT DISTINCT ?item {columns} WHERE {{ {ALL} {what} }}"):
        value = values[0] if len(values) == 1 else tuple(values)
        if value not in found[item]:
            found[item].append(value)
    return found


def names(name, thing, ids):
    """In English, or what Wikidata has for all languages."""
    found = {}
    for one, word, language in ask(name, f"SELECT ?{thing} ?word (LANG(?word) AS ?language) WHERE {{ {these(thing, ids)} "
                                   f'?{thing} rdfs:label ?word . FILTER(LANG(?word) = "en" || LANG(?word) = "mul") }}'):
        if language == "en" or one not in found:
            found[one] = word
    return found


few = [item for item in chosen if item not in pages]
if few:
    pages.update((item, int(count)) for item, count in ask("pages-few", f"SELECT ?item (COUNT(?page) AS ?count) WHERE {{ {these('item', few)} {PAGES.format('item')} }} GROUP BY ?item"))
