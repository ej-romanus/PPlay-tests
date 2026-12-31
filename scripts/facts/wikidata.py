"""Asks QLever's copy of Wikidata, one question after the other, and keeps the answers in build/facts."""
import csv, io, pathlib, re, time, urllib.error, urllib.parse, urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
KEPT = ROOT / "build/facts"
SERVER = "https://qlever.dev/api/wikidata"
PREFIXES = "".join(f"PREFIX {name}: <{address}> " for name, address in {
    "wd": "http://www.wikidata.org/entity/", "wdt": "http://www.wikidata.org/prop/direct/", "p": "http://www.wikidata.org/prop/",
    "ps": "http://www.wikidata.org/prop/statement/", "psv": "http://www.wikidata.org/prop/statement/value/",
    "pq": "http://www.wikidata.org/prop/qualifier/", "wikibase": "http://wikiba.se/ontology#", "schema": "http://schema.org/",
    "rdfs": "http://www.w3.org/2000/01/rdf-schema#", "skos": "http://www.w3.org/2004/02/skos/core#"}.items())
WORD = re.compile(r'^"(.*)"(?:@([\w-]+)|\^\^<.*>)?$', re.S)


def ask(name, question):
    """Rows of plain words: Q-numbers, numbers and names. Remove build/facts to ask again."""
    file = KEPT / f"{name}.tsv"
    if not file.exists():
        KEPT.mkdir(parents=True, exist_ok=True)
        began = time.time()
        request = urllib.request.Request(SERVER, urllib.parse.urlencode({"query": PREFIXES + question}).encode(),
                                         {"Accept": "text/tab-separated-values", "User-Agent": "open-facts/1.0"})
        for wait in (60, 60, 120, 300, 600, 0):  # It allows 30 s a minute and 10 minutes an hour.
            try:
                with urllib.request.urlopen(request, timeout=170) as answer:
                    file.write_bytes(answer.read())
                break
            except urllib.error.HTTPError as error:  # 429 is "too many questions".
                if error.code != 429 or not wait:
                    raise
                time.sleep(int(error.headers.get("Retry-After") or wait))
        print(f"{name}: {file.stat().st_size / 1e6:.1f} MB in {time.time() - began:.1f} s", flush=True)
        time.sleep(3)
    rows = csv.reader(io.StringIO(file.read_text("utf-8")), delimiter="\t", quoting=csv.QUOTE_NONE)
    next(rows)
    return [[plain(cell) for cell in row] for row in rows]


def plain(cell):
    if cell.startswith("<"):
        return cell[1:-1].rsplit("/", 1)[-1].rsplit("#", 1)[-1]
    word = WORD.match(cell)
    return re.sub(r"\s+", " ", re.sub(r"\\([\"\\tnr])", lambda m: {"t": " ", "n": " ", "r": " "}.get(m[1], m[1]), word[1])).strip() if word else cell


def these(name, ids):
    """Limits a question to some titles or people."""
    return f"VALUES ?{name} {{ {' '.join('wd:' + i for i in ids)} }} "


def write(name, rows):
    file = ROOT / "scripts/facts" / name
    file.write_text("".join("\t".join(map(str, row)) + "\n" for row in rows), "utf-8")
    print(f"{name}: {len(rows)} rows, {file.stat().st_size / 1e6:.2f} MB")
