#!/usr/bin/env python3
"""Keeps App/Languages/Localizable.xcstrings, the list of everything that PPlay says, up to date with the code, and the widgets' own
in Widgets/Localizable.xcstrings.

    scripts/words.py                adds the sentences that are new in the code, drops those that are gone, and says what needs a
                                    translation or has a mistake in it
    scripts/words.py check          only says it
    scripts/words.py missing [de]   the sentences without a translation, as JSON to fill in
    scripts/words.py merge          when git has a conflict in a list: puts both sides together
    scripts/words.py add FILE       puts translations in: {"Try again": {"de": "Nochmal versuchen", "fr": "Réessayer"}}

New text in the app: write whole sentences in English, as `tr("Because you watched \\(title)")`, or as they are in SwiftUI's
Text("…") and Button("…"). A number that the words depend on is `tr("\\(count: n) seasons")`, whose other forms are here under
"%lld seasons#one" (and "#few" for Russian). `tr("\\(place) left", "side")` is here under "%@ left#side", for words that only
English uses twice. Nothing fails when a translation is missing: that sentence is in English then.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIST = ROOT / "App/Languages/Localizable.xcstrings"
# The widgets are a program of their own. What they share with the app is in both lists.
WIDGETS = ROOT / "Widgets/Localizable.xcstrings"
FOLDERS = {LIST: ["App", "WidgetShared"], WIDGETS: ["WidgetShared", "Widgets"]}
LANGUAGES = ["es", "pt-BR", "fr", "de", "it", "ru", "tr", "ja", "ko", "zh-Hans"]
FORMS = {"en": ["one"], "es": ["one"], "pt-BR": ["one"], "fr": ["one"], "de": ["one"], "it": ["one"], "tr": [], "ru": ["one", "few"], "ja": [], "ko": [], "zh-Hans": []}

# EJ's own tool, the demo and logs. Nobody else reads them.
ENGLISH_ONLY = re.compile(r"^(?:HDRFrame|HDRRecipe|Showcase|DemoNetwork|PlayerLog\.)")
NATIVE = r"Text|Button|Toggle|Picker|TextField|SecureField|ColorPicker|CommandMenu|Label|Section|Menu|IntentDescription|" \
         r"\.(?:accessibilityLabel|accessibilityHint|accessibilityValue|accessibilityAction|confirmationDialog|alert|help|navigationTitle)"
START = re.compile(r"(?<![\w.])tr\((?!known:)|(?<![\w.])(?:" + NATIVE.replace(r"|\.", r")\(|(?:\.", 1) + r")\(|LocalizedStringResource = |TypeDisplayRepresentation\(name: |@Parameter\(title: |shortTitle: |String\(localized: |\.(?:configurationDisplayName|displayName|description)\((?=\")")

# EJ's own tool again, where it shows up on other pages.
TOOL = re.compile(r"HDR frames|HDR training|SDR and HDR10|this movie$|queued movies|^View progress|^Collect again|collected frames|^Stop choosing sources|^No automatic match|before matching frames")
HALF = re.compile(r'tr\("[^"\n]*"\)\s*:\s*"[A-Z][a-z][^"\n]*"|\?\s*"[A-Z][a-z][^"\n]*"\s*:\s*tr\([^\n)]*\)')
# The same in every language.
NAMES = {"Letterboxd", "PPlay", "AirPlay", "Anime4K", "Dolby Vision", "https://", "https://github.com/…", "name@example.com", "%@, %@", "Bluetooth"}

# Texts that reach `tr(known:)`: from add-ons, the engine and the core.
KNOWN = """
Action|Adventure|Animation|Anime|Biography|Comedy|Crime|Documentary|Drama|Family|Fantasy|Film-Noir|Game-Show|History|Horror|Kids|Music|Musical|Mystery|News
Reality|Reality-TV|Romance|Sci-Fi|Science Fiction|Short|Sport|Sports|Talk|Talk-Show|Thriller|War|Western
Popular|New|Featured|Trending|Top|Latest|Best|Top rated|Year|Language|Country|Genre|Sort|Order|Type|Season
Popular films|New films|Featured films|Trending films|Top films|Latest films|Best films|Top rated films|Recommended films
Popular series|New series|Featured series|Trending series|Top series|Latest series|Best series|Top rated series|Recommended series
All|Smaller|Not watched|Watched|Not started|Started|Community|Official
Full disc|Remux|DVD remux|Re-encode|TV|Upscaled|Lossless
It is already there.|It is no longer there.|It belongs to every account and can't be changed.|It has to be set up on its own page first.
The add-ons in your account haven't loaded yet. Try again once you are connected.|It is no longer in your library.|That is no longer on screen
That is not an add-on's address|The request was dropped|The answer makes no sense|The answer is too large|The core is stopped
It changes the film before its colours are known, which only mpv can do.|It compares neighbouring dots in a way that only mpv can do.
It has a mistake in it, or needs something that only mpv has.|It has a table in a form that only mpv can read.
It keeps notes from one picture to the next, which only mpv can do.|It uses too many pictures at once.|Nothing in it is for films.
The file is damaged or isn’t complete.|Nobody sharing this video answered in time.|The video couldn’t be saved while downloading.|The video engine has stopped.
There isn’t enough free space to play this video.|This torrent has no such video.|This torrent is damaged.|This video was closed.|The file is gone.|There is no room to prepare it.
The stream could not be opened|The stream could not be read|The stream stopped responding|The file could not be read|Local playback could not start
There is no picture in this file|This film doesn’t say how long it is|This film has no place to start|This film has too few places to start
This film’s tracks could not be read|This isn’t a film that can be read|This server doesn’t say how long the film is|This server does not support seeking
This video is too large for it|This is a playlist|Apple can’t open this file type|Apple can’t play this MKV’s audio format|Apple can’t play this MKV’s video format
Apple can’t play this film’s video format|This MKV has no usable seek index|This MKV’s track list could not be read|This file’s Dolby Vision could not be converted
"""


def literal(code, at):
    """The string that starts at the quotation mark, as the list has it, and where it ends. `None` for one that isn't a sentence."""
    key, at = "", at + 1
    while code[at] != '"':
        if code[at] != "\\":
            key, at = key + code[at], at + 1
        elif code[at + 1] == "(":
            count, end = code.startswith("(count:", at + 1), closing(code, at + 1)
            key, at = key + ("\0c" if count else "\0s"), end + 1
        elif code[at + 1] == "u":
            end = code.index("}", at)
            key, at = key + chr(int(code[at + 3:end], 16)), end + 1
        else:
            key, at = key + {"n": "\n", "t": "\t"}.get(code[at + 1], code[at + 1]), at + 2
    if "\0" in key:
        key = key.replace("%", "%%").replace("\0c", "%lld").replace("\0s", "%@")
    return key, at + 1


def closing(code, at):
    """Where the bracket that opens here closes."""
    depth = 0
    while True:
        if code[at] == '"':
            at = literal(code, at)[1]
            continue
        depth += (code[at] in "([{") - (code[at] in ")]}")
        if depth == 0:
            return at
        at += 1


def first_argument(code, at):
    """The strings in what is given first, but not those inside other calls, and where that ends."""
    found, depth, at = [], 0, at
    if re.match(r"\s*(verbatim|systemName|_?[a-z]\w*: \")", code[at:]) and not code.startswith("named: ", at):
        return found, at
    while True:
        letter = code[at]
        if letter == '"':
            key, end = literal(code, at)
            if depth == 0:
                found.append(key)
            at = end
            continue
        depth += (letter in "([{") - (letter in ")]}")
        if depth < 0 or depth == 0 and letter in ",\n":
            return found, at
        at += 1


def sentences(of):
    """Every sentence of a list, with the first file it is in."""
    found = {}
    for file in sorted(file for folder in FOLDERS[of] for file in (ROOT / folder).rglob("*.swift")):
        if ENGLISH_ONLY.search(file.name) or file.name == "Translate.swift":
            continue
        code = re.sub(r"(?m)^\s*//.*$", "", file.read_text())
        # One of two words in the viewer's language, and the other forgotten.
        for line in HALF.findall(code):
            # A name stays as it is.
            if not TOOL.search(line) and not re.search(r'[:?]\s*"(?:' + "|".join(NAMES) + ")", line):
                print(f"{file.relative_to(ROOT)}: only one of these is translated: {line}")
        if file.name == "SettingsFinder.swift":
            # What else a setting is called. Each language has its own words for it.
            for others in re.findall(r'others: "([^"]+)"', code):
                found.setdefault(others + "#search", str(file.relative_to(ROOT)))
        for start in START.finditer(code):
            is_native = not start.group().startswith("tr(")
            at = start.end() - (start.group() == 'shortTitle: "')
            keys, end = first_argument(code, at) if start.group().endswith("(") else ([literal(code, at)[0]], at)
            sense = None if is_native else re.match(r',\s*"(\w+)"\)', code[end:])
            for key in keys:
                if not key or is_native and not re.search(r"[^\W\d_]", re.sub(r"%(@|lld|%)", "", key)):
                    continue
                if is_native and "%" in key and file.is_relative_to(ROOT / "App"):
                    if not re.search("HDR|frames|matched pairs", key):
                        print(f"{file.relative_to(ROOT)}: write tr(…) around “{key}”, because it has something in it")
                    continue
                if key in NAMES or TOOL.search(key):
                    continue
                found.setdefault(key + (f"#{sense.group(1)}" if sense else ""), str(file.relative_to(ROOT)))
    for key in re.split(r"[|\n]", KNOWN.strip()) if of == LIST else []:
        found.setdefault(key, "KNOWN")
    return found


def plain(key):
    """The key without its form or sense."""
    return re.sub(r"#\w+$", "", key)


def places(text):
    """What a sentence puts in, in order, such as ["1@", "2lld"]."""
    next_place, found = 0, []
    for mark in re.finditer(r"%(?:%|(?:(\d+)\$)?(@|lld))", text):
        if mark.group(2):
            next_place = int(mark.group(1) or next_place + 1)
            found.append(f"{next_place}{mark.group(2)}")
    return sorted(set(found))


def read(of, text=None):
    if text is None and not of.exists():
        return {}
    return {key: {language: said["stringUnit"]["value"] for language, said in entry.get("localizations", {}).items()}
            for key, entry in json.loads(text or of.read_text())["strings"].items()}


def both_sides(of):
    """What git keeps of the branch and of what is merged into it. The branch wins where both changed a translation."""
    name = str(of.relative_to(ROOT))
    if not git("ls-files", "--unmerged", name):
        return read(of)
    before, ours, theirs = (read(of, git("show", f":{side}:{name}") or '{"strings": {}}') for side in (1, 2, 3))
    words = {}
    for key in ours.keys() | theirs.keys():
        old, mine, other = before.get(key, {}), ours.get(key, {}), theirs.get(key, {})
        words[key] = {language: mine[language] if mine.get(language, old.get(language)) != old.get(language) else other.get(language) or mine[language]
                      for language in mine.keys() | other.keys()}
    return words


def git(*words):
    """Empty when git has nothing there, such as a list that is new on both sides."""
    return subprocess.run(["git", *words], cwd=ROOT, capture_output=True, text=True).stdout


def write(of, words):
    """As Xcode has it, but with one line for each language."""
    text = lambda value: json.dumps(value, ensure_ascii=False)
    lines = []
    for key in sorted(words, key=lambda key: (key.lower(), key)):
        order = [language for language in ["en"] + LANGUAGES if language in words[key]]
        said = ",\n".join(f'        {text(language)} : {{ "stringUnit" : {{ "state" : "translated", "value" : {text(words[key][language])} }} }}' for language in order)
        lines.append(f'    {text(key)} : {{\n      "extractionState" : "manual"' + (f',\n      "localizations" : {{\n{said}\n      }}' if said else "") + "\n    }")
    of.write_text('{\n  "sourceLanguage" : "en",\n  "strings" : {\n' + ",\n".join(lines) + '\n  },\n  "version" : "1.0"\n}\n')


def wanted(found):
    """Every key that should be there, with the languages that need it."""
    all_keys = {}
    for key in found:
        all_keys[key] = LANGUAGES
        if "%lld" in key:
            for form in ("one", "few"):
                all_keys[f"{key}#{form}"] = [language for language in ["en"] + LANGUAGES if form in FORMS[language]]
    return all_keys


def missing(words, found):
    return {key: gaps for key, languages in wanted(found).items() if (gaps := [language for language in languages if not words.get(key, {}).get(language)])}


def report(words, found):
    for key, said in sorted(words.items()):
        said_as = plain(key)
        if key not in found and not ("%lld" in key and said_as in found):
            print(f"no longer in the code: {key}")
        for language, value in said.items():
            has, needs = places(value), places(said_as)
            # "One episode" may leave the number out.
            if [place for place in has if place not in needs] or [place for place in needs if place not in has and not place.endswith("lld")]:
                print(f"{language}: “{key}” puts in {needs}, but “{value}” has {has}")
            if "%" not in said_as.replace("%%", "") and "%@" in value:
                print(f"{language}: “{value}” has a place for something that isn’t there")
    gaps = missing(words, found)
    print(f"{len(found)} sentences")
    for language in ["en"] + LANGUAGES:
        some = [key for key, languages in gaps.items() if language in languages]
        if some:
            print(f"{language}: {len(some)} to translate, such as “{some[0]}”")


def main():
    task = sys.argv[1] if len(sys.argv) > 1 else "update"
    if task not in ("update", "check", "missing", "add", "merge"):
        sys.exit(__doc__)
    gaps = {}
    for of in FOLDERS:
        found, words = sentences(of), both_sides(of) if task == "merge" else read(of)
        if task == "missing":
            languages = sys.argv[2:] or ["en"] + LANGUAGES
            for key, some in missing(words, found).items():
                gaps.setdefault(key, {}).update({language: "" for language in some if language in languages})
            continue
        # A sentence that the other list has already.
        for key, said in read(LIST).items() if of == WIDGETS and task != "check" else []:
            words[key] = {**said, **words.get(key, {})}
        if task == "add":
            for key, said in json.loads(Path(sys.argv[2]).read_text()).items():
                words.setdefault(key, {}).update({language: value for language, value in said.items() if value})
        if task != "check":
            words = {key: words.get(key, {}) for key in wanted(found) if words.get(key) or not re.search("#(one|few)$", key)}
            write(of, words)
        print(f"{of.relative_to(ROOT)}:")
        report(words, found)
    if task == "missing":
        print(json.dumps({key: some for key, some in gaps.items() if some}, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
