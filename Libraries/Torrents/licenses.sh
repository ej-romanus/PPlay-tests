#!/bin/sh
# Writes LICENSES.txt: the licence and notices of every module in the iOS library.
set -eu
cd "$(dirname "$0")"
export GOOS=ios GOARCH=arm64 CGO_ENABLED=1
{
	echo "The torrent engine contains these open-source modules."
	echo "The source of each is at its address below, or in full from"
	echo "https://proxy.golang.org/<address>/@v/<version>.zip. None is changed."
	go list -deps -tags nowebtorrent,nosqlite,noboltdb,purego_utp \
		-f '{{with .Module}}{{if .Version}}{{.Path}} {{.Version}} {{.Dir}}{{end}}{{end}}' ./cmd/libpptorrent |
		sort -u | { cat; echo "The Go standard library and runtime (go.dev) $(go env GOVERSION) $(go env GOROOT)"; } |
		while read -r line; do
			dir=${line##* }
			files=$(find "$dir" -maxdepth 1 -type f \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'notice*' -o -iname 'patents*' \) | sort)
			[ -n "$files" ] || { echo "No licence in $line" >&2; exit 1; }
			printf '\n\n================================================================\n%s\n' "${line% *}"
			for file in $files; do
				printf '\n%s\n\n' "$(basename "$file")"
				cat "$file"
			done
		done
} >LICENSES.txt.new
mv LICENSES.txt.new LICENSES.txt
