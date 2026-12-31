#pragma once
// The usual way: pictures of one copy are looked for in the other, by a few workers. Only HDRFrames.mm uses this.
#include "HDRFramesFilm.h"

namespace {

// MARK: - Pool Sizing Helper

static int chooseWorkerCount(const FilmSpec &spec, int width, int height, bool isHDR) {
    const int cores = std::max(2, (int)std::thread::hardware_concurrency());
    int byTransport = 4;
    switch (spec.transport) {
        case Transport::LocalFile:    byTransport = std::min(6, std::max(2, cores / 2)); break;
        case Transport::LoopbackHTTP: byTransport = 2; break;
        case Transport::LANHTTP:      byTransport = 4; break;
#if TARGET_OS_IPHONE
        case Transport::RemoteHTTPS:  byTransport = 4; break;
#else
        case Transport::RemoteHTTPS:  byTransport = 8; break;
#endif
    }
#if TARGET_OS_IPHONE
    const size_t avail = os_proc_available_memory();
    const size_t bpp = isHDR ? 2 : 1;
    const size_t frameBytes = (size_t)std::max(width, 640) * (size_t)std::max(height, 360) * 3 / 2 * bpp;
    const size_t perWorker = frameBytes * 5 + (16ULL << 20);
    const size_t budget = std::min<size_t>((size_t)(avail * 0.30), 480ULL << 20);
    const int byMem = std::clamp<int>((int)(budget / std::max<size_t>(perWorker, 1)), 1, 4);
    return std::min(byTransport, byMem);
#else
    (void)width; (void)height; (void)isHDR;
    return byTransport;
#endif
}

struct CachedHDRFrame {
    double time = 0.0;
    Signature sig{};
    CachedPlanes planes;
};

struct MatchedPair {
    std::vector<uint16_t> sdr;
    std::vector<uint16_t> hdr;
    float t = 0.f;
    float at = 0.f;
    float like = 0.f;
};

// Matches a single cached HDR frame against an ordinary worker using:
// - Shared scene-cut IDR pre-roll optimization (using exact `firstDecodedTime` so no false duplicate GOP seeks occur!)
// - Single-pass [-1.0, +4.0] unsure scan (zero dead-code re-seek!)
// - AVDISCARD_NONREF pre-roll skipping & unimodal peak early-exit
// - Zero-copy av_frame_ref chroma deferral
static bool matchOneHDRFrame(OpenedFilm &ord, const CachedHDRFrame &hdrFrame,
                             std::vector<Move> &moves, std::optional<Move> &sure,
                             MatchedPair &outPair) {
    float bestLike = 0.f;
    double bestAt = -1.0;
    std::vector<float> bestY;
    FramePtr bestRawFrame;
    Move matchedMove{};

    std::vector<float> oy;
    std::string ignore;

    auto scanWindow = [&](double first, double last, double seekTarget, bool allowForward,
                          double earlyCheckAfter, double expected, bool locked, float &locBest, double &locAt,
                          std::vector<float> &locY, FramePtr &locFrame, double *firstDecoded) {
        ord.around(first, last, seekTarget, allowForward, firstDecoded, [&](double at, const AVFrame *other) -> bool {
            if (!ord.lumaInto(other, false, oy, ignore)) return true;
            Signature os;
            if (!signature(oy, os)) return true;
            const float like = dotSig(os, hdrFrame.sig);
            if (like > locBest) {
                locBest = like;
                locAt = at;
                if (like >= 0.95f) {
                    locY = oy;
                    if (!locFrame) locFrame.reset(av_frame_alloc());
                    av_frame_unref(locFrame.get());
                    av_frame_ref(locFrame.get(), other);
                }
            }
            // Nearly the same picture where it was expected, and the next one isn't closer: that was it.
            if (locked && locBest >= 0.985f && std::abs(locAt - expected) <= 0.06 && (at - locAt) >= 0.04 && like <= locBest) return false;
            // If we already passed the narrow initial sub-window (e.g. +1.0s) with a clean match, stop!
            if (earlyCheckAfter > 0.0 && at > earlyCheckAfter && locBest >= 0.955f) return false;
            // Unimodal peak early-exit once we passed a strong match peak by 2 or 3 frames and similarity drops.
            if (locBest >= 0.97f && (at - locAt) >= 0.09 && like < locBest - 0.01f) return false;
            return true;
        });
    };

    for (size_t mi = 0; mi < moves.size(); ++mi) {
        const Move move = moves[mi];
        const bool isSure = sure.has_value() && mi == 0 &&
                            std::abs(move.offset - sure->offset) < 1e-6 &&
                            std::abs(move.scale - sure->scale) < 1e-6;
        const double expected = move.predictOrdinary(hdrFrame.time);
        float locBest = 0.f;
        double locAt = -1.0;
        std::vector<float> locY;
        FramePtr locFrame;

        if (isSure) {
            const double tightFirst = expected - 0.16, tightLast = expected + 0.16;
            const bool canReuse = ord.lastDecodedTime >= 0.0 && ord.lastDecodedTime <= tightFirst && (tightFirst - ord.lastDecodedTime) < 2.0;
            if (canReuse) {
                scanWindow(tightFirst, tightLast, tightFirst, true, 0.0, expected, true, locBest, locAt, locY, locFrame, nullptr);
            } else {
                double firstDecoded = -1.0;
                scanWindow(tightFirst, tightLast, expected + 0.04, false, 0.0, expected, true, locBest, locAt, locY, locFrame, &firstDecoded);
                // The wider window only if the tight one missed it, because the seek landed later or the copies drift a little.
                if (locBest < 0.96f) {
                    const double wideFirst = expected - 0.35, wideLast = expected + 0.35;
                    if (firstDecoded < 0.0 || firstDecoded > wideFirst + 0.001) {
                        const double earlierLast = (firstDecoded > wideFirst && firstDecoded <= wideLast) ? (firstDecoded - 0.01) : wideLast;
                        scanWindow(wideFirst, earlierLast, wideFirst, false, 0.0, expected, false, locBest, locAt, locY, locFrame, nullptr);
                    }
                    if (locBest < 0.96f && ord.lastDecodedTime < wideLast) {
                        scanWindow(tightLast, wideLast, tightLast, true, 0.0, expected, false, locBest, locAt, locY, locFrame, nullptr);
                    }
                }
            }
        } else {
            // Single-pass [-1.0, +4.0] scan: stops right after +1.0 if matched, otherwise continues forward with 0 re-seeks!
            scanWindow(expected - 1.0, expected + 4.0, expected - 1.0, false, expected + 1.0, expected, false,
                       locBest, locAt, locY, locFrame, nullptr);
            if (locBest < 0.955f) {
                scanWindow(expected - 4.0, expected - 1.0, expected - 4.0, false, 0.0, expected, false,
                           locBest, locAt, locY, locFrame, nullptr);
            }
        }

        if (locBest > bestLike && locFrame && !locY.empty()) {
            bestLike = locBest;
            bestAt = locAt;
            bestY = std::move(locY);
            bestRawFrame = std::move(locFrame);
            matchedMove = move;
        }
        if ((isSure && bestLike >= 0.955f) || bestLike > 0.975f) break;
    }

    if (bestAt < 0.0 || bestLike < 0.95f || !bestRawFrame || bestY.empty()) return false;

    const double exactOffset = hdrFrame.time - matchedMove.scale * bestAt;
    if (!sure.has_value() || std::abs(exactOffset - sure->offset) > 0.2 || std::abs(matchedMove.scale - sure->scale) > 1e-6) {
        Move refined{matchedMove.scale, exactOffset};
        std::vector<Move> nextMoves;
        nextMoves.push_back(refined);
        for (const Move &m : moves) {
            if ((std::abs(m.offset - exactOffset) > 0.2 || std::abs(m.scale - refined.scale) > 1e-6) && nextMoves.size() < 5) {
                nextMoves.push_back(m);
            }
        }
        moves = std::move(nextMoves);
        sure = moves[0];
    }

    std::vector<float> bestU, bestV;
    if (!ord.chroma128Into(bestRawFrame.get(), bestU, bestV, ignore)) return false;
    bestRawFrame.reset();

    outPair.sdr = planesToPictureU16(bestY, bestU, bestV, false);
    outPair.hdr = hdrFrame.planes.toPictureU16(true);
    outPair.t = (float)hdrFrame.time;
    outPair.at = (float)bestAt;
    outPair.like = bestLike;
    return true;
}

/// Which copy a failure is about, so that another source is tried for that one. The two are what they turned out to be, whichever was given first.
enum class Copy { Ordinary, HDR, Pair };

/// The careful way, for copies without a table of keyframes, or whose keyframes have nothing in common: looks at pictures all
/// through both films, finds how they line up from those, and then searches the ordinary copy around each HDR picture.
static std::optional<std::vector<MatchedPair>> searchForPairs(std::unique_ptr<OpenedFilm> a, std::unique_ptr<OpenedFilm> b,
                                                              const FilmSpec &specA, const FilmSpec &specB, const RemoteMeta &metaA, const RemoteMeta &metaB,
                                                              PPHDRRangeSession *rangeSession, AbortToken &abortTok, std::atomic<bool> &rateLimited,
                                                              ProgressGate &gate, double minimumDuration, NSInteger minimumPairs, NSInteger maximumPairs,
                                                              NSInteger &code, std::string &why, Copy &copy) {
    auto fail = [&](NSInteger number, const std::string &text, Copy about = Copy::Pair) -> std::optional<std::vector<MatchedPair>> {
        code = number;
        why = text;
        copy = about;
        return std::nullopt;
    };
    const int nOrd = chooseWorkerCount(specA, a->dec->width, a->dec->height, false);
    const int nHDR = chooseWorkerCount(specB, b->dec->width, b->dec->height, true);
    const int swOrdThreads = (nOrd >= 4) ? 1 : 2;
    const int swHDRThreads = (nHDR >= 4) ? 1 : 2;

    std::vector<std::unique_ptr<OpenedFilm>> ordPool, hdrPool;
    ordPool.push_back(std::move(a));
    hdrPool.push_back(std::move(b));

    const int extraOrd = std::max(0, nOrd - 1);
    const int extraHDR = std::max(0, nHDR - 1);
    const int totalExtra = extraOrd + extraHDR;
    if (totalExtra > 0) {
        std::vector<std::unique_ptr<OpenedFilm>> extras((size_t)totalExtra);
        runParallel((size_t)totalExtra, [&](size_t idx) {
            const bool isOrdSide = (int)idx < extraOrd;
            const int localIdx = isOrdSide ? (int)idx : (int)idx - extraOrd;
            const FilmSpec &spec = isOrdSide ? specA : specB;
            const RemoteMeta &meta = isOrdSide ? metaA : metaB;
            if (!spec.isFileURL && !abortTok.waitMilliseconds(60 * (localIdx + 1))) return;
            if (rateLimited.load(std::memory_order_relaxed)) return;
            auto f = std::make_unique<OpenedFilm>();
            std::string p;
            if (f->open(spec, meta, rangeSession, minimumDuration, isOrdSide ? swOrdThreads : swHDRThreads,
                        &abortTok, &rateLimited, (uint32_t)(idx + 10), false, p)) {
                f->isHDR = !isOrdSide;
                f->colorSpace = isOrdSide ? ordPool[0]->colorSpace : hdrPool[0]->colorSpace;
                extras[idx] = std::move(f);
            }
        });
        for (int i = 0; i < extraOrd; ++i) if (extras[i]) ordPool.push_back(std::move(extras[i]));
        for (int i = 0; i < extraHDR; ++i) if (extras[extraOrd + i]) hdrPool.push_back(std::move(extras[extraOrd + i]));
    }
    if (abortTok.userCancelled()) return fail(2, "Cancelled.");
    gate.emit(PPHDRFrameStageOpening, 1.0, 0, true);

    const double lenA = ordPool[0]->length;
    const double lenB = hdrPool[0]->length;
    const double sharedLen = std::min(lenA, lenB);

    // MARK: Stage 1 — Parallel Black-Bar Detection + Free Tier-0 Probe Signatures (14 A + 14 B concurrently)
    gate.emit(PPHDRFrameStageMeasuring, 0.0, 0, true);
    constexpr int kProbes = 14;
    std::vector<std::vector<float>> looksA(kProbes), looksB(kProbes);
    std::vector<double> probeTimesA(kProbes, -1.0), probeTimesB(kProbes, -1.0);
    std::atomic<int> measureDone{0};
    std::string measureProblem;
    Copy measureSide = Copy::Pair, indexSide = Copy::Pair;
    std::mutex errMu;

    const size_t nWOrd = ordPool.size();
    const size_t nWHDR = hdrPool.size();
    runParallel(nWOrd + nWHDR, [&](size_t wIdx) {
        const bool isOrdSide = wIdx < nWOrd;
        const size_t localW = isOrdSide ? wIdx : (wIdx - nWOrd);
        const size_t sideWorkers = isOrdSide ? nWOrd : nWHDR;
        OpenedFilm &film = isOrdSide ? *ordPool[localW] : *hdrPool[localW];
        auto &looks = isOrdSide ? looksA : looksB;
        auto &ptimes = isOrdSide ? probeTimesA : probeTimesB;

        const int beginK = (int)(localW * kProbes / sideWorkers);
        const int endK = (int)((localW + 1) * kProbes / sideWorkers);
        for (int k = beginK; k < endK; ++k) {
            if (abortTok.cancelled()) return;
            const double frac = 0.08 + (0.85 - 0.08) * (double)k / (double)(kProbes - 1);
            if (FramePtr f = film.key(sharedLen * frac)) {
                std::vector<float> light;
                std::string p;
                if (!film.lumaInto(f.get(), true, light, p)) {
                    std::lock_guard<std::mutex> lock(errMu);
                    if (measureProblem.empty()) { measureProblem = p; measureSide = isOrdSide ? Copy::Ordinary : Copy::HDR; }
                    abortTok.triggerStageAbort();
                    return;
                }
                looks[k] = std::move(light);
                ptimes[k] = film.frameTime(f.get());
            }
            const int d = measureDone.fetch_add(1, std::memory_order_relaxed) + 1;
            gate.emit(PPHDRFrameStageMeasuring, (double)d / (double)(kProbes * 2), 0);
        }
    });

    if (abortTok.userCancelled()) return fail(2, "Cancelled.");
    if (!measureProblem.empty()) return fail(4, measureProblem, measureSide);

    std::vector<std::vector<float>> validLooksA, validLooksB;
    for (const auto &v : looksA) if (!v.empty()) validLooksA.push_back(v);
    for (const auto &v : looksB) if (!v.empty()) validLooksB.push_back(v);

    Box boxA, boxB;
    std::string problem;
    if (!detectEdges(validLooksA, false, boxA, problem)) return fail(4, problem, Copy::Ordinary);
    if (!detectEdges(validLooksB, true, boxB, problem)) return fail(4, problem, Copy::HDR);

    const double shapeA = (boxA.right - boxA.left) * (double)ordPool[0]->dec->width /
                          ((boxA.bottom - boxA.top) * (double)ordPool[0]->dec->height);
    const double shapeB = (boxB.right - boxB.left) * (double)hdrPool[0]->dec->width /
                          ((boxB.bottom - boxB.top) * (double)hdrPool[0]->dec->height);
    if (std::abs(shapeA / shapeB - 1.0) > 0.03) {
        char buf[160];
        std::snprintf(buf, sizeof(buf), "The two copies show different parts of the picture (%.2f and %.2f to 1).", shapeA, shapeB);
        return fail(4, buf);
    }

    for (auto &f : ordPool) f->setBox(boxA);
    for (auto &f : hdrPool) f->setBox(boxB);
    gate.emit(PPHDRFrameStageMeasuring, 1.0, 0, true);

    Move fastLockedMove{};
    bool hasFastLock = false;
    {
        std::vector<double> pta, ptb;
        std::vector<Signature> psa, psb;
        for (int k = 0; k < kProbes; ++k) {
            if (!looksA[k].empty() && probeTimesA[k] >= 0.0) {
                auto smallA = downsampleFloatPlane(looksA[k], kEdgeW, kEdgeH, kW, kH, &boxA);
                Signature s;
                if (signature(smallA, s)) { pta.push_back(probeTimesA[k]); psa.push_back(s); }
            }
            if (!looksB[k].empty() && probeTimesB[k] >= 0.0) {
                auto smallB = downsampleFloatPlane(looksB[k], kEdgeW, kEdgeH, kW, kH, &boxB);
                Signature s;
                if (signature(smallB, s)) { ptb.push_back(probeTimesB[k]); psb.push_back(s); }
            }
        }
        hasFastLock = tryFastProbeLock(pta, psa, ptb, psb, fastLockedMove);
    }
    looksA.clear(); looksA.shrink_to_fit();
    looksB.clear(); looksB.shrink_to_fit();

    // MARK: Stage 2 — Parallel Fused HDR Index+Cache (B) + Adaptive Coprime Sparse Index (A)
    const int targetMost = (int)std::max<NSInteger>(1, maximumPairs);
    const int desiredB = (targetMost >= 200) ? std::max(277, (int)std::ceil(targetMost * 1.16)) : std::max(30, (int)std::ceil(targetMost * 1.5));
    const int countB = std::clamp<int>(desiredB, 30, 600);
    const double stepB = std::max(0.5, lenB / (double)countB);
    std::vector<double> targetsB;
    for (double t = stepB * 0.5; t < lenB - 0.5; t += stepB) targetsB.push_back(t);

    // Coprime prime count on A (107 remote / 137 local vs 277 on B) avoids grid resonance and finishes while B is still scanning.
    const int maxA = (specA.transport == Transport::LocalFile || specA.transport == Transport::LANHTTP) ? 137 : 107;
    const int countA = hasFastLock ? 0 : std::clamp<int>(std::min(maxA, std::max(30, (int)lenA)), 30, maxA);
    const double stepA = countA > 0 ? std::max(0.5, lenA / (double)countA) : 1.0;
    std::vector<double> targetsA;
    if (!hasFastLock) {
        for (double t = stepA * 0.5; t < lenA - 0.5; t += stepA) targetsA.push_back(t);
    }

    gate.emit(PPHDRFrameStageIndexing, 0.0, 0, true);
    const size_t totalIndexTargets = targetsA.size() + targetsB.size();
    std::atomic<size_t> indexDone{0};
    std::string indexProblem;

    const size_t chunksB = std::min(targetsB.size(), std::max<size_t>(1, nWHDR * 3));
    const size_t chunksA = targetsA.empty() ? 0 : std::min(targetsA.size(), std::max<size_t>(1, nWOrd * 3));
    std::vector<std::vector<CachedHDRFrame>> hdrChunks(chunksB);
    std::vector<std::vector<std::pair<double, Signature>>> ordChunks(chunksA);
    std::atomic<size_t> nextChunkB{0}, nextChunkA{0};

    const size_t activeIndexWorkers = nWHDR + (targetsA.empty() ? 0 : nWOrd);
    runParallel(activeIndexWorkers, [&](size_t wIdx) {
        if (wIdx < nWHDR) {
            OpenedFilm &film = *hdrPool[wIdx];
            std::vector<float> y, u, v;
            while (!abortTok.cancelled()) {
                const size_t c = nextChunkB.fetch_add(1, std::memory_order_relaxed);
                if (c >= chunksB) break;
                const size_t beg = c * targetsB.size() / chunksB;
                const size_t end = (c + 1) * targetsB.size() / chunksB;
                auto &out = hdrChunks[c];
                double lastT = -1.0;
                for (size_t i = beg; i < end; ++i) {
                    if (abortTok.cancelled()) return;
                    if (FramePtr f = film.key(targetsB[i])) {
                        const double ft = film.frameTime(f.get());
                        if (ft >= 0.0 && ft > lastT) {
                            lastT = ft;
                            std::string p;
                            if (!film.planes128Into(f.get(), y, u, v, p)) {
                                std::lock_guard<std::mutex> lock(errMu);
                                if (indexProblem.empty()) { indexProblem = p; indexSide = Copy::HDR; }
                                abortTok.triggerStageAbort();
                                return;
                            }
                            Signature s;
                            if (signature(y, s)) {
                                out.push_back(CachedHDRFrame{ft, s, CachedPlanes::encode(y, u, v)});
                            }
                        }
                    }
                    const size_t d = indexDone.fetch_add(1, std::memory_order_relaxed) + 1;
                    gate.emit(PPHDRFrameStageIndexing, (double)d / (double)std::max<size_t>(1, totalIndexTargets), 0);
                }
            }
        } else {
            OpenedFilm &film = *ordPool[wIdx - nWHDR];
            std::vector<float> y;
            while (!abortTok.cancelled()) {
                const size_t c = nextChunkA.fetch_add(1, std::memory_order_relaxed);
                if (c >= chunksA) break;
                const size_t beg = c * targetsA.size() / chunksA;
                const size_t end = (c + 1) * targetsA.size() / chunksA;
                auto &out = ordChunks[c];
                double lastT = -1.0;
                for (size_t i = beg; i < end; ++i) {
                    if (abortTok.cancelled()) return;
                    if (FramePtr f = film.key(targetsA[i])) {
                        const double ft = film.frameTime(f.get());
                        if (ft >= 0.0 && ft > lastT) {
                            lastT = ft;
                            std::string p;
                            if (!film.lumaInto(f.get(), false, y, p)) {
                                std::lock_guard<std::mutex> lock(errMu);
                                if (indexProblem.empty()) { indexProblem = p; indexSide = Copy::Ordinary; }
                                abortTok.triggerStageAbort();
                                return;
                            }
                            Signature s;
                            if (signature(y, s)) out.emplace_back(ft, s);
                        }
                    }
                    const size_t d = indexDone.fetch_add(1, std::memory_order_relaxed) + 1;
                    gate.emit(PPHDRFrameStageIndexing, (double)d / (double)std::max<size_t>(1, totalIndexTargets), 0);
                }
            }
        }
    });

    if (abortTok.userCancelled()) return fail(2, "Cancelled.");
    if (!indexProblem.empty()) return fail(5, indexProblem, indexSide);

    std::vector<CachedHDRFrame> hdrCache;
    std::vector<double> tb;
    std::vector<Signature> sb;
    {
        double globalLast = -1.0;
        for (auto &chunk : hdrChunks) {
            for (auto &item : chunk) {
                if (item.time > globalLast) {
                    globalLast = item.time;
                    tb.push_back(item.time);
                    sb.push_back(item.sig);
                    hdrCache.push_back(std::move(item));
                }
            }
        }
    }
    hdrChunks.clear();

    // If an unusually dark/static film yielded fewer distinct HDR frames than targetMost, run a quick midpoint top-up before freeing hdrPool.
    std::vector<size_t> pickIdxs = choosePickIndices(tb, sb, targetMost);
    if ((int)pickIdxs.size() < targetMost && targetsB.size() >= 30 && lenB > 120.0 && !abortTok.cancelled()) {
        std::vector<double> extraB;
        extraB.reserve(targetsB.size() / 2 + 1);
        for (size_t i = 0; i < targetsB.size(); i += 2) {
            const double mt = targetsB[i] + stepB * 0.5;
            if (mt < lenB - 0.5) extraB.push_back(mt);
        }
        const size_t topChunks = std::min(extraB.size(), std::max<size_t>(1, nWHDR * 2));
        std::vector<std::vector<CachedHDRFrame>> topOut(topChunks);
        std::atomic<size_t> nextTop{0};
        runParallel(nWHDR, [&](size_t wIdx) {
            OpenedFilm &film = *hdrPool[wIdx];
            std::vector<float> y, u, v;
            while (!abortTok.cancelled()) {
                const size_t c = nextTop.fetch_add(1, std::memory_order_relaxed);
                if (c >= topChunks) break;
                const size_t beg = c * extraB.size() / topChunks;
                const size_t end = (c + 1) * extraB.size() / topChunks;
                double lastT = -1.0;
                for (size_t i = beg; i < end; ++i) {
                    if (abortTok.cancelled()) return;
                    if (FramePtr f = film.key(extraB[i])) {
                        const double ft = film.frameTime(f.get());
                        if (ft >= 0.0 && ft > lastT) {
                            lastT = ft;
                            std::string p;
                            if (film.planes128Into(f.get(), y, u, v, p)) {
                                Signature s;
                                if (signature(y, s)) topOut[c].push_back(CachedHDRFrame{ft, s, CachedPlanes::encode(y, u, v)});
                            }
                        }
                    }
                }
            }
        });
        if (!abortTok.userCancelled()) {
            for (auto &ch : topOut) for (auto &item : ch) hdrCache.push_back(std::move(item));
            std::sort(hdrCache.begin(), hdrCache.end(), [](const CachedHDRFrame &x, const CachedHDRFrame &y) { return x.time < y.time; });
            std::vector<CachedHDRFrame> dedup;
            tb.clear(); sb.clear();
            double lastT = -1.0;
            for (auto &item : hdrCache) {
                if (item.time > lastT + 0.05) {
                    lastT = item.time;
                    tb.push_back(item.time);
                    sb.push_back(item.sig);
                    dedup.push_back(std::move(item));
                }
            }
            hdrCache = std::move(dedup);
            pickIdxs = choosePickIndices(tb, sb, targetMost);
        }
    }

    // Free ALL HDR decoders now — every picked HDR frame is cached in RAM (~16-24 MB)!
    hdrPool.clear();

    if ((int)hdrCache.size() < std::min<int>(20, (int)minimumPairs)) {
        return fail(5, "Too little can be seen in the HDR copy.", Copy::HDR);
    }

    std::vector<Move> moves;
    if (hasFastLock) {
        moves.push_back(fastLockedMove);
    } else {
        std::vector<double> ta;
        std::vector<Signature> sa;
        {
            double globalLast = -1.0;
            for (const auto &chunk : ordChunks) {
                for (const auto &kv : chunk) {
                    if (kv.first > globalLast) {
                        globalLast = kv.first;
                        ta.push_back(kv.first);
                        sa.push_back(kv.second);
                    }
                }
            }
        }
        ordChunks.clear();
        if ((int)ta.size() < std::min<int>(20, (int)minimumPairs)) {
            return fail(5, "Too little can be seen in the ordinary copy.", Copy::Ordinary);
        }
        moves = findMoves(ta, sa, tb, sb, 6, problem);

        if (moves.empty() && !abortTok.cancelled()) {
            std::vector<double> midTargets;
            midTargets.reserve(targetsA.size());
            for (double t : targetsA) {
                const double mt = t + stepA * 0.5;
                if (mt < lenA - 0.5) midTargets.push_back(mt);
            }
            const size_t midChunks = std::min(midTargets.size(), std::max<size_t>(1, nWOrd * 3));
            std::vector<std::vector<std::pair<double, Signature>>> extraOrd(midChunks);
            std::atomic<size_t> nextMid{0};
            runParallel(nWOrd, [&](size_t wIdx) {
                OpenedFilm &film = *ordPool[wIdx];
                std::vector<float> y;
                while (!abortTok.cancelled()) {
                    const size_t c = nextMid.fetch_add(1, std::memory_order_relaxed);
                    if (c >= midChunks) break;
                    const size_t beg = c * midTargets.size() / midChunks;
                    const size_t end = (c + 1) * midTargets.size() / midChunks;
                    double lastT = -1.0;
                    for (size_t i = beg; i < end; ++i) {
                        if (abortTok.cancelled()) return;
                        if (FramePtr f = film.key(midTargets[i])) {
                            const double ft = film.frameTime(f.get());
                            if (ft >= 0.0 && ft > lastT) {
                                lastT = ft;
                                std::string p;
                                if (film.lumaInto(f.get(), false, y, p)) {
                                    Signature s;
                                    if (signature(y, s)) extraOrd[c].emplace_back(ft, s);
                                }
                            }
                        }
                    }
                }
            });
            if (abortTok.userCancelled()) return fail(2, "Cancelled.");
            std::vector<std::pair<double, Signature>> merged;
            merged.reserve(ta.size() + midTargets.size());
            for (size_t i = 0; i < ta.size(); ++i) merged.emplace_back(ta[i], sa[i]);
            for (const auto &ch : extraOrd) merged.insert(merged.end(), ch.begin(), ch.end());
            std::sort(merged.begin(), merged.end(), [](const auto &x, const auto &y) { return x.first < y.first; });
            ta.clear(); sa.clear();
            double lastT = -1.0;
            for (const auto &kv : merged) {
                if (kv.first > lastT + 0.05) {
                    lastT = kv.first;
                    ta.push_back(kv.first);
                    sa.push_back(kv.second);
                }
            }
            moves = findMoves(ta, sa, tb, sb, 8, problem);
        }
        if (moves.empty()) return fail(6, problem);
    }
    gate.emit(PPHDRFrameStageIndexing, 1.0, 0, true);

    if (pickIdxs.empty()) return fail(8, "Too few pictures could be lined up. Nothing was saved.");

#if !TARGET_OS_IPHONE
    // The HDR decoders are gone, so the ordinary copy gets more. They open from what is kept of its start and end.
    if (specA.transport == Transport::RemoteHTTPS && !rateLimited.load(std::memory_order_relaxed) && ordPool.size() < 12) {
        std::vector<std::unique_ptr<OpenedFilm>> more(12 - ordPool.size());
        runParallel(more.size(), [&](size_t idx) {
            auto film = std::make_unique<OpenedFilm>();
            std::string ignore;
            if (!film->open(specA, metaA, rangeSession, minimumDuration, 1, &abortTok, &rateLimited, (uint32_t)(idx + 50), false, ignore)) return;
            film->isHDR = false;
            film->colorSpace = ordPool[0]->colorSpace;
            film->setBox(boxA);
            more[idx] = std::move(film);
        });
        for (auto &film : more) if (film) ordPool.push_back(std::move(film));
    }
#endif
    // A server that has asked for less gets less.
    const size_t matchers = rateLimited.load(std::memory_order_relaxed) ? std::min<size_t>(ordPool.size(), 4) : ordPool.size();

    // Switch SDR workers to bitrate-adaptive GOP fetch windows (1-4 MB) for Stage 3.
    for (auto &f : ordPool) f->tuneFetchWindow(true);

    // MARK: Stage 3 — Pre-Refine Seed + Stratified Two-Pass Parallel SDR Matching (Zero HDR Seeks!)
    gate.emit(PPHDRFrameStageMatching, 0.0, 0, true);
    std::vector<std::optional<MatchedPair>> slots(pickIdxs.size());
    std::atomic<size_t> matchTried{0};
    std::atomic<int> matchFound{0};

    std::optional<Move> refinedSeed;
    {
        std::vector<Move> probeMoves = moves;
        std::optional<Move> probeSure;
        const size_t probePts[3] = {pickIdxs.size() / 4, pickIdxs.size() / 2, (pickIdxs.size() * 3) / 4};
        for (size_t idxPos : probePts) {
            if (idxPos >= pickIdxs.size()) continue;
            MatchedPair preMatched;
            if (matchOneHDRFrame(*ordPool[0], hdrCache[pickIdxs[idxPos]], probeMoves, probeSure, preMatched)) {
                moves = probeMoves;
                refinedSeed = probeSure;
                slots[idxPos] = std::move(preMatched);
                matchTried.fetch_add(1, std::memory_order_relaxed);
                matchFound.fetch_add(1, std::memory_order_relaxed);
                break;
            }
        }
    }

    // Stratified Pass 1 (~targetMost picks spanning 0%..100%) + Pass 2 (reserve ~20% only if Pass 1 < targetMost)
    // guarantees uniform timeline coverage including the final act while keeping full early-stop speedup!
    std::vector<size_t> pass1, pass2;
    pass1.reserve(pickIdxs.size());
    pass2.reserve(pickIdxs.size() / 4 + 1);
    for (size_t p = 0; p < pickIdxs.size(); ++p) {
        if (slots[p].has_value()) continue;
        if ((int)pickIdxs.size() > targetMost && (p % 5 == 4)) pass2.push_back(p);
        else pass1.push_back(p);
    }

    auto runMatchPass = [&](const std::vector<size_t> &positions, bool stopAtTarget) {
        if (positions.empty() || abortTok.cancelled()) return;
        const size_t numChunks = std::min(positions.size(), std::max<size_t>(1, matchers * 3));
        std::atomic<size_t> nextChunk{0};
        const double denom = (double)std::max<size_t>(1, stopAtTarget ? pickIdxs.size() : std::min(pickIdxs.size(), (size_t)targetMost));

        runParallel(matchers, [&](size_t wIdx) {
            OpenedFilm &ord = *ordPool[wIdx];
            std::vector<Move> localMoves = moves;
            std::optional<Move> localSure = refinedSeed;

            while (!abortTok.cancelled()) {
                if (stopAtTarget && matchFound.load(std::memory_order_relaxed) >= targetMost) return;
                const size_t c = nextChunk.fetch_add(1, std::memory_order_relaxed);
                if (c >= numChunks) break;
                const size_t beg = c * positions.size() / numChunks;
                const size_t end = (c + 1) * positions.size() / numChunks;
                int consecMisses = 0;

                for (size_t i = beg; i < end; ++i) {
                    if (abortTok.cancelled()) return;
                    if (stopAtTarget && matchFound.load(std::memory_order_relaxed) >= targetMost) return;
                    if (consecMisses >= 3) {
                        localSure.reset();
                        consecMisses = 0;
                    }
                    const size_t p = positions[i];
                    MatchedPair pair;
                    if (matchOneHDRFrame(ord, hdrCache[pickIdxs[p]], localMoves, localSure, pair)) {
                        slots[p] = std::move(pair);
                        consecMisses = 0;
                        matchFound.fetch_add(1, std::memory_order_relaxed);
                    } else {
                        ++consecMisses;
                    }
                    const size_t tried = matchTried.fetch_add(1, std::memory_order_relaxed) + 1;
                    gate.emit(PPHDRFrameStageMatching,
                              std::min(0.99, (double)tried / denom),
                              matchFound.load(std::memory_order_relaxed));
                }
            }
        });
    };

    runMatchPass(pass1, false);
    if (!abortTok.cancelled() && matchFound.load(std::memory_order_relaxed) < targetMost && !pass2.empty()) {
        runMatchPass(pass2, true);
    }

    if (abortTok.userCancelled()) return fail(2, "Cancelled.");

    ordPool.clear();
    hdrCache.clear();
    hdrCache.shrink_to_fit();

    std::vector<MatchedPair> collected;
    collected.reserve(pickIdxs.size());
    for (auto &slot : slots) {
        if (slot.has_value()) collected.push_back(std::move(*slot));
    }
    slots.clear();

    if ((int)collected.size() > targetMost) {
        std::vector<MatchedPair> sub;
        sub.reserve((size_t)targetMost);
        for (int i = 0; i < targetMost; ++i) {
            const size_t k = (targetMost > 1)
                ? (size_t)((double)i * (double)(collected.size() - 1) / (double)(targetMost - 1))
                : 0;
            sub.push_back(std::move(collected[k]));
        }
        collected = std::move(sub);
    }
    return collected;
}

} // namespace
