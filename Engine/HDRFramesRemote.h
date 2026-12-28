#pragma once
// Where a copy of a film is, and how it is read from there. Only HDRFrames.mm uses this.
#import "HDRRangeSession.h"

namespace {

// MARK: - Concurrency & Cancellation Primitives

struct AbortToken {
    std::atomic<bool> *userCancel = nullptr;
    std::atomic<bool> stageAbort{false};
    std::mutex mu;
    std::condition_variable cv;

    bool cancelled() const {
        return (userCancel && userCancel->load(std::memory_order_relaxed)) ||
               stageAbort.load(std::memory_order_relaxed);
    }

    bool userCancelled() const {
        return userCancel && userCancel->load(std::memory_order_relaxed);
    }

    void triggerStageAbort() {
        {
            std::lock_guard<std::mutex> lock(mu);
            stageAbort.store(true, std::memory_order_relaxed);
        }
        cv.notify_all();
    }

    void notify() {
        { std::lock_guard<std::mutex> lock(mu); }
        cv.notify_all();
    }

    bool waitMilliseconds(int ms) {
        if (ms <= 0) return !cancelled();
        std::unique_lock<std::mutex> lock(mu);
        return !cv.wait_for(lock, std::chrono::milliseconds(ms), [this] { return cancelled(); });
    }
};

template <typename Fn>
void runParallel(size_t count, Fn &&fn) {
    if (count == 0) return;
    if (count == 1) {
        fn(size_t(0));
        return;
    }
    std::vector<std::thread> threads;
    threads.reserve(count - 1);
    struct JoinGuard {
        std::vector<std::thread> &ts;
        ~JoinGuard() { for (auto &t : ts) if (t.joinable()) t.join(); }
    } guard{threads};
    for (size_t i = 1; i < count; ++i) {
        threads.emplace_back([i, &fn] { fn(i); });
    }
    fn(size_t(0));
}

// 10 Hz lock-minimal progress gate with monotonic stage progress enforcement.
class ProgressGate {
public:
    using Callback = void (^)(PPHDRFrameStage stage, double fraction, NSInteger pairs);

    explicit ProgressGate(Callback cb) : _cb(cb) {}

    /// Since it began.
    double seconds() const { return (double)(clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - _began) / 1e9; }

    void emit(PPHDRFrameStage stage, double frac, NSInteger pairs, bool force = false) {
        if (!_cb) return;
        const double clamped = std::clamp(frac, 0.0, 1.0);
        const uint64_t now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        if (!force && (now - _lastNs.load(std::memory_order_relaxed)) < 100000000ULL) return;
        std::lock_guard<std::mutex> lock(_mu);
        if (!force && stage == _lastStage && (now - _lastNs.load(std::memory_order_relaxed)) < 100000000ULL) return;
        if (stage != _lastStage) {
            _lastStage = stage;
            _lastFrac = clamped;
            _lastPairs = pairs;
        } else {
            _lastFrac = std::max(_lastFrac, clamped);
            _lastPairs = std::max(_lastPairs, pairs);
        }
        _lastNs.store(now, std::memory_order_relaxed);
        _cb(_lastStage, _lastFrac, _lastPairs);
    }

private:
    Callback _cb;
    std::mutex _mu;
    std::atomic<uint64_t> _lastNs{0};
    const uint64_t _began = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    PPHDRFrameStage _lastStage = (PPHDRFrameStage)-1;
    double _lastFrac = 0.0;
    NSInteger _lastPairs = 0;
};

// MARK: - Pure C++ Source Specification & Transport Detection

enum class Transport { LocalFile, LoopbackHTTP, LANHTTP, RemoteHTTPS };

static bool isPrivateHost(const std::string &h) {
    if (h == "localhost" || h == "127.0.0.1" || h == "::1") return true;
    if (h.rfind("10.", 0) == 0 || h.rfind("192.168.", 0) == 0) return true;
    if (h.size() > 6 && h.compare(h.size() - 6, 6, ".local") == 0) return true;
    if (h.rfind("172.", 0) == 0) {
        const size_t dot = h.find('.', 4);
        if (dot != std::string::npos) {
            const int second = std::atoi(h.substr(4, dot - 4).c_str());
            if (second >= 16 && second <= 31) return true;
        }
    }
    return false;
}

static bool isSensitiveHeader(const std::string &key) {
    std::string low = key;
    for (char &c : low) c = (char)std::tolower((unsigned char)c);
    return low == "authorization" || low == "cookie" || low == "host";
}

static std::string hostOfURL(const std::string &urlStr) {
    @autoreleasepool {
        NSURL *u = [NSURL URLWithString:[NSString stringWithUTF8String:urlStr.c_str()]];
        NSString *h = u.host.lowercaseString ?: @"";
        return h.UTF8String ?: "";
    }
}

struct FilmSpec {
    std::string path;
    std::string host;
    std::string label;
    std::string caFile;
    std::string userAgent;
    std::vector<std::pair<std::string, std::string>> headers;
    std::string headersRaw;
    bool isFileURL = false;
    bool trustsServer = false;
    Transport transport = Transport::RemoteHTTPS;

    static FilmSpec from(PPHDRFrameSource *src) {
        FilmSpec s;
        NSURL *url = src.url;
        s.isFileURL = url.isFileURL;
        s.trustsServer = src.trustsServer;
        s.path = (url.isFileURL ? url.path : url.absoluteString).UTF8String ?: "";
        NSString *hostStr = url.host.lowercaseString ?: @"";
        s.host = hostStr.UTF8String ?: "";
        NSString *last = url.lastPathComponent.length > 0 ? url.lastPathComponent : (url.host ?: @"video");
        s.label = last.UTF8String ?: "video";
        NSString *ca = [NSBundle.mainBundle pathForResource:@"cacert" ofType:@"pem" inDirectory:@"mpv"];
        if (ca.length > 0) s.caFile = ca.UTF8String;
        for (NSString *k in src.headers) {
            NSString *v = src.headers[k];
            const std::string ks = k.UTF8String ?: "";
            const std::string vs = v.UTF8String ?: "";
            if (ks.empty()) continue;
            s.headers.emplace_back(ks, vs);
            if ([k caseInsensitiveCompare:@"User-Agent"] == NSOrderedSame) {
                s.userAgent = vs;
            } else {
                s.headersRaw += ks + ": " + vs + "\r\n";
            }
        }
        if (s.isFileURL) {
            s.transport = Transport::LocalFile;
        } else if (s.host == "127.0.0.1" || s.host == "localhost" || s.host == "::1") {
            s.transport = Transport::LoopbackHTTP;
        } else if (isPrivateHost(s.host)) {
            s.transport = Transport::LANHTTP;
        } else {
            s.transport = Transport::RemoteHTTPS;
        }
        return s;
    }
};

// MARK: - Bounded-Range NSURLSession Custom AVIO (HTTP/2 persistent pool, 206-only OOM guard)

/// Pieces of a film that are here already: its beginning, its end, and the table of its keyframes.
static const char *const kServerStopped = "The server doesn’t send this film any more. Try again later, or with another source.";

struct KeptPieces {
    void keep(int64_t at, const void *bytes, size_t count) {
        if (!count) return;
        std::lock_guard<std::mutex> lock(_mu);
        auto &piece = _pieces[at];
        if (piece.size() < count) piece.assign((const uint8_t *)bytes, (const uint8_t *)bytes + count);
    }
    /// Copies what there is from `at` on, up to `count`.
    size_t copy(int64_t at, uint8_t *to, size_t count) {
        std::lock_guard<std::mutex> lock(_mu);
        size_t most = 0;
        for (auto it = _pieces.upper_bound(at); it != _pieces.begin();) {
            --it;
            const int64_t left = it->first + (int64_t)it->second.size() - at;
            if (left <= (int64_t)most) continue;
            const size_t n = std::min<size_t>(count, (size_t)left);
            std::memcpy(to + most, it->second.data() + (at - it->first) + most, n - most);
            most = n;
            if (most == count) break;
        }
        return most;
    }
    /// Reads that failed one after the other, although each was tried several times. After a few the server is left alone.
    std::atomic<int> failures{0};
    bool gone() const { return failures.load() >= 8; }
private:
    std::mutex _mu;
    std::map<int64_t, std::vector<uint8_t>> _pieces;
};

struct RemoteMeta {
    bool supported = false;
    int64_t size = -1;
    std::string finalURL;
    std::string finalHost;
    std::shared_ptr<KeptPieces> kept;
};

static NSMutableURLRequest *rangeRequest(const FilmSpec &spec, const std::string &link, const std::string &host, NSString *range) {
    NSURL *url = [NSURL URLWithString:[NSString stringWithUTF8String:link.c_str()]];
    if (!url) return nil;
    NSMutableURLRequest *req = [NSMutableURLRequest requestWithURL:url];
    req.HTTPMethod = @"GET";
    [req setValue:range forHTTPHeaderField:@"Range"];
    [req setValue:@"identity" forHTTPHeaderField:@"Accept-Encoding"];
    for (const auto &kv : spec.headers) {
        // Never leak origin Authorization/Cookie headers onto cross-origin S3/R2/CDN presigned URLs.
        if (host != spec.host && isSensitiveHeader(kv.first)) continue;
        [req setValue:[NSString stringWithUTF8String:kv.second.c_str()]
   forHTTPHeaderField:[NSString stringWithUTF8String:kv.first.c_str()]];
    }
    return req;
}

/// Asks for the beginning and the end of a film at once: what is needed to open it, and mostly its table of keyframes.
/// Servers can take a second for each answer, so nothing here waits for something else.
static RemoteMeta probeRemote(const FilmSpec &spec, PPHDRRangeSession *rangeSession, AbortToken *abort, bool whole = true) {
    constexpr int64_t kHead = 1 << 20, kTail = 3 << 19;
    RemoteMeta meta;
    if (spec.isFileURL || !rangeSession) return meta;
    @autoreleasepool {
        const int64_t first = whole ? kHead : 1;
        NSMutableURLRequest *head = rangeRequest(spec, spec.path, spec.host, [NSString stringWithFormat:@"bytes=0-%lld", (long long)first - 1]);
        if (!head) return meta;
        NSURLSessionDataTask *headTask = nil, *tailTask = nil;
        // A 200 OK on a 50 GB file is cancelled before any of it is buffered.
        PPHDRRangeTaskState *state = [rangeSession startRequest:head maxBytes:std::max<int64_t>(first, 4096) taskOut:&headTask], *tail = nil;
        if (whole) {
            NSMutableURLRequest *end = rangeRequest(spec, spec.path, spec.host, [NSString stringWithFormat:@"bytes=-%lld", (long long)kTail]);
            tail = [rangeSession startRequest:end maxBytes:kTail taskOut:&tailTask];
        }
        auto wait = [&](PPHDRRangeTaskState *one, NSURLSessionDataTask *task, double seconds) {
            const auto until = std::chrono::steady_clock::now() + std::chrono::milliseconds((int64_t)(seconds * 1000));
            while (dispatch_semaphore_wait(one.done, dispatch_time(DISPATCH_TIME_NOW, 50 * NSEC_PER_MSEC)) != 0) {
                if ((abort && abort->cancelled()) || std::chrono::steady_clock::now() > until) {
                    [task cancel];
                    return false;
                }
            }
            return true;
        };
        if (!wait(state, headTask, 45)) {
            [tailTask cancel];
            return meta;
        }
        if (!state.rejected && state.statusCode == 206 && state.totalSize > 0) {
            meta.supported = true;
            meta.size = state.totalSize;
            meta.finalURL = state.resolvedURL.UTF8String ?: spec.path;
            meta.finalHost = hostOfURL(meta.finalURL);
            meta.kept = std::make_shared<KeptPieces>();
            if (whole) meta.kept->keep(0, state.buffer.bytes, state.buffer.length);
            // Not every server knows how to count from the end, and some take long over it. Then it is asked for by place.
            if (tail && wait(tail, tailTask, 3) && !tail.rejected && tail.statusCode == 206 && !tail.error && tail.buffer.length > 0 &&
                tail.totalSize == meta.size && (int64_t)tail.buffer.length == std::min(kTail, meta.size)) {
                meta.kept->keep(meta.size - (int64_t)tail.buffer.length, tail.buffer.bytes, tail.buffer.length);
            }
        } else [tailTask cancel];
    }
    return meta;
}

struct RemoteIO {
    PPHDRRangeSession *rangeSession = nil;
    FilmSpec originSpec;
    std::string urlStr;
    std::string urlHost;
    int64_t fileSize = 0;
    int64_t pos = 0;
    int64_t bufStart = 0;
    std::vector<uint8_t> bufData;
    int64_t baseFetchSize = 512 * 1024;
    int64_t curFetchSize = 512 * 1024;
    AbortToken *abort = nullptr;
    std::atomic<bool> *rateLimited = nullptr;
    uint32_t jitterSeed = 1;
    std::shared_ptr<KeptPieces> kept;
    bool keeps = false;     // what it loads

    std::string read(int64_t at, int64_t count) {
        std::string out((size_t)std::max<int64_t>(0, std::min(count, fileSize - at)), 0);
        size_t have = 0;
        pos = at;
        while (have < out.size()) {
            const int got = readPacket(this, (uint8_t *)&out[have], (int)std::min<size_t>(out.size() - have, 1 << 30));
            if (got <= 0) break;
            have += (size_t)got;
        }
        out.resize(have);
        return out;
    }

    void setFetchWindow(int64_t bytes) {
        baseFetchSize = std::clamp<int64_t>(bytes, 256 * 1024, 4 * 1024 * 1024);
        curFetchSize = baseFetchSize;
    }

    bool fetchAt(int64_t start, int64_t minLen) {
        if (start >= fileSize || (kept && kept->gone())) return false;
        if (fetch(start, minLen)) {
            if (kept) kept->failures = 0;
            return true;
        }
        if (kept && !(abort && abort->cancelled())) ++kept->failures;
        return false;
    }

    bool fetch(int64_t start, int64_t minLen) {
        // Sequential continuation doubling: if a single IDR/Cluster or GOP spills past the last fetch, double up to 4 MB.
        const bool isContiguous = !bufData.empty() && start == bufStart + (int64_t)bufData.size();
        if (isContiguous) {
            curFetchSize = std::min<int64_t>(4 * 1024 * 1024, curFetchSize * 2);
        } else {
            curFetchSize = baseFetchSize;
        }
        const int64_t want = std::max(curFetchSize, minLen);
        const int64_t end = std::min(fileSize - 1, start + want - 1);
        const int64_t maxAllowed = (end - start + 1) + 65536;
        static constexpr int kBackoffMs[3] = {200, 600, 1500};
        bool refreshedRedirect = false;

        // Gentle pacing if the server previously signaled 429/503 to avoid thundering herd.
        if (rateLimited && rateLimited->load(std::memory_order_relaxed)) {
            if (abort && !abort->waitMilliseconds(40)) return false;
        }

        for (int attempt = 0; attempt < 4; ++attempt) {
            if ((abort && abort->cancelled()) || (kept && kept->gone())) return false;
            PPHDRRangeTaskState *state = nil;
            @autoreleasepool {
                NSMutableURLRequest *req = rangeRequest(originSpec, urlStr, urlHost, [NSString stringWithFormat:@"bytes=%lld-%lld", (long long)start, (long long)end]);
                if (!req) return false;
                NSURLSessionDataTask *task = nil;
                state = [rangeSession startRequest:req maxBytes:maxAllowed taskOut:&task];
                while (dispatch_semaphore_wait(state.done, dispatch_time(DISPATCH_TIME_NOW, 100 * NSEC_PER_MSEC)) != 0) {
                    if (abort && abort->cancelled()) {
                        [task cancel];
                        return false;
                    }
                }
                if (!state.rejected && state.statusCode == 206 && state.buffer.length > 0 && state.error == nil) {
                    const uint8_t *raw = (const uint8_t *)state.buffer.bytes;
                    bufStart = start;
                    bufData.assign(raw, raw + (size_t)state.buffer.length);
                    if (keeps && kept) kept->keep(start, raw, (size_t)state.buffer.length);
                    return true;
                }
            }

            const NSInteger status = state.statusCode;
            // Handle expired presigned redirect URL or cross-origin token refresh once.
            if (!refreshedRedirect && (status == 400 || status == 401 || status == 403 || status == 410)) {
                refreshedRedirect = true;
                RemoteMeta fresh = probeRemote(originSpec, rangeSession, abort, false);
                if (fresh.supported) {
                    urlStr = fresh.finalURL;
                    urlHost = fresh.finalHost;
                    fileSize = fresh.size;
                    continue;
                }
            }
            if (status == 429 || status == 503) {
                if (rateLimited) rateLimited->store(true, std::memory_order_relaxed);
            }
            const bool retryable = (state.error != nil && !state.rejected) ||
                                   status == 429 || status == 500 || status == 502 || status == 503 || status == 504 || status == 509 ||
                                   status == 403;      // some say that when too many ask at once
            if (!retryable || attempt == 3) return false;

            int delayMs = state.retryAfterMs > 0 ? state.retryAfterMs : kBackoffMs[attempt];
            jitterSeed = jitterSeed * 1664525u + 1013904223u;
            const int jitterPct = 70 + (int)((jitterSeed >> 16) % 61u); // 70%..130%
            delayMs = (delayMs * jitterPct) / 100;
            if (abort && !abort->waitMilliseconds(delayMs)) return false;
        }
        return false;
    }

    static int readPacket(void *opaque, uint8_t *dst, int dstSize) {
        auto *io = static_cast<RemoteIO *>(opaque);
        if (io->abort && io->abort->cancelled()) return AVERROR_EXIT;
        if (io->pos >= io->fileSize) return AVERROR_EOF;
        if (io->pos < io->bufStart || io->pos >= io->bufStart + (int64_t)io->bufData.size()) {
            if (io->kept) {
                if (const size_t got = io->kept->copy(io->pos, dst, (size_t)dstSize)) {
                    io->pos += (int64_t)got;
                    return (int)got;
                }
            }
            if (!io->fetchAt(io->pos, dstSize)) {
                return (io->abort && io->abort->cancelled()) ? AVERROR_EXIT : AVERROR(EIO);
            }
        }
        const int64_t off = io->pos - io->bufStart;
        const int avail = (int)std::min<int64_t>((int64_t)dstSize, (int64_t)io->bufData.size() - off);
        if (avail <= 0) return AVERROR_EOF;
        std::memcpy(dst, io->bufData.data() + off, (size_t)avail);
        io->pos += avail;
        return avail;
    }

    static int64_t seekPos(void *opaque, int64_t offset, int whence) {
        auto *io = static_cast<RemoteIO *>(opaque);
        if (whence == AVSEEK_SIZE) return io->fileSize;
        const int base = whence & ~AVSEEK_FORCE;
        int64_t target = 0;
        if (base == SEEK_SET) target = offset;
        else if (base == SEEK_CUR) target = io->pos + offset;
        else if (base == SEEK_END) target = io->fileSize + offset;
        else return AVERROR(EINVAL);
        if (target < 0) return AVERROR(EINVAL);
        if (target > io->fileSize) target = io->fileSize;
        if (target != io->pos) io->curFetchSize = io->baseFetchSize;
        io->pos = target;
        return io->pos;
    }
};

} // namespace
