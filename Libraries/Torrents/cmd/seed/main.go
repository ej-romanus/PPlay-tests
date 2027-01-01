// Command seed runs a tracker and a seeder on this machine, to measure against:
// seed <file> <tracker port> <peer port> <piece KiB> [bytes/s ...]
// Each speed adds a peer behind a line that fast, on the ports after the first.
package main

import (
	"fmt"
	"log"
	"net/http"
	"net/netip"
	"os"
	"strconv"

	"pplay/torrents/swarm"
)

func number(s string) int {
	n, err := strconv.Atoi(s)
	check(err)
	return n
}

func check(err error) {
	if err != nil {
		log.Fatal(err)
	}
}

func main() {
	if len(os.Args) < 5 {
		log.Fatal("seed <file> <tracker port> <peer port> <piece KiB> [bytes/s ...]")
	}
	file, tracker, port := os.Args[1], "127.0.0.1:"+os.Args[2], number(os.Args[3])
	mi, err := swarm.Torrent(file, int64(number(os.Args[4]))<<10, "http://"+tracker+"/announce")
	check(err)
	seeder, _, err := swarm.Seed(mi, file, port)
	check(err)
	var peers []netip.AddrPort
	for i, r := range os.Args[5:] {
		line, _, err := swarm.Line(seeder, port+1+i, number(r))
		check(err)
		peers = append(peers, line)
	}
	if len(peers) == 0 {
		peers = append(peers, seeder)
	}
	f, err := os.Create(file + ".torrent")
	check(err)
	check(mi.Write(f))
	check(f.Close())
	fmt.Println(mi.HashInfoBytes(), true)
	check(http.ListenAndServe(tracker, swarm.Tracker(peers...)))
}
