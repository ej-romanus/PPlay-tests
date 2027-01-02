// Made from engine.go by windows_copy_test.go. Change it there.

// Package ppt streams torrents to a player in the same app, over HTTP on
// 127.0.0.1, with the routes Stremio's core expects of its streaming server.
package ppt

import (
	"context"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"net"
	"net/http"
	"net/netip"
	"net/url"
	"os"
	"path/filepath"
	"runtime/debug"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"

	"github.com/anacrolix/dht/v2"
	"github.com/anacrolix/dht/v2/krpc"
	"github.com/anacrolix/torrent"
	"github.com/anacrolix/torrent/iplist"
	"github.com/anacrolix/torrent/metainfo"
	"golang.org/x/time/rate"
)

type Config struct {
	CacheDir        string   `json:"cacheDir"`
	Token           string   `json:"token"`           // first path segment of every URL
	Port            int      `json:"port"`            // tried first; any free port if taken
	CacheBytes      int64    `json:"cacheBytes"`      // 0 = 2 GiB
	ReadaheadBytes  int64    `json:"readaheadBytes"`  // 0 = 64 MiB
	MaxPeers        int      `json:"maxPeers"`        // 0 = 40
	UploadBytesPerS int64    `json:"uploadBytesPerS"` // 0 = 256 KiB/s, <0 = none
	MetadataSeconds int      `json:"metadataSeconds"` // 0 = 90
	NoDHT           bool     `json:"noDHT"`
	Trackers        []string `json:"trackers"`        // added to every torrent
	AllowLocalPeers bool     `json:"allowLocalPeers"` // tests only
	MemoryLimit     int64    `json:"memoryLimit"`     // Go soft limit, 0 = 128 MiB
}

type Engine struct {
	Port  int
	cfg   Config
	store *pieceStore
	asked requests
	srv   *http.Server
	ctx   context.Context // done once stopped
	quit  context.CancelFunc

	life sync.RWMutex    // held to open or close cl, to drop a torrent, or to change what is sent
	cl   *torrent.Client // nil while nobody plays, so nothing uses the network or wakes the phone

	mu      sync.Mutex
	users   int // requests that need cl
	idle    *time.Timer
	rests   time.Duration // idleAfter when it started
	speed   map[metainfo.Hash]sample
	windows map[*window]struct{}
	raising sync.Mutex               // held while a stream asks for pieces itself. Never taken with mu held
	raised  map[pieceKey]int         // how many streams ask for a piece themselves. Under raising
	broken  map[metainfo.Hash]string // what stopped a torrent's download

	trackers map[metainfo.Hash][]string // from the links. Only the first link's are saved with the torrent
	upload   *rate.Limiter
}

// idleAfter is how long peers are kept once nobody plays, in case a player
// comes back.
var idleAfter = 2 * time.Minute

type sample struct {
	at       time.Time
	down, up int64
	ds, us   float64
}

type window struct {
	ih         metainfo.Hash
	begin, end int
	near       int // how many of its missing pieces come before all others
}

// localRanges blocks peers on the phone itself and on its own network, so a
// peer list can neither reach a device at home nor bring up iOS's local
// network question.
type localRanges struct{}

func (localRanges) NumRanges() int { return 1 }
func (localRanges) Lookup(ip net.IP) (iplist.Range, bool) {
	a, ok := netip.AddrFromSlice(ip)
	return iplist.Range{First: ip, Last: ip, Description: "local"}, !ok || isLocal(a)
}

var cgnat = netip.MustParsePrefix("100.64.0.0/10")

func isLocal(a netip.Addr) bool {
	a = a.Unmap()
	return !a.IsGlobalUnicast() || a.IsPrivate() || cgnat.Contains(a)
}

// publicOnly refuses connections to local addresses once the name is resolved,
// for HTTP trackers and web seeds.
var publicOnly = net.Dialer{Timeout: 15 * time.Second, Control: func(_, addr string, _ syscall.RawConn) error {
	if ap, err := netip.ParseAddrPort(addr); err != nil || isLocal(ap.Addr()) {
		return errors.New("local address refused: " + addr)
	}
	return nil
}}

// publicPackets is the same for UDP trackers.
type publicPackets struct{ net.PacketConn }

func (c publicPackets) WriteTo(b []byte, to net.Addr) (int, error) {
	if ap, err := netip.ParseAddrPort(to.String()); err != nil || isLocal(ap.Addr()) {
		return 0, errors.New("local address refused: " + to.String())
	}
	return c.PacketConn.WriteTo(b, to)
}

func Start(cfg Config) (*Engine, error) {
	if len(cfg.Token) < 16 || strings.ContainsAny(cfg.Token, "/?#%") {
		return nil, errors.New("token must be at least 16 URL-safe characters")
	}
	if cfg.CacheBytes <= 0 {
		cfg.CacheBytes = 2 << 30
	}
	if cfg.ReadaheadBytes <= 0 {
		cfg.ReadaheadBytes = 64 << 20
	}
	cfg.ReadaheadBytes = min(cfg.ReadaheadBytes, cfg.CacheBytes/4)
	if cfg.MaxPeers <= 0 {
		cfg.MaxPeers = 40
	}
	if cfg.MetadataSeconds <= 0 {
		cfg.MetadataSeconds = 90
	}
	if cfg.UploadBytesPerS == 0 {
		cfg.UploadBytesPerS = 256 << 10
	}
	store, err := newPieceStore(cfg.CacheDir, cfg.CacheBytes)
	if err != nil {
		return nil, err
	}

	ln, err := net.Listen("tcp4", fmt.Sprintf("127.0.0.1:%d", cfg.Port))
	if err != nil && cfg.Port != 0 {
		ln, err = net.Listen("tcp4", "127.0.0.1:0")
	}
	if err != nil {
		return nil, err
	}
	ctx, quit := context.WithCancel(context.Background())
	e := &Engine{Port: ln.Addr().(*net.TCPAddr).Port, cfg: cfg, store: store, ctx: ctx, quit: quit, rests: idleAfter,
		speed: map[metainfo.Hash]sample{}, windows: map[*window]struct{}{}, broken: map[metainfo.Hash]string{}, raised: map[pieceKey]int{},
		trackers: map[metainfo.Hash][]string{}, upload: rate.NewLimiter(rate.Limit(max(0, cfg.UploadBytesPerS)), 256<<10)}
	e.idle = time.AfterFunc(time.Hour, e.rest)
	e.idle.Stop()
	store.inWindow, store.evicted = e.inWindow, e.evicted
	e.asked.wanted = e.isNext
	store.evict(0) // the budget may be smaller than last time
	e.srv = &http.Server{
		Handler:           e,
		ReadHeaderTimeout: 10 * time.Second,
		IdleTimeout:       2 * time.Minute,
		BaseContext:       func(net.Listener) context.Context { return ctx },
	}
	go func() { _ = e.srv.Serve(ln) }()
	return e, nil
}

// Stop ends every stream, peer and listener. Finished pieces stay on disk.
func (e *Engine) Stop() {
	e.quit()
	_ = e.srv.Close() // not Shutdown: a paused player would hold it open
	e.idle.Stop()
	e.life.Lock()
	e.closeClient()
	e.life.Unlock()
	e.store.close()
}

// use returns the torrent for ih, adding it if needed, and keeps it until done
// is called. Metadata saved by an earlier run is used, so a restart needs no
// peer to answer first.
func (e *Engine) use(ih metainfo.Hash, trackers []string) (t *torrent.Torrent, done func(), err error) {
	e.life.Lock()
	defer e.life.Unlock()
	if e.ctx.Err() != nil {
		return nil, nil, errors.New("The video engine has stopped.")
	}
	if e.cl == nil {
		cl, err := torrent.NewClient(e.clientConfig())
		if err != nil {
			return nil, nil, err
		}
		e.cl = cl
	}
	e.mu.Lock()
	e.users++
	e.idle.Stop()
	e.mu.Unlock()
	done = func() {
		e.mu.Lock()
		defer e.mu.Unlock()
		if e.users--; e.users == 0 {
			e.idle.Reset(e.rests)
		}
	}
	for _, s := range trackers {
		if !slices.Contains(e.trackers[ih], s) {
			e.trackers[ih] = append(e.trackers[ih], s)
		}
	}
	t, isNew := e.cl.AddTorrentInfoHash(ih)
	if isNew {
		trackers = e.trackers[ih]
		t.SetOnWriteChunkError(func(err error) { e.writeFailed(t, err) })
		if e.cfg.UploadBytesPerS < 0 {
			t.DisallowDataUpload()
		}
		if mi, err := metainfo.LoadFromFile(e.infoPath(ih)); err == nil && mi.HashInfoBytes() == ih {
			_ = t.SetInfoBytes(mi.InfoBytes)
			trackers = append(mi.UpvertedAnnounceList().DistinctValues(), trackers...)
		}
		trackers = append(slices.Clone(trackers), e.cfg.Trackers...)
	}
	e.addTrackers(t, trackers)
	return t, done, nil
}

// rest closes the client once nobody has used it for a while.
func (e *Engine) rest() {
	e.life.Lock()
	defer e.life.Unlock()
	e.mu.Lock()
	users := e.users
	e.mu.Unlock()
	if users == 0 {
		e.closeClient()
		debug.FreeOSMemory()
	}
}

func (e *Engine) nodesPath() string { return filepath.Join(e.cfg.CacheDir, "nodes") }

func (e *Engine) closeClient() {
	if e.cl == nil {
		return
	}
	var nodes []krpc.NodeInfo
	for _, s := range e.cl.DhtServers() {
		if d, ok := s.(torrent.AnacrolixDhtServerWrapper); ok {
			nodes = append(nodes, d.Nodes()...)
		}
	}
	if len(nodes) > 0 {
		_ = dht.WriteNodesToFile(nodes, e.nodesPath())
	}
	e.cl.Close()
	e.cl = nil
}

var publicNodes = dht.GlobalBootstrapAddrs

// dhtStart gives the nodes known last time as well as the public ones, which are
// slow to answer.
func (e *Engine) dhtStart() ([]dht.Addr, error) {
	addrs, err := publicNodes("udp")
	known, _ := dht.ReadNodesFromFile(e.nodesPath())
	for _, n := range known {
		addrs = append(addrs, dht.NewAddr(n.Addr.UDP()))
	}
	if len(addrs) > 0 {
		err = nil
	}
	return addrs, err
}

func (e *Engine) clientConfig() *torrent.ClientConfig {
	cc := torrent.NewDefaultClientConfig()
	cc.DefaultStorage = e.store
	cc.ListenPort, cc.ListenHost = 0, listenHost
	cc.NoDefaultPortForwarding = true // no UPnP multicast
	cc.LocalServiceDiscovery = nil    // no BEP 14 multicast
	cc.AcceptPeerConnections = false  // only dial out
	cc.DisableWebtorrent = true
	cc.NoDHT = e.cfg.NoDHT
	cc.DhtStartingNodes = func(string) dht.StartingNodesGetter { return e.dhtStart }
	cc.ConfigureAnacrolixDhtServer = func(c *dht.ServerConfig) { c.Passive = true } // ask, but serve nobody
	cc.EstablishedConnsPerTorrent = e.cfg.MaxPeers
	cc.HalfOpenConnsPerTorrent = 20
	cc.TotalHalfOpenConns = 40
	cc.TorrentPeersHighWater = 200
	cc.MaxAllocPeerRequestDataPerConn = 256 << 10
	cc.UploadRateLimiter = e.upload
	if !e.cfg.AllowLocalPeers {
		cc.IPBlocklist = localRanges{}
		cc.TrackerDialContext = publicOnly.DialContext
		cc.HTTPDialContext = publicOnly.DialContext
		cc.TrackerListenPacket = func(network, addr string) (net.PacketConn, error) {
			c, err := net.ListenPacket(network, addr)
			return publicPackets{c}, err
		}
	}
	cc.Slogger = slog.New(slog.DiscardHandler)
	cc.StealRequestGrace = time.Hour // requests decides instead: the library's way fetched a sixth twice
	e.asked.install(&cc.Callbacks)
	return cc
}

// SetUpload changes how much is sent to others: bytes a second, or nothing below 0.
func (e *Engine) SetUpload(bytesPerS int64) {
	e.life.Lock()
	defer e.life.Unlock()
	e.cfg.UploadBytesPerS = bytesPerS
	e.upload.SetLimit(rate.Limit(max(0, bytesPerS)))
	if e.cl == nil {
		return
	}
	for _, t := range e.cl.Torrents() {
		if bytesPerS < 0 {
			t.DisallowDataUpload()
		} else {
			t.AllowDataUpload()
		}
	}
}

func (e *Engine) torrent(ih metainfo.Hash) (*torrent.Torrent, bool) {
	e.life.RLock()
	defer e.life.RUnlock()
	if e.cl == nil {
		return nil, false
	}
	return e.cl.Torrent(ih)
}

func (e *Engine) torrents() []*torrent.Torrent {
	e.life.RLock()
	defer e.life.RUnlock()
	if e.cl == nil {
		return nil
	}
	return e.cl.Torrents()
}

// evicted tells the library that a piece is gone from the disk.
func (e *Engine) evicted(k pieceKey) {
	e.life.RLock() // the library panics if the torrent is dropped meanwhile
	defer e.life.RUnlock()
	if e.cl == nil {
		return
	}
	if t, ok := e.cl.Torrent(k.ih); ok && t.Info() != nil {
		t.Piece(k.idx).UpdateCompletion()
	}
}

func (e *Engine) infoPath(ih metainfo.Hash) string {
	return filepath.Join(e.cfg.CacheDir, ih.HexString()+".torrent")
}

func localHost(h string) bool {
	h = strings.ToLower(strings.TrimSuffix(h, "."))
	if a, err := netip.ParseAddr(h); err == nil {
		return isLocal(a)
	}
	return !strings.Contains(h, ".") || strings.HasSuffix(h, ".local") || strings.HasSuffix(h, ".localhost")
}

func (e *Engine) addTrackers(t *torrent.Torrent, trackers []string) {
	var tiers [][]string
	for _, s := range trackers {
		s = strings.TrimSpace(strings.TrimPrefix(strings.TrimSpace(s), "tracker:"))
		l := strings.ToLower(s)
		if u, err := url.Parse(s); err != nil || !e.cfg.AllowLocalPeers && localHost(u.Hostname()) {
			continue
		}
		if strings.HasPrefix(l, "udp://") || strings.HasPrefix(l, "http://") || strings.HasPrefix(l, "https://") {
			tiers = append(tiers, []string{s})
		}
	}
	if len(tiers) > 0 {
		t.AddTrackers(tiers)
	}
}

func (e *Engine) ready(ctx context.Context, t *torrent.Torrent) error {
	ctx, cancel := context.WithTimeout(ctx, time.Duration(e.cfg.MetadataSeconds)*time.Second)
	defer cancel()
	select {
	case <-t.GotInfo():
	case <-ctx.Done():
		return errors.New("Nobody sharing this video answered in time.")
	case <-t.Closed():
		return errors.New("This video was closed.")
	}
	if t.Info().PieceLength <= 0 {
		return errors.New("This torrent is damaged.")
	}
	p := e.infoPath(t.InfoHash())
	if _, err := os.Stat(p); err != nil {
		mi := t.Metainfo()
		if f, err := os.CreateTemp(e.cfg.CacheDir, "info-*"); err == nil {
			werr := mi.Write(f)
			_ = f.Close()
			if werr != nil || os.Rename(f.Name(), p) != nil {
				_ = os.Remove(f.Name())
			}
		}
	}
	return nil
}

func (e *Engine) remove(ih metainfo.Hash) {
	e.life.Lock()
	if e.cl != nil {
		if t, ok := e.cl.Torrent(ih); ok {
			t.Drop()
		}
	}
	e.life.Unlock()
	e.store.forget(ih)
	_ = os.Remove(e.infoPath(ih))
}

// writeFailed frees space if the disk is full, else stops the download, which
// also ends the streams waiting for it. The next request tries again.
func (e *Engine) writeFailed(t *torrent.Torrent, err error) {
	why := "The video couldn’t be saved while downloading."
	if errors.Is(err, syscall.ENOSPC) {
		if e.store.makeRoom() {
			return
		}
		why = "There isn’t enough free space to play this video."
	}
	e.mu.Lock()
	e.broken[t.InfoHash()] = why
	e.mu.Unlock()
	t.DisallowDataDownload()
}

// mend lets a stopped download try again.
func (e *Engine) mend(t *torrent.Torrent) {
	e.mu.Lock()
	delete(e.broken, t.InfoHash())
	e.mu.Unlock()
	t.AllowDataDownload()
}

func (e *Engine) inWindow(k pieceKey) bool {
	e.mu.Lock()
	defer e.mu.Unlock()
	for w := range e.windows {
		if w.ih == k.ih && k.idx >= w.begin && k.idx < w.end {
			return true
		}
	}
	return false
}

// isNext says whether some player reads piece i now or soon.
func (e *Engine) isNext(t *torrent.Torrent, i int) bool {
	const soon = 2 << 20
	e.mu.Lock()
	defer e.mu.Unlock()
	for w := range e.windows {
		if w.ih == t.InfoHash() && i >= w.begin && i <= w.begin+int(soon/t.Info().PieceLength) {
			return true
		}
	}
	return false
}

// stream is one player request: it reads, orders the pieces after its position
// first, and keeps them from being evicted.
type stream struct {
	torrent.Reader
	e        *Engine
	f        *torrent.File
	w        *window
	pos      int64
	from     int64 // where it started reading
	pieceLen int64
	last     int  // the piece pos is in
	fresh    bool // nothing was read here yet
	cut      atomic.Bool
	rescue   atomic.Bool

	steering sync.Mutex
	raised   map[int]torrent.PiecePriority // the pieces it asked for itself. nil once closed
	stop     chan struct{}
}

func (e *Engine) open(ctx context.Context, f *torrent.File) *stream {
	r := f.NewReader()
	r.SetContext(ctx)
	s := &stream{Reader: r, e: e, f: f, w: &window{ih: f.Torrent().InfoHash()}, pieceLen: f.Torrent().Info().PieceLength, last: -1,
		raised: map[int]torrent.PiecePriority{}, stop: make(chan struct{})}
	e.mu.Lock()
	e.windows[s.w] = struct{}{}
	e.mu.Unlock()
	s.moved()
	r.SetReadaheadFunc(s.readahead)
	go s.steer()
	return s
}

// readahead starts small, or the pieces after the one a seek needs share the
// line with it, then grows four bytes for each byte played. The library calls it
// on every move with its lock held, just before asking for the new pieces.
func (s *stream) readahead(c torrent.ReadaheadContext) int64 {
	piece := int((s.f.Offset() + c.CurrentPos) / s.pieceLen)
	if s.cut.Swap(false) && !s.f.Torrent().Piece(piece).Storage().Completion().Complete {
		s.e.asked.cut(s.f.Torrent(), piece)
	}
	if s.rescue.Swap(false) {
		s.e.asked.rescue(s.f.Torrent(), piece)
	}
	return min(s.e.cfg.ReadaheadBytes, 1<<20+4*(c.CurrentPos-c.ContiguousReadStartPos))
}

func (s *stream) moved() {
	i := int((s.f.Offset() + s.pos) / s.pieceLen)
	if i == s.last {
		return
	}
	s.last = i
	s.e.store.touch(pieceKey{s.w.ih, i})
	s.e.mu.Lock()
	s.w.begin, s.w.end = i, i+int(s.e.cfg.ReadaheadBytes/s.pieceLen)+2
	s.w.near = max(1, int(min(near, 1<<20+4*(s.pos-s.from))/s.pieceLen)) // see readahead
	s.e.mu.Unlock()
	s.raise()
}

// steer keeps what comes next in front while the player reads nothing, as when it
// is paused.
func (s *stream) steer() {
	for {
		select {
		case <-s.stop:
			return
		case <-time.After(500 * time.Millisecond):
			s.raise()
		}
	}
}

// near is how much is fetched before anything further on: the first bytes that
// aren't here yet. Of the rest the library takes what the fewest peers have first,
// so on a slow line the film would wait for a piece while others came that are
// played minutes later.
const near = 4 << 20

// raise asks for the nearest missing pieces first, and for those that a reader
// forgets. It stops at the sum of the files' lengths, but in a v2 torrent every
// file starts on a piece of its own, so the last files lie past that.
func (s *stream) raise() {
	s.steering.Lock()
	defer s.steering.Unlock()
	t := s.f.Torrent()
	if s.raised == nil {
		return
	}
	want := map[int]torrent.PiecePriority{}
	s.e.mu.Lock()
	begin, end, near := s.w.begin, min(s.w.end, s.f.EndPieceIndex()), s.w.near
	s.e.mu.Unlock()
	if t.Info().FilesArePieceAligned() && int64(end)*s.pieceLen > t.Length() {
		for i := begin; i < end; i++ {
			want[i] = torrent.PiecePriorityReadahead
		}
		want[begin] = torrent.PiecePriorityNow
	}
	missing := s.e.store.missing(s.w.ih, begin, end)
	for i := missing; i < min(end, missing+near); i++ {
		want[i] = max(want[i], torrent.PiecePriorityNext)
	}
	s.want(want)
}

// want replaces the pieces this stream asks for. Called with steering held.
func (s *stream) want(want map[int]torrent.PiecePriority) {
	t := s.f.Torrent()
	s.e.life.RLock() // the library panics if the torrent is dropped meanwhile
	defer s.e.life.RUnlock()
	gone := false
	select {
	case <-t.Closed():
		gone = true
	default:
	}
	s.e.raising.Lock() // so that no piece is dropped just after another stream asked for it
	defer s.e.raising.Unlock()
	for i := range s.raised {
		if _, still := want[i]; still {
			continue
		}
		k := pieceKey{s.w.ih, i}
		if s.e.raised[k]--; s.e.raised[k] <= 0 {
			delete(s.e.raised, k)
			if !gone {
				t.CancelPieces(i, i+1)
			}
		}
	}
	for i, priority := range want {
		before, had := s.raised[i]
		if !had {
			s.e.raised[pieceKey{s.w.ih, i}]++
		}
		if before != priority && !gone {
			t.Piece(i).SetPriority(priority)
		}
	}
	s.raised = want
}

const patience = 300 * time.Millisecond

func (s *stream) Read(b []byte) (int, error) {
	s.cut.Store(s.fresh)
	s.fresh = false
	done := make(chan struct{})
	waiting := time.AfterFunc(patience, func() {
		for {
			s.rescue.Store(true)
			s.SetReadaheadFunc(s.readahead) // calls it now
			select {
			case <-done:
				return
			case <-time.After(patience):
			}
		}
	})
	n, err := s.Reader.Read(b)
	waiting.Stop()
	close(done)
	s.pos += int64(n)
	s.moved()
	return n, err
}

func (s *stream) Seek(off int64, whence int) (int64, error) {
	p, err := s.Reader.Seek(off, whence)
	if err == nil && whence != io.SeekEnd { // ServeContent seeks to the end only to learn the size
		s.pos, s.from, s.fresh = p, p, true
		s.moved()
	}
	return p, err
}

func (s *stream) Close() error {
	close(s.stop)
	s.steering.Lock()
	s.e.mu.Lock()
	delete(s.e.windows, s.w)
	s.e.mu.Unlock()
	s.want(nil)
	s.steering.Unlock()
	return s.Reader.Close()
}
