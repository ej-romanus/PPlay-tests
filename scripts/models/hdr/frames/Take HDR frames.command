#!/bin/bash
# Double-click this. It asks for the ordinary and the HDR copy of a film and keeps tiny pictures of both in "Frames", beside it.
cd "$(dirname "$0")" || exit 1
here="$PWD"; tools="$HOME/Library/Caches/PPlay HDR frames"
say() { printf '\n%s\n' "$1"; }
finish() { say "$1"; read -r -n 1 -p "Press any key to close."; exit; }
clear; echo "PPlay HDR frames"

if [ ! -x "$tools/bin/python3" ] || ! "$tools/bin/python3" -c "import av, numpy" 2>/dev/null; then
    say "Getting what reads the films (about 60 MB, only this once)…"
    xcode-select -p >/dev/null 2>&1 || finish "Python is missing. Install Xcode, or run: xcode-select --install"
    /usr/bin/python3 -m venv "$tools" && "$tools/bin/python3" -m pip install --quiet --disable-pip-version-check --only-binary :all: "av>=14,<18" "numpy<3" ||
        finish "That didn’t work. Is the Mac online?"
fi

start="$HOME/Library/Application Support/PPlay/Downloads"
[ -d "$start" ] || start="$HOME/Movies"
choose() {
    osascript - "$1" "$start" <<'A' 2>/dev/null
on run {words, start}
    activate
    try
        return POSIX path of (choose file with prompt words default location (POSIX file start))
    on error number -1700
        return POSIX path of (choose file with prompt words)
    end try
end run
A
}
while true; do
    ordinary=$(choose "1 of 2: the ordinary copy of the film") || break
    start=$(dirname "$ordinary")
    bright=$(choose "2 of 2: the HDR copy of the same film") || break
    name=$(osascript - 2>/dev/null <<'A'
activate
text returned of (display dialog "A short name for this film:" default answer "" buttons {"Go on"} default button 1 with title "PPlay HDR frames")
A
) || break
    kind=$(osascript - 2>/dev/null <<'A'
activate
button returned of (display dialog "Is it drawn or filmed?" buttons {"Filmed", "Drawn or animated"} default button 2 with title "PPlay HDR frames")
A
) || break
    say "$name"
    drawn=(); [ "$kind" = "Drawn or animated" ] && drawn=(--drawn)
    # ${drawn[@]+…}: the Mac's own bash is old and trips over an empty list otherwise.
    caffeinate -i "$tools/bin/python3" "$here/frames.py" "$ordinary" "$bright" "$name" "$here/Frames" ${drawn[@]+"${drawn[@]}"}
    again=$(osascript - 2>/dev/null <<'A'
activate
button returned of (display dialog "Another film?" buttons {"Done", "Another film"} default button 2 with title "PPlay HDR frames")
A
)
    [ "$again" = "Another film" ] || break
done
finish "Everything is in the folder Frames. Tell Claude when you’re done."
