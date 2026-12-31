package ppt

import (
	"testing"
	"time"

	"github.com/anacrolix/torrent"
	pp "github.com/anacrolix/torrent/peer_protocol"
)

func block(i int) torrent.Request {
	return torrent.Request{Index: pp.Integer(i / 16), ChunkSpec: torrent.ChunkSpec{Begin: pp.Integer(i % 16 * chunkSize), Length: chunkSize}}
}

// What a seek cancelled stops counting as it arrives, or each such block makes
// room for one more that nobody needs yet.
func TestCancelledBlocksStopCounting(t *testing.T) {
	p := &peer{sent: map[torrent.Request]sent{block(9): {time.Now(), 1}}, cancelled: 3}
	p.settled(block(9)) // still wanted
	if p.cancelled != 3 {
		t.Error("a wanted block counted as a cancelled one:", p.cancelled)
	}
	for i := range 4 {
		p.settled(block(i))
	}
	if p.cancelled != 0 {
		t.Error("after all of them arrived:", p.cancelled)
	}
}

// A slow peer whose first blocks come in one burst isn't taken for a quick one,
// but a quick one soon has a long queue.
func TestBurstIsNoSpeed(t *testing.T) {
	p := &peer{sent: map[torrent.Request]sent{}, target: firstTarget}
	send := func(from, to int) {
		for i := from; i < to; i++ {
			p.sent[block(i)] = sent{time.Now().Add(-80 * time.Millisecond), firstTarget}
			p.received(block(i))
		}
	}
	send(0, 3)
	if waiting := firstTarget - 3; p.target > waiting {
		t.Errorf("%d are waiting and it would be asked for %d", waiting, p.target)
	}
	send(3, 30)
	if p.target < 2*firstTarget {
		t.Error("a quick peer is only asked for", p.target)
	}
}
