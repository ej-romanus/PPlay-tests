package ppt

import (
	"bytes"
	"context"
	"encoding/hex"
	"fmt"
	"io"
	"math/rand"
	"net/http"
	"os"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/anacrolix/torrent/bencode"
	"github.com/anacrolix/torrent/metainfo"
)

// Anybody can write a torrent, and its list of files comes from strangers. A panic on
// one of the library's own threads would end the app, so whatever is in there, the engine has to
// go on. NONSENSE=<n> tries more, NONSENSE_FROM=<seed> starts there.
func TestNonsenseDoesNotEndIt(t *testing.T) {
	setting := func(name string, usual int) int {
		if n, err := strconv.Atoi(os.Getenv(name)); err == nil {
			return n
		}
		return usual
	}
	p := start(t, Config{NoDHT: true, MetadataSeconds: 1})
	from := setting("NONSENSE_FROM", 1)
	for seed := from; seed < from+setting("NONSENSE", 100); seed++ {
		if testing.Verbose() {
			fmt.Println("nonsense", seed) // the last one is to blame when the test itself ends
		}
		p.nonsense(rand.New(rand.NewSource(int64(seed))))
	}
	if got := p.get(p.url("heartbeat"), "").StatusCode; got != 200 {
		t.Error("the engine ended:", got)
	}
}

// Pieces without a size can't be counted: the first look at one would divide by zero.
func TestPiecesOfNoSizeAreRefused(t *testing.T) {
	p := start(t, Config{NoDHT: true})
	raw := bencode.MustMarshal(map[string]any{"info": map[string]any{"name": "Film.mkv", "piece length": 0, "length": 0, "pieces": ""}})
	r, err := http.Post(p.url("create"), "application/json", strings.NewReader(`{"blob":"`+hex.EncodeToString(raw)+`"}`))
	if err != nil {
		t.Fatal(err)
	}
	r.Body.Close()
	if r.StatusCode == http.StatusOK {
		t.Error("created:", r.StatusCode)
	}
}

func (p player) nonsense(r *rand.Rand) {
	info := oddInfo(r)
	raw, err := bencode.Marshal(map[string]any{"info": info})
	if err != nil {
		p.Fatal(err)
	}
	if r.Intn(4) == 0 {
		raw[r.Intn(len(raw))] = byte(r.Intn(256))
	}
	mi, err := metainfo.Load(bytes.NewReader(raw))
	if err != nil {
		return
	}
	hash := mi.HashInfoBytes().HexString()
	ask := func(method, path, span, body string) {
		ctx, cancel := context.WithTimeout(context.Background(), 40*time.Millisecond)
		defer cancel()
		req, _ := http.NewRequestWithContext(ctx, method, p.url(path), strings.NewReader(body))
		if span != "" {
			req.Header.Set("Range", "bytes="+span)
		}
		if got, err := http.DefaultClient.Do(req); err == nil {
			_, _ = io.CopyN(io.Discard, got.Body, 1<<20)
			got.Body.Close()
		}
	}
	ask("POST", "create", "", `{"blob":"`+hex.EncodeToString(raw)+`"}`)
	for _, file := range []string{"0", "-1", strconv.Itoa(r.Intn(5))} {
		ask("GET", hash+"/"+file, []string{"", "0-", "-1", "70000-"}[r.Intn(4)], "")
		ask("GET", hash+"/"+file+"/stats.json", "", "")
	}
	ask("GET", hash+"/remove", "", "")
}

// oddInfo is what a torrent says about its files, partly right and partly impossible.
func oddInfo(r *rand.Rand) map[string]any {
	one := func(right int64) int64 {
		if r.Intn(5) > 0 {
			return right
		}
		odd := []int64{0, -1, 1, 3, 16383, 16385, 1 << 31, 1 << 40, 1<<63 - 1, -1 << 63}
		return odd[r.Intn(len(odd))]
	}
	piece := one(16 << 10 << r.Intn(5))
	name := func() string { return []string{"Film.mkv", "", "..", "/", "a/../../b.mkv", "\xff\x00"}[r.Intn(6)] }
	info := map[string]any{"piece length": piece, "name": name()}
	total := int64(0)
	if r.Intn(2) == 0 {
		total = one(r.Int63n(3 << 20))
		info["length"] = total
	} else {
		files := []any{}
		for range r.Intn(5) {
			length := one(r.Int63n(1 << 20))
			total += length
			path := []any{}
			for range r.Intn(3) {
				path = append(path, name())
			}
			files = append(files, map[string]any{"length": length, "path": path, "attr": []string{"", "p", "x"}[r.Intn(3)]})
		}
		info["files"] = files
	}
	count := int64(r.Intn(8))
	if piece > 0 && total > 0 && total/piece < 4096 && r.Intn(4) > 0 {
		count = (total + piece - 1) / piece
	}
	hashes := make([]byte, max(0, count*20+int64(r.Intn(8)/7)))
	r.Read(hashes)
	info["pieces"] = string(hashes)
	if r.Intn(6) == 0 {
		info["meta version"] = one(2)
	}
	return info
}
