package ppt

import (
	"os"
	"strings"
	"testing"
)

type change struct {
	count     int
	apple, pc string
}

// storage_windows.go is storage.go with the calls of files_windows.go in place of Go's own, and engine_windows.go is engine.go with listen_windows.go.
// This makes sure that a change in one is in the other too. After a change in storage.go or engine.go: WRITE=1 go test ./ppt -run ForWindows
func TestStorageForWindows(t *testing.T) {
	copied(t, "storage", []change{
		{2, "os.Open(", "openFile("},
		{2, "os.OpenFile(", "openFileAs("},
		{1, "os.RemoveAll(", "removeFiles("},
		{5, "os.Remove(", "removeFile("},
		{1, "os.Rename(", "renameFile("},
		{2, "defer f.Close()", "defer closeFile(f)"},
		{1, "(*os.File).WriteAt", "writeFile"},
		{1, "\ts.closed = true\n", "\ts.closed = true\n\tcloseFiles(s.root)\n"},
	})
}

func TestEngineForWindows(t *testing.T) {
	copied(t, "engine", []change{
		{1, "\tcc.ListenPort = 0\n", "\tcc.ListenPort, cc.ListenHost = 0, listenHost\n"},
	})
}

func copied(t *testing.T, name string, changes []change) {
	from, to := name+".go", name+"_windows.go"
	text, err := os.ReadFile(from)
	if err != nil {
		t.Skip("the code isn't here: ", err) // a test that was built on another machine
	}
	windows := strings.ReplaceAll(string(text), "\r\n", "\n")
	changes = append([]change{{1, "//go:build !windows\n\n", "// Made from " + from + " by windows_copy_test.go. Change it there.\n\n"}}, changes...)
	for _, each := range changes {
		if got := strings.Count(windows, each.apple); got != each.count {
			t.Errorf("%q is there %d times and not %d: see whether it still does what it should on Windows, and change the number here", each.apple, got, each.count)
		}
		windows = strings.ReplaceAll(windows, each.apple, each.pc)
	}
	if os.Getenv("WRITE") != "" && !t.Failed() {
		if err := os.WriteFile(to, []byte(windows), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	if now, err := os.ReadFile(to); err != nil || strings.ReplaceAll(string(now), "\r\n", "\n") != windows {
		t.Errorf("%s isn't what %s makes of it. Write it again with WRITE=1", to, from)
	}
}
