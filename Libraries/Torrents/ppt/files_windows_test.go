package ppt

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"syscall"
	"testing"
	"time"

	"github.com/anacrolix/torrent/metainfo"
	"github.com/anacrolix/torrent/storage"
	"golang.org/x/sys/windows"
)

// hold opens a file as most programs do: nobody may delete or rename it until it is closed.
func hold(t *testing.T, path string) (letGo func()) {
	t.Helper()
	name, _ := windows.UTF16PtrFromString(path)
	h, err := windows.CreateFile(name, windows.GENERIC_READ, windows.FILE_SHARE_READ|windows.FILE_SHARE_WRITE, nil, windows.OPEN_EXISTING, 0, 0)
	if err != nil {
		t.Fatal(err)
	}
	return func() { _ = windows.CloseHandle(h) }
}

func pieces(t *testing.T, budget int64) (*pieceStore, func(int) storage.PieceImpl, string) {
	t.Helper()
	dir := t.TempDir()
	s, err := newPieceStore(dir, budget)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(s.close)
	s.inWindow, s.evicted = func(pieceKey) bool { return false }, func(pieceKey) {}
	info, _ := mi.UnmarshalInfo()
	ti, err := s.OpenTorrent(context.Background(), &info, mi.HashInfoBytes())
	if err != nil {
		t.Fatal(err)
	}
	return s, func(i int) storage.PieceImpl { return ti.Piece(info.Piece(i)) }, filepath.Join(dir, mi.HashInfoBytes().HexString())
}

func fill(t *testing.T, p storage.PieceImpl) {
	t.Helper()
	if _, err := p.WriteAt(film[:pieceSize], 0); err != nil {
		t.Fatal(err)
	}
	if err := p.MarkComplete(); err != nil {
		t.Fatal(err)
	}
}

// A piece may go while the player or a peer still reads it, and its place is free at once.
func TestEvictedWhileRead(t *testing.T) {
	s, piece, dir := pieces(t, 1<<30)
	fill(t, piece(0))
	f, err := openFile(filepath.Join(dir, "0"))
	if err != nil {
		t.Fatal(err)
	}
	s.drop(pieceKey{mi.HashInfoBytes(), 0})
	if piece(0).Completion().Complete {
		t.Error("it is still there")
	}
	b := make([]byte, 100)
	if _, err := f.ReadAt(b, 1000); err != nil || !bytes.Equal(b, film[1000:1100]) {
		t.Error("its reader lost it:", err)
	}
	fill(t, piece(0))
	closeFile(f)
	if _, err := piece(0).ReadAt(b, 2000); err != nil || !bytes.Equal(b, film[2000:2100]) {
		t.Error("the new one:", err)
	}
}

// Half a piece is thrown away while a peer still writes to it.
func TestUnfinishedGoesWhileWritten(t *testing.T) {
	s, piece, dir := pieces(t, 1<<30)
	if _, err := piece(1).WriteAt(film[:100], 0); err != nil {
		t.Fatal(err)
	}
	f, err := openFileAs(filepath.Join(dir, "1.part"), os.O_WRONLY, 0o600)
	if err != nil {
		t.Fatal(err)
	}
	s.drop(pieceKey{mi.HashInfoBytes(), 1})
	if _, err := f.WriteAt(film[100:200], 100); err != nil {
		t.Error(err)
	}
	if _, err := os.Stat(filepath.Join(dir, "1.part")); !errors.Is(err, os.ErrNotExist) {
		t.Error("its name is still taken:", err)
	}
	closeFile(f)
}

// A virus scanner looks at what was just written.
func TestFinishedWhileAScannerLooks(t *testing.T) {
	_, piece, dir := pieces(t, 1<<30)
	if _, err := piece(0).WriteAt(film[:pieceSize], 0); err != nil {
		t.Fatal(err)
	}
	time.AfterFunc(150*time.Millisecond, hold(t, filepath.Join(dir, "0.part")))
	if err := piece(0).MarkComplete(); err != nil {
		t.Fatal(err)
	}
	if !piece(0).Completion().Complete {
		t.Error("not complete")
	}
}

func TestDeletedOnceTheScannerLetsGo(t *testing.T) {
	s, piece, dir := pieces(t, 1<<30)
	fill(t, piece(0))
	letGo := hold(t, filepath.Join(dir, "0"))
	s.drop(pieceKey{mi.HashInfoBytes(), 0})
	letGo()
	eventually(t, "it went", func() bool { _, err := os.Stat(filepath.Join(dir, "0")); return errors.Is(err, os.ErrNotExist) })

	// One that came back meanwhile stays.
	fill(t, piece(2))
	letGo = hold(t, filepath.Join(dir, "2"))
	s.drop(pieceKey{mi.HashInfoBytes(), 2})
	letGo()
	fill(t, piece(2))
	time.Sleep(keptFor + 500*time.Millisecond)
	if !piece(2).Completion().Complete {
		t.Error("the new one was deleted")
	}
}

// Nothing stays open once nobody plays, and no timer runs.
func TestFilesAreClosed(t *testing.T) {
	_, piece, _ := pieces(t, 1<<30)
	for i := range 40 {
		fill(t, piece(i))
		if _, err := piece(i).ReadAt(make([]byte, 10), 0); err != nil {
			t.Fatal(err)
		}
	}
	count := func() int { kept.mu.Lock(); defer kept.mu.Unlock(); return len(kept.files) }
	if n := count(); n > keptMost || n == 0 {
		t.Error(n, "are open")
	}
	eventually(t, "all closed", func() bool { kept.mu.Lock(); defer kept.mu.Unlock(); return len(kept.files) == 0 && kept.idle == nil })
}

// Windows has its own numbers for a full disk.
func TestFullDiskHasItsName(t *testing.T) {
	for _, number := range []syscall.Errno{39, 112, 1295} {
		if !errors.Is(full(&os.PathError{Op: "write", Path: "a", Err: number}), syscall.ENOSPC) {
			t.Error(number)
		}
	}
	if err := full(windows.ERROR_ACCESS_DENIED); errors.Is(err, syscall.ENOSPC) || err == nil {
		t.Error(err)
	}
	if full(nil) != nil {
		t.Error("a fault out of nothing")
	}
}

func BenchmarkBlocks(b *testing.B) {
	s, err := newPieceStore(b.TempDir(), 1<<30)
	if err != nil {
		b.Fatal(err)
	}
	defer s.close()
	s.inWindow, s.evicted = func(pieceKey) bool { return false }, func(pieceKey) {}
	info := metainfo.Info{PieceLength: 4 << 20, Length: 1 << 40, Pieces: make([]byte, 20<<18)}
	ti, _ := s.OpenTorrent(context.Background(), &info, metainfo.Hash{1})
	b.SetBytes(16 << 10)
	for i := range b.N {
		p := ti.Piece(info.Piece(i / 256 % 100))
		if _, err := p.WriteAt(film[:16<<10], int64(i%256)<<14); err != nil {
			b.Fatal(fmt.Sprint(i, err))
		}
	}
}
