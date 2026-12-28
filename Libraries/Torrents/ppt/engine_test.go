package ppt

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"io/fs"
	"math/rand"
	"net"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"syscall"
	"testing"
	"time"

	"github.com/anacrolix/dht/v2"
	"github.com/anacrolix/dht/v2/krpc"
	peer_store "github.com/anacrolix/dht/v2/peer-store"
	"github.com/anacrolix/torrent"
	"github.com/anacrolix/torrent/bencode"
	"github.com/anacrolix/torrent/metainfo"
	"pplay/torrents/swarm"
)

const (
	token     = "0123456789abcdef"
	pieceSize = 256 << 10
)

var (
	film   = make([]byte, 24<<20)
	mi     *metainfo.MetaInfo
	seeder netip.AddrPort
)

func TestMain(m *testing.M) {
	os.Exit(func() int {
		dir, err := os.MkdirTemp("", "pptorrent")
		if err != nil {
			panic(err)
		}
		defer os.RemoveAll(dir)
		rand.New(rand.NewSource(1)).Read(film)
		file := filepath.Join(dir, "film.mkv")
		if err := os.WriteFile(file, film, 0o600); err != nil {
			panic(err)
		}
		if mi, err = swarm.Torrent(file, pieceSize, ""); err != nil {
			panic(err)
		}
		var stop func()
		if seeder, stop, err = swarm.Seed(mi, file, 0); err != nil {
			panic(err)
		}
		defer stop()
		return m.Run()
	}())
}

type player struct {
	*testing.T
	*Engine
}

func start(t *testing.T, c Config) player {
	t.Helper()
	if c.CacheDir == "" {
		c.CacheDir = t.TempDir()
	}
	c.Token, c.AllowLocalPeers = token, true
	e, err := Start(c)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		if e.ctx.Err() == nil {
			e.Stop()
		}
	})
	return player{t, e}
}

func (p player) url(path string) string {
	return fmt.Sprintf("http://127.0.0.1:%d/%s/%s", p.Port, token, path)
}

func (p player) film() string { return p.url(mi.HashInfoBytes().HexString() + "/0") }

// create finds peers through a tracker, as the app has it done.
func (p player) create(peers ...netip.AddrPort) map[string]any {
	p.Helper()
	tracker := httptest.NewServer(swarm.Tracker(peers...))
	p.Cleanup(tracker.Close)
	body := fmt.Sprintf(`{"peerSearch":{"sources":["tracker:%s/announce"]},"guessFileIdx":{}}`, tracker.URL)
	r, err := http.Post(p.url(mi.HashInfoBytes().HexString()+"/create"), "application/json", strings.NewReader(body))
	if err != nil {
		p.Fatal(err)
	}
	defer r.Body.Close()
	var reply map[string]any
	if err := json.NewDecoder(r.Body).Decode(&reply); err != nil || r.StatusCode != 200 {
		p.Fatal(r.StatusCode, reply, err)
	}
	return reply
}

func (p player) get(url, span string) *http.Response {
	p.Helper()
	req, _ := http.NewRequest("GET", url, nil)
	if span != "" {
		req.Header.Set("Range", "bytes="+span)
	}
	r, err := http.DefaultClient.Do(req)
	if err != nil {
		p.Fatal(err)
	}
	p.Cleanup(func() { r.Body.Close() })
	return r
}

// In a torrent with v2 info every file starts on a piece of its own.
func TestSeasonInV2(t *testing.T) {
	const episodes, size = 6, 4*pieceSize + 1000
	root := filepath.Join(t.TempDir(), "Season")
	if err := os.Mkdir(root, 0o700); err != nil {
		t.Fatal(err)
	}
	episode := func(i int) []byte { return film[i*size : (i+1)*size] }
	for i := range episodes {
		if err := os.WriteFile(filepath.Join(root, fmt.Sprintf("E%d.mkv", i+1)), episode(i), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	info := metainfo.Info{PieceLength: pieceSize}
	layers, err := info.BuildHybridFromFilePath(root)
	if err != nil {
		t.Fatal(err)
	}
	season := &metainfo.MetaInfo{InfoBytes: bencode.MustMarshal(&info), PieceLayers: layers}
	addr, stop, err := swarm.Seed(season, root, 0)
	if err != nil {
		t.Fatal(err)
	}
	defer stop()
	tracker := httptest.NewServer(swarm.Tracker(addr))
	defer tracker.Close()

	p := start(t, Config{NoDHT: true})
	hash := season.HashInfoBytes().HexString()
	body := fmt.Sprintf(`{"peerSearch":{"sources":["tracker:%s/announce"]},"guessFileIdx":{}}`, tracker.URL)
	r, err := http.Post(p.url(hash+"/create"), "application/json", strings.NewReader(body))
	if err != nil {
		t.Fatal(err)
	}
	r.Body.Close()
	client := http.Client{Timeout: 10 * time.Second}
	// Add-ons number the files as v1 has them: with one of padding after each episode but the last.
	if len(info.Files) != 2*episodes-1 || info.Files[2].Path[0] != "E2.mkv" {
		t.Fatal(info.Files)
	}
	var listed struct{ Files []struct{ Name string } }
	if err := json.NewDecoder(p.get(p.url(hash+"/stats.json"), "").Body).Decode(&listed); err != nil || len(listed.Files) != len(info.Files) || listed.Files[4].Name != "E3.mkv" {
		t.Error(listed, err)
	}
	if got := p.get(p.url(hash+"/1"), "").StatusCode; got != 404 {
		t.Error("padding played:", got)
	}
	for _, i := range []int{episodes - 1, 0, episodes - 2} {
		for _, off := range []int{size - 1000, 0, size / 2} { // the end first, as for an index
			req, _ := http.NewRequest("GET", p.url(fmt.Sprintf("%s/%d", hash, 2*i)), nil)
			req.Header.Set("Range", fmt.Sprintf("bytes=%d-", off))
			r, err := client.Do(req)
			if err != nil {
				t.Fatalf("episode %d from %d: %v", i+1, off, err)
			}
			b, err := io.ReadAll(r.Body)
			r.Body.Close()
			if err != nil || !bytes.Equal(b, episode(i)[off:]) {
				t.Fatalf("episode %d from %d: %d bytes, %v", i+1, off, len(b), err)
			}
		}
	}
}

// play reads n bytes from off, checks them, closes and returns how long it took.
func (p player) play(off, n int) time.Duration {
	p.Helper()
	begin := time.Now()
	r := p.get(p.film(), fmt.Sprintf("%d-", off))
	b := make([]byte, n)
	if _, err := io.ReadFull(r.Body, b); err != nil || !bytes.Equal(b, film[off:off+n]) {
		p.Fatalf("%d bytes from %d: wrong bytes or %v", n, off, err)
	}
	r.Body.Close()
	return time.Since(begin)
}

func (p player) stats() (s struct {
	Name       string
	Error      string
	Downloaded int64
	Uploaded   int64
}) {
	p.Helper()
	if err := json.NewDecoder(p.get(p.film()+"/stats.json", "").Body).Decode(&s); err != nil {
		p.Fatal(err)
	}
	return s
}

func onDisk(dir string) (size int64, parts int) {
	_ = filepath.WalkDir(dir, func(path string, d fs.DirEntry, err error) error {
		if err == nil && !d.IsDir() {
			if fi, err := d.Info(); err == nil {
				size += fi.Size()
			}
			if filepath.Ext(path) == ".part" {
				parts++
			}
		}
		return nil
	})
	return size, parts
}

func eventually(t *testing.T, what string, ok func() bool) {
	t.Helper()
	for range 250 {
		if ok() {
			return
		}
		time.Sleep(20 * time.Millisecond)
	}
	t.Fatal("never: " + what)
}

func TestRanges(t *testing.T) {
	p := start(t, Config{NoDHT: true})
	if s := p.create(seeder); s["guessedFileIdx"] != 0.0 || s["name"] != "film.mkv" {
		t.Error(s)
	}
	last := len(film) - 1
	for _, c := range []struct {
		span        string
		code        int
		first, last int
	}{
		{"", 200, 0, last},
		{"0-0", 206, 0, 0},
		{"1000000-1999999", 206, 1000000, 1999999},
		{"-70000", 206, last - 69999, last},
		{fmt.Sprint(last, "-"), 206, last, last},
	} {
		r := p.get(p.film(), c.span)
		b, err := io.ReadAll(r.Body)
		if r.StatusCode != c.code || err != nil || !bytes.Equal(b, film[c.first:c.last+1]) {
			t.Errorf("%q: %d, %d bytes, %v", c.span, r.StatusCode, len(b), err)
		}
	}
	web, _ := http.NewRequest("GET", p.url("heartbeat"), nil)
	web.Header.Set("Origin", "https://example.com")
	r, err := http.DefaultClient.Do(web)
	if err != nil || r.StatusCode != 403 {
		t.Error("a web page got in", r, err)
	}
	for url, code := range map[string]int{
		p.film() + "9":     404,
		p.url("heartbeat"): 200,
		strings.Replace(p.film(), token, "fedcba9876543210", 1): 404,
	} {
		if got := p.get(url, "").StatusCode; got != code {
			t.Error(url, got)
		}
	}
	if got := p.get(p.film(), fmt.Sprint(len(film), "-")).StatusCode; got != 416 {
		t.Error("past the end:", got)
	}
}

func line(t *testing.T, bytesPerS int) netip.AddrPort { return lineTo(t, seeder, bytesPerS) }

func lineTo(t *testing.T, peer netip.AddrPort, bytesPerS int) netip.AddrPort {
	t.Helper()
	peer, stop, err := swarm.Line(peer, 0, bytesPerS)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(stop)
	return peer
}

// A piece takes 65 ms here and a round trip 80. Without requests.go the seeks
// take over a second.
func TestSeek(t *testing.T) {
	p := start(t, Config{NoDHT: true})
	p.create(line(t, 4<<20))
	p.play(0, 4<<20)
	for _, mb := range []int{12, 20, 8, 16} {
		if d := p.play(mb<<20, 1000); d > 700*time.Millisecond {
			t.Errorf("a seek to %d MB took %v", mb, d)
		}
		p.play(mb<<20, 1<<20)
	}
}

func TestPeersAddUp(t *testing.T) {
	p := start(t, Config{NoDHT: true})
	p.create(line(t, 3<<20), line(t, 3<<20), line(t, 3<<20), line(t, 10<<10))
	p.play(0, 1) // meets the slow peer
	if d := p.play(0, len(film)); d > 5*time.Second {
		t.Errorf("24 MB at 9 MB/s took %v", d)
	}
}

// A quick peer is no reason to hang up on a slow one that is alone in having the piece.
func TestOnlySlowPeerHasIt(t *testing.T) {
	file := filepath.Join(t.TempDir(), "film.mkv")
	begin := append(bytes.Clone(film[:len(film)/2]), make([]byte, len(film)/2)...)
	if err := os.WriteFile(file, begin, 0o600); err != nil {
		t.Fatal(err)
	}
	partial, stop, err := swarm.Seed(mi, file, 0)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(stop)
	p := start(t, Config{NoDHT: true, ReadaheadBytes: pieceSize})
	p.create(lineTo(t, partial, 4<<20), line(t, 40<<10))
	p.play(0, 1<<20)
	if d := p.play(len(film)/2, 1000); d > 12*time.Second {
		t.Errorf("a piece of 6 seconds took %v", d)
	}
}

// uneven starts a player with a peer that has the whole film, and one half as quick that has only the first bytes of it.
func (p player) uneven(has, rate int) {
	p.Helper()
	file := filepath.Join(p.TempDir(), "film.mkv")
	begin := append(bytes.Clone(film[:has]), make([]byte, len(film)-has)...)
	if err := os.WriteFile(file, begin, 0o600); err != nil {
		p.Fatal(err)
	}
	partial, stop, err := swarm.Seed(mi, file, 0)
	if err != nil {
		p.Fatal(err)
	}
	p.Cleanup(stop)
	p.create(line(p.T, rate), lineTo(p.T, partial, rate/2))
}

// What only one peer has isn't fetched ahead of what is needed next, though the library likes rare pieces best.
func TestNearComesBeforeRare(t *testing.T) {
	p := start(t, Config{NoDHT: true})
	p.uneven(12<<20, 1<<20)
	if d := p.play(0, 10<<20); d > 9*time.Second {
		t.Errorf("10 MB at 1.5 MB/s took %v", d)
	}
}

// Whoever pauses to let a film load gets the part that comes next.
func TestLoadsInOrderWhilePaused(t *testing.T) {
	p := start(t, Config{NoDHT: true})
	p.uneven(18<<20, 3<<20)
	r := p.get(p.film(), "0-")
	if _, err := io.ReadFull(r.Body, make([]byte, 1<<20)); err != nil {
		t.Fatal(err)
	}
	const pieces = 17 << 20 / pieceSize
	begin := time.Now()
	for p.store.missing(mi.HashInfoBytes(), 0, pieces) < pieces {
		if time.Since(begin) > 15*time.Second {
			t.Fatal("what comes next never came")
		}
		time.Sleep(50 * time.Millisecond)
	}
	early := 0
	for i := 18 << 20 / pieceSize; i < len(film)/pieceSize; i++ {
		if p.store.missing(mi.HashInfoBytes(), i, i+1) > i {
			early++
		}
	}
	if early > 12 {
		t.Errorf("%d of the last 24 pieces came first", early)
	}
}

// quick starts a player with a quick peer, which it can have refuse, and four slow ones.
func (p player) quick(slow int) (refuse func()) {
	p.Helper()
	file := filepath.Join(p.TempDir(), "film.mkv")
	if err := os.WriteFile(file, film, 0o600); err != nil {
		p.Fatal(err)
	}
	addr, sharing, stop, err := swarm.Peer(mi, file, 0)
	if err != nil {
		p.Fatal(err)
	}
	p.Cleanup(stop)
	peers := []netip.AddrPort{lineTo(p.T, addr, 8<<20)}
	for range 4 {
		peers = append(peers, line(p.T, slow))
	}
	p.create(peers...)
	return sharing.DisallowDataUpload
}

// Peers take turns in whom they send to. One that has stopped is no help, however quick it was.
func TestQuickPeerStopsSending(t *testing.T) {
	p := start(t, Config{NoDHT: true, ReadaheadBytes: 1 << 20})
	refuse := p.quick(100 << 10)
	p.play(0, 1<<20)
	refuse()
	time.Sleep(300 * time.Millisecond)
	if d := p.play(12<<20, 1<<20); d > 9*time.Second {
		t.Errorf("1 MB at 400 KB/s took %v", d)
	}
}

// Peers that were too slow beside a quick one are welcome again once that one stops.
func TestSlowPeersComeBack(t *testing.T) {
	p := start(t, Config{NoDHT: true, ReadaheadBytes: 4 << 20})
	refuse := p.quick(20 << 10)
	p.play(0, 12<<20)
	eventually(t, "a slow peer left", func() bool { return p.torrents()[0].Stats().ActivePeers < 3 })
	refuse()
	go func() {
		if r, err := http.Get(p.film()); err == nil {
			_, _ = io.Copy(io.Discard, r.Body)
			r.Body.Close()
		}
	}()
	eventually(t, "they came back", func() bool { return p.torrents()[0].Stats().ActivePeers >= 4 })
}

func (p player) span(off, n int) {
	p.Helper()
	r := p.get(p.film(), fmt.Sprintf("%d-%d", off, off+n-1))
	if b, err := io.ReadAll(r.Body); err != nil || !bytes.Equal(b, film[off:off+n]) {
		p.Fatal(len(b), err)
	}
}

// Apple's player asks for a film in parts, and mpv opens it while its start is still being read.
func TestNothingIsFetchedTwice(t *testing.T) {
	const most = 26 << 20
	p := start(t, Config{NoDHT: true})
	p.create(line(t, 2<<20), line(t, 2<<20), line(t, 2<<20))
	for off := 0; off < len(film); off += 1 << 20 {
		p.span(off, 1<<20)
	}
	if s := p.stats(); s.Downloaded > most {
		t.Errorf("%d MB for parts of a film of 24", s.Downloaded>>20)
	}

	p = start(t, Config{NoDHT: true})
	p.create(line(t, 2<<20), line(t, 2<<20), line(t, 2<<20))
	p.span(0, 1)
	stop, done := make(chan struct{}), make(chan struct{})
	go func() {
		defer close(done)
		for i := 0; ; i++ {
			select {
			case <-stop:
				return
			case <-time.After(20 * time.Millisecond):
				p.span(20<<20+i%8*(300<<10), 1000)
			}
		}
	}()
	p.span(0, 16<<20)
	close(stop)
	<-done
	if s := p.stats(); s.Downloaded > most {
		t.Errorf("%d MB for two readers of a film of 24", s.Downloaded>>20)
	}
}

// FFmpeg closes the old connection only when the new one has answered.
func TestAnswersBeforeTheFilmComes(t *testing.T) {
	p := start(t, Config{NoDHT: true})
	p.create(line(t, 100<<10))
	begin := time.Now()
	r := p.get(p.film(), "12000000-")
	if d := time.Since(begin); d > 500*time.Millisecond || r.StatusCode != 206 {
		t.Errorf("answered %d after %v", r.StatusCode, d)
	}
}

func TestUploadCanBeSwitched(t *testing.T) {
	half := append(bytes.Clone(film[:len(film)/2]), make([]byte, len(film)/2)...)
	file := filepath.Join(t.TempDir(), "film.mkv")
	if err := os.WriteFile(file, half, 0o600); err != nil {
		t.Fatal(err)
	}
	addr, other, stop, err := swarm.Peer(mi, file, 0)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(stop)
	p := start(t, Config{NoDHT: true, UploadBytesPerS: -1})
	p.create(line(t, 1<<20), lineTo(t, addr, 1<<20))
	p.play(len(film)/2, 1<<20) // what the other one lacks
	go func() {                // and something it has, because only those who give get
		if r, err := http.Get(p.film()); err == nil {
			_, _ = io.Copy(io.Discard, r.Body)
			r.Body.Close()
		}
	}()
	other.DownloadAll()
	time.Sleep(time.Second)
	if s := p.stats(); s.Uploaded != 0 {
		t.Errorf("sent %d bytes before it might", s.Uploaded)
	}
	p.SetUpload(1 << 20)
	eventually(t, "something sent", func() bool { return p.stats().Uploaded > 0 })
	p.SetUpload(-1)
	time.Sleep(300 * time.Millisecond)
	sent := p.stats().Uploaded
	time.Sleep(500 * time.Millisecond)
	if s := p.stats(); s.Uploaded != sent {
		t.Errorf("sent %d more bytes", s.Uploaded-sent)
	}
}

func TestBudget(t *testing.T) {
	const budget = 8 << 20
	dir := t.TempDir()
	p := start(t, Config{CacheDir: dir, CacheBytes: budget, NoDHT: true})
	p.create(seeder)
	var most atomic.Int64
	done := make(chan struct{})
	go func() {
		defer close(done)
		for p.ctx.Err() == nil {
			size, _ := onDisk(dir)
			most.Store(max(most.Load(), size))
			time.Sleep(5 * time.Millisecond)
		}
	}()
	p.play(0, len(film))
	p.play(0, 1<<20)
	p.Stop()
	<-done
	if most.Load() > budget+4*pieceSize {
		t.Errorf("%d bytes on disk", most.Load())
	}
}

func TestUnfinishedPiecesAreEvicted(t *testing.T) {
	dir := t.TempDir()
	s, err := newPieceStore(dir, 2*pieceSize)
	if err != nil {
		t.Fatal(err)
	}
	playing := pieceKey{mi.HashInfoBytes(), 0}
	s.inWindow, s.evicted = func(k pieceKey) bool { return k == playing }, func(pieceKey) {}
	info, _ := mi.UnmarshalInfo()
	ti, err := s.OpenTorrent(context.Background(), &info, mi.HashInfoBytes())
	if err != nil {
		t.Fatal(err)
	}
	for i := range 6 {
		if _, err := ti.Piece(info.Piece(i)).WriteAt(film[:100], 0); err != nil {
			t.Fatal(err)
		}
	}
	if _, parts := onDisk(dir); parts != 2 || s.used != 2*pieceSize {
		t.Errorf("%d unfinished pieces left, %d bytes counted", parts, s.used)
	}
	// A piece that lost its first half must not be read as if it were whole.
	gone := ti.Piece(info.Piece(1))
	if _, err := gone.WriteAt(film[100:200], 100); err != nil {
		t.Fatal(err)
	}
	if _, err := gone.ReadAt(make([]byte, 10), 0); err != errTorn {
		t.Error(err)
	}
}

// A full cache isn't sorted again for every new piece.
func TestMakesRoomForSeveral(t *testing.T) {
	const pieces = 256
	s, err := newPieceStore(t.TempDir(), pieces*100)
	if err != nil {
		t.Fatal(err)
	}
	s.inWindow, s.evicted = func(pieceKey) bool { return false }, func(pieceKey) {}
	for i := range pieces + 1 {
		s.stamp[pieceKey{mi.HashInfoBytes(), i}] = &pieceRec{size: 100, last: time.Unix(int64(i), 0), complete: true}
		s.used += 100
	}
	s.evict(0)
	if left := len(s.stamp); left != pieces-pieces/32 || s.stamp[pieceKey{mi.HashInfoBytes(), pieces}] == nil {
		t.Errorf("%d pieces left", left)
	}
}

func TestRestartFromCache(t *testing.T) {
	dir := t.TempDir()
	p := start(t, Config{CacheDir: dir, NoDHT: true})
	p.create(seeder)
	p.play(0, len(film))
	p.Stop()
	p = start(t, Config{CacheDir: dir, NoDHT: true})
	p.play(5<<20, 10<<20) // no peers
}

func TestLocalPeersRefused(t *testing.T) {
	l, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer l.Close()
	var calls atomic.Int32
	go func() {
		for {
			c, err := l.Accept()
			if err != nil {
				return
			}
			calls.Add(1)
			c.Close()
		}
	}()
	e, err := Start(Config{CacheDir: t.TempDir(), Token: token, NoDHT: true})
	if err != nil {
		t.Fatal(err)
	}
	defer e.Stop()
	a := l.Addr().String()
	tor, done, err := e.use(mi.HashInfoBytes(), []string{"http://" + a + "/announce"})
	if err != nil {
		t.Fatal(err)
	}
	defer done()
	tor.AddTrackers([][]string{{"http://" + a + "/announce"}}) // past our own check
	tor.AddPeers([]torrent.PeerInfo{{Addr: l.Addr()}})
	time.Sleep(500 * time.Millisecond)
	if n := calls.Load(); n > 0 {
		t.Errorf("reached %d times", n)
	}
	for s, local := range map[string]bool{"192.168.1.2": true, "10.0.0.1": true, "169.254.1.1": true, "100.64.0.1": true,
		"::1": true, "fe80::1": true, "fd00::1": true, "::ffff:192.168.1.2": true, "224.0.0.251": true, "1.1.1.1": false} {
		if isLocal(netip.MustParseAddr(s)) != local {
			t.Error(s)
		}
	}
}

// A name is only known to be local once it is looked up.
func TestLocalNamesOfTrackersRefused(t *testing.T) {
	inside, err := net.ListenPacket("udp4", "127.0.0.1:0")
	if err != nil {
		t.Skip("no UDP here: ", err)
	}
	defer inside.Close()
	c := (&Engine{}).clientConfig()
	conn, err := c.TrackerListenPacket("udp", ":0")
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	if _, err := conn.WriteTo([]byte("hello"), inside.LocalAddr()); err == nil {
		t.Error("sent to a local address")
	}
	if _, err := conn.WriteTo([]byte("hello"), &net.UDPAddr{IP: net.IPv4(192, 168, 1, 1), Port: 9}); err == nil {
		t.Error("sent to a private address")
	}
}

func TestStopWhilePlaying(t *testing.T) {
	p := start(t, Config{NoDHT: true})
	p.create(line(t, 1<<20))
	r := p.get(p.film(), "")
	if _, err := io.ReadFull(r.Body, make([]byte, 1000)); err != nil {
		t.Fatal(err)
	}
	begin := time.Now()
	p.Stop()
	if d := time.Since(begin); d > time.Second {
		t.Error("took", d)
	}
	if _, err := io.Copy(io.Discard, r.Body); err == nil {
		t.Error("the stream ended as if complete")
	}
}

func TestDiskFull(t *testing.T) {
	p := start(t, Config{NoDHT: true})
	var full atomic.Bool
	var writes atomic.Int32
	p.store.write = func(f *os.File, b []byte, off int64) (int, error) {
		writes.Add(1)
		if full.Load() {
			return 0, &os.PathError{Op: "write", Path: f.Name(), Err: syscall.ENOSPC}
		}
		return f.WriteAt(b, off)
	}
	full.Store(true)
	p.create(seeder)
	if n, err := io.Copy(io.Discard, p.get(p.film(), "").Body); err == nil {
		t.Error("no error after", n)
	}
	if s := p.stats(); !strings.Contains(s.Error, "free space") {
		t.Errorf("%+v", s)
	}
	time.Sleep(100 * time.Millisecond)
	n := writes.Load()
	time.Sleep(300 * time.Millisecond)
	if writes.Load() != n {
		t.Error("still writing")
	}
	full.Store(false)
	p.play(0, 1<<20)
	if s := p.stats(); s.Error != "" {
		t.Error(s.Error)
	}
	// With something to delete, the film goes on.
	p.play(16<<20, 8<<20)
	full.Store(true)
	time.AfterFunc(200*time.Millisecond, func() { full.Store(false) })
	p.store.mu.Lock()
	p.store.roomAt = time.Time{}
	p.store.mu.Unlock()
	p.play(4<<20, 4<<20)
}

// Nothing is fetched or sent once the player leaves, and later the client goes.
func TestIdle(t *testing.T) {
	defer func(d time.Duration) { idleAfter = d }(idleAfter)
	idleAfter = 1500 * time.Millisecond
	p := start(t, Config{NoDHT: true})
	p.create(line(t, 4<<20))
	p.play(0, 2<<20)
	time.Sleep(500 * time.Millisecond) // what was already on its way
	a := p.stats()
	time.Sleep(500 * time.Millisecond)
	if b := p.stats(); b != a || a.Downloaded == 0 || a.Uploaded != 0 {
		t.Errorf("%+v then %+v", a, b)
	}
	eventually(t, "the client closed", func() bool { return len(p.torrents()) == 0 })
	p.play(1<<20, 1000)
}

// A newer link's trackers are still asked after a rest, not only those saved with the first.
func TestTrackersSurviveARest(t *testing.T) {
	defer func(d time.Duration) { idleAfter = d }(idleAfter)
	idleAfter = 200 * time.Millisecond
	p := start(t, Config{NoDHT: true})
	p.create(seeder)
	p.create(seeder)
	known := func() int { m := p.torrents()[0].Metainfo(); return len(m.UpvertedAnnounceList().DistinctValues()) }
	if n := known(); n != 2 {
		t.Fatal(n)
	}
	eventually(t, "the client closed", func() bool { return len(p.torrents()) == 0 })
	p.play(0, 1000)
	if n := known(); n != 2 {
		t.Errorf("%d trackers left", n)
	}
}

func TestDHT(t *testing.T) {
	defer func(f func(string) ([]dht.Addr, error)) { publicNodes = f }(publicNodes)
	publicNodes = func(string) ([]dht.Addr, error) { return nil, nil }
	udp, err := net.ListenPacket("udp4", "127.0.0.1:0")
	if err != nil {
		t.Skip("no UDP here: ", err)
	}
	peers := &peer_store.InMemory{}
	peers.AddPeer(peer_store.InfoHash(mi.HashInfoBytes()), krpc.NodeAddr{IP: seeder.Addr().AsSlice(), Port: int(seeder.Port())})
	c := dht.NewDefaultServerConfig()
	c.Conn, c.PeerStore = udp, peers
	c.StartingNodes = func() ([]dht.Addr, error) { return nil, nil }
	node, err := dht.NewServer(c)
	if err != nil {
		t.Fatal(err)
	}
	defer node.Close()

	dir := t.TempDir()
	nodes := []krpc.NodeInfo{{ID: node.ID(), Addr: krpc.NodeAddr{IP: net.IPv4(127, 0, 0, 1), Port: udp.LocalAddr().(*net.UDPAddr).Port}}}
	if err := dht.WriteNodesToFile(nodes, filepath.Join(dir, "nodes")); err != nil {
		t.Fatal(err)
	}
	p := start(t, Config{CacheDir: dir, MetadataSeconds: 10})
	p.create()
	p.play(0, 1<<20)
	_ = os.Remove(p.nodesPath())
	p.Stop()
	if known, err := dht.ReadNodesFromFile(p.nodesPath()); err != nil || len(known) == 0 {
		t.Error("nodes not kept", known, err)
	}
}
