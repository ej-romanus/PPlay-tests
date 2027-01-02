# Torrent engine

A small Go library that plays a torrent as if it were a file on a web server. It downloads the part of the film being watched, and serves it to the player at an address only this phone can reach. The app links it as `libPPTorrent.a` and calls it through `PPTorrent.h`.

It is built on [anacrolix/torrent](https://github.com/anacrolix/torrent). Of the engines tried, librqbit does not build for iOS and Rivulet searches the home network on every start, which makes iOS ask for permission. `ppt/requests.go` changes how that library asks peers for data, because it left each line idle between batches and never took requests back after a seek.

## Interface

`PPTorrentStart` takes JSON:

| Key | Default | |
|---|---|---|
| `cacheDir` | required | Absolute path. Use a folder in Caches. |
| `token` | required | At least 16 characters that are safe in a URL. |
| `port` | any | Another is used if it is taken, so always use the port returned. |
| `cacheBytes` | 2 GiB | Pieces watched longest ago are deleted first. |
| `readaheadBytes` | 64 MiB | How far ahead of the player to download. |
| `maxPeers` | 40 | |
| `uploadBytesPerS` | 256 KiB | Below 0 uploads nothing. `PPTorrentSetUpload` changes it while the engine runs. |
| `metadataSeconds` | 90 | How long to wait for a torrent's file list. |
| `trackers` | none | Added to every torrent, for links that name none. |
| `noDHT` | false | |
| `memoryLimit` | 128 MiB | What Go's memory manager aims to stay under. |

## Routes

All are under `http://127.0.0.1:<port>/<token>`. `<ih>` is the torrent's info hash in hex. Errors are `{"error": "…"}`.

| Route | |
|---|---|
| `POST /<ih>/create` | Body `{"peerSearch":{"sources":["tracker:<url>"]},"guessFileIdx":{}}`. Waits for the file list, then replies with the statistics and `guessedFileIdx`. |
| `GET /<ih>/<index>` | The film, with ranges. An index of -1 picks it. Files are numbered as add-ons and magnets do it, so in a torrent for both v1 and v2 the padding between them counts too. |
| `GET /<ih>/<index>/stats.json` | `name`, `peers`, `queued`, `unique`, `downloadSpeed` in bytes a second, `downloaded`, `streamProgress` and `files`. `error` says why the download stopped, for example on a full phone. `null` when the torrent is not open. |
| `GET /<ih>/remove`, `GET /removeAll` | Forgets the torrent and deletes its pieces. |
| `GET /heartbeat` | Answers while the engine runs. |

`POST /create` with a torrent file, `/settings`, `/network-info`, `/device-info`, `/casting` and `/stats.json` answer what Stremio's core asks of its server.

Nothing is downloaded or uploaded unless a player is reading. Two minutes after the last one leaves, all peers are let go and the engine uses no network or processor time until the next request.

## Working on it

```sh
TAGS=nowebtorrent,nosqlite,noboltdb,purego_utp
go vet ./... && go test -race -tags $TAGS ./...   # needs no network
./licenses.sh                                     # rewrites LICENSES.txt after a change to go.mod
go run -tags $TAGS ./cmd/seed film.mkv 6969 4401 1024 6000000   # a tracker and a slow peer to try it against
```

After updating `anacrolix/torrent`, check that `TestSeek` and `TestPeersAddUp` pass: `ppt/requests.go` uses five of its private names.

## Windows

PPlay for Windows loads the same engine as `pptorrent.dll`, made by `Windows/scripts/torrents.sh`. What is different there is in files that end in `_windows.go`:

- `files_windows.go` opens files so that they can be deleted while they are read, keeps them open for a moment, tries again when a virus scanner holds one, and knows Windows' numbers for a full disk.
- `listen_windows.go` keeps the library's TCP socket on this PC, or the firewall would ask the viewer about it.
- `storage_windows.go` and `engine_windows.go` are copies of `storage.go` and `engine.go` that use these. Change only the originals, and then run `WRITE=1 go test -tags $TAGS -run ForWindows ./ppt`. The tests fail if one was forgotten.
