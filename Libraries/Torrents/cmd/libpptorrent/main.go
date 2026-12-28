// Command libpptorrent is the C interface PPlay links (go build -buildmode=c-archive).
package main

/*
#include <stdlib.h>
#include "../../PPTorrent.h" // the build fails if it and the functions below disagree
typedef const char constChar;
*/
import "C"

import (
	"encoding/json"
	"fmt"
	"runtime/debug"
	"sync"
	"unsafe"

	"pplay/torrents/ppt"
)

var (
	mu  sync.Mutex
	cur *ppt.Engine
)

// PPTorrent.h describes these functions.
//
//export PPTorrentStart
func PPTorrentStart(config *C.constChar, errOut **C.char) (port C.int32_t) {
	mu.Lock()
	defer mu.Unlock()
	fail := func(m string) C.int32_t {
		if errOut != nil {
			*errOut = C.CString(m)
		}
		return 0
	}
	defer func() {
		if r := recover(); r != nil {
			port = fail(fmt.Sprint("The video engine could not start: ", r))
		}
	}()
	if cur != nil {
		return C.int32_t(cur.Port)
	}
	var c ppt.Config
	if err := json.Unmarshal([]byte(C.GoString((*C.char)(config))), &c); err != nil {
		return fail(err.Error())
	}
	if c.MemoryLimit <= 0 {
		c.MemoryLimit = 128 << 20 // three times what 40 quick peers need
	}
	debug.SetMemoryLimit(c.MemoryLimit)
	e, err := ppt.Start(c)
	if err != nil {
		return fail(err.Error())
	}
	cur = e
	return C.int32_t(e.Port)
}

//export PPTorrentStop
func PPTorrentStop() {
	mu.Lock()
	defer mu.Unlock()
	defer func() { _ = recover() }()
	if cur != nil {
		e := cur
		cur = nil
		e.Stop()
		debug.FreeOSMemory()
	}
}

//export PPTorrentSetUpload
func PPTorrentSetUpload(bytesPerSecond C.int64_t) {
	mu.Lock()
	defer mu.Unlock()
	defer func() { _ = recover() }()
	if cur != nil {
		cur.SetUpload(int64(bytesPerSecond))
	}
}

//export PPTorrentFree
func PPTorrentFree(p *C.char) { C.free(unsafe.Pointer(p)) }

func main() {}
