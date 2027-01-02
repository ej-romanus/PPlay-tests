package ppt

import (
	"net"
	"testing"
)

func TestNobodyIsLetIn(t *testing.T) {
	p := start(t, Config{NoDHT: true})
	_, done, err := p.use(mi.HashInfoBytes(), nil)
	if err != nil {
		t.Fatal(err)
	}
	defer done()
	doors := 0
	for _, a := range p.cl.ListenAddrs() {
		if tcp, ok := a.(*net.TCPAddr); ok {
			doors++
			if !tcp.IP.IsLoopback() {
				t.Errorf("anybody can come to %v", a)
			}
		}
	}
	if doors == 0 {
		t.Error("without a socket for TCP it can't reach others by TCP either")
	}
}
