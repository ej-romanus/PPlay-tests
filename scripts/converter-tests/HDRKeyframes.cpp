#include "HDRKeyframes.h"
#include <cassert>
#include <cstdio>
#include <random>

using namespace hdrframes;

static constexpr double kPicture = 1001.0 / 24000.0;

/// A film's keyframes: at each cut, and every `each` pictures after one.
static std::vector<Keyframe> keys(const std::vector<int> &cuts, int pictures, int each, double from, double scale = 1) {
    std::vector<Keyframe> out;
    size_t cut = 0;
    int last = 0;
    for (int i = 0; i < pictures; ++i) {
        const bool cuts_here = cut < cuts.size() && cuts[cut] == i;
        if (cuts_here) ++cut;
        if (i && !cuts_here && i - last < each) continue;
        last = i;
        Keyframe k;
        k.time = std::round((from + i * kPicture) * scale * 1000) / 1000;      // as Matroska writes it
        k.at = (int64_t)i * 100000;
        k.next = k.at + (int64_t)each * 100000;
        out.push_back(k);
    }
    return out;
}

static std::string vint(uint64_t v, int n) { std::string s; for (int i = n - 1; i >= 0; --i) s += (char)(v >> (8 * i)); s[0] |= (char)(1 << (8 - n)); return s; }
static std::string box(const std::string &id, const std::string &body, int n = 8) { return id + vint(body.size(), n) + body; }
static std::string num(uint64_t v, int n) { std::string s; for (int i = n - 1; i >= 0; --i) s += (char)(v >> (8 * i)); return s; }
static std::string block(int track, int apart, bool key, const std::string &body) { return box("\xA3", vint(track, 1) + num((uint16_t)apart, 2) + (char)(key ? 0x80 : 0) + body, 4); }

int main() {
    std::mt19937 dice(7);
    std::vector<int> cuts;
    const int pictures = 24 * 60 * 90;
    for (int at = 40; at < pictures; at += 20 + (int)(dice() % 200)) cuts.push_back(at);

    // How they line up: another beginning, every one or two seconds between cuts.
    {
        const auto a = keys(cuts, pictures, 24, 0), b = keys(cuts, pictures, 48, 7.3);
        const auto moves = lineUpKeys(a, b, kPicture);
        assert(moves.size() == 1);
        assert(moves[0].scale == 1.0 && std::abs(moves[0].offset - 7.3) < 0.002);
        FilmTable ta, tb;
        ta.keys = a; tb.keys = b;
        const auto all = moments(ta, tb, moves, kPicture);
        assert(all.size() == b.size());
        size_t free = 0;
        for (const auto &m : all) { free += m.cost == 0; assert(std::abs(m.at + 7.3 - m.time) < 0.003); }
        assert(free >= cuts.size() - 5);

        // Wherever one stops, all parts of the film are in it.
        Spread spread(all, 240);
        std::vector<int> parts(8, 0);
        Moment one; size_t part;
        for (int i = 0; i < 80; ++i) { assert(spread.next(one, part)); assert(one.cost == 0 && one.odd > 0.2f); ++parts[(size_t)(one.time / (pictures * kPicture + 8) * 8)]; }
        for (int n : parts) assert(n >= 8 && n <= 12);
        for (int i = 80; i < 240; ++i) assert(spread.next(one, part));
        spread.failed(17);
        assert(spread.next(one, part) && part == 17);
        size_t more = 241;
        while (spread.next(one, part)) ++more;
        assert(more == all.size());
    }
    // Other speeds.
    for (double scale : {24.0 * 1001 / 24000, 25.0 * 1001 / 24000, 24000.0 / 1001 / 25}) {
        const auto moves = lineUpKeys(keys(cuts, pictures, 24, 0), keys(cuts, pictures, 250, 3, scale), kPicture);
        assert(moves.size() == 1 && std::abs(moves[0].scale - scale) < 1e-9 && std::abs(moves[0].offset - 3 * scale) < 0.003);
    }
    // Two minutes are missing in the middle: each half has its own move.
    {
        const int from = pictures / 2, gone = 24 * 120;
        std::vector<int> fewer;
        for (int c : cuts) if (c < from) fewer.push_back(c); else if (c >= from + gone) fewer.push_back(c - gone);
        FilmTable ta, tb;
        ta.keys = keys(cuts, pictures, 24, 0); tb.keys = keys(fewer, pictures - gone, 48, 0);
        const auto moves = lineUpKeys(ta.keys, tb.keys, kPicture);
        assert(moves.size() == 2);
        for (const auto &m : moments(ta, tb, moves, kPicture)) {
            const double middle = from * kPicture;
            if (m.time < middle - 100) assert(std::abs(m.at - m.time) < 0.003);
            if (m.time > middle + 100) assert(std::abs(m.at - m.time - gone * kPicture) < 0.003);
        }
    }
    // Keyframes every two seconds and nothing else, or another film: the tables can't tell.
    assert(lineUpKeys(keys({}, pictures, 48, 0), keys({}, pictures, 48, 5), kPicture).empty());
    {
        std::vector<int> other;
        for (int at = 33; at < pictures; at += 20 + (int)(dice() % 200)) other.push_back(at);
        assert(lineUpKeys(keys(cuts, pictures, 24, 0), keys(other, pictures, 24, 0), kPicture).empty());
    }

    // The bytes of a picture in Matroska: a keyframe in the middle of a cluster, and one further on in the next.
    {
        const std::string sound(300, 's'), first(5000, 'A'), second(900, 'B'), third(800, 'C'), fourth(700, 'D'), next(4000, 'E');
        std::string cluster = box("\xE7", num(10000, 2), 1) + block(2, 0, true, sound);
        const int64_t within = (int64_t)cluster.size();
        cluster += block(1, 42, true, first) + block(2, 30, true, sound) + block(1, 167, false, second) + block(1, 83, false, third);
        for (int width : {4, 8}) {
            const std::string id("\x1F\x43\xB6\x75", 4);
            const std::string file = std::string(100, 'x') + box(id, cluster, width) + box(id, box("\xE7", num(10200, 2), 1) + block(1, 9, false, fourth) + block(1, 50, true, next), width);
            FilmTable t;
            t.kind = FilmTable::Kind::Matroska;
            t.track = 1; t.size = (int64_t)file.size();
            Keyframe k; k.time = 10.042; k.at = 100; k.within = within; k.next = (int64_t)file.size();
            t.keys = {k};
            const int64_t from = firstByte(t, 0);
            auto load = [&](double until, size_t start) {      // a little at a time, as asked for
                size_t have = start;
                for (int i = 0; i < 50; ++i) {
                    have = std::min(have, file.size() - (size_t)from);
                    const Run run = readRun(t, 0, until, 0.016, (const uint8_t *)file.data() + from, have);
                    assert(!run.broken);
                    if (run.whole) return run;
                    assert(run.need > from + (int64_t)have);
                    have = (size_t)(run.need - from);
                }
                assert(false);
                return Run{};
            };
            Run run = load(10.042, 100);
            assert(run.pictures.size() == 1 && run.pictures[0].key && run.pictures[0].size == 5000 && file[(size_t)(from + run.pictures[0].at)] == 'A');
            run = load(10.209, 40);
            assert(run.pictures.size() == 4 && file[(size_t)(from + run.pictures[3].at)] == 'D' && std::abs(run.pictures[3].time - 10.209) < 1e-9 && !run.pictures[3].key);
            // Something else is there than the table says.
            t.track = 5;
            assert(readRun(t, 0, 10.042, 0.016, (const uint8_t *)file.data() + from, file.size() - (size_t)from).broken);
        }
    }
    // An MP4's table, with pictures that are shown in another order than they are stored in.
    {
        auto atom = [](const char *name, const std::string &body) { return num(body.size() + 8, 4) + name + body; };
        const std::string stts = num(0, 4) + num(1, 4) + num(8, 4) + num(1001, 4);
        std::string ctts = num(0, 4) + num(8, 4);
        for (int shift : {1, 3, 1, 0, 1, 3, 1, 0}) ctts += num(1, 4) + num((uint64_t)shift * 1001 + 1001, 4);
        const std::string stss = num(0, 4) + num(2, 4) + num(1, 4) + num(5, 4);
        std::string stsz = num(0, 4) + num(0, 4) + num(8, 4);
        for (int i = 0; i < 8; ++i) stsz += num(1000 + (uint64_t)i, 4);
        const std::string stsc = num(0, 4) + num(2, 4) + num(1, 4) + num(3, 4) + num(1, 4) + num(2, 4) + num(5, 4) + num(1, 4);
        const std::string stco = num(0, 4) + num(2, 4) + num(50000, 4) + num(60000, 4);
        const std::string mdhd = std::string(12, 0) + num(24000, 4) + num(8008, 4) + num(0, 4);
        const std::string hdlr = std::string(8, 0) + "vide" + std::string(12, 0);
        const std::string stbl = atom("stts", stts) + atom("ctts", ctts) + atom("stss", stss) + atom("stsz", stsz) + atom("stsc", stsc) + atom("stco", stco);
        std::string file = atom("ftyp", "isom0000") + atom("moov", atom("trak", atom("mdia", atom("mdhd", mdhd) + atom("hdlr", hdlr) + atom("minf", atom("stbl", stbl)))));
        file.resize(70000);
        const FilmTable t = readTable([&](int64_t at, int64_t count) { return file.substr((size_t)at, (size_t)count); }, (int64_t)file.size());
        assert(t.kind == FilmTable::Kind::Mp4 && t.samples.size() == 8 && t.keys.size() == 2);
        assert(t.keys[1].at == 60000 + 1003);
        assert(t.samples[3].at == 60000 && t.samples[2].at == 50000 + 1000 + 1001);
        assert(std::abs(t.keys[0].time - 0) < 1e-9 && std::abs(t.keys[1].time - 4 * kPicture) < 1e-9);
        // The second one shown is the last of the four stored, so all four are needed.
        const Run run = readRun(t, 0, 3 * kPicture, 0.016, nullptr, 0);
        assert(!run.whole && run.need == 51000);
        const std::string piece(20000, 0);
        assert(readRun(t, 0, 2 * kPicture, 0.016, (const uint8_t *)piece.data(), piece.size()).pictures.size() == 3);
    }
    SizeGuess sizes(700000);
    assert(sizes.guess() == 700000);
    for (int i = 1; i <= 20; ++i) sizes.saw(i * 1000);
    assert(sizes.guess() == 18000 + 4096);
    return 0;
}
