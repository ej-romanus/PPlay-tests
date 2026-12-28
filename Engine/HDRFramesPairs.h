#pragma once
// The fast way: only the pictures that are kept, many at once. Only HDRFrames.mm uses this.
#include "HDRFramesMatch.h"

namespace {

/// Two copies with a table of keyframes each are lined up from those tables. Then every pair is two pictures (or a short run in the
/// ordinary copy), loaded side by side and decoded by whoever is free, so slow answers of a server hardly add up.
class PairLoader {
public:
    enum class End { Done, NotThisWay, Failed, Cancelled };
    struct Limits {
        int most = kMost;             // pairs
        int least = 20;
        int enough = 80;              // when time is up
        double seconds = 26;          // from now
    };

    PairLoader(OpenedFilm &a, OpenedFilm &b, const FilmSpec &specA, const FilmSpec &specB, const RemoteMeta &metaA, const RemoteMeta &metaB,
               PPHDRRangeSession *session, AbortToken &abort, ProgressGate &gate, Limits limits)
        : _session(session), _abort(abort), _gate(gate), _limits(limits), _until(Clock::now() + std::chrono::milliseconds((int64_t)(limits.seconds * 1000))) {
        _films[0].primary = &a; _films[0].spec = specA; _films[0].meta = metaA;
        _films[1].primary = &b; _films[1].spec = specB; _films[1].meta = metaB;
    }

    std::string problem;
    Copy about() const { return _about; }     // which copy the problem is about
    std::string notes;      // what it did, for whoever measures

    End run(std::vector<MatchedPair> &out) {
        runParallel(2, [&](size_t f) { prepare(_films[f]); });
        if (_abort.userCancelled()) return End::Cancelled;
        if (!_films[0].table.usable() || !_films[1].table.usable()) { problem = "no table of keyframes"; return End::NotThisWay; }
        _picture = std::clamp(_films[0].primary->pictureTime(), 0.008, 0.05);
        char line[240];
        std::snprintf(line, sizeof line, "%zu and %zu keyframes", _films[0].table.keys.size(), _films[1].table.keys.size());
        notes = line;
        auto moves = lineUpKeys(_films[0].table.keys, _films[1].table.keys, _picture);
        bool looked = false;
        std::vector<Agreed> support;
        while (true) {
            // Keyframes at fixed distances say nothing, and in others the same may happen to fall together. Then the pictures have to tell.
            if (moves.empty() || _doubt) {
                if (looked) { problem = "the copies don't line up"; return End::NotThisWay; }
                looked = true;
                clear();
                moves = look(support);
                if (_abort.userCancelled()) return End::Cancelled;
                if (!_fatal.empty()) { problem = _fatal; return End::Failed; }
                if (moves.empty()) { problem = "the pictures don't line up"; return End::NotThisWay; }
            }
            if (!load(moves, support)) { problem = "too few moments"; return End::NotThisWay; }
            if (_abort.userCancelled()) return End::Cancelled;
            if (!_fatal.empty()) { problem = _fatal; return End::Failed; }
            std::snprintf(line, sizeof line, "; %d pairs of %d tried, %d unlike, %d alike, %d unread, %d requests, %.0f MB, up to %d and %d at once",
                          _taken, _judged, _unlike, _alike, _unread, _requests, (double)_loaded / 1e6, _films[0].most, _films[1].most);
            notes += line;
            if (!_doubt) break;
        }
        if (_taken < _limits.least) { problem = "too few pairs"; return End::NotThisWay; }
        for (auto &pair : _pairs) if (pair->taken) out.push_back(std::move(pair->result));
        std::sort(out.begin(), out.end(), [](const MatchedPair &x, const MatchedPair &y) { return x.t < y.t; });
        return End::Done;
    }

private:
    using Clock = std::chrono::steady_clock;

    /// Everything kept at one time, for one try at how the copies line up.
    bool load(const std::vector<Move> &moves, const std::vector<Agreed> &support) {
        auto all = moments(_films[0].table, _films[1].table, moves, _picture, support);
        if (all.size() < (size_t)std::max(_limits.least, 8)) return false;
        size_t free = 0;
        for (Moment &m : all) {
            free += m.cost == 0;
            // Of moments that cost about the same, rather one whose HDR picture is here already.
            if (!_known.empty() && !_known.count(m.b)) m.cost += _films[1].sizes.guess();
        }
        char line[240];
        std::snprintf(line, sizeof line, ", %zu moves (%.3f s, speed %.5f), %zu moments, %zu of them shared, %.1f s", moves.size(), moves[0].offset, moves[0].scale, all.size(), free, _gate.seconds());
        notes += line;
        _spread.emplace(std::move(all), _limits.most);
        _probes = _boxed ? 0 : std::min(24, std::max(8, _limits.most / 2));
        _gate.emit(_boxed ? PPHDRFrameStageMatching : PPHDRFrameStageMeasuring, 0, 0, true);
        {
            std::lock_guard<std::mutex> lock(_mu);
            pump();
        }
        runParallel((size_t)workers(), [&](size_t) { work(); });
        // Whatever still comes in finds nobody waiting.
        std::unique_lock<std::mutex> lock(_mu);
        _over = true;
        for (auto &pair : _pairs) for (Side &side : pair->sides) if (side.task) [side.task cancel];
        _cv.wait(lock, [&] { return _films[0].loading + _films[1].loading == 0; });
        return true;
    }

    void clear() {
        _pairs.clear(); _ready.clear(); _later.clear(); _seen.clear();
        for (Film &film : _films) { film.wanted.clear(); film.stale = film.renewing = false; }
        for (auto &looks : _looks) looks.clear();
        _probesOut = _probesDone = _open = _taken = _judged = _unlike = _alike = _unread = 0;
        _held = 0;
        _over = _doubt = _dry = false;
    }

    static int workers() { return std::clamp((int)std::thread::hardware_concurrency(), 2, kWorkers); }

    // MARK: Lining up by looking

    struct Shot {
        size_t key = 0;
        double time = -1;
        std::vector<float> look, y, u, v;
        Signature sig{};
        bool seen = false;
    };

    /// Waits for the bytes of a run. Many threads do this at once.
    bool loadNow(int f, size_t k, double until, int64_t extra, double close, std::string &bytes, Run &run) {
        Film &film = _films[f];
        const int64_t from = firstByte(film.table, k);
        int64_t need;
        {
            std::lock_guard<std::mutex> lock(_mu);
            Moment m;
            (f ? m.b : m.a) = k;
            m.at = until;
            m.cost = extra;
            need = firstNeed(f, m);
        }
        for (int round = 0, tries = 0; round < 12 && !_abort.cancelled();) {
            const int64_t at = from + (int64_t)bytes.size(), count = std::min(film.table.size, need) - at;
            if (count > 0) {
                bool whole = false;
                int status = 0, rest = 0;
                if (film.file >= 0) {
                    const std::string got = readFile(film.file, at, count);
                    if ((whole = (int64_t)got.size() == count)) bytes += got;
                } else @autoreleasepool {
                    std::string link, host;
                    {
                        // In turn, and not while the server wants to be left alone.
                        std::unique_lock<std::mutex> lock(_mu);
                        while (true) {
                            if (_abort.cancelled() || !_fatal.empty()) return false;
                            if (renew(film, lock)) continue;
                            if (!film.stale && film.loading < film.limit && Clock::now() >= film.pause) break;
                            _cv.wait_for(lock, std::chrono::milliseconds(50));
                        }
                        ++film.loading;
                        link = film.meta.finalURL; host = film.meta.finalHost;
                    }
                    auto done = [&] { std::lock_guard<std::mutex> lock(_mu); --film.loading; _cv.notify_all(); };
                    NSMutableURLRequest *request = rangeRequest(film.spec, link, host, [NSString stringWithFormat:@"bytes=%lld-%lld", (long long)at, (long long)(at + count - 1)]);
                    if (!request) { done(); return false; }
                    NSURLSessionDataTask *task = nil;
                    PPHDRRangeTaskState *state = [_session startRequest:request maxBytes:count + 65536 taskOut:&task];
                    while (dispatch_semaphore_wait(state.done, dispatch_time(DISPATCH_TIME_NOW, 100 * NSEC_PER_MSEC)) != 0)
                        if (_abort.cancelled()) { [task cancel]; done(); return false; }
                    done();
                    whole = !state.rejected && state.error == nil && state.statusCode == 206 && (int64_t)state.buffer.length == count;
                    status = (int)state.statusCode; rest = state.retryAfterMs;
                    if (whole) bytes.append((const char *)state.buffer.bytes, state.buffer.length);
                }
                std::lock_guard<std::mutex> lock(_mu);
                ++_requests;
                if (whole) {
                    _loaded += count;
                    if (film.file < 0) answered(film);
                } else {
                    const bool busy = refused(film, status, rest);
                    if ((!busy && status >= 400 && status < 500 && status != 408) || ++tries > (busy ? 12 : 4)) return false;
                    continue;
                }
            }
            run = readRun(film.table, k, until, close, (const uint8_t *)bytes.data(), bytes.size());
            if (run.broken) return false;
            if (run.whole) {
                if (film.table.kind == FilmTable::Kind::Matroska) {
                    std::lock_guard<std::mutex> lock(_mu);
                    film.sizes.saw(run.pictures[0].at + run.pictures[0].size);
                }
                return true;
            }
            if (from + (int64_t)bytes.size() >= film.table.size) return false;
            // A long run is better loaded in few steps.
            need = std::min(film.table.size, std::max(run.need, until > film.table.keys[k].time + close ? from + (int64_t)bytes.size() * 5 / 4 : 0));
            if (need - from > (96 << 20)) return false;
            ++round;
        }
        return false;
    }

    /// A decoder to use for a while. There are only so many.
    template <typename Fn>
    void decode(int f, Fn &&fn) {
        std::unique_ptr<OpenedFilm> film;
        {
            std::unique_lock<std::mutex> lock(_mu);
            _cv.wait(lock, [&] { return _decoding < workers(); });
            ++_decoding;
            if (!_idle[f].empty()) { film = std::move(_idle[f].back()); _idle[f].pop_back(); }
        }
        if (!film) film = _films[f].primary->twin();
        if (film) {
            if (_films[f].box && !film->box) film->setBox(*_films[f].box);
            fn(*film);
        }
        std::lock_guard<std::mutex> lock(_mu);
        --_decoding;
        if (film) _idle[f].push_back(std::move(film));
        _cv.notify_all();
    }

    /// Keyframes, many at once. Before the black bars are known only what is needed to find them is made of each.
    void shoot(const std::vector<size_t> (&keys)[2], std::vector<Shot> (&shots)[2]) {
        std::vector<std::pair<int, size_t>> list;
        for (int f = 0; f < 2; ++f) shots[f].assign(keys[f].size(), {});
        for (size_t i = 0; i < std::max(keys[0].size(), keys[1].size()); ++i) for (int f = 0; f < 2; ++f) if (i < keys[f].size()) list.emplace_back(f, i);
        std::atomic<size_t> next{0};
        const int threads = std::max(2, _films[0].ceiling + _films[1].ceiling);
        runParallel(std::min(list.size(), (size_t)threads), [&](size_t) {
            for (size_t n; (n = next.fetch_add(1)) < list.size() && !_abort.cancelled();) {
                const int f = list[n].first;
                const size_t i = list[n].second;
                Shot &shot = shots[f][i];
                shot.key = keys[f][i];
                std::string bytes;
                Run run;
                const double until = _films[f].table.keys[shot.key].time;
                if (!loadNow(f, shot.key, until, 0, close(), bytes, run)) continue;
                decode(f, [&](OpenedFilm &film) {
                    double time = -1;
                    std::string trouble;
                    if (FramePtr frame = film.picture(run.pictures, (const uint8_t *)bytes.data(), _films[f].table.strip, until, close(), time)) {
                        if (!_boxed) shot.seen = film.lumaInto(frame.get(), true, shot.look, trouble);
                        else if (f == 0) shot.seen = film.lumaInto(frame.get(), false, shot.y, trouble) && signature(shot.y, shot.sig);
                        else shot.seen = film.planes128Into(frame.get(), shot.y, shot.u, shot.v, trouble) && signature(shot.y, shot.sig);
                        if (shot.seen) shot.time = time;
                    }
                    if (!trouble.empty()) { std::lock_guard<std::mutex> lock(_mu); if (_fatal.empty()) blame(f, trouble); }
                });
            }
        });
    }

    struct Likely { double time; Signature sig; double middle; };      // an HDR picture, and about where the ordinary copy shows it

    /// Looks at every picture of the ordinary copy around a few places, and finds the one move that fits them all to the picture.
    std::optional<Move> refine(std::vector<Likely> likely, double around) {
        struct Seen { double time; float like; };
        std::vector<std::vector<Seen>> seen(likely.size());
        const auto &keys = _films[0].table.keys;
        runParallel(likely.size(), [&](size_t i) {
            const double from = std::max(0.0, likely[i].middle - around), until = likely[i].middle + around;
            auto it = std::upper_bound(keys.begin(), keys.end(), from + close(), [](double v, const Keyframe &k) { return v < k.time; });
            if (it == keys.begin()) return;
            const size_t first = (size_t)(it - keys.begin()) - 1;
            std::vector<std::pair<double, Signature>> pictures;
            // From one keyframe to the next, side by side.
            size_t last = first;
            while (last + 1 < keys.size() && keys[last + 1].time <= until) ++last;
            std::mutex mine;
            runParallel(last - first + 1, [&](size_t n) {
                const size_t k = first + n;
                const double end = std::min(until, k + 1 < keys.size() ? keys[k + 1].time - _picture : until);
                const double whole = k + 1 < keys.size() ? keys[k + 1].time - keys[k].time : 5.0;
                std::string bytes;
                Run run;
                const int64_t extra = (int64_t)((double)(keys[k].next - keys[k].at) * std::min(1.0, (end - keys[k].time + 4 * _picture) / std::max(whole, 0.01)));
                if (!loadNow(0, k, end, extra, _picture * 0.51, bytes, run) && run.pictures.empty()) return;
                decode(0, [&](OpenedFilm &film) {
                    std::vector<float> y;
                    std::string ignore;
                    film.pictures(run.pictures, (const uint8_t *)bytes.data(), _films[0].table.strip, from, [&](double time, const AVFrame *frame) {
                        Signature sig;
                        if (!film.lumaInto(frame, false, y, ignore) || !signature(y, sig)) return;
                        std::lock_guard<std::mutex> lock(mine);
                        seen[i].push_back({time, dotSig(sig, likely[i].sig)});
                    });
                });
            });
            std::sort(seen[i].begin(), seen[i].end(), [](const Seen &x, const Seen &y) { return x.time < y.time; });
        });
        std::optional<Move> best;
        double most = 0;
        for (double scale : kSpeeds) {
            for (size_t i = 0; i < likely.size(); ++i) for (const Seen &one : seen[i]) {
                if (one.like < 0.95f) continue;
                const Move move{scale, likely[i].time - scale * one.time};
                double sum = 0;
                size_t fits = 0;
                for (size_t j = 0; j < likely.size(); ++j) {
                    const double at = move.predictOrdinary(likely[j].time);
                    auto it = std::lower_bound(seen[j].begin(), seen[j].end(), at - _picture * 0.5, [](const Seen &s, double v) { return s.time < v; });
                    if (it == seen[j].end() || it->time > at + _picture * 0.5) continue;
                    if (it->like >= 0.95f) { ++fits; sum += it->like - 0.9; }
                }
                // Not another speed unless it fits clearly better.
                if (fits >= std::max<size_t>(3, likely.size() / 2) && sum > most * (scale == 1.0 || (best && best->scale == scale) ? 1.0 : 1.1) + 1e-9) { most = sum; best = move; }
            }
        }
        return best;
    }

    std::vector<Move> look(std::vector<Agreed> &support) {
        const auto &a = _films[0].table.keys, &b = _films[1].table.keys;
        const double shared = std::min(_films[0].primary->length, _films[1].primary->length);
        auto at = [](const std::vector<Keyframe> &keys, double t) {
            auto it = std::upper_bound(keys.begin(), keys.end(), t, [](double v, const Keyframe &k) { return v < k.time; });
            return it == keys.begin() ? (size_t)0 : (size_t)(it - keys.begin()) - 1;
        };
        auto spread = [&](const std::vector<Keyframe> &keys, double length, int count) {
            std::vector<size_t> out;
            for (int i = 0; i < count; ++i) { const size_t k = at(keys, length * (i + 0.5) / count); if (out.empty() || k > out.back()) out.push_back(k); }
            return out;
        };
        _gate.emit(PPHDRFrameStageMeasuring, 0, 0, true);
        std::vector<size_t> keys[2];
        std::vector<Shot> shots[2];
        keys[1] = spread(b, shared, 32);
        for (size_t k : keys[1]) keys[0].push_back(at(a, b[k].time + close()));
        shoot(keys, shots);
        if (_abort.cancelled() || !_fatal.empty()) return {};
        if (!_boxed) {
            for (int f = 0; f < 2; ++f) for (const Shot &shot : shots[f]) if (shot.seen) _looks[f].push_back(shot.look);
            settleBars();
            if (!_fatal.empty()) return {};
            for (int f = 0; f < 2; ++f) for (Shot &shot : shots[f])
                if (shot.seen) shot.seen = signature(downsampleFloatPlane(shot.look, kEdgeW, kEdgeH, kW, kH, &*_films[f].box), shot.sig);
        }
        _gate.emit(PPHDRFrameStageIndexing, 0.1, 0, true);
        // Most copies begin at nearly the same moment. Then these already show the same shots.
        std::vector<Likely> likely;
        size_t both = 0;
        for (size_t i = 0; i < shots[1].size(); ++i) {
            if (!shots[0][i].seen || !shots[1][i].seen) continue;
            ++both;
            if (dotSig(shots[0][i].sig, shots[1][i].sig) > 0.93f) likely.push_back({shots[1][i].time, shots[1][i].sig, shots[1][i].time});
        }
        auto few = [](std::vector<Likely> all, size_t count) {
            if (all.size() <= count) return all;
            std::vector<Likely> out;
            for (size_t i = 0; i < count; ++i) out.push_back(all[i * (all.size() - 1) / (count - 1)]);
            return out;
        };
        if (likely.size() >= std::max<size_t>(5, both * 3 / 10)) {
            if (auto move = refine(few(likely, 8), 1.0)) { support.clear(); return {*move}; }
            if (_abort.cancelled()) return {};
        }

        // Another beginning, or other cuts: look all through both, at places that don't fall together on purpose.
        keys[0] = spread(a, _films[0].primary->length, 211);
        keys[1] = spread(b, _films[1].primary->length, 240);
        shoot(keys, shots);
        if (_abort.cancelled() || !_fatal.empty()) return {};
        std::vector<double> times[2];
        std::vector<Signature> sigs[2];
        for (int f = 0; f < 2; ++f) for (Shot &shot : shots[f]) if (shot.seen) { times[f].push_back(shot.time); sigs[f].push_back(shot.sig); }
        for (Shot &shot : shots[1]) if (shot.seen) _known.emplace(shot.key, std::move(shot));
        _gate.emit(PPHDRFrameStageIndexing, 0.8, 0, true);
        std::string ignore;
        std::vector<Move> moves;
        support.clear();
        size_t most = 0;
        for (const Move &rough : findMoves(times[0], sigs[0], times[1], sigs[1], 5, ignore)) {
            std::vector<Likely> near;
            Agreed agreed;
            for (size_t j = 0; j < times[1].size(); ++j) {
                float best = 0.93f;
                bool found = false;
                for (size_t i = 0; i < times[0].size(); ++i) {
                    if (std::abs(times[1][j] - rough.scale * times[0][i] - rough.offset) > 4) continue;
                    const float like = dotSig(sigs[0][i], sigs[1][j]);
                    if (like > best) { best = like; found = true; }
                }
                if (!found) continue;
                near.push_back({times[1][j], sigs[1][j], rough.predictOrdinary(times[1][j])});
                agreed.emplace_back(times[1][j], 1.f);
            }
            // What only looks alike by chance isn't worth the time.
            if (near.size() * 6 < most || near.size() < 4) continue;
            // Nor is what the same shots say a few seconds beside a move that is known.
            const bool beside = std::any_of(moves.begin(), moves.end(), [&](const Move &m) { return std::abs(m.predictOrdinary(near[0].time) - near[0].middle) < 6; });
            if (beside && near.size() * 10 < most * 7) continue;
            most = std::max(most, near.size());
            auto move = refine(few(near, 8), 1.2);
            if (!move && !_abort.cancelled()) move = refine(few(near, 8), 4.0);
            if (!move) continue;
            const bool known = std::any_of(moves.begin(), moves.end(), [&](const Move &m) { return std::abs(m.predictOrdinary(near[0].time) - move->predictOrdinary(near[0].time)) < _picture; });
            if (known) continue;
            moves.push_back(*move);
            support.push_back(std::move(agreed));
        }
        return moves;
    }

#if TARGET_OS_IPHONE
    static constexpr int kWorkers = 4;
    static constexpr int64_t kWaiting = 96LL << 20;
#else
    static constexpr int kWorkers = 6;
    static constexpr int64_t kWaiting = 512LL << 20;
#endif

    struct Pair;
    struct Film {
        OpenedFilm *primary = nullptr;
        FilmSpec spec;
        RemoteMeta meta;
        FilmTable table;
        SizeGuess sizes{768 * 1024};
        std::deque<std::pair<Pair *, int>> wanted;   // to be loaded, with the side
        int loading = 0, limit = 8, ceiling = 24, top = 24, most = 0;
        Clock::time_point pause{};                          // the server asked for a rest
        int refusals = 0, answers = 0;                      // rests since the last whole answer, and whole answers
        Clock::time_point answered = Clock::now();          // the last whole one
        bool stale = false, renewing = false, renewed = false;  // the link may have run out
        int file = -1;
        std::optional<Box> box;
    };

    struct Side {
        std::string bytes;
        int64_t from = 0, need = 0;
        int tries = 0;
        bool probed = false, done = false;
        __strong NSURLSessionDataTask *task = nil;
        std::vector<float> y, u, v;
        Signature sig{};
        bool seen = false;
        double time = -1;
    };

    struct Pair {
        Moment moment;
        size_t part = 0;
        bool probe = false, dead = false, taken = false;
        Side sides[2];
        Signature sig{};
        MatchedPair result;
    };

    Film _films[2];
    PPHDRRangeSession *_session;
    AbortToken &_abort;
    ProgressGate &_gate;
    Limits _limits;
    Clock::time_point _until;
    double _picture = 1 / 24.0;
    std::optional<Spread> _spread;

    std::mutex _mu;
    std::condition_variable _cv;
    std::vector<std::unique_ptr<Pair>> _pairs;
    std::deque<std::pair<Pair *, int>> _ready, _later;      // loaded; _later waits until the black bars are known
    int _probes = 24, _probesOut = 0, _probesDone = 0, _open = 0, _taken = 0, _judged = 0, _unlike = 0, _alike = 0, _unread = 0, _requests = 0;
    int64_t _held = 0, _loaded = 0;
    int _decoding = 0;
    std::vector<std::unique_ptr<OpenedFilm>> _idle[2];
    std::map<size_t, Shot> _known;                          // HDR pictures that are here from lining up, by keyframe
    bool _boxed = false, _over = false, _doubt = false, _dry = false;
    std::vector<std::vector<float>> _looks[2];
    std::string _fatal;
    Copy _about = Copy::Pair;
    std::map<double, Signature> _seen;                      // of the pairs taken, by time

    void prepare(Film &film) {
        const FilmSpec &spec = film.spec;
        if (spec.isFileURL) {
            film.file = ::open(spec.path.c_str(), O_RDONLY);
            if (film.file < 0) return;
            const int64_t size = lseek(film.file, 0, SEEK_END);
            film.table = readTable([&](int64_t at, int64_t count) { return readFile(film.file, at, std::min(count, size - at)); }, size);
            film.limit = film.ceiling = film.top = 4;
        } else {
            if (!film.meta.supported || !film.primary->remoteIO) return;
            RemoteIO io;
            io.rangeSession = _session;
            io.originSpec = spec;
            io.urlStr = film.meta.finalURL;
            io.urlHost = film.meta.finalHost;
            io.fileSize = film.meta.size;
            io.abort = &_abort;
            io.kept = film.meta.kept;
            io.setFetchWindow(4 * 1024 * 1024);
            film.table = readTable([&](int64_t at, int64_t count) { return io.read(at, count); }, film.meta.size);
            // A torrent on this device gets each piece from elsewhere: more at once only makes all of them late.
            if (spec.transport == Transport::LoopbackHTTP) { film.limit = 6; film.ceiling = film.top = 12; }
        }
        // Matroska's times are the film's own, MP4's begin at 0 already.
        if (film.table.kind == FilmTable::Kind::Matroska) {
            film.table.start = film.primary->start;
            for (Keyframe &k : film.table.keys) k.time -= film.table.start;
        }
    }

    static std::string readFile(int file, int64_t at, int64_t count) {
        std::string out((size_t)std::max<int64_t>(0, count), 0);
        size_t have = 0;
        while (have < out.size()) {
            const ssize_t got = pread(file, &out[have], out.size() - have, at + (int64_t)have);
            if (got <= 0) break;
            have += (size_t)got;
        }
        out.resize(have);
        return out;
    }

    double left() const { return std::chrono::duration<double>(_until - Clock::now()).count(); }
    double close() const { return std::max(0.005, _picture * 0.4); }
    bool enough() const { return _taken >= _limits.most || (_taken >= std::min(_limits.enough, _limits.most) && left() <= 0); }
    bool finished() const { return _over || _doubt || !_fatal.empty() || enough() || (_dry && _open == 0); }

    // Everything from here to "Decoding" is called with the lock.

    /// Keeps as much on its way as the servers take.
    void pump() {
        if (finished()) return;
        // A few more than needed, so that nobody waits for the slowest answers at the end.
        const int spare = std::max(4, _limits.most / 16);
        while (!_dry && _held < kWaiting && _taken + _open < _limits.most + spare &&
               ((int)_films[0].wanted.size() < _films[0].ceiling || (int)_films[1].wanted.size() < _films[1].ceiling)) {
            auto pair = std::make_unique<Pair>();
            if (!_spread->next(pair->moment, pair->part)) { _dry = true; break; }
            pair->probe = !_boxed && _probesOut < _probes;
            if (pair->probe) ++_probesOut;
            const Moment &m = pair->moment;
            for (int f = 0; f < 2; ++f) {
                Side &side = pair->sides[f];
                if (auto known = _known.find(m.b); f && known != _known.end()) {
                    Shot &shot = known->second;
                    side.y = std::move(shot.y); side.u = std::move(shot.u); side.v = std::move(shot.v);
                    side.sig = shot.sig; side.time = shot.time;
                    side.seen = side.done = side.probed = true;
                    _known.erase(known);
                    continue;
                }
                side.from = firstByte(_films[f].table, f ? m.b : m.a);
                side.need = firstNeed(f, m);
                _films[f].wanted.emplace_back(pair.get(), f);
            }
            ++_open;
            _pairs.push_back(std::move(pair));
        }
        for (Film &film : _films) {
            const auto now = Clock::now();
            while (!film.wanted.empty() && film.loading < film.limit && !film.stale && now >= film.pause) {
                auto [pair, f] = film.wanted.front();
                film.wanted.pop_front();
                if (pair->dead) { closeSide(*pair, f); continue; }
                load(film, *pair, f);
            }
        }
    }

    int64_t firstNeed(int f, const Moment &m) {
        const FilmTable &table = _films[f].table;
        const Keyframe &key = table.keys[f ? m.b : m.a];
        const int64_t from = firstByte(table, f ? m.b : m.a);
        if (table.kind == FilmTable::Kind::Mp4) {
            const Run run = readRun(table, f ? m.b : m.a, f ? key.time : m.at, close(), nullptr, 0);
            // Up to the last picture, which the table knows.
            int64_t to = run.need;
            for (size_t i = key.sample; !f && m.cost && i < table.samples.size() && i < key.sample + 2000; ++i) {
                to = table.samples[i].at + table.samples[i].size;
                if (std::abs(table.samples[i].time - m.at) <= close()) break;
            }
            return to;
        }
        int64_t want = _films[f].sizes.guess() + (f ? 0 : m.cost);
        if (key.within < 0) want += 65536;
        return std::min(table.size, from + std::clamp<int64_t>(std::min(want, key.next - from), 65536, 48 << 20));
    }

    void load(Film &film, Pair &pair, int f) {
        Side &side = pair.sides[f];
        const int64_t at = side.from + (int64_t)side.bytes.size(), count = std::min(film.table.size, side.need) - at;
        if (count <= 0) { fail(pair, f); return; }
        ++film.loading;
        film.most = std::max(film.most, film.loading);
        ++_requests;
        Pair *one = &pair;
        if (film.file >= 0) {
            const int file = film.file;
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
                const std::string got = readFile(file, at, count);
                arrived(one, f, (int64_t)got.size() == count, got.data(), got.size(), 0, 0);
            });
            return;
        }
        @autoreleasepool {
            NSString *range = [NSString stringWithFormat:@"bytes=%lld-%lld", (long long)at, (long long)(at + count - 1)];
            NSMutableURLRequest *request = rangeRequest(film.spec, film.meta.finalURL, film.meta.finalHost, range);
            if (!request) { --film.loading; fail(pair, f); return; }
            side.task = [_session startRequest:request maxBytes:count + 65536 whenDone:^(PPHDRRangeTaskState *state) {
                const bool whole = !state.rejected && state.error == nil && state.statusCode == 206 && (int64_t)state.buffer.length == count;
                arrived(one, f, whole, (const char *)state.buffer.bytes, state.buffer.length, (int)state.statusCode, state.retryAfterMs);
            }];
        }
    }

    void blame(int f, const std::string &what) {
        _fatal = what;
        _about = f ? Copy::HDR : Copy::Ordinary;
    }

    static bool linkRefused(int status) { return status == 400 || status == 401 || status == 403 || status == 410; }

    void answered(Film &film) {
        film.refusals = 0;
        film.answered = Clock::now();
        // What was too many a while ago may be welcome again.
        if (++film.answers % 24 == 0 && film.ceiling < film.top) ++film.ceiling;
        if (film.limit < film.ceiling) ++film.limit;
    }

    /// After an answer without the bytes: asks for less and later, and in the end not at all. Says whether the server only wants to be left alone.
    bool refused(Film &film, int status, int rest) {
        // Many say 403 when a link has run out, and some when too many ask at once. So a new link is fetched once, and after that it means too many.
        const bool link = linkRefused(status), busy = link || status == 429 || status == 503 || status == 509;
        if (link && !film.renewed) film.stale = true;
        if (film.stale || !(busy || status == 0 || status >= 500)) return busy;
        // As many as were on their way were too many.
        film.limit = std::max(2, std::min(film.limit, film.loading + 1) * (busy ? 3 : 4) / 5);
        if (busy || status == 0) film.ceiling = std::max(2, std::min(film.ceiling, film.loading));
        const auto now = Clock::now();
        // All that were refused together count as one, and each rest is twice as long as the one before.
        if (now >= film.pause) {
            const int usual = std::min(4000, (busy ? 400 : 150) << std::min(film.refusals, 5));
            film.pause = now + std::chrono::milliseconds(std::max(rest, usual));
            ++film.refusals;
        } else if (rest > 0) film.pause = std::max(film.pause, now + std::chrono::milliseconds(rest));
        if (film.refusals > 5 && now - film.answered > std::chrono::seconds(10)) {
            if (_taken >= _limits.least) _over = true;
            else if (_fatal.empty()) blame((int)(&film - _films), kServerStopped);
        }
        return busy;
    }

    /// Fetches a new link, if nobody else does. The lock is open meanwhile.
    bool renew(Film &film, std::unique_lock<std::mutex> &lock) {
        if (!film.stale || film.renewing) return false;
        film.renewing = true;
        lock.unlock();
        const RemoteMeta fresh = probeRemote(film.spec, _session, &_abort, false);
        lock.lock();
        if (fresh.supported && fresh.size == film.meta.size) { film.meta.finalURL = fresh.finalURL; film.meta.finalHost = fresh.finalHost; }
        film.stale = film.renewing = false;
        film.renewed = true;
        _cv.notify_all();
        return true;
    }

    /// Without the lock, on any queue.
    void arrived(Pair *pair, int f, bool whole, const char *bytes, size_t count, int status, int rest) {
        std::lock_guard<std::mutex> lock(_mu);
        Film &film = _films[f];
        Side &side = pair->sides[f];
        side.task = nil;
        --film.loading;
        if (_over || finished()) { _cv.notify_all(); return; }
        if (whole) {
            side.bytes.append(bytes, count);
            _held += (int64_t)count;
            _loaded += (int64_t)count;
            side.tries = 0;
            answered(film);
            look(*pair, f);
        } else if (pair->dead) {
            closeSide(*pair, f);
        } else {
            const bool busy = refused(film, status, rest);
            // Being asked to wait isn't a failure of this picture.
            if (++side.tries > (busy ? 12 : 4)) fail(*pair, f);
            else film.wanted.emplace_front(pair, f);
        }
        pump();
        _cv.notify_all();
    }

    /// Whether all of it is here.
    void look(Pair &pair, int f) {
        if (pair.dead) { closeSide(pair, f); return; }
        Side &side = pair.sides[f];
        const Run run = runOf(pair, f);
        if (run.broken) { fail(pair, f); return; }
        if (!run.whole) {
            side.need = std::min(_films[f].table.size, std::max(run.need, side.from + (int64_t)side.bytes.size() + 4096));
            if (side.need - side.from > (64 << 20)) { fail(pair, f); return; }
            _films[f].wanted.emplace_front(&pair, f);
            return;
        }
        if (_films[f].table.kind == FilmTable::Kind::Matroska) _films[f].sizes.saw(run.pictures[0].at + run.pictures[0].size);
        if (pair.probe || _boxed) _ready.emplace_back(&pair, f);
        else _later.emplace_back(&pair, f);
    }

    Run runOf(const Pair &pair, int f) const {
        const FilmTable &table = _films[f].table;
        const Moment &m = pair.moment;
        const size_t k = f ? m.b : m.a;
        return readRun(table, k, f ? table.keys[k].time : m.at, close(), (const uint8_t *)pair.sides[f].bytes.data(), pair.sides[f].bytes.size());
    }

    void drop(Side &side) {
        _held -= (int64_t)side.bytes.size();
        std::string().swap(side.bytes);
    }

    void closeSide(Pair &pair, int f) {
        Side &side = pair.sides[f];
        if (side.done) return;
        side.done = true;
        if (pair.probe && !side.probed) { side.probed = true; ++_probesDone; }
        drop(side);
        if (pair.sides[0].done && pair.sides[1].done) --_open;
    }

    void fail(Pair &pair, int f) {
        if (!pair.dead) { pair.dead = true; ++_unread; _spread->failed(pair.part); }
        closeSide(pair, f);
        // The other one may wait for its turn, or for the black bars.
        const int o = 1 - f;
        for (auto *list : {&_films[o].wanted, &_ready, &_later})
            for (auto it = list->begin(); it != list->end(); ++it)
                if (it->first == &pair && it->second == o) { list->erase(it); closeSide(pair, o); return; }
    }

    // MARK: Decoding

    struct Decoder {
        std::unique_ptr<OpenedFilm> films[2];
        bool boxed = false;
    };

    void work() {
        Decoder decoder;
        std::unique_lock<std::mutex> lock(_mu);
        while (true) {
            if (_abort.cancelled() || finished()) { _over = true; _cv.notify_all(); return; }
            if (_films[0].stale || _films[1].stale) {
                if (renew(_films[_films[0].stale ? 0 : 1], lock)) {
                    pump();
                    continue;
                }
            }
            if (_ready.empty()) {
                pump();
                if (_ready.empty()) _cv.wait_for(lock, std::chrono::milliseconds(50));
                continue;
            }
            auto [pair, f] = _ready.front();
            _ready.pop_front();
            if (pair->dead) { closeSide(*pair, f); continue; }
            Side &side = pair->sides[f];
            const bool probing = pair->probe && !side.probed;
            const Run run = runOf(*pair, f);
            const double until = f ? _films[1].table.keys[pair->moment.b].time : pair->moment.at;
            lock.unlock();

            if (!decoder.films[f]) decoder.films[f] = _films[f].primary->twin();
            OpenedFilm *film = decoder.films[f].get();
            std::string trouble;
            std::vector<float> look, y, u, v;
            Signature sig{};
            double time = -1;
            bool good = false, seen = false;
            if (film) {
                if (!probing && !film->box) film->setBox(*_films[f].box);
                if (FramePtr frame = film->picture(run.pictures, (const uint8_t *)side.bytes.data(), _films[f].table.strip, until, close(), time)) {
                    good = probing ? film->lumaInto(frame.get(), true, look, trouble) : film->planes128Into(frame.get(), y, u, v, trouble);
                    if (good && !probing) seen = signature(y, sig);
                }
            }
            lock.lock();
            if (!trouble.empty() && _taken == 0 && _fatal.empty()) { blame(f, trouble); continue; }
            if (probing) {
                if (!side.probed) { side.probed = true; ++_probesDone; }
                if (good && !_boxed) _looks[f].push_back(std::move(look));
                // The last few come after the bars are known.
                if (good && !pair->dead) (_boxed ? _ready : _later).emplace_front(pair, f); else fail(*pair, f);
                if (!_boxed) {
                    _gate.emit(PPHDRFrameStageMeasuring, (double)_probesDone / (2.0 * _probes), 0);
                    measure();
                }
            } else if (!good || pair->dead) {
                fail(*pair, f);
            } else {
                side.y = std::move(y); side.u = std::move(u); side.v = std::move(v);
                side.sig = sig; side.seen = seen; side.time = time;
                drop(side);
                side.done = true;
                if (pair->sides[1 - f].done) judge(*pair, lock);
            }
            pump();
            _cv.notify_all();
        }
    }

    /// Finds the black bars once most of the first pictures are there: the slowest few answers don't hold up everything.
    void measure() {
        if (_boxed || _probesOut == 0) return;
        const size_t want = (size_t)std::max(4, _probesOut * 5 / 6);
        if ((_looks[0].size() < want || _looks[1].size() < want) && _probesDone < 2 * _probesOut) return;
        settleBars();
        if (!_boxed) return;
        for (auto &one : _later) _ready.push_back(one);
        _later.clear();
        _gate.emit(PPHDRFrameStageMatching, 0, 0, true);
    }

    void settleBars() {
        Box boxes[2];
        double shapes[2];
        for (int f = 0; f < 2; ++f) {
            std::string trouble;
            if (!detectEdges(_looks[f], f == 1, boxes[f], trouble)) { blame(f, trouble); return; }
            const OpenedFilm &film = *_films[f].primary;
            shapes[f] = (boxes[f].right - boxes[f].left) * film.dec->width / ((boxes[f].bottom - boxes[f].top) * film.dec->height);
        }
        if (std::abs(shapes[0] / shapes[1] - 1.0) > 0.03) {
            char text[160];
            std::snprintf(text, sizeof text, "The two copies show different parts of the picture (%.2f and %.2f to 1).", shapes[0], shapes[1]);
            _fatal = text;
            return;
        }
        for (int f = 0; f < 2; ++f) { _films[f].box = boxes[f]; _looks[f].clear(); }
        _boxed = true;
    }

    void judge(Pair &pair, std::unique_lock<std::mutex> &lock) {
        Side &a = pair.sides[0], &b = pair.sides[1];
        --_open;
        ++_judged;
        const float like = a.seen && b.seen ? dotSig(a.sig, b.sig) : 0.f;
        bool take = like >= 0.95f;
        if (a.seen && b.seen && !take) ++_unlike;
        // Too much like the pairs around it.
        if (take) {
            auto next = _seen.lower_bound(b.time), it = next;
            for (int i = 0; i < 2 && it != _seen.end() && take; ++i, ++it) take = dotSig(it->second, b.sig) < 0.985f;
            it = next;
            for (int i = 0; i < 2 && it != _seen.begin() && take; ++i) take = dotSig((--it)->second, b.sig) < 0.985f;
            if (!take) ++_alike;
        }
        // Keyframes that fall together by chance show different things. After this many that is clear.
        if (_unlike >= 12 && _unlike * 2 > _judged) _doubt = true;
        if (!take || _taken >= _limits.most) {
            _spread->failed(pair.part);
            free(pair);
            return;
        }
        _seen.emplace(b.time, b.sig);
        ++_taken;
        const int taken = _taken;
        lock.unlock();
        MatchedPair &result = pair.result;
        result.sdr = planesToPictureU16(a.y, a.u, a.v, false);
        result.hdr = planesToPictureU16(b.y, b.u, b.v, true);
        result.t = (float)b.time;
        result.at = (float)a.time;
        result.like = like;
        _gate.emit(PPHDRFrameStageMatching, std::min(0.99, (double)taken / _limits.most), taken);
        lock.lock();
        free(pair);
        pair.taken = true;
    }

    static void free(Pair &pair) {
        for (Side &side : pair.sides) for (auto *plane : {&side.y, &side.u, &side.v}) std::vector<float>().swap(*plane);
    }

public:
    ~PairLoader() { for (Film &film : _films) if (film.file >= 0) ::close(film.file); }
};

} // namespace
