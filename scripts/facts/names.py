"""Makes names.tsv: what well-known titles are called in other languages, for the search."""
from collections import Counter, defaultdict
from titles import chosen, imdb, names, pages
from wikidata import ROOT, ask, these, write
import re, unicodedata

MOST_KNOWN, MOST_NAMES = 1950, 8
# The first language of each group that has a name counts.
LANGUAGES = [["es"], ["pt-br", "pt"], ["fr"], ["de"], ["it"], ["ru"], ["tr"], ["ja"], ["ko"], ["zh-hans", "zh-cn", "zh"]]

taste = {int(line.split("\t")[1]) for line in (ROOT / "App/Taste/TasteTitles.tsv").read_text("utf-8").splitlines()}
number = {item: int(imdb[item][2:]) for item in chosen}
missing = taste - set(number.values())
if missing:
    asked = " ".join(f'"tt{one:07}"' for one in sorted(missing))
    for item, address in ask("taste-items", f"SELECT ?item ?imdb WHERE {{ VALUES ?imdb {{ {asked} }} ?item wdt:P345 ?imdb }}"):
        if int(address[2:]) not in number.values():
            number[item] = int(address[2:])
famous = set(sorted(chosen, key=lambda item: -pages.get(item, 0))[:MOST_KNOWN])
ids = sorted(item for item in number if number[item] in taste or item in famous)
ITEMS = these("item", ids)
ENGLISH = names("names-english", "item", ids)


def plain(word):
    """Without accents, signs and capitals."""
    word = unicodedata.normalize("NFKD", word.casefold())
    return "".join(sign for sign in word if sign.isalnum())


def fits(word):
    return len(plain(word)) >= (2 if re.search(r"[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]", word) else 3)


labels, aliases = defaultdict(dict), defaultdict(list)
# One language at a time, or the server has to look at every name that there is.
for language in (language for group in LANGUAGES for language in group):
    for item, word in ask(f"names-{language}", f'SELECT ?item ?word WHERE {{ {ITEMS} ?item rdfs:label ?word . FILTER(LANG(?word) = "{language}") }}'):
        labels[item][language] = word
JAPAN = f"SELECT ?item ?word WHERE {{ {ITEMS} ?item wdt:P495 wd:Q17 . ?item "
for name, what in (("latin", 'rdfs:label ?word . FILTER(LANG(?word) = "ja-latn") }'), ("aliases", 'skos:altLabel ?word . FILTER(LANG(?word) = "en") }')):
    for item, word in ask(f"names-japan-{name}", JAPAN + what):
        aliases[item].append(word)

found = {}
for item in ids:
    kept, seen = [], {plain(ENGLISH.get(item, ""))}
    several = [next((labels[item][language] for language in group if language in labels[item]), "") for group in LANGUAGES]
    for word in [*aliases[item][:3], *several]:
        word = re.sub(r"\s*[(（][^()（）]*[)）]$", "", word).replace("|", " ")
        if fits(word) and plain(word) not in seen:
            seen.add(plain(word))
            kept.append(word)
    found[item] = kept
shared = Counter(plain(word) for kept in found.values() for word in kept)
if __name__ == "__main__":
    rows = {number[item]: [word for word in kept if shared[plain(word)] <= 3][:MOST_NAMES] for item, kept in found.items()}
    write("names.tsv", [[one, "|".join(kept)] for one, kept in sorted(rows.items()) if kept])
