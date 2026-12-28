#import "HDRFrames.h"
#include "HDRFramesCore.h"
#include "HDRKeyframes.h"

#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <VideoToolbox/VideoToolbox.h>

#include <atomic>
#include <chrono>
#include <cmath>
#include <condition_variable>
#include <deque>
#include <fstream>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <thread>
#include <vector>
#include <fcntl.h>
#include <time.h>
#include <unistd.h>
#include <zlib.h>

#if TARGET_OS_IPHONE
#include <os/proc.h>
#endif

extern "C" {
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/buffer.h>
#include <libavutil/dict.h>
#include <libavutil/dovi_meta.h>
#include <libavutil/error.h>
#include <libavutil/frame.h>
#include <libavutil/hwcontext.h>
#include <libavutil/pixdesc.h>
}

using namespace hdrframes;

static NSErrorDomain const PPHDRFramesErrorDomain = @"com.pplay.hdrframes";
NSString * const PPHDRFramesFailedSideKey = @"failedSide";

static NSError *makeError(NSInteger code, const std::string &message, NSString * _Nullable failedSide = nil) {
    NSString *text = [NSString stringWithUTF8String:message.c_str()] ?: @"Something went wrong.";
    NSMutableDictionary *info = [NSMutableDictionary dictionaryWithObject:text forKey:NSLocalizedDescriptionKey];
    if (failedSide) info[PPHDRFramesFailedSideKey] = failedSide;
    return [NSError errorWithDomain:PPHDRFramesErrorDomain code:code userInfo:info];
}

static bool zlibDeflateRaw(const uint8_t *in, size_t len, std::vector<uint8_t> &out) {
    z_stream strm{};
    // Level 1 (Z_BEST_SPEED) is 4-6x faster than level 6 on noisy 16-bit pixels with nearly identical size.
    if (deflateInit2(&strm, Z_BEST_SPEED, Z_DEFLATED, -MAX_WBITS, 8, Z_DEFAULT_STRATEGY) != Z_OK) return false;
    out.resize(deflateBound(&strm, (uLong)len));
    strm.next_in = const_cast<Bytef *>(in);
    strm.avail_in = (uInt)len;
    strm.next_out = out.data();
    strm.avail_out = (uInt)out.size();
    const int ret = deflate(&strm, Z_FINISH);
    out.resize(strm.total_out);
    deflateEnd(&strm);
    return ret == Z_STREAM_END;
}

static bool zlibInflateRaw(const uint8_t *in, size_t compLen, size_t rawLen, std::vector<uint8_t> &out) {
    z_stream strm{};
    if (inflateInit2(&strm, -MAX_WBITS) != Z_OK) return false;
    out.resize(rawLen);
    strm.next_in = const_cast<Bytef *>(in);
    strm.avail_in = (uInt)compLen;
    strm.next_out = out.data();
    strm.avail_out = (uInt)rawLen;
    const int ret = inflate(&strm, Z_FINISH);
    const size_t got = strm.total_out;
    inflateEnd(&strm);
    if (ret != Z_STREAM_END && ret != Z_OK) return false;
    out.resize(got);
    return true;
}

// MARK: - Streaming NSURLSession Delegate (206-only OOM guard + per-host TLS trust + Retry-After)

@interface PPHDRRangeTaskState : NSObject
@property(nonatomic) int64_t maxBytes;
@property(nonatomic) NSInteger statusCode;
@property(nonatomic) int64_t totalSize;
@property(nonatomic) int retryAfterMs;
@property(nonatomic, copy, nullable) NSString *resolvedURL;
@property(nonatomic, strong) NSMutableData *buffer;
@property(nonatomic, strong, nullable) NSError *error;
@property(nonatomic) BOOL rejected;
@property(nonatomic, strong) dispatch_semaphore_t done;
/// Called once, on a queue of its own.
@property(nonatomic, copy, nullable) void (^whenDone)(PPHDRRangeTaskState *state);
@end

@implementation PPHDRRangeTaskState
- (instancetype)initWithMaxBytes:(int64_t)maxBytes {
    if ((self = [super init])) {
        _maxBytes = maxBytes;
        _totalSize = -1;
        _buffer = [NSMutableData new];
        _done = dispatch_semaphore_create(0);
    }
    return self;
}
@end

@interface PPHDRRangeSession : NSObject <NSURLSessionDataDelegate>
@property(nonatomic, strong) NSURLSession *session;
@property(nonatomic, copy) NSSet<NSString *> *trustedHosts;
- (instancetype)initWithTrustedHosts:(NSSet<NSString *> *)hosts;
- (PPHDRRangeTaskState *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes taskOut:(NSURLSessionDataTask * _Nullable * _Nullable)taskOut;
- (NSURLSessionDataTask *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes whenDone:(void (^)(PPHDRRangeTaskState *state))whenDone;
- (void)invalidate;
@end

@implementation PPHDRRangeSession {
    NSMutableDictionary<NSNumber *, PPHDRRangeTaskState *> *_states;
    NSLock *_lock;
}

- (instancetype)initWithTrustedHosts:(NSSet<NSString *> *)hosts {
    if ((self = [super init])) {
        _trustedHosts = [hosts copy] ?: [NSSet set];
        _states = [NSMutableDictionary dictionary];
        _lock = [NSLock new];
        NSURLSessionConfiguration *cfg = [NSURLSessionConfiguration ephemeralSessionConfiguration];
        cfg.URLCache = nil;
        cfg.HTTPCookieStorage = nil;
        cfg.HTTPMaximumConnectionsPerHost = 32;
        cfg.timeoutIntervalForRequest = 15.0;
        cfg.timeoutIntervalForResource = 45.0;
        cfg.HTTPShouldUsePipelining = YES;
        NSOperationQueue *q = [NSOperationQueue new];
        // One after the other: with more, two pieces of one answer can be added at the same moment, or in the wrong order.
        q.maxConcurrentOperationCount = 1;
        _session = [NSURLSession sessionWithConfiguration:cfg delegate:self delegateQueue:q];
    }
    return self;
}

- (PPHDRRangeTaskState *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes taskOut:(NSURLSessionDataTask * _Nullable * _Nullable)taskOut {
    return [self startRequest:request maxBytes:maxBytes whenDone:nil taskOut:taskOut];
}

- (NSURLSessionDataTask *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes whenDone:(void (^)(PPHDRRangeTaskState *))whenDone {
    NSURLSessionDataTask *task = nil;
    [self startRequest:request maxBytes:maxBytes whenDone:whenDone taskOut:&task];
    return task;
}

- (PPHDRRangeTaskState *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes
                             whenDone:(void (^ _Nullable)(PPHDRRangeTaskState *))whenDone
                              taskOut:(NSURLSessionDataTask * _Nullable * _Nullable)taskOut {
    NSURLSessionDataTask *task = [_session dataTaskWithRequest:request];
    PPHDRRangeTaskState *state = [[PPHDRRangeTaskState alloc] initWithMaxBytes:maxBytes];
    state.whenDone = whenDone;
    [_lock lock];
    _states[@(task.taskIdentifier)] = state;
    [_lock unlock];
    if (taskOut) *taskOut = task;
    [task resume];
    return state;
}

- (void)invalidate {
    [_session invalidateAndCancel];
}

- (nullable PPHDRRangeTaskState *)stateFor:(NSURLSessionTask *)task remove:(BOOL)remove {
    [_lock lock];
    NSNumber *key = @(task.taskIdentifier);
    PPHDRRangeTaskState *state = _states[key];
    if (remove) [_states removeObjectForKey:key];
    [_lock unlock];
    return state;
}

- (void)URLSession:(NSURLSession *)session
didReceiveChallenge:(NSURLAuthenticationChallenge *)challenge
  completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition, NSURLCredential * _Nullable))completionHandler {
    NSString *host = challenge.protectionSpace.host.lowercaseString ?: @"";
    if ([_trustedHosts containsObject:host] &&
        [challenge.protectionSpace.authenticationMethod isEqualToString:NSURLAuthenticationMethodServerTrust] &&
        challenge.protectionSpace.serverTrust != NULL) {
        completionHandler(NSURLSessionAuthChallengeUseCredential,
                          [NSURLCredential credentialForTrust:challenge.protectionSpace.serverTrust]);
        return;
    }
    completionHandler(NSURLSessionAuthChallengePerformDefaultHandling, nil);
}

- (void)URLSession:(NSURLSession *)session
          dataTask:(NSURLSessionDataTask *)dataTask
didReceiveResponse:(NSURLResponse *)response
 completionHandler:(void (^)(NSURLSessionResponseDisposition))completionHandler {
    PPHDRRangeTaskState *state = [self stateFor:dataTask remove:NO];
    if (!state || ![response isKindOfClass:[NSHTTPURLResponse class]]) {
        completionHandler(NSURLSessionResponseCancel);
        return;
    }
    NSHTTPURLResponse *http = (NSHTTPURLResponse *)response;
    state.statusCode = http.statusCode;
    state.resolvedURL = http.URL.absoluteString;

    NSString *ra = [http valueForHTTPHeaderField:@"Retry-After"];
    if (ra.length > 0) {
        int secs = ra.intValue;
        if (secs > 0) state.retryAfterMs = MIN(secs * 1000, 10000);
    }

    NSString *cr = [http valueForHTTPHeaderField:@"Content-Range"];
    if (cr.length > 0) {
        NSRange slash = [cr rangeOfString:@"/"];
        if (slash.location != NSNotFound) {
            long long parsed = [[cr substringFromIndex:slash.location + 1] longLongValue];
            if (parsed > 0) state.totalSize = (int64_t)parsed;
        }
    }

    // Strictly require 206 Partial Content and bounded Content-Length so a 200 OK on a 50 GB file never buffers in RAM!
    const int64_t expected = response.expectedContentLength;
    if (http.statusCode != 206 || (expected > 0 && expected > state.maxBytes)) {
        state.rejected = YES;
        completionHandler(NSURLSessionResponseCancel);
        return;
    }
    completionHandler(NSURLSessionResponseAllow);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)dataTask didReceiveData:(NSData *)data {
    PPHDRRangeTaskState *state = [self stateFor:dataTask remove:NO];
    if (!state) return;
    if ((int64_t)state.buffer.length + (int64_t)data.length > state.maxBytes) {
        state.rejected = YES;
        [dataTask cancel];
        return;
    }
    [state.buffer appendData:data];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(nullable NSError *)error {
    PPHDRRangeTaskState *state = [self stateFor:task remove:YES];
    if (!state) return;
    state.error = error;
    dispatch_semaphore_signal(state.done);
    if (void (^then)(PPHDRRangeTaskState *) = state.whenDone) {
        state.whenDone = nil;
        then(state);
    }
}
@end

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

// MARK: - FFmpeg RAII Helpers & Hardware Decode Setup

struct AVFree {
    void operator()(AVFormatContext *c) const { avformat_close_input(&c); }
    void operator()(AVIOContext *c) const { if (c) av_freep(&c->buffer); avio_context_free(&c); }
    void operator()(AVCodecContext *c) const { avcodec_free_context(&c); }
    void operator()(AVFrame *f) const { av_frame_free(&f); }
    void operator()(AVPacket *p) const { av_packet_free(&p); }
    void operator()(AVBufferRef *b) const { av_buffer_unref(&b); }
};

using FramePtr = std::unique_ptr<AVFrame, AVFree>;

static std::mutex gCodecOpenMu;

static int interruptCheck(void *opaque) {
    auto *tok = static_cast<AbortToken *>(opaque);
    return (tok && tok->cancelled()) ? 1 : 0;
}

static enum AVPixelFormat pickVideoToolboxFormat(AVCodecContext *ctx, const enum AVPixelFormat *pixFmts) {
    for (const enum AVPixelFormat *p = pixFmts; *p != AV_PIX_FMT_NONE; ++p) {
        if (*p == AV_PIX_FMT_VIDEOTOOLBOX) return AV_PIX_FMT_VIDEOTOOLBOX;
    }
    return avcodec_default_get_format(ctx, pixFmts);
}

static bool codecPrefersVideoToolbox(const AVCodec *codec, const AVCodecParameters *par) {
    if (!codec || !par) return false;
    if (par->codec_id == AV_CODEC_ID_AV1) {
        if (@available(macOS 14.0, iOS 17.0, *)) {
            if (!VTIsHardwareDecodeSupported(kCMVideoCodecType_AV1)) return false;
        } else {
            return false;
        }
    } else if (par->codec_id == AV_CODEC_ID_VP9) {
        if (!VTIsHardwareDecodeSupported(kCMVideoCodecType_VP9)) return false;
    }
    // VideoToolbox does not support 10-bit H.264 (Hi10P anime), 4:2:2/4:4:4 H.264, or >10-bit HEVC.
    if (par->bits_per_raw_sample > 10) return false;
    if (par->codec_id == AV_CODEC_ID_H264) {
        if (par->bits_per_raw_sample > 8) return false;
        const int prof = par->profile;
        if (prof == AV_PROFILE_H264_HIGH_10 || prof == AV_PROFILE_H264_HIGH_10_INTRA ||
            prof == AV_PROFILE_H264_HIGH_422 || prof == AV_PROFILE_H264_HIGH_422_INTRA ||
            prof == AV_PROFILE_H264_HIGH_444 || prof == AV_PROFILE_H264_HIGH_444_PREDICTIVE ||
            prof == AV_PROFILE_H264_HIGH_444_INTRA) {
            return false;
        }
    }
    const AVPixFmtDescriptor *desc = av_pix_fmt_desc_get((AVPixelFormat)par->format);
    if (desc && desc->nb_components > 0) {
        const int depth = desc->comp[0].depth;
        if (par->codec_id == AV_CODEC_ID_H264 && depth > 8) return false;
        if (depth > 10) return false;
    }
    for (int i = 0;; ++i) {
        const AVCodecHWConfig *cfg = avcodec_get_hw_config(codec, i);
        if (!cfg) break;
        if ((cfg->methods & AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX) &&
            cfg->device_type == AV_HWDEVICE_TYPE_VIDEOTOOLBOX) {
            return true;
        }
    }
    return false;
}

static int supportedSWBits(AVPixelFormat fmt, bool isHDR, bool &isFullRange) {
    isFullRange = false;
    switch (fmt) {
        case AV_PIX_FMT_YUV420P:
        case AV_PIX_FMT_YUV422P:
        case AV_PIX_FMT_YUV444P:
            return isHDR ? 0 : 8;
        case AV_PIX_FMT_YUVJ420P:
        case AV_PIX_FMT_YUVJ422P:
        case AV_PIX_FMT_YUVJ444P:
            isFullRange = true;
            return isHDR ? 0 : 8;
        case AV_PIX_FMT_YUV420P10LE:
        case AV_PIX_FMT_YUV422P10LE:
        case AV_PIX_FMT_YUV444P10LE:
            return 10;
        case AV_PIX_FMT_YUV420P12LE:
        case AV_PIX_FMT_YUV444P12LE:
            return isHDR ? 12 : 0;
        default:
            return 0;
    }
}

static bool cvPixelFormatInfo(OSType fmt, bool isHDR, int &bits, int &rightShift, int &log2CW, int &log2CH, bool &isFullRange) {
    isFullRange = false;
    switch (fmt) {
        case kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange:
            if (isHDR) return false;
            bits = 8; rightShift = 0; log2CW = 1; log2CH = 1;
            return true;
        case kCVPixelFormatType_420YpCbCr8BiPlanarFullRange:
            if (isHDR) return false;
            bits = 8; rightShift = 0; log2CW = 1; log2CH = 1; isFullRange = true;
            return true;
        case kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange:
            bits = 10; rightShift = 6; log2CW = 1; log2CH = 1;
            return true;
        case kCVPixelFormatType_420YpCbCr10BiPlanarFullRange:
            bits = 10; rightShift = 6; log2CW = 1; log2CH = 1; isFullRange = true;
            return true;
        case kCVPixelFormatType_422YpCbCr10BiPlanarVideoRange:
            bits = 10; rightShift = 6; log2CW = 1; log2CH = 0;
            return true;
        case kCVPixelFormatType_422YpCbCr10BiPlanarFullRange:
            bits = 10; rightShift = 6; log2CW = 1; log2CH = 0; isFullRange = true;
            return true;
        case kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange:
            bits = 10; rightShift = 6; log2CW = 0; log2CH = 0;
            return true;
        case kCVPixelFormatType_444YpCbCr10BiPlanarFullRange:
            bits = 10; rightShift = 6; log2CW = 0; log2CH = 0; isFullRange = true;
            return true;
        default:
            return false;
    }
}

// MARK: - OpenedFilm Worker (Exclusive Per-Thread Demuxer + HW/SW Decoder)

struct OpenedFilm {
    std::unique_ptr<RemoteIO> remoteIO;
    std::unique_ptr<AVIOContext, AVFree> customIO;
    std::unique_ptr<AVFormatContext, AVFree> fmt;
    std::unique_ptr<AVBufferRef, AVFree> hwDev;
    std::unique_ptr<AVCodecContext, AVFree> dec;
    std::unique_ptr<AVPacket, AVFree> pkt;
    AVStream *video = nullptr;
    const AVCodec *codec = nullptr;
    int videoIndex = -1;
    AbortToken *abort = nullptr;
    std::string label;
    bool isRemote = false;
    bool isHDR = false;
    bool isDolbyProfile5 = false;
    bool usingHW = false;
    bool decodedAnyFrame = false;
    int swThreads = 1;
    int colorSpace = AVCOL_SPC_UNSPECIFIED;
    double start = 0.0;
    double length = 0.0;
    int64_t fileSize = 0;
    double lastDecodedTime = -1e9;
    std::optional<Box> box;

    SampleGrid gridEdge, gridY, gridUV;
    int cachedYW = 0, cachedYH = 0, cachedCW = 0, cachedCH = 0;
    bool gridsDirty = true;

    void setBox(const Box &b) {
        box = b;
        gridsDirty = true;
    }

    void setFetchWindow(int64_t bytes) {
        if (remoteIO) remoteIO->setFetchWindow(bytes);
    }

    void tuneFetchWindow(bool isAroundMode) {
        if (!remoteIO || fileSize <= 0 || length <= 0.0) return;
        const double bytesPerSec = (double)fileSize / length;
        // A TS has no index: every place in it is searched for, and small pieces only make that take more requests.
        const bool searches = fmt && fmt->iformat && std::strcmp(fmt->iformat->name, "mpegts") == 0;
        if (isAroundMode) {
            // About 0.65 s of the ordinary copy at first (320 KB to 1.5 MB). What reaches further is loaded in doubling steps.
            if (searches) remoteIO->setFetchWindow(std::clamp<int64_t>((int64_t)(bytesPerSec * 2.5), 1024 * 1024, 4 * 1024 * 1024));
            else remoteIO->setFetchWindow(std::clamp<int64_t>((int64_t)(bytesPerSec * 0.65), 320 * 1024, 1536 * 1024));
        } else {
            // About one keyframe with its cluster's header at first (256 to 960 KB), and more for the very large ones.
            if (searches) remoteIO->setFetchWindow(std::clamp<int64_t>((int64_t)(bytesPerSec * 0.35), 512 * 1024, 2 * 1024 * 1024));
            else remoteIO->setFetchWindow(std::clamp<int64_t>((int64_t)(bytesPerSec * 0.14), 256 * 1024, 960 * 1024));
        }
    }

    bool openDecoder(bool tryHW, std::string &problem) {
        dec.reset();
        hwDev.reset();
        usingHW = false;

        AVCodecContext *rawDec = avcodec_alloc_context3(codec);
        if (!rawDec || avcodec_parameters_to_context(rawDec, video->codecpar) < 0) {
            avcodec_free_context(&rawDec);
            problem = "Couldn’t prepare the video decoder.";
            return false;
        }

        if (tryHW && codecPrefersVideoToolbox(codec, video->codecpar)) {
            AVBufferRef *dev = nullptr;
            if (av_hwdevice_ctx_create(&dev, AV_HWDEVICE_TYPE_VIDEOTOOLBOX, nullptr, nullptr, 0) == 0 && dev) {
                hwDev.reset(dev);
                rawDec->hw_device_ctx = av_buffer_ref(dev);
                rawDec->get_format = pickVideoToolboxFormat;
                rawDec->thread_count = 1;
                usingHW = true;
            }
        }
        if (!usingHW) {
            rawDec->thread_type = FF_THREAD_SLICE;
            rawDec->thread_count = swThreads;
        }

        AVDictionary *codecOpts = nullptr;
        if (!usingHW && video->codecpar->codec_id == AV_CODEC_ID_AV1) {
            av_dict_set(&codecOpts, "max_frame_delay", "1", 0);
        }
        int openRet = 0;
        {
            std::lock_guard<std::mutex> lock(gCodecOpenMu);
            openRet = avcodec_open2(rawDec, codec, &codecOpts);
        }
        av_dict_free(&codecOpts);
        if (openRet < 0) {
            avcodec_free_context(&rawDec);
            if (usingHW) return openDecoder(false, problem);
            problem = "Couldn’t open the video decoder.";
            return false;
        }
        dec.reset(rawDec);
        return true;
    }

    bool open(const FilmSpec &spec, const RemoteMeta &remoteMeta, PPHDRRangeSession *rangeSession,
              double minDuration, int swThreadCount, AbortToken *abortTok,
              std::atomic<bool> *rateLimited, uint32_t workerSeed, bool isPrimary, std::string &problem) {
        abort = abortTok;
        label = spec.label;
        isRemote = !spec.isFileURL;
        swThreads = std::max(1, swThreadCount);

        AVFormatContext *rawFmt = avformat_alloc_context();
        if (!rawFmt) { problem = "Not enough memory to open the film."; return false; }
        rawFmt->interrupt_callback.callback = interruptCheck;
        rawFmt->interrupt_callback.opaque = abortTok;
        // 4 MB probesize handles heavy 4K remux first clusters (FFmpeg stops early once video params are found).
        rawFmt->probesize = 4 << 20;
        rawFmt->max_analyze_duration = 1000000;
        rawFmt->fps_probe_size = 0;

        int ret = 0;
        if (isRemote && remoteMeta.supported && rangeSession != nil) {
            auto rio = std::make_unique<RemoteIO>();
            rio->rangeSession = rangeSession;
            rio->originSpec = spec;
            rio->urlStr = remoteMeta.finalURL;
            rio->urlHost = remoteMeta.finalHost;
            rio->fileSize = remoteMeta.size;
            rio->abort = abortTok;
            rio->rateLimited = rateLimited;
            rio->jitterSeed = workerSeed * 2654435761u + 17u;
            rio->kept = remoteMeta.kept;
            rio->keeps = isPrimary;
            // Going through a table in the middle or at the end of the file, not through pictures.
            rio->setFetchWindow(isPrimary ? 2 * 1024 * 1024 : 512 * 1024);

            constexpr int kBufSize = 256 * 1024;
            uint8_t *avioBuf = (uint8_t *)av_malloc(kBufSize);
            AVIOContext *avio = avio_alloc_context(avioBuf, kBufSize, 0, rio.get(),
                                                   &RemoteIO::readPacket, nullptr, &RemoteIO::seekPos);
            if (!avio) {
                av_free(avioBuf);
                avformat_free_context(rawFmt);
                problem = "Not enough memory to open the network stream.";
                return false;
            }
            avio->seekable = AVIO_SEEKABLE_NORMAL;
            rawFmt->pb = avio;
            rawFmt->flags |= AVFMT_FLAG_CUSTOM_IO;
            remoteIO = std::move(rio);
            customIO.reset(avio);
            fileSize = remoteMeta.size;
            ret = avformat_open_input(&rawFmt, remoteMeta.finalURL.c_str(), nullptr, nullptr);
        } else {
            AVDictionary *opts = nullptr;
            if (isRemote) {
                av_dict_set(&opts, "multiple_requests", "1", 0);
                av_dict_set(&opts, "tcp_nodelay", "1", 0);
                av_dict_set(&opts, "short_seek_size", "262144", 0);
                av_dict_set(&opts, "reconnect", "1", 0);
                av_dict_set(&opts, "reconnect_streamed", "1", 0);
                av_dict_set(&opts, "reconnect_on_network_error", "1", 0);
                av_dict_set(&opts, "reconnect_on_http_error", "429,500,502,503,504", 0);
                av_dict_set(&opts, "reconnect_delay_max", "5", 0);
                av_dict_set(&opts, "rw_timeout", "15000000", 0);
                av_dict_set(&opts, "seekable", "1", 0);
                av_dict_set(&opts, "tls_verify", spec.trustsServer ? "0" : "1", 0);
                if (!spec.caFile.empty()) av_dict_set(&opts, "ca_file", spec.caFile.c_str(), 0);
                if (!spec.userAgent.empty()) av_dict_set(&opts, "user_agent", spec.userAgent.c_str(), 0);
                if (!spec.headersRaw.empty()) av_dict_set(&opts, "headers", spec.headersRaw.c_str(), 0);
            }
            ret = avformat_open_input(&rawFmt, spec.path.c_str(), nullptr, &opts);
            av_dict_free(&opts);
        }

        if (ret < 0) {
            avformat_free_context(rawFmt);
            customIO.reset();
            remoteIO.reset();
            if (abortTok && abortTok->cancelled()) { problem = "Cancelled."; return false; }
            char errBuf[256] = {};
            av_strerror(ret, errBuf, sizeof(errBuf));
            problem = "A file couldn’t be read: " + std::string(errBuf);
            return false;
        }
        fmt.reset(rawFmt);

        // Pre-discard ONLY non-video streams and attached pictures before avformat_find_stream_info
        // so all candidate video tracks remain visible to av_find_best_stream while TrueHD/PGS are skipped.
        bool hasVideoStream = false;
        for (unsigned i = 0; i < fmt->nb_streams; ++i) {
            AVStream *st = fmt->streams[i];
            if (st->codecpar->codec_type == AVMEDIA_TYPE_VIDEO && !(st->disposition & AV_DISPOSITION_ATTACHED_PIC)) {
                hasVideoStream = true;
            }
        }
        if (hasVideoStream) {
            for (unsigned i = 0; i < fmt->nb_streams; ++i) {
                AVStream *st = fmt->streams[i];
                const bool isVid = st->codecpar->codec_type == AVMEDIA_TYPE_VIDEO && !(st->disposition & AV_DISPOSITION_ATTACHED_PIC);
                if (!isVid) st->discard = AVDISCARD_ALL;
            }
        }

        if (avformat_find_stream_info(fmt.get(), nullptr) < 0) {
            problem = label + " couldn’t be inspected.";
            return false;
        }

        videoIndex = av_find_best_stream(fmt.get(), AVMEDIA_TYPE_VIDEO, -1, -1, nullptr, 0);
        if (videoIndex < 0) {
            problem = label + " has no picture.";
            return false;
        }
        video = fmt->streams[videoIndex];
        for (unsigned i = 0; i < fmt->nb_streams; ++i) {
            if ((int)i != videoIndex) fmt->streams[i]->discard = AVDISCARD_ALL;
        }
        if (video->codecpar->width <= 0 || video->codecpar->height <= 0) {
            problem = label + " has no readable video dimensions.";
            return false;
        }

        codec = avcodec_find_decoder(video->codecpar->codec_id);
        if (!codec) {
            problem = label + " uses a video codec that isn’t supported.";
            return false;
        }
        if (!openDecoder(true, problem)) return false;
        pkt.reset(av_packet_alloc());

        const double tb = av_q2d(video->time_base);
        if (video->start_time != AV_NOPTS_VALUE) start = (double)video->start_time * tb;
        else if (fmt->start_time != AV_NOPTS_VALUE) start = (double)fmt->start_time / (double)AV_TIME_BASE;
        else start = 0.0;

        if (fmt->duration != AV_NOPTS_VALUE && fmt->duration > 0) length = (double)fmt->duration / (double)AV_TIME_BASE;
        else if (video->duration != AV_NOPTS_VALUE && video->duration > 0) length = (double)video->duration * tb;
        else length = 0.0;

        if (length < minDuration) {
            problem = label + " is too short, or cut off.";
            return false;
        }
        if (remoteIO) remoteIO->keeps = false;
        tuneFetchWindow(false);

        isHDR = (video->codecpar->color_trc == AVCOL_TRC_SMPTE2084);
        colorSpace = video->codecpar->color_space;

        if (const AVPacketSideData *sd = av_packet_side_data_get(
                video->codecpar->coded_side_data, video->codecpar->nb_coded_side_data, AV_PKT_DATA_DOVI_CONF)) {
            if (sd->size >= sizeof(AVDOVIDecoderConfigurationRecord)) {
                const auto *dovi = reinterpret_cast<const AVDOVIDecoderConfigurationRecord *>(sd->data);
                if (dovi->dv_profile == 5) isDolbyProfile5 = true;
            }
        }

        if (isPrimary && (video->codecpar->color_trc == AVCOL_TRC_UNSPECIFIED || colorSpace == AVCOL_SPC_UNSPECIFIED)) {
            if (FramePtr probe = key(std::min(length * 0.1, 5.0))) {
                if (probe->color_trc == AVCOL_TRC_SMPTE2084) isHDR = true;
                if (colorSpace == AVCOL_SPC_UNSPECIFIED && probe->colorspace != AVCOL_SPC_UNSPECIFIED) {
                    colorSpace = probe->colorspace;
                }
            }
        }
        return true;
    }

    double pictureTime() const {
        const AVRational rate = video->avg_frame_rate.num > 0 ? video->avg_frame_rate : video->r_frame_rate;
        return rate.num > 0 && rate.den > 0 ? av_q2d(av_inv_q(rate)) : 1.0 / 24.0;
    }

    /// Another decoder for the same film, that is given its pictures. It reads nothing by itself.
    std::unique_ptr<OpenedFilm> twin() const {
        auto other = std::make_unique<OpenedFilm>();
        other->abort = abort;
        other->video = video;
        other->codec = codec;
        other->videoIndex = videoIndex;
        other->isHDR = isHDR;
        other->colorSpace = colorSpace;
        other->swThreads = 1;
        other->pkt.reset(av_packet_alloc());
        std::string ignore;
        return other->pkt && other->openDecoder(true, ignore) ? std::move(other) : nullptr;
    }

    bool give(const Coded &one, const uint8_t *bytes, const std::string &strip, double from) {
        av_packet_unref(pkt.get());
        if (av_new_packet(pkt.get(), (int)(strip.size() + (size_t)one.size)) < 0) return false;
        std::memcpy(pkt->data, strip.data(), strip.size());
        std::memcpy(pkt->data + strip.size(), bytes + one.at, (size_t)one.size);
        pkt->pts = std::llround(one.time * 1e6);
        if (one.key) pkt->flags |= AV_PKT_FLAG_KEY;
        // Pictures on the way that nothing else is made from can be left out.
        dec->skip_frame = one.time < from ? AVDISCARD_NONREF : AVDISCARD_DEFAULT;
        return avcodec_send_packet(dec.get(), pkt.get()) >= 0;
    }

    /// Every picture from `from` on, out of coded ones that begin with a keyframe.
    void pictures(const std::vector<Coded> &coded, const uint8_t *bytes, const std::string &strip, double from, const std::function<void(double, const AVFrame *)> &visit) {
        avcodec_flush_buffers(dec.get());
        FramePtr frame(av_frame_alloc());
        for (size_t next = 0; next <= coded.size() && !(abort && abort->cancelled()); ++next) {
            if (next == coded.size()) avcodec_send_packet(dec.get(), nullptr);
            else if (!give(coded[next], bytes, strip, from)) return;
            while (avcodec_receive_frame(dec.get(), frame.get()) == 0) {
                const int64_t pts = frame->best_effort_timestamp != AV_NOPTS_VALUE ? frame->best_effort_timestamp : frame->pts;
                if ((double)pts / 1e6 >= from) visit((double)pts / 1e6, frame.get());
            }
        }
    }

    /// The picture shown at `until`, out of coded ones that begin with a keyframe and end with it.
    FramePtr picture(const std::vector<Coded> &coded, const uint8_t *bytes, const std::string &strip, double until, double close, double &time) {
        for (int turn = 0; turn < 2; ++turn) {
            avcodec_flush_buffers(dec.get());
            FramePtr frame(av_frame_alloc());
            size_t next = 0;
            bool failed = false;
            while (!(abort && abort->cancelled())) {
                const int got = avcodec_receive_frame(dec.get(), frame.get());
                if (got == 0) {
                    const int64_t pts = frame->best_effort_timestamp != AV_NOPTS_VALUE ? frame->best_effort_timestamp : frame->pts;
                    time = (double)pts / 1e6;
                    if (coded.size() > 1 && time < until - close) continue;
                    if (time > until + close) return nullptr;
                    if (usingHW && (AVPixelFormat)frame->format == AV_PIX_FMT_VIDEOTOOLBOX) {
                        CVPixelBufferRef pb = (CVPixelBufferRef)frame->data[3];
                        int b, sh, cw, ch; bool fr;
                        if (!pb || !cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, b, sh, cw, ch, fr)) { failed = true; break; }
                    }
                    decodedAnyFrame = true;
                    return frame;
                }
                if (got != AVERROR(EAGAIN)) { failed = got != AVERROR_EOF || !decodedAnyFrame; break; }
                if (next == coded.size()) { avcodec_send_packet(dec.get(), nullptr); ++next; continue; }
                if (next > coded.size()) break;
                if (!give(coded[next++], bytes, strip, until - close)) { failed = true; break; }
            }
            // What the hardware can't do, software can.
            std::string ignore;
            if (!failed || !usingHW || decodedAnyFrame || !openDecoder(false, ignore)) return nullptr;
        }
        return nullptr;
    }

    double frameTime(const AVFrame *f) const {
        const int64_t pts = (f->best_effort_timestamp != AV_NOPTS_VALUE) ? f->best_effort_timestamp : f->pts;
        if (pts == AV_NOPTS_VALUE) return -1.0;
        return (double)pts * av_q2d(video->time_base) - start;
    }

    double packetTime(const AVPacket *p) const {
        const int64_t pts = (p->pts != AV_NOPTS_VALUE) ? p->pts : p->dts;
        if (pts == AV_NOPTS_VALUE) return -1.0;
        return (double)pts * av_q2d(video->time_base) - start;
    }

    void seek(double at) {
        const double tb = av_q2d(video->time_base);
        const int64_t ts = std::max<int64_t>(0, (int64_t)std::llround((at + start) / tb));
        av_seek_frame(fmt.get(), videoIndex, ts, AVSEEK_FLAG_BACKWARD);
        avcodec_flush_buffers(dec.get());
        lastDecodedTime = -1e9;
    }

    // Decodes a single keyframe at or before `at`. Uses AVDISCARD_NONINTRA (so Open-GOP H.264/HEVC non-IDR
    // I-frames are never silently discarded), drains right after the key packet, caps read-ahead at 64 video packets,
    // and falls back from VideoToolbox to software transparently on unsupported formats or decode errors.
    FramePtr key(double at) {
        for (int hwAttempt = 0; hwAttempt < 2; ++hwAttempt) {
            if (abort && abort->cancelled()) return nullptr;
            seek(at);
            dec->skip_frame = AVDISCARD_NONINTRA;
            FramePtr frame(av_frame_alloc());
            bool eof = false;
            bool sentKey = false;
            bool drainedAfterKey = false;
            bool hwFailed = false;
            int videoPkts = 0;

            while (!(abort && abort->cancelled())) {
                int ret = avcodec_receive_frame(dec.get(), frame.get());
                if (ret == 0) {
                    // Verify VT pixel format is supported; if not, switch cleanly to SW decode.
                    if (usingHW && (AVPixelFormat)frame->format == AV_PIX_FMT_VIDEOTOOLBOX) {
                        CVPixelBufferRef pb = (CVPixelBufferRef)frame->data[3];
                        int b, sh, cw, ch; bool fr;
                        if (!pb || !cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, b, sh, cw, ch, fr)) {
                            hwFailed = true;
                            break;
                        }
                    }
                    decodedAnyFrame = true;
                    lastDecodedTime = frameTime(frame.get());
                    return frame;
                }
                if (ret == AVERROR_EOF) {
                    if (drainedAfterKey && !eof) {
                        avcodec_flush_buffers(dec.get());
                        dec->skip_frame = AVDISCARD_DEFAULT;
                        drainedAfterKey = false;
                        sentKey = false;
                        continue;
                    }
                    break;
                }
                if (ret != AVERROR(EAGAIN)) {
                    if (usingHW && !decodedAnyFrame) hwFailed = true;
                    break;
                }
                if (eof) break;

                if (sentKey && !drainedAfterKey) {
                    avcodec_send_packet(dec.get(), nullptr);
                    drainedAfterKey = true;
                    continue;
                }

                while (!(abort && abort->cancelled())) {
                    av_packet_unref(pkt.get());
                    int r = av_read_frame(fmt.get(), pkt.get());
                    if (r < 0) {
                        avcodec_send_packet(dec.get(), nullptr);
                        eof = true;
                        break;
                    }
                    if (pkt->stream_index != videoIndex) continue;
                    if (++videoPkts > 64) {
                        avcodec_send_packet(dec.get(), nullptr);
                        eof = true;
                        break;
                    }
                    const bool isKeyPkt = (pkt->flags & AV_PKT_FLAG_KEY) != 0;
                    int sret = avcodec_send_packet(dec.get(), pkt.get());
                    if (sret < 0 && usingHW && !decodedAnyFrame) {
                        hwFailed = true;
                        break;
                    }
                    if (isKeyPkt) sentKey = true;
                    break;
                }
                if (hwFailed) break;
            }

            if (hwFailed && hwAttempt == 0) {
                std::string ignore;
                if (openDecoder(false, ignore)) continue;
            }
            return nullptr;
        }
        return nullptr;
    }

    // Decodes frames in [first, last] using AVDISCARD_NONREF during pre-roll (switching at first - 0.75s for 16-B-frame safety)
    // and reports the timestamp of the very first decoded frame after seeking (`outFirstDecodedTime`).
    template <typename Fn>
    void around(double first, double last, double seekTarget, bool allowForwardReuse, double *outFirstDecodedTime, Fn &&fn) {
        if (outFirstDecodedTime) *outFirstDecodedTime = -1.0;
        if (abort && abort->cancelled()) return;
        const bool reuseForward = allowForwardReuse && lastDecodedTime >= 0.0 &&
                                  lastDecodedTime <= first && (first - lastDecodedTime) < 2.0 &&
                                  dec->skip_frame == AVDISCARD_DEFAULT;
        if (!reuseForward) seek(seekTarget);

        const double switchAt = first - 0.35;
        dec->skip_frame = (lastDecodedTime >= switchAt) ? AVDISCARD_DEFAULT : AVDISCARD_NONREF;

        FramePtr frame(av_frame_alloc());
        bool eof = false;
        bool recordedFirst = false;
        while (!(abort && abort->cancelled())) {
            int ret = avcodec_receive_frame(dec.get(), frame.get());
            if (ret == 0) {
                if (usingHW && (AVPixelFormat)frame->format == AV_PIX_FMT_VIDEOTOOLBOX) {
                    CVPixelBufferRef pb = (CVPixelBufferRef)frame->data[3];
                    int b, sh, cw, ch; bool fr;
                    if (!pb || !cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, b, sh, cw, ch, fr)) {
                        std::string ignore;
                        if (openDecoder(false, ignore)) {
                            seek(seekTarget);
                            dec->skip_frame = AVDISCARD_NONREF;
                            eof = false;
                            recordedFirst = false;
                            if (outFirstDecodedTime) *outFirstDecodedTime = -1.0;
                            continue;
                        }
                        return;
                    }
                }
                decodedAnyFrame = true;
                const double t = frameTime(frame.get());
                if (t < 0.0) continue;
                if (!recordedFirst) {
                    recordedFirst = true;
                    if (outFirstDecodedTime) *outFirstDecodedTime = t;
                }
                lastDecodedTime = t;
                if (t > last) return;
                if (t >= first) {
                    if (!fn(t, frame.get())) return;
                }
                continue;
            }
            if (ret == AVERROR_EOF) {
                lastDecodedTime = -1e9;
                return;
            }
            if (ret != AVERROR(EAGAIN)) {
                if (usingHW && !decodedAnyFrame) {
                    std::string ignore;
                    if (openDecoder(false, ignore)) {
                        seek(seekTarget);
                        dec->skip_frame = AVDISCARD_NONREF;
                        eof = false;
                        recordedFirst = false;
                        if (outFirstDecodedTime) *outFirstDecodedTime = -1.0;
                        continue;
                    }
                }
                return;
            }
            if (eof) {
                lastDecodedTime = -1e9;
                return;
            }

            while (!(abort && abort->cancelled())) {
                av_packet_unref(pkt.get());
                int r = av_read_frame(fmt.get(), pkt.get());
                if (r < 0) {
                    avcodec_send_packet(dec.get(), nullptr);
                    eof = true;
                    break;
                }
                if (pkt->stream_index != videoIndex) continue;
                const double pt = packetTime(pkt.get());
                if (dec->skip_frame == AVDISCARD_NONREF && (pt < 0.0 || pt >= switchAt)) {
                    dec->skip_frame = AVDISCARD_DEFAULT;
                }
                int sret = avcodec_send_packet(dec.get(), pkt.get());
                if (sret < 0 && usingHW && !decodedAnyFrame) {
                    std::string ignore;
                    if (openDecoder(false, ignore)) {
                        seek(seekTarget);
                        dec->skip_frame = AVDISCARD_NONREF;
                        eof = false;
                        recordedFirst = false;
                        if (outFirstDecodedTime) *outFirstDecodedTime = -1.0;
                        break;
                    }
                    return;
                }
                break;
            }
        }
    }

    void ensureGrids(int yW, int yH, int cW, int cH) {
        if (!gridsDirty && yW == cachedYW && yH == cachedYH && cW == cachedCW && cH == cachedCH) return;
        const Box *b = box.has_value() ? &(*box) : nullptr;
        gridEdge = SampleGrid::make(yW, yH, kEdgeW, kEdgeH, nullptr);
        gridY = SampleGrid::make(yW, yH, kW, kH, b);
        gridUV = SampleGrid::make(cW, cH, kW, kH, b);
        cachedYW = yW; cachedYH = yH; cachedCW = cW; cachedCH = cH;
        gridsDirty = false;
    }

    bool lumaInto(const AVFrame *f, bool wholeEdge, std::vector<float> &out, std::string &problem) {
        const auto pf = (AVPixelFormat)f->format;
        if (pf == AV_PIX_FMT_VIDEOTOOLBOX) {
            CVPixelBufferRef pb = (CVPixelBufferRef)f->data[3];
            if (!pb || CVPixelBufferGetPlaneCount(pb) < 2) { problem = "Hardware video frame was empty."; return false; }
            int bits = 0, shift = 0, l2w = 1, l2h = 1;
            bool fullRange = false;
            if (!cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, bits, shift, l2w, l2h, fullRange)) {
                problem = "This kind of hardware picture isn’t supported.";
                return false;
            }
            if (CVPixelBufferLockBaseAddress(pb, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess) {
                problem = "Couldn’t read hardware video frame.";
                return false;
            }
            const int yW = std::min(f->width, (int)CVPixelBufferGetWidthOfPlane(pb, 0));
            const int yH = std::min(f->height, (int)CVPixelBufferGetHeightOfPlane(pb, 0));
            const int cW = std::min(AV_CEIL_RSHIFT(f->width, l2w), (int)CVPixelBufferGetWidthOfPlane(pb, 1));
            const int cH = std::min(AV_CEIL_RSHIFT(f->height, l2h), (int)CVPixelBufferGetHeightOfPlane(pb, 1));
            ensureGrids(yW, yH, cW, cH);
            const uint8_t *yPtr = (const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(pb, 0);
            const int yStride = (int)CVPixelBufferGetBytesPerRowOfPlane(pb, 0);
            downsamplePlaneInto(yPtr, yStride, bits, shift, wholeEdge ? gridEdge : gridY, out);
            CVPixelBufferUnlockBaseAddress(pb, kCVPixelBufferLock_ReadOnly);
            if (fullRange || f->color_range == AVCOL_RANGE_JPEG) rescaleFullRangeLuma(out);
            return true;
        }
        bool fullRange = false;
        const int bits = supportedSWBits(pf, isHDR, fullRange);
        if (!bits) {
            const char *name = av_get_pix_fmt_name(pf);
            problem = std::string("This kind of picture (") + (name ? name : "unknown") + ") isn’t supported.";
            return false;
        }
        const AVPixFmtDescriptor *desc = av_pix_fmt_desc_get(pf);
        const int cW = desc ? AV_CEIL_RSHIFT(f->width, desc->log2_chroma_w) : (f->width / 2);
        const int cH = desc ? AV_CEIL_RSHIFT(f->height, desc->log2_chroma_h) : (f->height / 2);
        ensureGrids(f->width, f->height, cW, cH);
        downsamplePlaneInto(f->data[0], f->linesize[0], bits, 0, wholeEdge ? gridEdge : gridY, out);
        if (fullRange || f->color_range == AVCOL_RANGE_JPEG) rescaleFullRangeLuma(out);
        return true;
    }

    bool chroma128Into(const AVFrame *f, std::vector<float> &us, std::vector<float> &vs, std::string &problem) {
        const auto pf = (AVPixelFormat)f->format;
        if (pf == AV_PIX_FMT_VIDEOTOOLBOX) {
            CVPixelBufferRef pb = (CVPixelBufferRef)f->data[3];
            if (!pb || CVPixelBufferGetPlaneCount(pb) < 2) { problem = "Hardware video frame was empty."; return false; }
            int bits = 0, shift = 0, l2w = 1, l2h = 1;
            bool fullRange = false;
            if (!cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, bits, shift, l2w, l2h, fullRange)) {
                problem = "This kind of hardware picture isn’t supported.";
                return false;
            }
            if (CVPixelBufferLockBaseAddress(pb, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess) {
                problem = "Couldn’t read hardware video frame.";
                return false;
            }
            const int yW = std::min(f->width, (int)CVPixelBufferGetWidthOfPlane(pb, 0));
            const int yH = std::min(f->height, (int)CVPixelBufferGetHeightOfPlane(pb, 0));
            const int cW = std::min(AV_CEIL_RSHIFT(f->width, l2w), (int)CVPixelBufferGetWidthOfPlane(pb, 1));
            const int cH = std::min(AV_CEIL_RSHIFT(f->height, l2h), (int)CVPixelBufferGetHeightOfPlane(pb, 1));
            ensureGrids(yW, yH, cW, cH);
            const uint8_t *uvPtr = (const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(pb, 1);
            const int uvStride = (int)CVPixelBufferGetBytesPerRowOfPlane(pb, 1);
            downsampleBiPlanarUVInto(uvPtr, uvStride, bits, shift, gridUV, us, vs);
            CVPixelBufferUnlockBaseAddress(pb, kCVPixelBufferLock_ReadOnly);
            if (fullRange || f->color_range == AVCOL_RANGE_JPEG) {
                rescaleFullRangeChroma(us);
                rescaleFullRangeChroma(vs);
            }
            return true;
        }
        bool fullRange = false;
        const int bits = supportedSWBits(pf, isHDR, fullRange);
        if (!bits) {
            const char *name = av_get_pix_fmt_name(pf);
            problem = std::string("This kind of picture (") + (name ? name : "unknown") + ") isn’t supported.";
            return false;
        }
        const AVPixFmtDescriptor *desc = av_pix_fmt_desc_get(pf);
        const int cW = desc ? AV_CEIL_RSHIFT(f->width, desc->log2_chroma_w) : (f->width / 2);
        const int cH = desc ? AV_CEIL_RSHIFT(f->height, desc->log2_chroma_h) : (f->height / 2);
        ensureGrids(f->width, f->height, cW, cH);
        downsamplePlaneInto(f->data[1], f->linesize[1], bits, 0, gridUV, us);
        downsamplePlaneInto(f->data[2], f->linesize[2], bits, 0, gridUV, vs);
        if (fullRange || f->color_range == AVCOL_RANGE_JPEG) {
            rescaleFullRangeChroma(us);
            rescaleFullRangeChroma(vs);
        }
        return true;
    }

    // Single-lock fused Y+U+V extraction for VideoToolbox frames (halves IOSurface lock cycles on 4K HDR).
    bool planes128Into(const AVFrame *f, std::vector<float> &ys, std::vector<float> &us, std::vector<float> &vs, std::string &problem) {
        const auto pf = (AVPixelFormat)f->format;
        if (pf == AV_PIX_FMT_VIDEOTOOLBOX) {
            CVPixelBufferRef pb = (CVPixelBufferRef)f->data[3];
            if (!pb || CVPixelBufferGetPlaneCount(pb) < 2) { problem = "Hardware video frame was empty."; return false; }
            int bits = 0, shift = 0, l2w = 1, l2h = 1;
            bool fullRange = false;
            if (!cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, bits, shift, l2w, l2h, fullRange)) {
                problem = "This kind of hardware picture isn’t supported.";
                return false;
            }
            if (CVPixelBufferLockBaseAddress(pb, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess) {
                problem = "Couldn’t read hardware video frame.";
                return false;
            }
            const int yW = std::min(f->width, (int)CVPixelBufferGetWidthOfPlane(pb, 0));
            const int yH = std::min(f->height, (int)CVPixelBufferGetHeightOfPlane(pb, 0));
            const int cW = std::min(AV_CEIL_RSHIFT(f->width, l2w), (int)CVPixelBufferGetWidthOfPlane(pb, 1));
            const int cH = std::min(AV_CEIL_RSHIFT(f->height, l2h), (int)CVPixelBufferGetHeightOfPlane(pb, 1));
            ensureGrids(yW, yH, cW, cH);
            const uint8_t *yPtr = (const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(pb, 0);
            const int yStride = (int)CVPixelBufferGetBytesPerRowOfPlane(pb, 0);
            const uint8_t *uvPtr = (const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(pb, 1);
            const int uvStride = (int)CVPixelBufferGetBytesPerRowOfPlane(pb, 1);
            downsamplePlaneInto(yPtr, yStride, bits, shift, gridY, ys);
            downsampleBiPlanarUVInto(uvPtr, uvStride, bits, shift, gridUV, us, vs);
            CVPixelBufferUnlockBaseAddress(pb, kCVPixelBufferLock_ReadOnly);
            if (fullRange || f->color_range == AVCOL_RANGE_JPEG) {
                rescaleFullRangeLuma(ys);
                rescaleFullRangeChroma(us);
                rescaleFullRangeChroma(vs);
            }
            return true;
        }
        return lumaInto(f, false, ys, problem) && chroma128Into(f, us, vs, problem);
    }
};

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

// MARK: - The fast way: only the pictures that are kept, many at once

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

// MARK: - Objective-C Interface Implementation

@implementation PPHDRFrameSource
- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *, NSString *> *)headers trustsServer:(BOOL)trusts {
    if ((self = [super init])) {
        _url = url;
        _headers = [headers copy] ?: @{};
        _trustsServer = trusts;
    }
    return self;
}
@end

@implementation PPHDRFrameSummary
@end

@implementation PPHDRFrames {
    std::atomic<bool> _cancelled;
    std::mutex _abortMu;
    AbortToken *_activeAbort;
}

- (instancetype)init {
    if ((self = [super init])) {
        _minimumDuration = 60.0;
        _maximumPairs = kMost;
        _minimumPairs = 20;
        _timeLimit = 26.0;
        _notes = @"";
        _cancelled.store(false);
        _activeAbort = nullptr;
    }
    return self;
}

- (void)cancel {
    _cancelled.store(true, std::memory_order_relaxed);
    std::lock_guard<std::mutex> lock(_abortMu);
    if (_activeAbort) _activeAbort->notify();
}

+ (NSString *)sanitizeName:(NSString *)name {
    const std::string slug = sanitizeName(name.UTF8String ?: "");
    return [NSString stringWithUTF8String:slug.c_str()] ?: @"film";
}

+ (nullable PPHDRFrameSummary *)inspectFile:(NSURL *)file {
    NSData *data = [NSData dataWithContentsOfURL:file options:NSDataReadingMappedIfSafe error:nil];
    if (!data || data.length < 22) return nil;
    std::vector<uint8_t> bytes((const uint8_t *)data.bytes, (const uint8_t *)data.bytes + data.length);
    const Summary s = readNPZSummary(bytes, zlibInflateRaw);
    if (!s.valid) return nil;
    PPHDRFrameSummary *out = [PPHDRFrameSummary new];
    out.film = [NSString stringWithUTF8String:s.film.c_str()] ?: file.URLByDeletingPathExtension.lastPathComponent;
    out.pairs = s.pairs;
    out.meanLike = s.meanLike;
    out.drawn = s.drawn;
    out.bytes = (int64_t)data.length;
    return out;
}

- (nullable PPHDRFrameSummary *)collectOrdinary:(PPHDRFrameSource *)ordinary
                                            hdr:(PPHDRFrameSource *)hdr
                                           name:(NSString *)name
                                      outputDir:(NSURL *)outputDir
                                          drawn:(BOOL)drawn
                                       progress:(void (^ _Nullable)(PPHDRFrameStage stage, double fraction, NSInteger pairs))progress
                                          error:(NSError * _Nullable * _Nullable)error {
    static std::once_flag netInitOnce;
    std::call_once(netInitOnce, [] { avformat_network_init(); });

    // Not set back to false: Stop can come before this begins.
    AbortToken abortTok;
    abortTok.userCancel = &_cancelled;
    {
        std::lock_guard<std::mutex> lock(_abortMu);
        _activeAbort = &abortTok;
    }
    struct AbortClearGuard {
        std::mutex &mu;
        AbortToken *&ptr;
        ~AbortClearGuard() { std::lock_guard<std::mutex> l(mu); ptr = nullptr; }
    } abortGuard{_abortMu, _activeAbort};

    ProgressGate gate(progress);
    RemoteMeta metaA, metaB;
    bool swapped = false;       // the HDR copy was given first
    auto nameOf = [&](Copy copy) -> NSString * { return copy == Copy::Pair ? @"pair" : (copy == Copy::HDR) != swapped ? @"hdr" : @"ordinary"; };
    auto fail = [&](NSInteger code, const std::string &msg, NSString * _Nullable failedSide = nil) -> PPHDRFrameSummary * {
        // Whatever it looked like, without its bytes no film can be read.
        const bool goneA = metaA.kept && metaA.kept->gone(), goneB = metaB.kept && metaB.kept->gone();
        if (error) *error = code != 2 && code != 9 && (goneA || goneB) ? makeError(4, kServerStopped, goneA && goneB ? @"both" : nameOf(goneA ? Copy::Ordinary : Copy::HDR))
                                                                      : makeError(code, msg, failedSide);
        return nil;
    };

    FilmSpec specA = FilmSpec::from(ordinary);
    FilmSpec specB = FilmSpec::from(hdr);
    NSMutableSet<NSString *> *trusted = [NSMutableSet set];
    if (specA.trustsServer && !specA.host.empty()) [trusted addObject:[NSString stringWithUTF8String:specA.host.c_str()]];
    if (specB.trustsServer && !specB.host.empty()) [trusted addObject:[NSString stringWithUTF8String:specB.host.c_str()]];

    PPHDRRangeSession *rangeSession = (!specA.isFileURL || !specB.isFileURL)
        ? [[PPHDRRangeSession alloc] initWithTrustedHosts:trusted]
        : nil;
    struct SessionGuard {
        PPHDRRangeSession *s;
        ~SessionGuard() { if (s) [s invalidate]; }
    } sessionGuard{rangeSession};

    std::atomic<bool> rateLimited{false};

    // MARK: Stage 0 — Parallel Remote Probe + Parallel Open A & B
    gate.emit(PPHDRFrameStageOpening, 0.0, 0, true);
    auto a = std::make_unique<OpenedFilm>();
    auto b = std::make_unique<OpenedFilm>();
    std::string probA, probB;
    bool okA = false, okB = false;

    runParallel(2, [&](size_t idx) {
        if (idx == 0) {
            metaA = probeRemote(specA, rangeSession, &abortTok);
            okA = a->open(specA, metaA, rangeSession, _minimumDuration, 2, &abortTok, &rateLimited, 1, true, probA);
        } else {
            metaB = probeRemote(specB, rangeSession, &abortTok);
            okB = b->open(specB, metaB, rangeSession, _minimumDuration, 2, &abortTok, &rateLimited, 2, true, probB);
        }
    });

    if (abortTok.userCancelled()) return fail(2, "Cancelled.");
    if (!okA && !okB) return fail(1, probA, @"both");
    if (!okA) return fail(1, probA, @"ordinary");
    if (!okB) return fail(1, probB, @"hdr");
    gate.emit(PPHDRFrameStageOpening, 0.6, 0, true);

    if (a->isDolbyProfile5 && b->isDolbyProfile5) {
        return fail(3, "One copy has to be ordinary and the other in HDR10. Dolby Vision without HDR10 (profile 5) can’t be read.", @"both");
    }
    if (a->isDolbyProfile5) {
        return fail(3, "The ordinary copy is Dolby Vision without HDR10 (profile 5) and can’t be read.", @"ordinary");
    }
    if (b->isDolbyProfile5) {
        return fail(3, "The HDR copy is Dolby Vision without HDR10 (profile 5) and can’t be read.", @"hdr");
    }
    if (a->isHDR && !b->isHDR) {
        std::swap(a, b);
        std::swap(specA, specB);
        std::swap(metaA, metaB);
        swapped = true;
    }
    if (a->isHDR && b->isHDR) {
        return fail(3, "Both copies are HDR. One copy has to be ordinary SDR and the other in HDR10.", @"ordinary");
    }
    if (!a->isHDR && !b->isHDR) {
        return fail(3, "Neither copy is HDR10. One copy has to be ordinary SDR and the other in HDR10.", @"hdr");
    }
    if (b->colorSpace != AVCOL_SPC_BT2020_NCL && b->colorSpace != AVCOL_SPC_UNSPECIFIED && b->colorSpace != AVCOL_SPC_RGB) {
        return fail(3, "This kind of HDR isn’t supported.", nameOf(Copy::HDR));
    }

    // MARK: The fast way, and the careful one where that can't tell
    std::vector<MatchedPair> collected;
    PairLoader::Limits limits;
    limits.most = (int)std::max<NSInteger>(1, _maximumPairs);
    limits.least = (int)std::max<NSInteger>(1, _minimumPairs);
    limits.seconds = std::max(1.0, _timeLimit - gate.seconds());
    std::string problem;
    Copy about = Copy::Pair;
    PairLoader::End end;
    {
        PairLoader loader(*a, *b, specA, specB, metaA, metaB, rangeSession, abortTok, gate, limits);
        end = loader.run(collected);
        problem = loader.problem;
        about = loader.about();
        _notes = [NSString stringWithUTF8String:(loader.notes + (problem.empty() ? "" : "; " + problem)).c_str()];
    }
    if (end == PairLoader::End::Cancelled) return fail(2, "Cancelled.");
    if (end == PairLoader::End::Failed) return fail(4, problem, nameOf(about));
    if (end == PairLoader::End::NotThisWay) {
        NSInteger code = 8;
        auto found = searchForPairs(std::move(a), std::move(b), specA, specB, metaA, metaB, rangeSession, abortTok, rateLimited,
                                    gate, _minimumDuration, _minimumPairs, _maximumPairs, code, problem, about);
        if (!found) return fail(code, problem, nameOf(about));
        collected = std::move(*found);
    }

    gate.emit(PPHDRFrameStageMatching, 1.0, (NSInteger)collected.size(), true);
    if ((NSInteger)collected.size() < _minimumPairs) {
        return fail(8, "Too few pictures could be lined up. Nothing was saved.", nameOf(Copy::Pair));
    }

    // MARK: Stage 4 — Save Compressed .npz Atomically
    gate.emit(PPHDRFrameStageSaving, 0.2, (NSInteger)collected.size(), true);
    NSError *dirErr = nil;
    if (![NSFileManager.defaultManager createDirectoryAtURL:outputDir withIntermediateDirectories:YES attributes:nil error:&dirErr]) {
        return fail(9, dirErr.localizedDescription.UTF8String ?: "Couldn’t make the folder for the frames.");
    }

    Dataset ds;
    ds.film = sanitizeName(name.UTF8String ?: "");
    ds.drawn = (bool)drawn;
    ds.sdr.reserve(collected.size());
    ds.hdr.reserve(collected.size());
    ds.t.reserve(collected.size());
    ds.at.reserve(collected.size());
    ds.like.reserve(collected.size());
    double sumLike = 0.0;
    for (auto &p : collected) {
        ds.sdr.push_back(std::move(p.sdr));
        ds.hdr.push_back(std::move(p.hdr));
        ds.t.push_back(p.t);
        ds.at.push_back(p.at);
        ds.like.push_back(p.like);
        sumLike += p.like;
    }
    collected.clear();

    const std::vector<uint8_t> npz = encodeNPZ(ds, zlibDeflateRaw);
    NSString *slug = [NSString stringWithUTF8String:ds.film.c_str()] ?: @"film";
    NSURL *finalURL = [outputDir URLByAppendingPathComponent:[slug stringByAppendingString:@".npz"]];
    NSURL *tmpURL = [outputDir URLByAppendingPathComponent:[slug stringByAppendingString:@".npz.tmp"]];

    std::ofstream out(tmpURL.fileSystemRepresentation, std::ios::binary | std::ios::trunc);
    if (!out.write(reinterpret_cast<const char *>(npz.data()), (std::streamsize)npz.size())) {
        out.close();
        [NSFileManager.defaultManager removeItemAtURL:tmpURL error:nil];
        return fail(9, "Couldn’t save the frames file.");
    }
    out.close();
    if (std::rename(tmpURL.fileSystemRepresentation, finalURL.fileSystemRepresentation) != 0) {
        [NSFileManager.defaultManager removeItemAtURL:tmpURL error:nil];
        return fail(9, "Couldn’t finish saving the frames file.");
    }
    gate.emit(PPHDRFrameStageSaving, 1.0, (NSInteger)ds.like.size(), true);

    PPHDRFrameSummary *summary = [PPHDRFrameSummary new];
    summary.film = slug;
    summary.pairs = (NSInteger)ds.like.size();
    summary.meanLike = (float)(sumLike / (double)ds.like.size());
    summary.drawn = drawn;
    summary.bytes = (int64_t)npz.size();
    return summary;
}

@end
