#include "HDRFramesCore.h"
#include <cassert>
#include <cmath>
#include <cstdio>
#include <fstream>
#include <iterator>
#include <thread>
#include <vector>

using namespace hdrframes;

static void fillPattern(std::vector<uint8_t> &y, int w, int h, int seed, int topBar, int botBar) {
    y.assign((size_t)w * h, 16);
    uint32_t state = (uint32_t)(seed * 2654435761u + 17u);
    int grid[8][16];
    for (int r = 0; r < 8; ++r) {
        for (int c = 0; c < 16; ++c) {
            state = state * 1664525u + 1013904223u;
            grid[r][c] = 24 + (int)((state >> 16) % 200u);
        }
    }
    const int activeH = std::max(1, h - topBar - botBar);
    for (int r = topBar; r < h - botBar; ++r) {
        const int gr = std::min(7, (r - topBar) * 8 / activeH);
        for (int c = 0; c < w; ++c) {
            const int gc = std::min(15, c * 16 / w);
            y[(size_t)r * w + c] = (uint8_t)grid[gr][gc];
        }
    }
}

int main() {
    // 1. PQ round-trip and LUT parity (< 1 LSB of uint16 across 0..10000 nits)
    assert(std::abs(nits(0.0) - 0.0) < 1e-6);
    assert(std::abs(nits(1.0) - 10000.0) < 1e-3);
    assert(std::abs(pq(100.0) - 0.5080784) < 1e-5);
    const auto &luts = detail::pqLUTs();
    for (int i = 0; i <= 1024; ++i) {
        const double p = (double)i / 1024.0;
        const double exactN = nits(p), fastN = luts.fastNits(p);
        assert(std::abs(exactN - fastN) <= std::max(1e-4, exactN * 2e-4));
        const double exactP = pq(exactN), fastP = luts.fastPQ(exactN);
        assert(std::abs(exactP - fastP) * 65535.0 < 1.0);
    }

    // 2. Neutral grey invariance & CachedPlanes round-trip
    for (int r = 0; r < 3; ++r) {
        const double sum = kInvP3To2020[r][0] + kInvP3To2020[r][1] + kInvP3To2020[r][2];
        assert(std::abs(sum - 1.0) < 1e-6);
    }
    {
        const size_t n = (size_t)kW * kH;
        std::vector<float> y(n, 16.f + 0.5f * 219.f), u(n, 128.f), v(n, 128.f);
        auto sdrPic = planesToPictureU16(y, u, v, false);
        auto hdrPic = planesToPictureU16(y, u, v, true);
        auto cachedHdr = CachedPlanes::encode(y, u, v).toPictureU16(true);
        assert(std::abs((int)sdrPic[0] - (int)std::lround(0.5 * 65535.0)) <= 1);
        assert(std::abs((int)hdrPic[0] - (int)std::lround(0.5 * 65535.0)) <= 2);
        assert(hdrPic[0] == hdrPic[1] && hdrPic[1] == hdrPic[2]);
        assert(std::abs((int)hdrPic[0] - (int)cachedHdr[0]) <= 1);
    }

    // 3. 10-bit planar, P010 (>> 6 MSB-aligned), and interleaved NV12/P010 UV parity
    {
        const int w = 640, h = 360;
        std::vector<uint8_t> y8;
        fillPattern(y8, w, h, 3, 45, 45);
        std::vector<uint16_t> y10((size_t)w * h), p010((size_t)w * h);
        for (size_t i = 0; i < y8.size(); ++i) {
            y10[i] = (uint16_t)(y8[i] << 2);
            p010[i] = (uint16_t)(y10[i] << 6); // CoreVideo P010 upper-10-bit packing
        }

        auto d8 = downsamplePlane(y8.data(), w, h, w, 8, kEdgeW, kEdgeH, nullptr);
        auto d10 = downsamplePlane(reinterpret_cast<const uint8_t *>(y10.data()), w, h, w * 2, 10, kEdgeW, kEdgeH, nullptr);
        auto dP010 = downsamplePlane(reinterpret_cast<const uint8_t *>(p010.data()), w, h, w * 2, 10, kEdgeW, kEdgeH, nullptr, 6);
        for (size_t i = 0; i < d8.size(); ++i) {
            assert(std::abs(d8[i] - d10[i]) < 1e-4f);
            assert(std::abs(d8[i] - dP010[i]) < 1e-4f);
        }

        // Bi-planar UV test (8-bit NV12 and 10-bit P010)
        const int cw = w / 2, ch = h / 2;
        std::vector<uint8_t> uv8((size_t)cw * ch * 2);
        std::vector<uint16_t> uv10((size_t)cw * ch * 2);
        for (size_t i = 0; i < (size_t)cw * ch; ++i) {
            uv8[i * 2 + 0] = 100;
            uv8[i * 2 + 1] = 160;
            uv10[i * 2 + 0] = (uint16_t)((100 << 2) << 6);
            uv10[i * 2 + 1] = (uint16_t)((160 << 2) << 6);
        }
        SampleGrid cg = SampleGrid::make(cw, ch, kW, kH, nullptr);
        std::vector<float> u8, v8, u10, v10;
        downsampleBiPlanarUVInto(uv8.data(), cw * 2, 8, 0, cg, u8, v8);
        downsampleBiPlanarUVInto(reinterpret_cast<const uint8_t *>(uv10.data()), cw * 4, 10, 6, cg, u10, v10);
        for (size_t i = 0; i < u8.size(); ++i) {
            assert(std::abs(u8[i] - 100.f) < 1e-3f && std::abs(v8[i] - 160.f) < 1e-3f);
            assert(std::abs(u10[i] - 100.f) < 1e-3f && std::abs(v10[i] - 160.f) < 1e-3f);
        }

        Box box;
        std::string prob;
        assert(detectEdges({d8}, false, box, prob));
        assert(std::abs(box.top - 45.0 / 360.0) < 0.02);
        assert(std::abs(box.bottom - (360.0 - 45.0) / 360.0) < 0.02);
        assert(box.left == 0.0 && box.right == 1.0);
    }

    // 4. Multi-cut offset recovery + Tier-0 fast probe lock + PAL/NTSC speed-drift recovery
    {
        std::vector<double> ta, tb;
        std::vector<Signature> sa, sb;
        const int w = 256, h = 144;
        for (int k = 0; k < 40; ++k) {
            std::vector<uint8_t> y;
            fillPattern(y, w, h, k * 7 + 1, 0, 0);
            auto lA = downsamplePlane(y.data(), w, h, w, 8, kW, kH, nullptr);
            std::vector<float> lB(lA.size());
            for (size_t i = 0; i < lA.size(); ++i) lB[i] = 16.f + std::min(219.f, (lA[i] - 16.f) * 1.15f);
            Signature sigA, sigB;
            assert(signature(lA, sigA) && signature(lB, sigB));
            assert(dotSig(sigA, sigB) > 0.99f);
            const double t = 10.0 + k * 4.0;
            ta.push_back(t); sa.push_back(sigA);
            tb.push_back(t + (k < 20 ? 7.5 : 19.25)); sb.push_back(sigB);
        }
        std::string prob;
        auto offs = findOffsets(ta, sa, tb, sb, prob);
        assert(offs.size() == 2);
        bool saw1 = false, saw2 = false;
        for (double o : offs) {
            if (std::abs(o - 7.5) < 0.1) saw1 = true;
            if (std::abs(o - 19.25) < 0.1) saw2 = true;
        }
        assert(saw1 && saw2);

        // Tier-0 lock must reject multi-cut films and accept single-offset films
        Move locked;
        assert(!tryFastProbeLock(ta, sa, tb, sb, locked));

        std::vector<double> tbSingle;
        for (double t : ta) tbSingle.push_back(t + 3.2);
        assert(tryFastProbeLock(ta, sa, tbSingle, sb, locked));
        assert(std::abs(locked.offset - 3.2) < 0.1);

        // PAL 25fps vs 23.976fps drift recovery across a 20-minute span (51s drift)
        std::vector<double> taLong, tbPAL;
        constexpr double kScale = 25.0 / 23.976023976;
        for (size_t k = 0; k < ta.size(); ++k) {
            const double t = 10.0 + (double)k * 30.0;
            taLong.push_back(t);
            tbPAL.push_back(t * kScale + 4.0);
        }
        auto palMoves = findMoves(taLong, sa, tbPAL, sb, 6, prob);
        assert(palMoves.size() == 1);
        assert(std::abs(palMoves[0].scale - kScale) < 1e-4 && std::abs(palMoves[0].offset - 4.0) < 0.2);

        auto picks = choosePicks(tb, sb, 20);
        assert(picks.size() >= 15 && picks.size() <= 25);
    }

    // 5. Name sanitization matches frames.py
    assert(sanitizeName("Ghost in the Shell (1995)") == "ghost-in-the-shell-1995");
    assert(sanitizeName("   !!!  ") == "film");
    assert(sanitizeName("A" + std::string(60, 'b')).size() == 48);

    // 6. .npz write + summary read round-trip
    {
        Dataset ds;
        ds.film = "sol-levante";
        ds.drawn = true;
        const size_t n = (size_t)kW * kH * 3;
        for (int i = 0; i < 3; ++i) {
            ds.sdr.emplace_back(n, (uint16_t)(1000 * (i + 1)));
            ds.hdr.emplace_back(n, (uint16_t)(2000 * (i + 1)));
            ds.t.push_back(12.5f + i * 10.f);
            ds.at.push_back(10.0f + i * 10.f);
            ds.like.push_back(0.97f + i * 0.005f);
        }
        auto zip = encodeNPZ(ds);
        auto sum = readNPZSummary(zip);
        assert(sum.valid);
        assert(sum.film == "sol-levante");
        assert(sum.pairs == 3);
        assert(sum.drawn == true);
        assert(std::abs(sum.meanLike - 0.975f) < 1e-4f);
    }

    // 7. Single pictures are kept as they are, however the decoder lays them out, in a file that is written piece by piece
    {
        const int w = 38, h = 22, cw = 19, ch = 11, stride = 48;
        std::vector<uint8_t> y8((size_t)stride * h, 255), u8((size_t)stride * ch, 255), v8(u8), uv8(u8);
        std::vector<uint16_t> y10((size_t)stride * h, 1023), u10((size_t)stride * ch, 1023), v10(u10), uvTop(u10), yTop(y10);
        for (int r = 0; r < h; ++r) for (int x = 0; x < w; ++x) {
            y8[r * stride + x] = (uint8_t)(16 + r * 9 + x);
            y10[r * stride + x] = (uint16_t)(64 + r * 37 + x);
            yTop[r * stride + x] = (uint16_t)(y10[r * stride + x] << 6);
        }
        for (int r = 0; r < ch; ++r) for (int x = 0; x < cw; ++x) {
            u8[r * stride + x] = uv8[r * stride + x * 2] = (uint8_t)(r * 11 + x);
            v8[r * stride + x] = uv8[r * stride + x * 2 + 1] = (uint8_t)(200 - r - x);
            u10[r * stride + x] = (uint16_t)(r * 41 + x);
            v10[r * stride + x] = (uint16_t)(1000 - r - x);
            uvTop[r * stride + x * 2] = (uint16_t)(u10[r * stride + x] << 6);
            uvTop[r * stride + x * 2 + 1] = (uint16_t)(v10[r * stride + x] << 6);
        }
        auto bytes = [](const std::vector<uint16_t> &v) { return reinterpret_cast<const uint8_t *>(v.data()); };
        FilmPicture apart, inTurns, apart10, inTurns10;
        apart10.bits = inTurns10.bits = 10;
        copyPicture<uint8_t>(y8.data(), stride, u8.data(), stride, v8.data(), stride, w, h, 0, apart);
        copyPicture<uint8_t>(y8.data(), stride, uv8.data(), stride, nullptr, 0, w, h, 0, inTurns);
        copyPicture<uint16_t>(bytes(y10), stride * 2, bytes(u10), stride * 2, bytes(v10), stride * 2, w, h, 0, apart10);
        copyPicture<uint16_t>(bytes(yTop), stride * 2, bytes(uvTop), stride * 2, nullptr, 0, w, h, 6, inTurns10);
        assert(apart.y == inTurns.y && apart.c == inTurns.c);
        assert(apart10.y == inTurns10.y && apart10.c == inTurns10.c);
        const uint8_t *luma = apart.y.data() + apart.y.size() - w * h, *chroma = apart.c.data() + apart.c.size() - cw * ch * 2;
        assert(luma[3 * w + 5] == 16 + 27 + 5 && chroma[(2 * cw + 4) * 2] == 26 && chroma[(2 * cw + 4) * 2 + 1] == 194);
        const uint8_t *last = apart10.y.data() + apart10.y.size() - 2;
        assert(detail::get16(last) == 64 + 21 * 37 + 37);

        // A black screen in either range, and one that isn't.
        for (const bool full : {false, true}) for (const int over : {0, 60}) {
            const std::vector<uint8_t> even((size_t)w * h, (uint8_t)((full ? 0 : 16) + over));
            FilmPicture one;
            one.full = full;
            copyPicture<uint8_t>(even.data(), w, even.data(), w, nullptr, 0, w, h, 0, one);
            assert((one.light < kNearBlack) == (over == 0));
        }

        const std::string path = "/tmp/pplay-pictures-" + std::to_string((unsigned long)std::hash<std::thread::id>{}(std::this_thread::get_id())) + ".npz";
        NPZFile file(path.c_str());
        assert(file.add("y00.npy", NPZFile::pack(apart10.y)) && file.add("c00.npy", NPZFile::pack(apart10.c)));
        assert(addFacts(file, {12.5f}, apart10, sanitizeName("Dust Choir S1 E2 tt1:1:2", 200)) && file.close());
        std::ifstream in(path, std::ios::binary);
        const std::vector<uint8_t> zip((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
        std::remove(path.c_str());
        assert((int64_t)zip.size() == file.size());
        const uint8_t *end = zip.data() + zip.size() - 22;
        assert(detail::get32(end) == 0x06054b50u && detail::get16(end + 10) == 7);
        const uint8_t *entry = zip.data() + detail::get32(end + 16);
        for (const std::string name : {"y00.npy", "c00.npy", "t.npy", "bits.npy", "full.npy", "matrix.npy", "film.npy"}) {
            const uint8_t *local = zip.data() + detail::get32(entry + 42), *body = local + 30 + name.size();
            assert(std::string(entry + 46, entry + 46 + name.size()) == name && std::string(local + 30, local + 30 + name.size()) == name);
            assert(detail::crc32(body, detail::get32(entry + 20)) == detail::get32(entry + 16));
            if (name == "y00.npy") assert(std::vector<uint8_t>(body, body + detail::get32(entry + 20)) == apart10.y);
            entry += 46 + name.size();
        }
        assert(!NPZFile("/nowhere/at all.npz").close());
        assert(sanitizeName("Dust Choir S1 E2 tt1:1:2", 200) == "dust-choir-s1-e2-tt1-1-2");
    }
    return 0;
}
