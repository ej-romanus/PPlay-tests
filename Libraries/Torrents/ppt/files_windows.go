package ppt

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"syscall"
	"time"
	"unsafe"

	"golang.org/x/sys/windows"
)

// How storage_windows.go opens, renames and deletes files. Three things are different on Windows.
//
// A file that Go opens can't be renamed or deleted by anybody until it is closed again, unlike everywhere else. A piece that is evicted while
// it is read would stay on the disk, where nobody counts it. So files are opened here in a way that allows both.
//
// Opening and closing costs much more, because a virus scanner looks at the file each time. A piece of 4 MB arrives in 256 writes, so a file
// stays open for a moment after it was used.
//
// Scanners and the like hold files for a moment themselves. What fails because of that is tried again.

const (
	keptFor  = 2 * time.Second
	keptMost = 32 // open files that nobody uses
	// How often the deletion of a file that somebody else holds is tried again, every keptFor.
	deleteTries = 30
)

type keptFile struct {
	file  *os.File
	path  string
	users int
	gone  bool // renamed, deleted or replaced: nobody else may have it
	used  time.Time
}

type keptFiles struct {
	mu      sync.Mutex
	paths   map[string]*keptFile
	files   map[*os.File]*keptFile
	deletes map[string]int // files and folders still to delete, and how often that was tried
	idle    *time.Timer    // runs only while there is something to close or to delete
}

var kept = keptFiles{paths: map[string]*keptFile{}, files: map[*os.File]*keptFile{}, deletes: map[string]int{}}

// openFile is os.Open. What is returned goes to closeFile.
func openFile(path string) (*os.File, error) { return kept.open(path, os.O_RDONLY) }

// openFileAs is os.OpenFile for the two ways that storage needs.
func openFileAs(path string, flags int, _ os.FileMode) (*os.File, error) {
	return kept.open(path, flags)
}

func (k *keptFiles) open(path string, flags int) (*os.File, error) {
	k.mu.Lock()
	defer k.mu.Unlock()
	if flags&os.O_CREATE != 0 {
		delete(k.deletes, path)
		delete(k.deletes, filepath.Dir(path))
	}
	if had := k.paths[path]; had != nil {
		had.users++
		return had.file, nil
	}
	name, err := windows.UTF16PtrFromString(path)
	if err != nil {
		return nil, &os.PathError{Op: "open", Path: path, Err: err}
	}
	access, how := uint32(windows.GENERIC_READ), uint32(windows.OPEN_EXISTING)
	if strings.HasSuffix(path, ".part") { // its readers and writers share it
		access |= windows.GENERIC_WRITE
	}
	if flags&os.O_CREATE != 0 {
		how = windows.OPEN_ALWAYS
	}
	var handle windows.Handle
	err = patiently(4, func() (err error) {
		handle, err = windows.CreateFile(name, access, windows.FILE_SHARE_READ|windows.FILE_SHARE_WRITE|windows.FILE_SHARE_DELETE, nil,
			how, windows.FILE_ATTRIBUTE_NORMAL, 0)
		return err
	})
	if err != nil {
		return nil, &os.PathError{Op: "open", Path: path, Err: full(err)}
	}
	one := &keptFile{file: os.NewFile(uintptr(handle), path), path: path, users: 1}
	k.paths[path], k.files[one.file] = one, one
	return one.file, nil
}

// closeFile gives back a file from openFile. It stays open a little longer, because the next one mostly comes soon.
func closeFile(f *os.File) {
	kept.mu.Lock()
	defer kept.mu.Unlock()
	one := kept.files[f]
	if one == nil {
		return
	}
	one.users--
	one.used = time.Now()
	if one.users == 0 && (one.gone || len(kept.files) > keptMost) {
		kept.end(one)
	}
	kept.wake()
}

func (k *keptFiles) end(one *keptFile) {
	if k.paths[one.path] == one {
		delete(k.paths, one.path)
	}
	delete(k.files, one.file)
	_ = one.file.Close()
}

// let has nobody get the file under this name again. Whoever reads or writes it now still can.
func (k *keptFiles) let(path string) {
	one := k.paths[path]
	if one == nil {
		return
	}
	one.gone = true
	delete(k.paths, path)
	if one.users == 0 {
		k.end(one)
	}
}

func (k *keptFiles) wake() {
	if len(k.files) == 0 && len(k.deletes) == 0 {
		return
	}
	if k.idle == nil {
		k.idle = time.AfterFunc(keptFor, k.rest)
	}
}

// rest closes what nobody used for a while, and deletes what couldn't be deleted before.
func (k *keptFiles) rest() {
	k.mu.Lock()
	defer k.mu.Unlock()
	k.idle = nil
	for _, one := range k.files {
		if one.users == 0 && time.Since(one.used) >= keptFor/2 {
			k.end(one)
		}
	}
	for path, tries := range k.deletes {
		if err := erase(path); err == nil || tries >= deleteTries {
			delete(k.deletes, path)
		} else {
			k.deletes[path] = tries + 1
		}
	}
	k.wake()
}

// closeFiles closes what is under a folder and not in use.
func closeFiles(folder string) {
	kept.mu.Lock()
	defer kept.mu.Unlock()
	kept.letAll(folder)
}

func (k *keptFiles) letAll(folder string) {
	for path := range k.paths {
		if strings.HasPrefix(path, folder+string(filepath.Separator)) {
			k.let(path)
		}
	}
}

// removeFile is os.Remove. Who reads the file meanwhile can go on, and a new one can take its name at once.
func removeFile(path string) error {
	kept.mu.Lock()
	defer kept.mu.Unlock()
	kept.let(path)
	return kept.erase(path)
}

// removeFiles is os.RemoveAll.
func removeFiles(folder string) error {
	kept.mu.Lock()
	defer kept.mu.Unlock()
	kept.letAll(folder)
	return kept.erase(folder)
}

func (k *keptFiles) erase(path string) error {
	err := erase(path)
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		k.deletes[path] = 0
		k.wake()
	}
	return err
}

// erase deletes a file, or a folder with what is in it.
func erase(path string) error {
	name, err := windows.UTF16PtrFromString(path)
	if err != nil {
		return err
	}
	attributes, err := windows.GetFileAttributes(name)
	if err != nil {
		return err
	}
	if attributes&windows.FILE_ATTRIBUTE_DIRECTORY != 0 {
		return os.RemoveAll(path)
	}
	handle, err := windows.CreateFile(name, windows.DELETE, windows.FILE_SHARE_READ|windows.FILE_SHARE_WRITE|windows.FILE_SHARE_DELETE, nil,
		windows.OPEN_EXISTING, 0, 0)
	if err != nil {
		return err
	}
	// The usual way keeps the name until the last one has closed the file. Some disks know only that, so the file gets another name first. As
	// ".part" it would go with the next start at the latest.
	how := uint32(windows.FILE_DISPOSITION_DELETE | windows.FILE_DISPOSITION_POSIX_SEMANTICS)
	err = windows.SetFileInformationByHandle(handle, windows.FileDispositionInfoEx, (*byte)(unsafe.Pointer(&how)), uint32(unsafe.Sizeof(how)))
	_ = windows.CloseHandle(handle)
	if err != nil {
		goneCount++
		other := fmt.Sprintf("%s.%d.part", path, goneCount)
		if os.Rename(path, other) != nil {
			return windows.DeleteFile(name)
		}
		return os.Remove(other)
	}
	return nil
}

var goneCount int // under kept.mu

// renameFile is os.Rename. If it failed, all of the piece would be fetched again, so it is worth waiting a second for.
func renameFile(from, to string) error {
	kept.mu.Lock()
	kept.let(from)
	kept.let(to)
	delete(kept.deletes, to)
	kept.mu.Unlock()
	return patiently(8, func() error { return os.Rename(from, to) })
}

// writeFile is WriteAt.
func writeFile(f *os.File, b []byte, off int64) (int, error) {
	n, err := f.WriteAt(b, off)
	return n, full(err)
}

// full gives a full disk the name that it has everywhere else. Go doesn't know the numbers that Windows has for it.
func full(err error) error {
	for _, each := range []error{windows.ERROR_DISK_FULL, windows.ERROR_HANDLE_DISK_FULL, windows.ERROR_DISK_QUOTA_EXCEEDED} {
		if errors.Is(err, each) {
			return &fs.PathError{Op: "write", Path: "a piece", Err: syscall.ENOSPC}
		}
	}
	return err
}

// patiently tries again what somebody else's hold on the file prevents: after 5 ms, 10 ms, and so on.
func patiently(tries int, work func() error) error {
	for wait := 5 * time.Millisecond; ; wait *= 2 {
		err := work()
		if tries--; tries == 0 || !errors.Is(err, windows.ERROR_SHARING_VIOLATION) && !errors.Is(err, windows.ERROR_LOCK_VIOLATION) &&
			!errors.Is(err, windows.ERROR_ACCESS_DENIED) {
			return err
		}
		time.Sleep(wait)
	}
}
