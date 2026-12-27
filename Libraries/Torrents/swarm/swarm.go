// Package swarm runs seeders on this machine, for tests and measurements.
package swarm

import (
	"context"
	"net"
	"net/http"
	"net/netip"
	"path/filepath"
	"time"

	"github.com/anacrolix/torrent"
	"github.com/anacrolix/torrent/bencode"
	"github.com/anacrolix/torrent/metainfo"
	"github.com/anacrolix/torrent/storage"
	"golang.org/x/time/rate"
)

// Torrent describes file, or every file in it if it is a folder.
func Torrent(file string, pieceLength int64, tracker string) (*metainfo.MetaInfo, error) {
	info := metainfo.Info{PieceLength: pieceLength}
	if err := info.BuildFromFilePath(file); err != nil {
		return nil, err
	}
	b, err := bencode.Marshal(info)
	return &metainfo.MetaInfo{Announce: tracker, InfoBytes: b}, err
}

// Seed shares file from 127.0.0.1:port, 0 for any.
func Seed(mi *metainfo.MetaInfo, file string, port int) (addr netip.AddrPort, stop func(), err error) {
	addr, _, stop, err = Peer(mi, file, port)
	return addr, stop, err
}

// Peer is a seeder whose torrent the caller can change.
func Peer(mi *metainfo.MetaInfo, file string, port int) (addr netip.AddrPort, t *torrent.Torrent, stop func(), err error) {
	cc := torrent.NewDefaultClientConfig()
	cc.Seed, cc.NoDHT, cc.NoDefaultPortForwarding, cc.DisableWebtorrent, cc.DisableTrackers = true, true, true, true, true
	cc.DisableIPv6, cc.DisableUTP, cc.DisablePEX = true, true, true
	cc.ListenHost, cc.ListenPort = func(string) string { return "127.0.0.1" }, port
	cc.DefaultStorage = storage.NewFileOpts(storage.NewFileClientOpts{
		ClientBaseDir: filepath.Dir(file), PieceCompletion: storage.NewMapPieceCompletion()})
	cl, err := torrent.NewClient(cc)
	if err != nil {
		return addr, nil, nil, err
	}
	t, err = cl.AddTorrent(mi)
	if err == nil {
		err = t.VerifyData()
	}
	return local(cl.LocalPort()), t, func() { cl.Close() }, err
}

func local(port int) netip.AddrPort {
	return netip.AddrPortFrom(netip.AddrFrom4([4]byte{127, 0, 0, 1}), uint16(port))
}

// Line puts a line of bytesPerS and 40 ms each way in front of a seeder, which
// then looks like one more peer, at 127.0.0.1:port.
func Line(seeder netip.AddrPort, port, bytesPerS int) (netip.AddrPort, func(), error) {
	l, err := net.ListenTCP("tcp4", net.TCPAddrFromAddrPort(local(port)))
	if err != nil {
		return netip.AddrPort{}, nil, err
	}
	go serve(l, seeder.String(), bytesPerS)
	return l.Addr().(*net.TCPAddr).AddrPort(), func() { l.Close() }, nil
}

// Tracker answers every announce with peers.
func Tracker(peers ...netip.AddrPort) http.Handler {
	var b []byte
	for _, p := range peers {
		b, _ = p.AppendBinary(b)
	}
	// AppendBinary writes the port low byte first and trackers send it last.
	for i := 5; i < len(b); i += 6 {
		b[i-1], b[i] = b[i], b[i-1]
	}
	return http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		_, _ = w.Write(bencode.MustMarshal(map[string]any{"interval": 60, "peers": string(b)}))
	})
}

func serve(l net.Listener, to string, bytesPerS int) {
	limit := rate.NewLimiter(rate.Limit(bytesPerS), 64<<10)
	for {
		a, err := l.Accept()
		if err != nil {
			return
		}
		b, err := net.Dial("tcp", to)
		if err != nil {
			a.Close()
			continue
		}
		for _, c := range []net.Conn{a, b} {
			_ = c.(*net.TCPConn).SetReadBuffer(64 << 10)
			_ = c.(*net.TCPConn).SetWriteBuffer(64 << 10)
		}
		go carry(a, b, limit)
		go carry(b, a, nil)
	}
}

func carry(dst, src net.Conn, limit *rate.Limiter) {
	type chunk struct {
		b   []byte
		due time.Time
	}
	way := make(chan chunk, 64)
	go func() {
		for c := range way {
			time.Sleep(time.Until(c.due))
			if _, err := dst.Write(c.b); err != nil {
				break
			}
		}
		dst.Close()
		src.Close()
		for range way {
		}
	}()
	defer close(way)
	for {
		b := make([]byte, 16<<10)
		n, err := src.Read(b)
		if err != nil {
			return
		}
		if limit != nil {
			_ = limit.WaitN(context.Background(), n)
		}
		way <- chunk{b[:n], time.Now().Add(40 * time.Millisecond)}
	}
}
