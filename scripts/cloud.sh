#!/usr/bin/env bash
# Tests what is committed here on GitHub's Macs, so that nothing runs on yours. Needs gh, and access to the public repository
# PPlay-tests, which gets the code without its history, plans, signing scripts and list of films. PPlay itself stays private.
#   scripts/cloud.sh start ipad mac              the iPad and Mac tests of this branch (also: iphone)
#   scripts/cloud.sh start ipad ChapterTests     only these tests
#   scripts/cloud.sh start shots                 pictures of Home and the player in the demo
#   scripts/cloud.sh start taps                  taps through the app in the demo, and checks its accessibility (also: taps-ipad, taps-iphone)
#   scripts/cloud.sh start taps-iphone page:search   only that page, also with very large words and on its side
#   scripts/cloud.sh start update                whether the Mac app replaces itself with a newer version
#   scripts/cloud.sh start released              whether the Mac app that friends get starts on older versions of macOS
#   scripts/cloud.sh start torrents              whether two free films really come in from strangers, needs no Mac
#   scripts/cloud.sh start threads               whether two threads could get in each other's way, see scripts/threads.sh
#   scripts/cloud.sh start film                  only a film of a title's page that opens and closes
#   scripts/cloud.sh start bare                  only pictures of titles that have no artwork
#   scripts/cloud.sh start widgets               only pictures of the widgets
#   scripts/cloud.sh start words                 only pictures of the app in other languages
#   scripts/cloud.sh start pages                 only pictures of the pages and the player, no films of what moves
#   scripts/cloud.sh start queue                 only pictures of the queue of films
#   scripts/cloud.sh start panels                only pictures of the player with each of its panels
#   scripts/cloud.sh start windows               the app for Windows on a Windows computer, with pictures of it (also: names of its crates)
#   scripts/cloud.sh start mac-pages             pictures of the Mac app's pages and player in windows of several sizes (also: mac-panels)
#   scripts/cloud.sh pictures <folder>           get them, once the run has ended
#   scripts/cloud.sh start from=<run>            put an earlier run's pictures there again
#   scripts/cloud.sh result                      how this branch's newest run went, with what failed
#   scripts/cloud.sh stop                        end this branch's newest run
# Everyone can read what is tested there, so commit no keys, links or pictures of an account.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
stop() { echo "$1" >&2; exit 1; }
REPO="${PPLAY_CLOUD:-ej-romanus/PPlay-tests}"
BRANCH="$(git branch --show-current)"
[ -n "$BRANCH" ] || stop "Switch to a branch first"
API="repos/$REPO/actions"

# One commit with only the code, from nobody in particular.
snapshot() {
    local index
    index="$(mktemp -d)"
    GIT_INDEX_FILE="$index/index" git read-tree HEAD
    GIT_INDEX_FILE="$index/index" git rm -rq --cached --ignore-unmatch docs Windows/docs App/Player/Look/HDRRecipes.json scripts/install.py scripts/update.py scripts/slowly.py scripts/test-update.py >&2
    GIT_AUTHOR_NAME=PPlay GIT_AUTHOR_EMAIL=noreply@example.com GIT_COMMITTER_NAME=PPlay GIT_COMMITTER_EMAIL=noreply@example.com \
        git commit-tree "$(GIT_INDEX_FILE="$index/index" git write-tree)" -m "PPlay $(git rev-parse --short HEAD)"
    rm -rf "$index"
}

newest() { gh api -X GET "$API/workflows/test.yml/runs" -f branch="$BRANCH" -F per_page=1 --jq '.workflow_runs[0] | select(.) | [.id, .status, .conclusion // "-", .head_commit.message, .html_url] | @tsv'; }

case "${1:-}" in
start)
    shift
    ipad=false iphone=false mac=false shots=false update=false torrents=false threads=false released=false windows=false from="" only="" taps=""
    for word in "$@"; do
        case $word in
        ipad) ipad=true ;;
        iphone) iphone=true ;;
        mac) mac=true ;;
        shots) shots=true ;;
        taps) taps=both ;;
        taps-ipad | taps-iphone) taps="${word#taps-}" ;;
        update) update=true ;;
        torrents) torrents=true ;;
        released) released=true ;;
        threads) threads=true ;;
        windows) windows=true ;;
        pplay-*) only="$only $word" ;;
        film | bare | widgets | words | pages | queue | panels | mac-pages | mac-panels) shots=true only=" $word" ;;
        from=*) from="${word#from=}" ;;
        [A-Z]* | page:*) only="$only $word" ;;
        *) stop "What is $word? Say ipad, iphone, mac, shots, taps, update, released, torrents, threads, windows, film, bare, widgets, words, pages, queue, panels, mac-pages, mac-panels, or the name of a test" ;;
        esac
    done
    [ "$ipad$iphone$mac$shots$update$torrents$threads$released$windows$from$taps" != falsefalsefalsefalsefalsefalsefalsefalsefalse ] || stop "Say ipad, iphone, mac, shots, taps, update, released, torrents, threads or windows"
    [ -z "$(git status --porcelain)" ] || echo "Changes that aren't committed won't be tested" >&2
    code="$(snapshot)"
    git push -q --force "https://github.com/$REPO.git" "$code:refs/heads/$BRANCH"
    gh api -X POST "$API/workflows/test.yml/dispatches" -f ref="$BRANCH" -f "inputs[ipad]=$ipad" -f "inputs[iphone]=$iphone" \
        -f "inputs[mac]=$mac" -f "inputs[shots]=$shots" -f "inputs[update]=$update" -f "inputs[torrents]=$torrents" -f "inputs[released]=$released" -f "inputs[threads]=$threads" -f "inputs[taps]=$taps" -f "inputs[windows]=$windows" -f "inputs[from]=$from" -f "inputs[only]=${only# }"
    echo "Started. See how it went with: scripts/cloud.sh result" ;;
result)
    IFS=$'\t' read -r id status conclusion commit url < <(newest) || stop "$BRANCH has no run yet"
    echo "$status $conclusion, $commit, $url"
    [ "$status" = completed ] || exit 0
    for job in $(gh api "$API/runs/$id/jobs" --jq '.jobs[] | select(.conclusion != "skipped") | .id'); do
        gh api "repos/$REPO/check-runs/$job/annotations" --jq '.[] | select(.annotation_level != "notice") | .message' || true
        # Every line starts with the time.
        gh api "$API/jobs/$job/logs" | sed -E 's/^[^ ]+Z //; s#/Users/runner/work/[^/]+/[^/]+/##g' |
            grep -E '^RESULT|error:' | grep -v 'failed with exit code 0' | sort -u || true
    done
    [ "$conclusion" = success ] ;;
pictures)
    [ -n "${2:-}" ] || stop "Say which folder"
    kept="$(mktemp -d)"
    git clone -q --depth 1 --branch "pictures/$BRANCH" "https://github.com/$REPO.git" "$kept" || stop "There are no pictures of $BRANCH"
    git -C "$kept" log -1 --format=%s
    mkdir -p "$2" && cp -R "$kept"/shots-*/. "$2" && rm -rf "$kept" ;;
stop)
    IFS=$'\t' read -r id _ < <(newest) || stop "$BRANCH has no run yet"
    gh api -X POST "$API/runs/$id/cancel" ;;
*) sed -n '2,25s/^# \{0,1\}//p' "$0"; exit 1 ;;
esac
