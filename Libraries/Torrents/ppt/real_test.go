package ppt

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"os"
	"strings"
	"testing"
	"time"
)

// Blender's open films, which anyone may share. Their torrents have been up for years.
var openFilms = []struct{ name, hash string }{
	{"Sintel", "08ada5a7a6183aae1e09d831df6748d566095a10"},
	{"Big Buck Bunny", "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c"},
}

// What the app asks when a link names no trackers, see TorrentServer.swift.
var appTrackers = []string{
	"udp://tracker.opentrackr.org:1337/announce",
	"udp://open.stealth.si:80/announce",
	"udp://tracker.torrent.eu.org:451/announce",
	"udp://exodus.desync.com:6969/announce",
	"udp://open.demonii.com:1337/announce",
}

// Real films from strangers, with what the app starts the engine with. It needs a network that lets UDP out, and depends on who is
// there, so it only runs when asked: PPLAY_REAL=1 go test ./ppt -run Real -v
func TestRealFilms(t *testing.T) {
	if os.Getenv("PPLAY_REAL") == "" {
		t.Skip("set PPLAY_REAL=1 to fetch real films from strangers")
	}
	for _, film := range openFilms {
		t.Run(film.name, func(t *testing.T) {
			e, err := Start(Config{CacheDir: t.TempDir(), Token: token, ReadaheadBytes: 256 << 20, UploadBytesPerS: 256 << 10, MetadataSeconds: 90})
			if err != nil {
				t.Fatal(err)
			}
			defer e.Stop()
			p := player{t, e}
			began := time.Now()
			since := func() string { return fmt.Sprintf("%.1f s", time.Since(began).Seconds()) }

			sources := []string{}
			for _, each := range appTrackers {
				sources = append(sources, "tracker:"+each)
			}
			body, _ := json.Marshal(map[string]any{"peerSearch": map[string]any{"sources": sources}, "guessFileIdx": map[string]any{}})
			answer, err := http.Post(p.url(film.hash+"/create"), "application/json", bytes.NewReader(body))
			if err != nil {
				t.Fatal(err)
			}
			defer answer.Body.Close()
			var said struct {
				GuessedFileIdx int
				Files          []struct {
					Name   string
					Length int64
				}
			}
			if err := json.NewDecoder(answer.Body).Decode(&said); err != nil || answer.StatusCode != http.StatusOK {
				t.Fatalf("no list of files after %s: %d %v", since(), answer.StatusCode, err)
			}
			file := said.Files[said.GuessedFileIdx]
			t.Logf("RESULT %s: files after %s, %s with %d MB", film.name, since(), file.Name, file.Length>>20)

			url := p.url(fmt.Sprintf("%s/%d", film.hash, said.GuessedFileIdx))
			// The start, a jump forward and the end, where an MP4 may keep its table.
			for _, place := range []struct {
				name string
				off  int64
			}{{"start", 0}, {"jump to 60%", file.Length * 6 / 10}, {"last 1 MB", file.Length - 1<<20}} {
				began = time.Now()
				got, err := read(url, place.off, 1<<20)
				if err != nil || len(got) != 1<<20 {
					t.Fatalf("%s: %d bytes after %s: %v", place.name, len(got), since(), err)
				}
				if place.off == 0 && strings.HasSuffix(file.Name, ".mp4") && string(got[4:8]) != "ftyp" {
					t.Errorf("that isn't the start of an MP4: %x", got[:12])
				}
				t.Logf("RESULT %s: 1 MB at the %s after %s", film.name, place.name, since())
			}

			// A download, from the front to the end.
			began = time.Now()
			whole, err := read(url, 0, file.Length)
			if err != nil || int64(len(whole)) != file.Length {
				t.Fatalf("%d of %d bytes after %s: %v", len(whole), file.Length, since(), err)
			}
			var stats struct{ Peers, Unique int }
			if answer, err := http.Get(url + "/stats.json"); err == nil {
				json.NewDecoder(answer.Body).Decode(&stats)
				answer.Body.Close()
			}
			t.Logf("RESULT %s: all of it after %s, %.1f MB/s, %d people of %d found", film.name, since(),
				float64(file.Length)/1e6/time.Since(began).Seconds(), stats.Peers, stats.Unique)
		})
	}
}

func read(url string, off, n int64) ([]byte, error) {
	request, err := http.NewRequest(http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}
	request.Header.Set("Range", fmt.Sprintf("bytes=%d-%d", off, off+n-1))
	client := http.Client{Timeout: 10 * time.Minute}
	answer, err := client.Do(request)
	if err != nil {
		return nil, err
	}
	defer answer.Body.Close()
	return io.ReadAll(answer.Body)
}
