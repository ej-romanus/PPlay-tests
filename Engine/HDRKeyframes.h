#pragma once
// Which pictures of two copies of a film to load, worked out from their tables of keyframes alone: how the copies line up,
// which moments cost least, and where the bytes of those pictures are. No platform code and no FFmpeg.
//
// Encoders put a keyframe at every cut. So two copies of one film share most of the odd distances between keyframes, which
// says to the millisecond how they line up, before a single picture is loaded. Where both have a keyframe at the same moment,
// a pair costs two pictures instead of several seconds of film.

#include "HDRFramesCore.h"
#include "Apple/Matroska.h"
#include "Apple/Mp4Probe.h"

namespace hdrframes {

/// A coded picture: where it is in the file, or in a piece of it.
struct Coded {
    int64_t at = 0;
    int64_t size = 0;
    double time = 0;      // when it is shown, in seconds
    bool key = false;
};

struct Keyframe {
    double time = 0;
    int64_t at = 0;       // of its cluster in Matroska, of its sample in MP4
    int64_t within = -1;  // from where the contents of that cluster begin, or -1
    int64_t next = 0;     // where the next keyframe begins, or the pictures end
    size_t sample = 0;    // MP4 only
};

// MARK: - Tables of keyframes

/// Reads part of the file. An empty answer means that it couldn't.
using ReadAt = std::function<std::string(int64_t at, int64_t count)>;

struct FilmTable {
    enum class Kind { None, Matroska, Mp4 } kind = Kind::None;
    std::vector<Keyframe> keys;
    int64_t size = 0;
    double scale = 1e-3;            // seconds for each tick
    double start = 0;               // taken off every time
    uint64_t track = 0;             // Matroska
    std::string strip;              // what every picture of the track begins with, left out of the file
    std::vector<Coded> samples;     // MP4, in the order they are stored in

    bool usable() const { return kind != Kind::None && keys.size() >= 8; }
};

namespace detail {

inline std::string element(const ReadAt &read, int64_t at, uint32_t id, int64_t most) {
    const std::string head = read(at, 16);
    mkv::Cursor c(head);
    mkv::Cursor::Element e;
    if (!c.header(e) || e.id != id || e.unknown || e.size > (uint64_t)most) return {};
    const std::string body = read(at + (int64_t)e.data, (int64_t)e.size);
    return body.size() == e.size ? body : std::string();
}

inline FilmTable matroskaTable(const ReadAt &read, int64_t size) {
    FilmTable t;
    const std::string head = read(0, std::min<int64_t>(size, 1 << 20));
    mkv::Cursor c(head);
    mkv::Cursor::Element e;
    if (!c.header(e) || e.id != 0x1A45DFA3 || e.size > c.n - c.at) return t;
    c.at += (size_t)e.size;
    if (!c.header(e) || e.id != 0x18538067) return t;
    const int64_t segment = (int64_t)e.data;
    std::map<uint32_t, int64_t> places;
    auto seekHead = [&](const uint8_t *p, size_t n) {
        mkv::Cursor(p, n).children([&](uint32_t id, const uint8_t *q, size_t m) {
            if (id != 0x4DBB) return;
            uint32_t target = 0; uint64_t position = 0;
            mkv::Cursor(q, m).children([&](uint32_t id, const uint8_t *r, size_t k) {
                if (id == 0x53AB) target = (uint32_t)mkv::number(r, k);
                if (id == 0x53AC) position = mkv::number(r, k);
            });
            places.emplace(target, segment + (int64_t)position);
        });
    };
    std::string info, tracks, cues;
    while (c.at < c.n) {
        if (!c.header(e) || e.id == 0x1F43B675 || e.unknown) break;
        const int64_t at = (int64_t)c.at;
        std::string body = e.size <= c.n - c.at ? head.substr(c.at, (size_t)e.size) : e.size < (32u << 20) && e.id != 0x1941A469 ? read(at, (int64_t)e.size) : std::string();
        if (e.id == 0x114D9B74) seekHead((const uint8_t *)body.data(), body.size());
        if (e.id == 0x1549A966) info = body;
        if (e.id == 0x1654AE6B) tracks = body;
        if (e.id == 0x1C53BB6B) cues = body;
        if (e.size > c.n - c.at) break;
        c.at += (size_t)e.size;
    }
    auto find = [&](uint32_t id) { return places.count(id) ? element(read, places[id], id, 32 << 20) : std::string(); };
    if (cues.empty() && !places.count(0x1C53BB6B)) {
        const std::string more = find(0x114D9B74);
        seekHead((const uint8_t *)more.data(), more.size());
    }
    if (info.empty()) info = find(0x1549A966);
    if (tracks.empty()) tracks = find(0x1654AE6B);
    if (cues.empty()) cues = find(0x1C53BB6B);
    if (tracks.empty() || cues.empty()) return t;
    mkv::Cursor(info).children([&](uint32_t id, const uint8_t *p, size_t n) {
        if (id == 0x2AD7B1 && mkv::number(p, n)) t.scale = (double)mkv::number(p, n) / 1e9;
    });
    bool packed = false;
    mkv::Cursor(tracks).children([&](uint32_t id, const uint8_t *p, size_t n) {
        if (id != 0xAE || t.track) return;
        const mkv::Track track = mkv::parseTrack(p, n);
        if (track.type != 1) return;
        t.track = track.number;
        t.strip = track.strip;
        packed = track.packed || track.undated;
    });
    if (!t.track || packed) return t;
    const auto points = mkv::parseCues((const uint8_t *)cues.data(), cues.size(), t.track);
    for (const auto &p : points) {
        Keyframe k;
        k.time = (double)p.time * t.scale;
        k.at = segment + (int64_t)p.cluster;
        k.within = p.relative ? (int64_t)p.relative : -1;
        if (k.at >= size || (!t.keys.empty() && k.time <= t.keys.back().time)) continue;
        t.keys.push_back(k);
    }
    for (size_t i = 0; i < t.keys.size(); ++i) {
        t.keys[i].next = size;
        // A cluster's own beginning, so with what is in it before the picture this is at most a little too early.
        if (i + 1 < t.keys.size()) t.keys[i].next = t.keys[i + 1].at + std::max<int64_t>(0, t.keys[i + 1].within) + 16;
    }
    t.size = size;
    t.kind = FilmTable::Kind::Matroska;
    return t;
}

inline uint64_t big(const uint8_t *p, int n) { uint64_t v = 0; while (n--) v = v << 8 | *p++; return v; }

/// Visits the boxes inside one. Those that are cut short aren't shown.
inline void boxes(const uint8_t *p, size_t n, const std::function<void(const char *, const uint8_t *, size_t)> &visit) {
    size_t at = 0;
    while (n - at >= 8) {
        uint64_t size = mp4::u32(p + at);
        size_t head = 8;
        if (size == 1 && n - at >= 16) { size = big(p + at + 8, 8); head = 16; }
        if (size == 0) size = n - at;
        if (size < head || size > n - at) return;
        visit((const char *)p + at + 4, p + at + head, (size_t)size - head);
        at += (size_t)size;
    }
}

inline FilmTable mp4Table(const ReadAt &read, int64_t size) {
    FilmTable t;
    int64_t at = 0;
    std::string moov;
    for (int i = 0; i < 32 && at + 8 <= size; ++i) {
        const std::string head = read(at, 16);
        if (head.size() < 16) return t;
        const uint8_t *p = (const uint8_t *)head.data();
        if (!i && std::memcmp(p + 4, "ftyp", 4)) return t;
        int64_t box = mp4::u32(p), start = 8;
        if (box == 1) { box = (int64_t)big(p + 8, 8); start = 16; }
        if (box == 0) box = size - at;
        if (box < start || box > size - at) return t;
        if (!std::memcmp(p + 4, "moov", 4)) {
            if (box > (64 << 20)) return t;
            moov = read(at + start, box - start);
            if ((int64_t)moov.size() != box - start) return t;
            break;
        }
        at += box;
    }
    struct Part { const uint8_t *p = nullptr; size_t n = 0; uint32_t count(size_t at = 4) const { return n >= at + 4 ? mp4::u32(p + at) : 0; } };
    bool done = false;
    boxes((const uint8_t *)moov.data(), moov.size(), [&](const char *name, const uint8_t *p, size_t n) {
        if (std::memcmp(name, "trak", 4) || done) return;
        double unit = 0;
        bool video = false;
        std::map<std::string, Part> parts;
        std::function<void(const char *, const uint8_t *, size_t)> visit = [&](const char *name, const uint8_t *p, size_t n) {
            const std::string id(name, 4);
            if (id == "mdia" || id == "minf" || id == "stbl") boxes(p, n, visit);
            else if (id == "mdhd" && n >= 24) { const uint32_t s = mp4::u32(p + (p[0] == 1 ? 20 : 12)); if (s) unit = 1.0 / s; }
            else if (id == "hdlr" && n >= 12) video = !std::memcmp(p + 8, "vide", 4);
            else if (id == "stts" || id == "ctts" || id == "stss" || id == "stsz" || id == "stsc" || id == "stco" || id == "co64") parts[id] = {p, n};
        };
        boxes(p, n, visit);
        const Part sizes = parts["stsz"], times = parts["stts"], shifts = parts["ctts"], syncs = parts["stss"], groups = parts["stsc"];
        const bool wide = parts.count("co64") > 0;
        const Part chunks = wide ? parts["co64"] : parts["stco"];
        if (!video || unit <= 0 || !sizes.n || !times.n || !groups.n || !chunks.n) return;
        done = true;
        const uint32_t same = sizes.count(4), count = sizes.count(8), nChunks = chunks.count();
        if (!count || count > 20000000 || (!same && sizes.n < 12 + (size_t)count * 4) || chunks.n < 8 + (size_t)nChunks * (wide ? 8 : 4)) return;
        std::vector<Coded> all(count);
        for (uint32_t i = 0; i < count; ++i) all[i].size = same ? same : mp4::u32(sizes.p + 12 + (size_t)i * 4);
        const uint32_t nGroups = groups.count();
        if (groups.n < 8 + (size_t)nGroups * 12) return;
        size_t i = 0;
        for (uint32_t g = 0; g < nGroups && i < count; ++g) {
            const uint8_t *e = groups.p + 8 + (size_t)g * 12;
            const uint32_t first = mp4::u32(e), each = mp4::u32(e + 4), last = g + 1 < nGroups ? mp4::u32(e + 12) : nChunks + 1;
            for (uint64_t c = first; c >= 1 && c < last && c <= nChunks && i < count; ++c) {
                int64_t place = (int64_t)big(chunks.p + 8 + (size_t)(c - 1) * (wide ? 8 : 4), wide ? 8 : 4);
                for (uint32_t k = 0; k < each && i < count; ++k, ++i) { all[i].at = place; place += all[i].size; }
            }
        }
        if (i < count) return;
        int64_t clock = 0;
        i = 0;
        const uint32_t nTimes = times.count();
        for (uint32_t g = 0; g < nTimes && times.n >= 16 + (size_t)g * 8; ++g) {
            const uint32_t many = mp4::u32(times.p + 8 + (size_t)g * 8), step = mp4::u32(times.p + 12 + (size_t)g * 8);
            for (uint32_t k = 0; k < many && i < count; ++k, ++i) { all[i].time = (double)clock * unit; clock += step; }
        }
        if (i < count) return;
        i = 0;
        const uint32_t nShifts = shifts.count();
        for (uint32_t g = 0; g < nShifts && shifts.n >= 16 + (size_t)g * 8; ++g) {
            const uint32_t many = mp4::u32(shifts.p + 8 + (size_t)g * 8);
            const int32_t shift = (int32_t)mp4::u32(shifts.p + 12 + (size_t)g * 8);
            for (uint32_t k = 0; k < many && i < count; ++k, ++i) all[i].time += (double)shift * unit;
        }
        if (syncs.n) {
            const uint32_t nSyncs = syncs.count();
            for (uint32_t s = 0; s < nSyncs && syncs.n >= 12 + (size_t)s * 4; ++s) {
                const uint32_t n = mp4::u32(syncs.p + 8 + (size_t)s * 4);
                if (n >= 1 && n <= count) all[n - 1].key = true;
            }
        } else for (auto &s : all) s.key = true;
        t.samples = std::move(all);
    });
    if (t.samples.empty()) return t;
    // As players see it: the first picture is shown at 0.
    double first = 1e18;
    for (size_t i = 0; i < std::min<size_t>(t.samples.size(), 64); ++i) first = std::min(first, t.samples[i].time);
    int64_t end = 0;
    for (auto &s : t.samples) { s.time -= first; end = std::max(end, s.at + s.size); if (s.at < 0 || s.at + s.size > size) return t; }
    for (size_t i = 0; i < t.samples.size(); ++i) {
        const Coded &s = t.samples[i];
        if (!s.key) continue;
        Keyframe k;
        k.time = s.time; k.at = s.at; k.sample = i; k.next = end;
        if (!t.keys.empty()) t.keys.back().next = k.at;
        t.keys.push_back(k);
    }
    t.size = size;
    t.kind = FilmTable::Kind::Mp4;
    return t;
}

} // namespace detail

inline FilmTable readTable(const ReadAt &read, int64_t size) {
    const std::string head = read(0, 16);
    if (head.size() < 16) return {};
    if (!std::memcmp(head.data() + 4, "ftyp", 4)) return detail::mp4Table(read, size);
    if ((uint8_t)head[0] == 0x1A && (uint8_t)head[1] == 0x45) return detail::matroskaTable(read, size);
    return {};
}

// MARK: - The bytes of one picture

/// What a piece of the file that was loaded from `from` on has of the pictures from keyframe `k` to the one shown at `until`,
/// in the order they are decoded in. `need` is where the file has to be loaded to when that isn't all of them yet.
/// `broken`: this isn't what the table promised.
struct Run {
    std::vector<Coded> pictures;   // `at` counts from the start of the piece
    int64_t need = 0;
    bool whole = false, broken = false;
};

inline int64_t firstByte(const FilmTable &t, size_t k) {
    const Keyframe &key = t.keys[k];
    // The contents of a cluster begin 5 to 12 bytes after it does.
    return key.at + (t.kind == FilmTable::Kind::Matroska && key.within >= 0 ? key.within + 5 : 0);
}

inline Run readRun(const FilmTable &t, size_t k, double until, double close, const uint8_t *p, size_t n) {
    Run run;
    const Keyframe &key = t.keys[k];
    const int64_t from = firstByte(t, k);
    const bool single = until <= key.time + close;
    if (t.kind == FilmTable::Kind::Mp4) {
        double beyond = 1e18;
        for (size_t i = key.sample; i < t.samples.size() && i < key.sample + 2000; ++i) {
            const Coded &s = t.samples[i];
            // The last pictures before a keyframe can be stored after it.
            if (s.time > beyond) break;
            if (s.key && s.time > until + close) beyond = s.time;
            const int64_t at = s.at - from;
            if (at < 0) { run.broken = true; return run; }
            if (at + s.size > (int64_t)n) { run.need = from + at + s.size; return run; }
            run.pictures.push_back({at, s.size, s.time, s.key});
            if (single || std::abs(s.time - until) <= close) { run.whole = true; return run; }
        }
        run.broken = true;
        return run;
    }

    size_t at = 0;
    int64_t tick = 0;       // of the cluster
    bool started = false;
    if (key.within >= 0) {
        // Up to seven bytes on, depending on how long the cluster's size is written.
        for (size_t skip = 0; skip <= 7 && !started; ++skip) {
            if (n < skip + 32) { run.need = from + 65536; return run; }
            mkv::Cursor c(p + skip, n - skip);
            mkv::Cursor::Element e;
            if (!c.header(e) || e.unknown || (e.id != 0xA3 && e.id != 0xA0) || e.size < 8 || e.size > (256u << 20)) continue;
            if (e.id == 0xA0) { mkv::Cursor::Element inner; if (!c.header(inner) || inner.id != 0xA1) continue; }
            if (c.vint(false) != t.track || !c.ok) continue;
            const int16_t apart = (int16_t)(c.p[c.at] << 8 | c.p[c.at + 1]);
            if (e.id == 0xA3 && !(c.p[c.at + 2] & 0x80)) continue;
            tick = std::llround((key.time + t.start) / t.scale) - apart;
            at = skip;
            started = true;
        }
        if (!started) { run.broken = true; return run; }
    }
    int count = 0;
    double beyond = 1e18;       // the last pictures before a keyframe can be stored after it
    while (true) {
        if (n - at < 12) { run.need = from + (int64_t)at + 65536; return run; }
        mkv::Cursor c(p + at, n - at);
        mkv::Cursor::Element e;
        if (!c.header(e)) { run.broken = true; return run; }
        const size_t data = at + e.data;
        if (e.id == 0x1F43B675) { at = data; continue; }
        if (e.unknown || e.size > (256u << 20)) { run.broken = true; return run; }
        if (e.id == 0xE7) {
            if (n - data < e.size) { run.need = from + (int64_t)(data + e.size); return run; }
            tick = (int64_t)mkv::number(p + data, (size_t)e.size);
        } else if (e.id == 0xA3 || e.id == 0xA0) {
            // The table knows better than to load what sound and subtitles have to say, but what it takes to step over them is here.
            size_t block = data, size = (size_t)e.size;
            if (e.id == 0xA0) {
                mkv::Cursor g(p + data, std::min(n - data, size));
                mkv::Cursor::Element inner;
                if (!g.header(inner)) { run.need = from + (int64_t)(data + size); return run; }
                block = data + inner.data; size = (size_t)inner.size;
                if (inner.id != 0xA1) { at = data + (size_t)e.size; if (at > n) { run.need = from + (int64_t)at + 65536; return run; } continue; }
            }
            if (n - std::min(n, block) < 16) { run.need = from + (int64_t)(block + size) + 65536; return run; }
            mkv::Cursor b(p + block, n - block);
            const uint64_t track = b.vint(false);
            if (track == t.track && b.ok) {
                const double time = (double)(tick + (int16_t)(b.p[b.at] << 8 | b.p[b.at + 1])) * t.scale - t.start;
                const bool lit = e.id == 0xA3 && (b.p[b.at + 2] & 0x80), laced = b.p[b.at + 2] & 0x06;
                if (laced) { run.broken = true; return run; }
                if (started && time > beyond) { run.broken = true; return run; }
                if (started || std::abs(time - key.time) < std::max(close, t.scale * 1.5)) {
                    started = true;
                    if (block + size > n) { run.need = from + (int64_t)(block + size); return run; }
                    const size_t bytes = block + b.at + 3;
                    run.pictures.push_back({(int64_t)bytes, (int64_t)(block + size - bytes), time, lit || run.pictures.empty()});
                    if (single || std::abs(time - until) <= close) { run.whole = true; return run; }
                    if (++count > 2000) { run.broken = true; return run; }
                    if (lit && time > until + close) beyond = time;
                }
            }
        } else if (e.id == 0x1C53BB6B || e.id == 0x1254C367) {
            run.broken = true;      // past the film's last picture
            return run;
        }
        at = data + (size_t)e.size;
        if (at >= n) { run.need = from + (int64_t)at + 65536; return run; }
    }
}

// MARK: - How two copies line up

namespace detail {

/// How unusual the distance to the keyframe before is, 0 to 1. Those that come every so many pictures say nothing.
inline std::vector<float> oddity(const std::vector<Keyframe> &keys) {
    std::vector<float> out(keys.size(), 0.f);
    std::map<long, int> count;
    auto cell = [&](size_t i) { return std::lround((keys[i].time - keys[i - 1].time) * 100.0); };
    for (size_t i = 1; i < keys.size(); ++i) ++count[cell(i)];
    const double all = std::log2((double)std::max<size_t>(keys.size(), 2));
    for (size_t i = 1; i < keys.size(); ++i) {
        int same = 0;
        for (long d = -1; d <= 1; ++d) { auto it = count.find(cell(i) + d); if (it != count.end()) same += it->second; }
        out[i] = (float)std::max(0.0, 1.0 - std::log2((double)same) / all);
    }
    return out;
}

} // namespace detail

/// Speeds that one copy can have against the other: 24 and 23.976 pictures a second, and 25 made of either.
constexpr double kSpeeds[] = {1.0, 1.001, 1 / 1.001, 25.0 * 1.001 / 24, 24 / 25.0 / 1.001, 25.0 / 24, 24.0 / 25};

/// Moves that make keyframes of both copies fall together, best first, all with the same speed. Empty when the tables can't tell.
inline std::vector<Move> lineUpKeys(const std::vector<Keyframe> &a, const std::vector<Keyframe> &b, double picture) {
    constexpr double kCell = 0.004, kReach = 900.0;
    const auto oa = detail::oddity(a), ob = detail::oddity(b);
    std::vector<std::pair<double, float>> ua, ub;
    for (size_t i = 0; i < a.size(); ++i) if (oa[i] >= 0.2f) ua.emplace_back(a[i].time, oa[i]);
    for (size_t i = 0; i < b.size(); ++i) if (ob[i] >= 0.2f) ub.emplace_back(b[i].time, ob[i]);
    if (ua.size() < 8 || ub.size() < 8) return {};

    struct Peak { double offset; double votes; };
    auto look = [&](double scale) {
        std::vector<Peak> peaks;
        std::vector<float> cells((size_t)(2 * kReach / kCell) + 4, 0.f);
        size_t low = 0;
        for (const auto &[tb, wb] : ub) {
            while (low < ua.size() && scale * ua[low].first < tb - kReach) ++low;
            for (size_t i = low; i < ua.size() && scale * ua[i].first < tb + kReach; ++i)
                cells[(size_t)((tb - scale * ua[i].first + kReach) / kCell) + 1] += std::min(wb, ua[i].second);
        }
        // How many votes a place gets by chance alone, somewhere among all of them. They only fall a whole number of pictures apart.
        const double each = std::accumulate(cells.begin(), cells.end(), 0.0) * picture / (2 * kReach);
        const double chance = 3.0 + each + 6.0 * std::sqrt(each);
        // Two pictures' width around a peak belongs to it.
        const int wide = std::max(2, (int)std::ceil(picture * 1.5 / kCell));
        for (int round = 0; round < 12; ++round) {
            size_t best = 0; float most = 0;
            for (size_t i = 1; i + 1 < cells.size(); ++i) {
                const float v = cells[i - 1] + cells[i] + cells[i + 1];
                if (v > most) { most = v; best = i; }
            }
            if (most < std::max(5.0, chance)) break;
            peaks.push_back({((double)best - 0.5) * kCell - kReach, most});
            for (int d = -wide; d <= wide; ++d) if ((long)best + d >= 0 && best + d < cells.size()) cells[best + d] = 0.f;
        }
        return peaks;
    };

    double chosen = 1;
    std::vector<Peak> best;
    for (double scale : kSpeeds) {
        auto peaks = look(scale);
        if (!peaks.empty() && (best.empty() || peaks[0].votes > best[0].votes * 1.15)) { best = std::move(peaks); chosen = scale; }
    }
    std::vector<Move> moves;
    for (const Peak &p : best) {
        // The middle one of all that fall there.
        std::vector<double> near;
        size_t low = 0;
        for (const auto &one : ub) {
            while (low < ua.size() && chosen * ua[low].first < one.first - p.offset - 0.012) ++low;
            for (size_t i = low; i < ua.size() && chosen * ua[i].first <= one.first - p.offset + 0.012; ++i) near.push_back(one.first - chosen * ua[i].first);
        }
        if (near.empty()) continue;
        std::nth_element(near.begin(), near.begin() + near.size() / 2, near.end());
        moves.push_back({chosen, near[near.size() / 2]});
    }
    return moves;
}

// MARK: - Which moments to take

struct Moment {
    size_t a = 0, b = 0;        // keyframes of the ordinary and the HDR copy
    double time = 0;            // in the HDR copy
    double at = 0;              // in the ordinary copy
    int64_t cost = 0;           // rough bytes beside the two keyframes themselves
    float odd = 0;              // likely a cut
    Move move;
};

/// Times in the HDR copy at which something agrees with a move, and how much that counts.
using Agreed = std::vector<std::pair<double, float>>;

/// Every keyframe of the HDR copy with the picture of the ordinary copy that shows the same, and what that one costs.
inline std::vector<Moment> moments(const FilmTable &a, const FilmTable &b, const std::vector<Move> &moves, double picture,
                                   const std::vector<Agreed> &support = {}) {
    std::vector<Moment> out;
    if (moves.empty()) return out;
    const auto oa = detail::oddity(a.keys), ob = detail::oddity(b.keys);
    const double close = std::max(0.005, picture * 0.4);
    auto before = [&](double t) -> long {      // the last keyframe that is shown by then
        auto it = std::upper_bound(a.keys.begin(), a.keys.end(), t + close, [](double v, const Keyframe &k) { return v < k.time; });
        return (long)(it - a.keys.begin()) - 1;
    };
    // Where a film was cut differently, each part has its own move: the one that most cuts nearby agree with.
    // `support` says so where keyframes can't, but it is thinner.
    const bool told = support.size() == moves.size();
    const double near = told ? 300 : 90, least = told ? 0.5 : 1.0;
    std::vector<Agreed> agree = told ? support : std::vector<Agreed>(moves.size());
    for (size_t m = 0; m < moves.size() && moves.size() > 1 && !told; ++m)
        for (size_t j = 0; j < b.keys.size(); ++j) {
            const double at = moves[m].predictOrdinary(b.keys[j].time);
            const long i = before(at);
            if (i >= 0 && std::abs(a.keys[(size_t)i].time - at) <= close) agree[m].emplace_back(b.keys[j].time, std::min(oa[(size_t)i], ob[j]));
        }
    std::vector<size_t> lows(moves.size(), 0), highs(moves.size(), 0);
    std::vector<double> sums(moves.size(), 0);
    const double last = a.keys.back().time;
    for (size_t j = 0; j < b.keys.size(); ++j) {
        const double t = b.keys[j].time;
        size_t m = 0;
        if (moves.size() > 1) {
            for (size_t k = 0; k < moves.size(); ++k) {
                while (highs[k] < agree[k].size() && agree[k][highs[k]].first <= t + near) sums[k] += agree[k][highs[k]++].second;
                while (lows[k] < highs[k] && agree[k][lows[k]].first < t - near) sums[k] -= agree[k][lows[k]++].second;
                if (sums[k] > sums[m] + 1e-6) m = k;
            }
            if (sums[m] < least) continue;
        }
        const double at = moves[m].predictOrdinary(t);
        if (at < -close || at > last + 10) continue;
        const long i = before(at);
        if (i < 0) continue;
        const Keyframe &key = a.keys[(size_t)i];
        Moment one;
        one.a = (size_t)i; one.b = j; one.time = t; one.at = at; one.move = moves[m];
        one.odd = std::min(oa[(size_t)i], ob[j]);
        const double off = at - key.time;
        if (off > close) {
            const double whole = (size_t)i + 1 < a.keys.size() ? a.keys[(size_t)i + 1].time - key.time : 5.0;
            if (off > 12 || whole <= 0) continue;
            // Pictures that are shown later but decoded first come along.
            one.cost = (int64_t)((double)(key.next - key.at) * std::min(1.0, (off + 4 * picture) / whole));
        }
        out.push_back(one);
    }
    return out;
}

/// Goes through a film so that it is spread evenly whenever one stops, and comes back to the parts that still have none.
class Spread {
public:
    Spread(std::vector<Moment> all, int parts) : _parts((size_t)std::max(1, parts)) {
        if (all.empty()) return;
        const double from = all.front().time, wide = std::max(1e-3, all.back().time - from + 1e-3);
        for (Moment &m : all) _parts[std::min(_parts.size() - 1, (size_t)((m.time - from) / wide * (double)_parts.size()))].left.push_back(m);
        for (Part &p : _parts) {
            // Cheapest last, to be taken off the end. Of two that cost nothing more, rather the one at a cut.
            std::sort(p.left.begin(), p.left.end(), [](const Moment &x, const Moment &y) { return x.cost != y.cost ? x.cost > y.cost : x.odd < y.odd; });
        }
        // Each step falls into the widest hole left: 0, 1/2, 1/4, 3/4, 1/8 and so on.
        size_t two = 1;
        while (two < _parts.size()) two *= 2;
        for (size_t i = 0; i < two; ++i) {
            size_t turned = 0;
            for (size_t bit = 1, back = two / 2; bit < two; bit *= 2, back /= 2) if (i & bit) turned += back;
            if (turned < _parts.size()) _order.push_back(turned);
        }
    }

    /// The next moment and the part it is from. Parts with fewer pairs, taken or on their way, come first.
    bool next(Moment &out, size_t &part) {
        for (int have = 0; have <= _most; ++have)
            for (size_t p : _order) {
                if (_parts[p].have != have || _parts[p].left.empty()) continue;
                out = _parts[p].left.back();
                _parts[p].left.pop_back();
                part = p;
                _most = std::max(_most, ++_parts[p].have);
                return true;
            }
        return false;
    }
    void failed(size_t part) { --_parts[part].have; }

private:
    struct Part { std::vector<Moment> left; int have = 0; };
    std::vector<Part> _parts;
    std::vector<size_t> _order;
    int _most = 0;
};

/// How much to ask for when a picture's size isn't known before it is there: enough for most of those seen so far.
class SizeGuess {
public:
    explicit SizeGuess(int64_t first) : _first(first) {}
    void saw(int64_t size) { _seen.insert(std::upper_bound(_seen.begin(), _seen.end(), size), size); }
    int64_t guess() const { return _seen.size() < 6 ? _first : _seen[_seen.size() * 17 / 20] + 4096; }
private:
    int64_t _first;
    std::vector<int64_t> _seen;
};

} // namespace hdrframes
