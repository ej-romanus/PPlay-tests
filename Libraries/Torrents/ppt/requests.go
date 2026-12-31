package ppt

import (
	"reflect"
	"slices"
	"sync"
	"time"
	"unsafe"

	"github.com/anacrolix/torrent"
	pp "github.com/anacrolix/torrent/peer_protocol"
)

// The library asks a peer for more only once everything it asked for before has
// arrived. That leaves the line idle for a round trip after every batch, and a
// seek has to wait for the old batch. It has no setting for either, so requests
// tops each peer up in time and takes back what a seek made useless, using
// five of the library's private names. go.mod pins its version, and the build
// or TestSeek fails if an update moves them.

//go:linkname updateRequests github.com/anacrolix/torrent.(*PeerConn).onNeedUpdateRequests
func updateRequests(c *torrent.PeerConn, reason string)

//go:linkname cancelRequest github.com/anacrolix/torrent.(*Torrent).cancelRequest
func cancelRequest(t *torrent.Torrent, r torrent.RequestIndex) *torrent.PeerConn

//go:linkname hangUp github.com/anacrolix/torrent.(*PeerConn).drop
func hangUp(c *torrent.PeerConn)

//go:linkname has github.com/anacrolix/torrent.(*PeerConn).peerHasPiece
func has(c *torrent.PeerConn, piece int) bool

var peakRequests = func() uintptr {
	f, ok := reflect.TypeFor[torrent.PeerConn]().FieldByName("peakRequests")
	if !ok || f.Type.Kind() != reflect.Int {
		panic("peakRequests has moved")
	}
	return f.Offset
}()

const (
	chunkSize = 16 << 10
	// A peer is asked for what it can send in this time plus a round trip.
	queueTime = 150 * time.Millisecond
	fewest    = 2    // requests waiting at the slowest peer
	most      = 1024 // and at the quickest
	// Before anything is known about a peer. What it is asked for keeps coming after
	// a seek, even if cancelled, and at 40 KB/s each of these takes 0.4 seconds.
	firstTarget = 12
)

// requests follows what each peer has been asked for. Its callbacks run with
// the library's lock held; cut and rescue must be called with it.
type requests struct {
	mu     sync.Mutex
	peers  map[*torrent.PeerConn]*peer
	wanted func(*torrent.Torrent, int) bool // pieces that some player is about to read
}

type peer struct {
	sends     bool               // it has not stopped sending to us ("choked" us), as every peer has at first
	replaces  []torrent.PeerInfo // the slow ones that rescue hung up on because this one could make up for them
	sent      map[torrent.Request]sent
	target    int           // how many requests to keep waiting there
	got       int           // blocks it has sent
	full      int           // how many there were after the last top-up
	roundTrip time.Duration // the quickest answer so far
	answer    time.Duration // how long the latest answer took
	cancelled int           // cancels it may not have seen yet: they fill its queue in the library's books
	cancelAt  time.Time
}

type sent struct {
	at    time.Time
	queue int // requests waiting there, this one included
}

func (q *requests) install(c *torrent.Callbacks) {
	q.mu.Lock()
	q.peers = map[*torrent.PeerConn]*peer{}
	q.mu.Unlock()
	c.PeerConnAdded = append(c.PeerConnAdded, func(c *torrent.PeerConn) {
		q.mu.Lock()
		defer q.mu.Unlock()
		q.peers[c] = &peer{sent: map[torrent.Request]sent{}, target: firstTarget}
	})
	c.ReadMessage = func(c *torrent.PeerConn, m *pp.Message) {
		if m.Keepalive {
			return
		}
		q.mu.Lock()
		defer q.mu.Unlock()
		p := q.peers[c]
		if p == nil {
			return
		}
		switch m.Type {
		case pp.Choke:
			p.sends = false
			p.askBack(c)
		case pp.Unchoke:
			p.sends = true
		case pp.Piece:
			p.settled(torrent.Request{Index: m.Index, ChunkSpec: torrent.ChunkSpec{Begin: m.Begin, Length: pp.Integer(len(m.Piece))}})
		case pp.Reject:
			r := torrent.Request{Index: m.Index, ChunkSpec: torrent.ChunkSpec{Begin: m.Begin, Length: m.Length}}
			p.settled(r)
			delete(p.sent, r) // it was refused, not cancelled
		}
	}
	c.PeerClosed = append(c.PeerClosed, func(c *torrent.PeerConn) {
		q.mu.Lock()
		defer q.mu.Unlock()
		if p := q.peers[c]; p != nil {
			p.askBack(c)
		}
		delete(q.peers, c)
	})
	c.SentRequest = append(c.SentRequest, func(e torrent.PeerRequestEvent) {
		q.mu.Lock()
		defer q.mu.Unlock()
		if p := q.peers[e.Peer]; p != nil {
			p.full = len(p.sent) + 1
			p.sent[e.Request] = sent{time.Now(), p.full}
			p.allow(e.Peer) // the library reads its limit again before each request
		}
	})
	c.ReceivedRequested = append(c.ReceivedRequested, func(e torrent.PeerMessageEvent) {
		q.mu.Lock()
		defer q.mu.Unlock()
		if p := q.peers[e.Peer]; p != nil {
			m := e.Message
			p.received(torrent.Request{Index: m.Index, ChunkSpec: torrent.ChunkSpec{Begin: m.Begin, Length: pp.Integer(len(m.Piece))}})
			if len(p.sent) <= p.full*3/4 {
				p.full = len(p.sent)
				p.allow(e.Peer)
				updateRequests(e.Peer, "running low")
			}
		}
	})
	// Only cancelled and refused requests are still in sent here.
	c.DeletedRequest = append(c.DeletedRequest, func(e torrent.PeerRequestEvent) {
		q.mu.Lock()
		defer q.mu.Unlock()
		if p := q.peers[e.Peer]; p != nil {
			if _, ok := p.sent[e.Request]; ok {
				delete(p.sent, e.Request)
				p.cancelled++
				p.cancelAt = time.Now()
			}
		}
	})
}

// askBack has the peers that this one replaced called again.
func (p *peer) askBack(c *torrent.PeerConn) {
	if len(p.replaces) > 0 {
		go c.Torrent().AddPeers(p.replaces) // it takes the lock that is held here
		p.replaces = nil
	}
}

// allow lets the library fill the peer's queue up to its target.
func (p *peer) allow(c *torrent.PeerConn) {
	*(*int)(unsafe.Add(unsafe.Pointer(c), peakRequests)) = (p.target + p.cancelled + 1) / 2
}

// settled notes that the peer has sent or refused r. If r was cancelled, it no
// longer fills the peer's queue. Still counting it would let out one more request
// for each block that a seek left behind, for parts far from the one needed now.
func (p *peer) settled(r torrent.Request) {
	if _, ok := p.sent[r]; !ok && p.cancelled > 0 {
		p.cancelled--
	}
}

func (p *peer) received(r torrent.Request) {
	s, ok := p.sent[r]
	if !ok {
		return
	}
	delete(p.sent, r)
	if s.at.After(p.cancelAt) {
		p.cancelled = 0
	}
	p.answer = max(time.Since(s.at), time.Millisecond)
	if p.roundTrip == 0 || p.answer < p.roundTrip {
		p.roundTrip = p.answer
	}
	p.got++
	// s.queue requests took p.answer, so this many take the time aimed for.
	aim := int(int64(s.queue) * int64(queueTime+p.roundTrip) / int64(p.answer))
	// The first few blocks can come in one burst from a slow peer too. A new
	// connection doubles its speed with each round trip at most, so twice what has
	// come is enough for a quick one.
	p.target = min(most, 2*p.got+2, max(fewest, (3*p.target+min(aim, 4*p.target))/4))
}

func number(t *torrent.Torrent, r torrent.Request) torrent.RequestIndex {
	perPiece := torrent.RequestIndex((t.Info().PieceLength + chunkSize - 1) / chunkSize)
	return torrent.RequestIndex(r.Index)*perPiece + torrent.RequestIndex(r.Begin/chunkSize)
}

// cut takes back every request except those for the piece the player is waiting
// for and those that some player reads next, and has the peers asked afresh in the
// new order. If that piece is already on its way, the film just goes on.
func (q *requests) cut(t *torrent.Torrent, piece int) {
	var useless []torrent.RequestIndex
	coming := false
	q.mu.Lock()
	for c, p := range q.peers {
		if c.Torrent() != t {
			continue
		}
		for r := range p.sent {
			i := int(r.Index)
			coming = coming || i == piece
			if i != piece && !q.wanted(t, i) {
				useless = append(useless, number(t, r))
			}
		}
	}
	q.mu.Unlock()
	if coming {
		return
	}
	for _, r := range useless {
		cancelRequest(t, r)
	}
	q.ask(t)
}

// rescue hangs up on peers that hold up the piece the player is waiting for, or
// one of the two after it, when another peer that has it would have answered
// long ago. That one then makes up for them. A peer that is alone in having
// something still to come only loses those requests.
func (q *requests) rescue(t *torrent.Torrent, piece int) {
	const pieces = 3
	quickest := [pieces]time.Duration{time.Hour, time.Hour, time.Hour}
	var by [pieces]*peer
	var late []*torrent.PeerConn
	var useless []torrent.RequestIndex
	q.mu.Lock()
	for c, p := range q.peers {
		if c.Torrent() != t {
			continue
		}
		var oldest time.Duration
		for _, s := range p.sent {
			oldest = max(oldest, time.Since(s.at))
		}
		// When every peer is late, it is the phone's own connection.
		if p.sends && p.answer > 0 && oldest < 2*p.answer {
			for i := range quickest {
				if p.answer < quickest[i] && has(c, piece+i) {
					quickest[i], by[i] = p.answer, p
				}
			}
		}
	}
	for c, p := range q.peers {
		if c.Torrent() != t {
			continue
		}
		var held []torrent.RequestIndex
		var better *peer
		for r, s := range p.sent {
			if i := int(r.Index) - piece; i >= 0 && i < pieces {
				held = append(held, number(t, r))
				if time.Since(s.at) > 2*quickest[i]+500*time.Millisecond {
					better = by[i]
				}
			}
		}
		if better == nil {
			continue
		}
		if q.alone(t, c, piece) {
			useless = append(useless, held...)
		} else {
			late = append(late, c)
			better.replaces = append(better.replaces, torrent.PeerInfo{Addr: c.RemoteAddr, Source: c.Discovery})
		}
	}
	q.mu.Unlock()
	for _, c := range late {
		hangUp(c)
	}
	for _, r := range useless {
		cancelRequest(t, r)
	}
	q.ask(t)
}

// alone says whether no other peer that sends has some piece from the given one on that c has.
func (q *requests) alone(t *torrent.Torrent, c *torrent.PeerConn, piece int) bool {
	var others []*torrent.PeerConn
	for o, p := range q.peers {
		if o != c && p.sends && o.Torrent() == t {
			others = append(others, o)
		}
	}
	for i := piece; i < t.NumPieces(); i++ {
		if !has(c, i) {
			continue
		}
		at := slices.IndexFunc(others, func(o *torrent.PeerConn) bool { return has(o, i) })
		if at < 0 {
			return true
		}
		// It probably has the next one too.
		others[0], others[at] = others[at], others[0]
	}
	return false
}

// ask has every peer's queue filled.
func (q *requests) ask(t *torrent.Torrent) {
	q.mu.Lock()
	defer q.mu.Unlock()
	for c, p := range q.peers {
		if c.Torrent() == t {
			p.allow(c)
			updateRequests(c, "asking afresh")
		}
	}
}
