// Made from storage.go by windows_copy_test.go. Change it there.

package ppt

import (
	"context"
	"errors"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"sync"
	"time"

	"github.com/anacrolix/torrent/metainfo"
	"github.com/anacrolix/torrent/storage"
)

// pieceStore keeps each piece in its own file, <root>/<infohash>/<index>, and
// deletes the pieces played longest ago once the total passes budget. A piece
// being downloaded is "<index>.part"; the rename to "<index>" is what makes it
// complete, so completion needs no database and survives a restart, and a file
// iOS purged from Caches just reads as "not downloaded".
type pieceStore struct {
	root   string
	budget int64
	capFn  func() (int64, bool)

	evicting sync.Mutex // held through evict, so two never free the same space

	mu       sync.Mutex
	closed   bool
	used     int64
	stamp    map[pieceKey]*pieceRec
	roomAt   time.Time           // when makeRoom last ran
	inWindow func(pieceKey) bool // pieces a player is about to read
	evicted  func(pieceKey)      // tells the client a piece is gone
	write    func(*os.File, []byte, int64) (int, error)
}

type pieceKey struct {
	ih  metainfo.Hash
	idx int
}

type pieceRec struct {
	size     int64
	last     time.Time
	complete bool
	torn     bool // its .part vanished half-way: evicted, or iOS cleared Caches
}

func newPieceStore(root string, budget int64) (*pieceStore, error) {
	if err := os.MkdirAll(root, 0o700); err != nil {
		return nil, err
	}
	s := &pieceStore{
		root: root, budget: budget, stamp: map[pieceKey]*pieceRec{},
		write: writeFile,
	}
	s.capFn = func() (int64, bool) { return s.limit(), true }
	// Left over from the last run: count finished pieces, drop unfinished ones
	// (the client does not remember which of their chunks were written).
	err := filepath.WalkDir(root, func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return nil
		}
		var ih metainfo.Hash
		if ih.FromHexString(filepath.Base(filepath.Dir(p))) != nil {
			return nil
		}
		if filepath.Ext(p) == ".part" {
			_ = removeFile(p)
			return nil
		}
		idx, err := strconv.Atoi(d.Name())
		if err != nil {
			return nil
		}
		if fi, err := d.Info(); err == nil {
			s.stamp[pieceKey{ih, idx}] = &pieceRec{size: fi.Size(), last: fi.ModTime(), complete: true}
			s.used += fi.Size()
		}
		return nil
	})
	return s, err
}

func (s *pieceStore) OpenTorrent(_ context.Context, _ *metainfo.Info, ih metainfo.Hash) (storage.TorrentImpl, error) {
	dir := filepath.Join(s.root, ih.HexString())
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return storage.TorrentImpl{}, err
	}
	return storage.TorrentImpl{
		Piece: func(p metainfo.Piece) storage.PieceImpl {
			return &filePiece{s: s, k: pieceKey{ih, p.Index()}, size: p.Length(), path: filepath.Join(dir, strconv.Itoa(p.Index()))}
		},
		Close:    func() error { return nil },
		Capacity: &s.capFn,
	}, nil
}

func (s *pieceStore) forget(ih metainfo.Hash) {
	s.mu.Lock()
	for k, r := range s.stamp {
		if k.ih == ih {
			s.used -= r.size
			delete(s.stamp, k)
		}
	}
	s.mu.Unlock()
	_ = removeFiles(filepath.Join(s.root, ih.HexString()))
}

func (s *pieceStore) touch(k pieceKey) {
	s.mu.Lock()
	if r := s.stamp[k]; r != nil {
		r.last = time.Now()
	}
	s.mu.Unlock()
}

// missing is the first piece from begin on that isn't complete, or end.
func (s *pieceStore) missing(ih metainfo.Hash, begin, end int) int {
	s.mu.Lock()
	defer s.mu.Unlock()
	for i := begin; i < end; i++ {
		if r := s.stamp[pieceKey{ih, i}]; r == nil || !r.complete {
			return i
		}
	}
	return end
}

// close refuses writes that peers' last messages still bring.
func (s *pieceStore) close() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.closed = true
	closeFiles(s.root)
}

func (s *pieceStore) limit() int64 {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.budget
}

// evict deletes the pieces played longest ago, outside every player's window,
// until the total is within the budget less spare, and reports whether it
// deleted any. It frees a little more, or a full cache would be sorted again for
// every new piece.
func (s *pieceStore) evict(spare int64) (any bool) {
	s.evicting.Lock()
	defer s.evicting.Unlock()
	type piece struct {
		pieceKey
		last time.Time
	}
	var old []piece
	s.mu.Lock()
	most := s.budget - spare
	extra := min(64<<20, s.budget/32)
	if s.used > most {
		for k, r := range s.stamp {
			if r.size > 0 {
				old = append(old, piece{k, r.last})
			}
		}
	}
	s.mu.Unlock()
	slices.SortFunc(old, func(a, b piece) int { return a.last.Compare(b.last) })
	for _, p := range old {
		if s.inWindow(p.pieceKey) {
			continue
		}
		s.mu.Lock()
		if r := s.stamp[p.pieceKey]; s.used <= most && (r == nil || s.used-r.size < most-extra) {
			s.mu.Unlock()
			break
		}
		complete := s.drop(p.pieceKey)
		s.mu.Unlock()
		any = true
		if complete {
			s.evicted(p.pieceKey)
		}
	}
	return any
}

// drop deletes a piece's file and reports whether it was a complete one.
func (s *pieceStore) drop(k pieceKey) (complete bool) {
	r := s.stamp[k]
	if r == nil {
		return false
	}
	path := filepath.Join(s.root, k.ih.HexString(), strconv.Itoa(k.idx))
	s.used -= r.size
	if r.complete {
		delete(s.stamp, k)
		_ = removeFile(path)
		return true
	}
	r.size, r.torn = 0, true // the client still counts the chunks that were in it
	_ = removeFile(path + ".part")
	return false
}

// makeRoom frees space on a full disk and keeps the cache that small from then
// on. It returns false when there is nothing left to delete.
func (s *pieceStore) makeRoom() bool {
	s.mu.Lock()
	recent := time.Since(s.roomAt) < time.Second // many writes fail at once
	if !recent {
		s.roomAt = time.Now()
	}
	spare := s.budget - s.used + 256<<20
	s.mu.Unlock()
	if recent {
		return true
	}
	if !s.evict(spare) {
		return false
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	s.budget = min(s.budget, max(s.used, 128<<20)) // a few pieces at least, or nothing is asked for
	return true
}

type filePiece struct {
	s    *pieceStore
	k    pieceKey
	size int64
	path string
}

// errTorn makes the hash check fail as a storage error, so the piece is fetched
// again. Reading the holes as zeros would blame, and ban, the peer that sent it.
var errTorn = errors.New("piece file was deleted while downloading")

func (p *filePiece) ReadAt(b []byte, off int64) (int, error) {
	f, err := openFile(p.path)
	if errors.Is(err, fs.ErrNotExist) {
		f, err = openFile(p.path + ".part")
	}
	if err != nil {
		return 0, err
	}
	defer closeFile(f)
	p.s.mu.Lock()
	r := p.s.stamp[p.k]
	torn := r != nil && r.torn
	p.s.mu.Unlock()
	if torn {
		return 0, errTorn
	}
	n, err := f.ReadAt(b, off)
	if n > 0 && err == io.EOF && off+int64(n) == p.size {
		err = nil
	}
	return n, err
}

func (p *filePiece) WriteAt(b []byte, off int64) (int, error) {
	f, isNew, err := p.openPart()
	if err != nil {
		return 0, err
	}
	defer closeFile(f)
	if isNew {
		p.s.evict(0)
	}
	return p.s.write(f, b, off)
}

func (p *filePiece) openPart() (f *os.File, isNew bool, err error) {
	p.s.mu.Lock()
	defer p.s.mu.Unlock()
	if p.s.closed {
		return nil, false, os.ErrClosed
	}
	f, err = openFileAs(p.path+".part", os.O_WRONLY, 0o600)
	if !errors.Is(err, fs.ErrNotExist) {
		return f, false, err
	}
	_ = os.MkdirAll(filepath.Dir(p.path), 0o700)
	if f, err = openFileAs(p.path+".part", os.O_WRONLY|os.O_CREATE, 0o600); err != nil {
		return nil, false, err
	}
	r := p.s.stamp[p.k]
	switch {
	case r == nil:
		r = &pieceRec{}
		p.s.stamp[p.k] = r
	case r.complete: // iOS deleted it, so it starts again
		r.complete = false
	default:
		r.torn = true
	}
	r.last = time.Now()
	if r.size == 0 {
		r.size = p.size
		p.s.used += p.size
	}
	return f, true, nil
}

func (p *filePiece) MarkComplete() error {
	err := renameFile(p.path+".part", p.path)
	if errors.Is(err, fs.ErrNotExist) {
		if _, e := os.Stat(p.path); e == nil {
			err = nil // already complete
		}
	}
	if err != nil {
		return err
	}
	p.s.mu.Lock()
	r := p.s.stamp[p.k]
	if r == nil {
		r = &pieceRec{size: p.size}
		p.s.stamp[p.k] = r
		p.s.used += p.size
	}
	r.complete, r.last = true, time.Now()
	p.s.mu.Unlock()
	return nil
}

func (p *filePiece) MarkNotComplete() error {
	p.s.mu.Lock()
	if r := p.s.stamp[p.k]; r != nil {
		p.s.used -= r.size
		delete(p.s.stamp, p.k)
	}
	p.s.mu.Unlock()
	_ = removeFile(p.path)
	_ = removeFile(p.path + ".part")
	return nil
}

func (p *filePiece) Completion() storage.Completion {
	fi, err := os.Stat(p.path)
	return storage.Completion{Ok: true, Complete: err == nil && fi.Size() == p.size}
}
