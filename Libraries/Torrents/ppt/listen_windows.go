package ppt

import (
	"strings"

	"github.com/anacrolix/torrent"
)

// listenHost keeps the library from listening for others. It opens a door for TCP even when nobody may come in, and Windows then asks the viewer, in
// front of the film, whether PPlay may be reached from the network. At an address of this PC alone it doesn't ask. What goes out isn't bound to it.
// UDP has no such door: what is sent and what is answered go the same way.
func listenHost(network string) string {
	if strings.HasPrefix(network, "udp") {
		return ""
	}
	return torrent.LoopbackListenHost(network)
}
