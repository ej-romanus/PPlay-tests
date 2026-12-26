#!/bin/sh
# Writes LICENSES.txt: the licence and notices of every crate in the iOS library.
set -eu
cd "$(dirname "$0")"
cargo tree --locked --target aarch64-apple-ios -e normal,no-proc-macro --prefix none -f '{p}' | sed 's/ (.*//' | sort -u >LICENSES.new
cargo metadata --locked --format-version 1 --filter-platform aarch64-apple-ios | python3 -c '
import json, pathlib, sys
used = set(open("LICENSES.new").read().split("\n"))
print("PPlay runs the open-source core of Stremio, with these crates. None is changed.")
print("The source of each is at its address below, or at https://crates.io/crates/<name>/<version>.")
for crate in sorted(json.load(sys.stdin)["packages"], key=lambda crate: crate["name"]):
    name = crate["name"] + " v" + crate["version"]
    if name not in used or crate["name"] == "pplay-core":
        continue
    folder = pathlib.Path(crate["manifest_path"]).parent
    # Crates in the core repository share the licence at its top.
    folders = [folder, folder.parent] if crate["source"].startswith("git+") else [folder]
    marks = ("license", "licence", "copying", "notice", "unlicense")
    files = next((found for found in (sorted(file for file in place.iterdir() if file.is_file()
        and file.name.lower().startswith(marks)) for place in folders) if found), [])
    # Where there is a choice, MIT is the one that is taken.
    mit = [file for file in files if "mit" in file.name.lower()]
    print("\n\n" + "=" * 64)
    print(name, crate["license"] or "", crate["repository"] or "")
    for file in mit or files:
        print("\n" + file.read_text().strip())
    if not files:
        print("\nBy " + (", ".join(crate["authors"]) or "its authors") + ". The crate has no licence file of its own.")
' >LICENSES.txt.new
rm LICENSES.new
mv LICENSES.txt.new LICENSES.txt
