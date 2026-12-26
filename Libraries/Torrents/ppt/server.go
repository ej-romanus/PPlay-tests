package ppt

import (
	"bytes"
	"crypto/subtle"
	"encoding/hex"
	"encoding/json"
	"io"
	"mime"
	"net/http"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"time"

	"github.com/anacrolix/torrent"
	"github.com/anacrolix/torrent/metainfo"
)

type obj = map[string]any

func reply(w http.ResponseWriter, code int, v any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(code)
	_ = json.NewEncoder(w).Encode(v)
}

func fail(w http.ResponseWriter, code int, msg string) { reply(w, code, obj{"error": msg}) }

// ServeHTTP serves /<token>/<route>. The core keeps the path of its server URL
// in every request it builds, and players just play the URL, so the token needs
// no header. Browser pages are refused outright.
func (e *Engine) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	if r.Header.Get("Origin") != "" {
		fail(w, http.StatusForbidden, "no browsers")
		return
	}
	seg := strings.Split(strings.Trim(r.URL.Path, "/"), "/")
	if subtle.ConstantTimeCompare([]byte(seg[0]), []byte(e.cfg.Token)) != 1 {
		http.NotFound(w, r)
		return
	}
	seg = seg[1:]
	route := strings.Join(seg, "/")
	switch {
	case route == "heartbeat":
		reply(w, 200, obj{"success": true})
	case route == "settings" && r.Method == http.MethodPost:
		reply(w, 200, obj{"success": true}) // the app owns the settings
	case route == "settings":
		reply(w, 200, e.settings(r))
	case route == "network-info":
		reply(w, 200, obj{"availableInterfaces": []string{}})
	case route == "device-info":
		reply(w, 200, obj{"availableHardwareAccelerations": []string{}})
	case route == "casting":
		reply(w, 200, []string{})
	case route == "stats.json":
		all := obj{}
		for _, t := range e.torrents() {
			all[t.InfoHash().HexString()] = e.stats(t, -1)
		}
		reply(w, 200, all)
	case route == "removeAll":
		for _, t := range e.torrents() {
			e.remove(t.InfoHash())
		}
		reply(w, 200, obj{})
	case route == "create" && r.Method == http.MethodPost:
		e.createFromFile(w, r)
	case len(seg) >= 2 && len(seg[0]) == 40:
		var ih metainfo.Hash
		if ih.FromHexString(strings.ToLower(seg[0])) != nil || ih.IsZero() {
			fail(w, http.StatusBadRequest, "bad info hash")
			return
		}
		e.torrentRoute(w, r, ih, seg[1:])
	default:
		http.NotFound(w, r)
	}
}

func (e *Engine) torrentRoute(w http.ResponseWriter, r *http.Request, ih metainfo.Hash, seg []string) {
	last := seg[len(seg)-1]
	switch {
	case seg[0] == "create" && len(seg) == 1:
		var b createBody
		_ = json.NewDecoder(io.LimitReader(r.Body, 3<<20)).Decode(&b) // no body is fine
		e.create(w, r, ih, b.PeerSearch.Sources, &b, nil)
	case seg[0] == "remove" && len(seg) == 1:
		e.remove(ih)
		reply(w, 200, obj{})
	case last == "stats.json" && len(seg) <= 2:
		t, ok := e.torrent(ih)
		if !ok {
			reply(w, 200, nil) // the core reads null as "nothing yet"
			return
		}
		idx := -1
		if len(seg) == 2 {
			idx, _ = strconv.Atoi(seg[0])
		}
		reply(w, 200, e.stats(t, idx))
	case len(seg) == 1 && (r.Method == http.MethodGet || r.Method == http.MethodHead):
		e.play(w, r, ih, seg[0])
	default:
		http.NotFound(w, r)
	}
}

type createBody struct {
	PeerSearch struct {
		Sources []string `json:"sources"`
	} `json:"peerSearch"`
	GuessFileIdx    json.RawMessage `json:"guessFileIdx"`
	FileMustInclude []string        `json:"fileMustInclude"`
}

// create replies once the file list is known. info is the list itself, when the
// request brought a torrent file.
func (e *Engine) create(w http.ResponseWriter, r *http.Request, ih metainfo.Hash, trackers []string, b *createBody, info []byte) {
	t, done, err := e.use(ih, trackers)
	if err != nil {
		fail(w, http.StatusInternalServerError, err.Error())
		return
	}
	defer done()
	if info != nil {
		if err := t.SetInfoBytes(info); err != nil {
			fail(w, http.StatusBadRequest, "bad torrent file: "+err.Error())
			return
		}
	}
	if err := e.ready(r.Context(), t); err != nil {
		fail(w, http.StatusGatewayTimeout, err.Error())
		return
	}
	st := e.stats(t, -1)
	if g := string(b.GuessFileIdx); len(b.FileMustInclude) > 0 || (g != "" && g != "false" && g != "null") {
		st["guessedFileIdx"] = guess(numbered(t), b.FileMustInclude)
	}
	reply(w, 200, st)
}

func (e *Engine) createFromFile(w http.ResponseWriter, r *http.Request) {
	var b struct {
		Blob string `json:"blob"`
	}
	if err := json.NewDecoder(io.LimitReader(r.Body, 32<<20)).Decode(&b); err != nil {
		fail(w, http.StatusBadRequest, err.Error())
		return
	}
	raw, err := hex.DecodeString(b.Blob)
	if err != nil {
		fail(w, http.StatusBadRequest, "blob is not hex")
		return
	}
	mi, err := metainfo.Load(bytes.NewReader(raw))
	if err != nil {
		fail(w, http.StatusBadRequest, "not a torrent file: "+err.Error())
		return
	}
	e.create(w, r, mi.HashInfoBytes(), mi.UpvertedAnnounceList().DistinctValues(), &createBody{}, mi.InfoBytes)
}

var videoTypes = map[string]string{
	".mkv": "video/x-matroska", ".mp4": "video/mp4", ".m4v": "video/x-m4v", ".mov": "video/quicktime",
	".webm": "video/webm", ".avi": "video/x-msvideo", ".ts": "video/mp2t", ".m2ts": "video/mp2t",
	".wmv": "video/x-ms-wmv", ".mpg": "video/mpeg", ".mpeg": "video/mpeg", ".flv": "video/x-flv", ".ogv": "video/ogg",
}

// numbered lists the files as add-ons and magnets number them: the way v1 has them,
// with the padding between them. The library leaves that out of a torrent that also
// has v2 info. Those places are nil.
func numbered(t *torrent.Torrent) []*torrent.File {
	info := t.Info()
	if !info.HasV2() || len(info.Files) == 0 {
		return t.Files()
	}
	at := map[string]*torrent.File{}
	for _, f := range t.Files() {
		at[f.DisplayPath()] = f
	}
	var files []*torrent.File
	for _, f := range info.Files {
		if strings.Contains(f.Attr, "p") {
			files = append(files, nil)
		} else {
			files = append(files, at[f.DisplayPath(info)])
		}
	}
	return files
}

// guess picks the first file matching an add-on's pattern ("/regex/flags" or a
// bare regex), else the largest video, else the largest file.
func guess(files []*torrent.File, must []string) int {
	for _, p := range must {
		if len(p) > 512 {
			continue
		}
		if i := strings.LastIndexByte(p, '/'); i > 0 && p[0] == '/' {
			flags := p[i+1:]
			p = p[1:i]
			if strings.Contains(flags, "i") {
				p = "(?i)" + p
			}
		}
		re, err := regexp.Compile(p) // RE2: no runaway patterns
		if err != nil {
			continue
		}
		for i, f := range files {
			if f != nil && re.MatchString(f.DisplayPath()) {
				return i
			}
		}
	}
	best, bestVideo := -1, false
	for i, f := range files {
		if f == nil {
			continue
		}
		_, video := videoTypes[strings.ToLower(filepath.Ext(f.DisplayPath()))]
		if best < 0 || (video && !bestVideo) || (video == bestVideo && f.Length() > files[best].Length()) {
			best, bestVideo = i, video
		}
	}
	return best
}

func (e *Engine) play(w http.ResponseWriter, r *http.Request, ih metainfo.Hash, which string) {
	idx, err := strconv.Atoi(which)
	if err != nil {
		http.NotFound(w, r)
		return
	}
	q := r.URL.Query()
	t, done, err := e.use(ih, q["tr"])
	if err != nil {
		fail(w, http.StatusInternalServerError, err.Error())
		return
	}
	defer done()
	if err := e.ready(r.Context(), t); err != nil {
		fail(w, http.StatusGatewayTimeout, err.Error())
		return
	}
	files := numbered(t)
	if idx < 0 {
		idx = guess(files, q["f"])
	}
	if idx < 0 || idx >= len(files) || files[idx] == nil {
		fail(w, http.StatusNotFound, "This torrent has no such video.")
		return
	}
	f := files[idx]
	ext := strings.ToLower(filepath.Ext(f.DisplayPath()))
	ct := videoTypes[ext]
	if ct == "" {
		ct = mime.TypeByExtension(ext)
	}
	if ct == "" {
		ct = "application/octet-stream"
	}
	w.Header().Set("Content-Type", ct)
	w.Header().Set("Cache-Control", "no-store")
	e.mend(t)
	s := e.open(r.Context(), f)
	defer s.Close()
	http.ServeContent(prompt{w}, r, "", time.Time{}, s)
}

// prompt answers before the film's first bytes are there. After a skip FFmpeg only
// then closes the old connection, whose part of the film would share the line.
type prompt struct{ http.ResponseWriter }

func (w prompt) WriteHeader(code int) {
	w.ResponseWriter.WriteHeader(code)
	_ = http.NewResponseController(w.ResponseWriter).Flush()
}

func (e *Engine) settings(r *http.Request) obj {
	return obj{
		"baseUrl": "http://" + r.Host + "/" + e.cfg.Token,
		"options": []any{},
		"values": obj{
			"serverVersion": "4.21.0", "appPath": "", "cacheRoot": "", "cacheSize": e.cfg.CacheBytes,
			"remoteHttps": "", "transcodeProfile": nil, "proxyStreamsEnabled": false,
			"btMaxConnections": e.cfg.MaxPeers, "btHandshakeTimeout": 4000, "btRequestTimeout": 4000,
			"btDownloadSpeedSoftLimit": 0, "btDownloadSpeedHardLimit": 0, "btMinPeersForStable": 5,
		},
	}
}

// stats has every field the core's Statistics type requires.
func (e *Engine) stats(t *torrent.Torrent, idx int) obj {
	ih := t.InfoHash()
	ts := t.Stats()
	now := time.Now()
	down, up := ts.BytesReadData.Int64(), ts.BytesWrittenData.Int64()
	e.mu.Lock()
	s := e.speed[ih]
	if dt := now.Sub(s.at).Seconds(); s.at.IsZero() || down < s.down {
		s = sample{at: now, down: down, up: up}
	} else if dt >= 0.5 {
		s = sample{now, down, up, float64(down-s.down) / dt, float64(up-s.up) / dt}
	}
	e.speed[ih] = s
	broken := e.broken[ih]
	e.mu.Unlock()

	files := []obj{}
	mi := t.Metainfo()
	srcs := []string{"dht:" + ih.HexString()}
	sources := []obj{}
	for _, u := range mi.UpvertedAnnounceList().DistinctValues() {
		srcs = append(srcs, "tracker:"+u)
		sources = append(sources, obj{"url": "tracker:" + u, "lastStarted": now.UTC().Format(time.RFC3339),
			"numFound": ts.TotalPeers, "numFoundUniq": ts.TotalPeers, "numRequests": 1})
	}
	out := obj{
		"infoHash": ih.HexString(), "name": t.Name(), "sources": sources,
		"peers": ts.ActivePeers, "unchoked": ts.ActivePeers, "queued": ts.PendingPeers + ts.HalfOpenPeers,
		"unique": ts.TotalPeers, "connectionTries": ts.HalfOpenPeers, "peerSearchRunning": true,
		"swarmPaused": false, "swarmConnections": ts.ActivePeers, "swarmSize": ts.TotalPeers,
		"downloaded": down, "uploaded": up, "downloadSpeed": s.ds, "uploadSpeed": s.us,
		"opts": obj{
			"connections": e.cfg.MaxPeers, "dht": !e.cfg.NoDHT, "growler": obj{"flood": 0, "pulse": nil},
			"handshakeTimeout": nil, "path": "", "timeout": nil, "tracker": true, "virtual": false,
			"peerSearch": obj{"min": 40, "max": 200, "sources": srcs},
			"swarmCap":   obj{"maxSpeed": nil, "minPeers": nil},
		},
	}
	if broken != "" {
		out["error"] = broken
	}
	if t.Info() != nil {
		fs := numbered(t)
		for _, f := range fs {
			if f == nil {
				files = append(files, obj{"name": "", "path": "", "length": 0, "offset": 0})
				continue
			}
			files = append(files, obj{"name": filepath.Base(f.DisplayPath()), "path": f.Path(), "length": f.Length(), "offset": f.Offset()})
		}
		if idx >= 0 && idx < len(fs) && fs[idx] != nil {
			f := fs[idx]
			out["streamName"], out["streamLen"] = filepath.Base(f.DisplayPath()), f.Length()
			p := 1.0
			if f.Length() > 0 {
				p = float64(f.BytesCompleted()) / float64(f.Length())
			}
			out["streamProgress"] = p
		}
	}
	out["files"] = files
	return out
}
