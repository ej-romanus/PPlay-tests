"""Makes people.tsv: everybody who is named in facts.tsv."""
from facts import FAME, USED
from titles import names
from wikidata import ask, these, write

ids = sorted(USED)
ONES = these("one", ids)
NAMES = names("names-people", "one", ids)
PICTURES, WORDS = {}, {}
for one, picture in ask("pictures", f"SELECT ?one ?picture WHERE {{ {ONES} ?one wdt:P18 ?picture }}"):
    PICTURES[one] = min(PICTURES.get(one, picture), picture)
for one, words in ask("words", f'SELECT ?one ?words WHERE {{ {ONES} ?one schema:description ?words . FILTER(LANG(?words) = "en") }}'):
    WORDS[one] = words


def short(words, most=60):
    return words if len(words) <= most else words[:most + 1].rsplit(" ", 1)[0].rstrip(" ,;(")


if __name__ == "__main__":
    write("people.tsv", [[one[1:], NAMES[one], PICTURES.get(one, ""), short(WORDS.get(one, "")), FAME[one]]
                         for one in sorted(ids, key=lambda one: (-FAME[one], one)) if one in NAMES])
