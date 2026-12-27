#import "HDRFrames.h"
#include "HDRFramesCore.h"

#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <VideoToolbox/VideoToolbox.h>

#include <atomic>
#include <chrono>
#include <cmath>
#include <condition_variable>
#include <fstream>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <thread>
#include <vector>
#include <time.h>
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

static NSError *makeError(NSInteger code, const std::string &message) {
    NSString *text = [NSString stringWithUTF8String:message.c_str()] ?: @"Something went wrong.";
    return [NSError errorWithDomain:PPHDRFramesErrorDomain code:code userInfo:@{NSLocalizedDescriptionKey: text}];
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
        cfg.HTTPMaximumConnectionsPerHost = 12;
        cfg.timeoutIntervalForRequest = 15.0;
        cfg.timeoutIntervalForResource = 45.0;
        cfg.HTTPShouldUsePipelining = YES;
        NSOperationQueue *q = [NSOperationQueue new];
        q.maxConcurrentOperationCount = 4;
        _session = [NSURLSession sessionWithConfiguration:cfg delegate:self delegateQueue:q];
    }
    return self;
}

- (PPHDRRangeTaskState *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes taskOut:(NSURLSessionDataTask * _Nullable * _Nullable)taskOut {
    NSURLSessionDataTask *task = [_session dataTaskWithRequest:request];
    PPHDRRangeTaskState *state = [[PPHDRRangeTaskState alloc] initWithMaxBytes:maxBytes];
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

struct RemoteMeta {
    bool supported = false;
    int64_t size = -1;
    std::string finalURL;
    std::string finalHost;
};

static RemoteMeta probeRemote(const FilmSpec &spec, PPHDRRangeSession *rangeSession, AbortToken *abort) {
    RemoteMeta meta;
    if (spec.isFileURL || !rangeSession) return meta;
    @autoreleasepool {
        NSURL *url = [NSURL URLWithString:[NSString stringWithUTF8String:spec.path.c_str()]];
        if (!url) return meta;
        NSMutableURLRequest *req = [NSMutableURLRequest requestWithURL:url];
        req.HTTPMethod = @"GET";
        [req setValue:@"bytes=0-0" forHTTPHeaderField:@"Range"];
        [req setValue:@"identity" forHTTPHeaderField:@"Accept-Encoding"];
        for (const auto &kv : spec.headers) {
            [req setValue:[NSString stringWithUTF8String:kv.second.c_str()]
       forHTTPHeaderField:[NSString stringWithUTF8String:kv.first.c_str()]];
        }
        NSURLSessionDataTask *task = nil;
        // Cap probe body at 4 KB so a 200 OK on a 50 GB file is cancelled before any body bytes are buffered.
        PPHDRRangeTaskState *state = [rangeSession startRequest:req maxBytes:4096 taskOut:&task];
        while (dispatch_semaphore_wait(state.done, dispatch_time(DISPATCH_TIME_NOW, 100 * NSEC_PER_MSEC)) != 0) {
            if (abort && abort->cancelled()) {
                [task cancel];
                return meta;
            }
        }
        if (!state.rejected && state.statusCode == 206 && state.totalSize > 0) {
            meta.supported = true;
            meta.size = state.totalSize;
            meta.finalURL = state.resolvedURL.UTF8String ?: spec.path;
            meta.finalHost = hostOfURL(meta.finalURL);
        }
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

    void setFetchWindow(int64_t bytes) {
        baseFetchSize = std::clamp<int64_t>(bytes, 256 * 1024, 4 * 1024 * 1024);
        curFetchSize = baseFetchSize;
    }

    bool fetchAt(int64_t start, int64_t minLen) {
        if (start >= fileSize) return false;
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
            if (abort && abort->cancelled()) return false;
            PPHDRRangeTaskState *state = nil;
            @autoreleasepool {
                NSURL *url = [NSURL URLWithString:[NSString stringWithUTF8String:urlStr.c_str()]];
                if (!url) return false;
                NSMutableURLRequest *req = [NSMutableURLRequest requestWithURL:url];
                req.HTTPMethod = @"GET";
                [req setValue:[NSString stringWithFormat:@"bytes=%lld-%lld", start, end] forHTTPHeaderField:@"Range"];
                [req setValue:@"identity" forHTTPHeaderField:@"Accept-Encoding"];
                const bool sameOrigin = (urlHost == originSpec.host);
                for (const auto &kv : originSpec.headers) {
                    // Never leak origin Authorization/Cookie headers onto cross-origin S3/R2/CDN presigned URLs.
                    if (!sameOrigin && isSensitiveHeader(kv.first)) continue;
                    [req setValue:[NSString stringWithUTF8String:kv.second.c_str()]
               forHTTPHeaderField:[NSString stringWithUTF8String:kv.first.c_str()]];
                }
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
                    return true;
                }
            }

            const NSInteger status = state.statusCode;
            // Handle expired presigned redirect URL or cross-origin token refresh once.
            if (!refreshedRedirect && (status == 400 || status == 401 || status == 403 || status == 410)) {
                refreshedRedirect = true;
                RemoteMeta fresh = probeRemote(originSpec, rangeSession, abort);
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
                                   status == 429 || status == 500 || status == 502 || status == 503 || status == 504;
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
        if (isAroundMode) {
            // Grab ~2.5s of SDR GOP per HTTP/2 request (1 MB..4 MB).
            remoteIO->setFetchWindow(std::clamp<int64_t>((int64_t)(bytesPerSec * 2.5), 1024 * 1024, 4 * 1024 * 1024));
        } else {
            // Grab ~0.35s (1 full Cluster + 4K IDR + interleaved audio) in a single HTTP/2 request (512 KB..2 MB).
            remoteIO->setFetchWindow(std::clamp<int64_t>((int64_t)(bytesPerSec * 0.35), 512 * 1024, 2 * 1024 * 1024));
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
            rio->setFetchWindow(512 * 1024);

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

        const double switchAt = first - 0.75;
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
        case Transport::RemoteHTTPS:  byTransport = 4; break;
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
                          double earlyCheckAfter, float &locBest, double &locAt,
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
            // If we already passed the narrow initial sub-window (e.g. +1.0s) with a clean match, stop!
            if (earlyCheckAfter > 0.0 && at > earlyCheckAfter && locBest >= 0.955f) return false;
            // Unimodal peak early-exit once we passed a strong match peak by >= 3 frames and similarity drops.
            if (locBest >= 0.97f && (at - locAt) >= 0.12 && like < locBest - 0.015f) return false;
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
            const double first = expected - 0.35;
            const double last = expected + 0.35;
            const bool canReuse = ord.lastDecodedTime >= 0.0 && ord.lastDecodedTime <= first && (first - ord.lastDecodedTime) < 2.0;
            if (canReuse) {
                scanWindow(first, last, first, true, 0.0, locBest, locAt, locY, locFrame, nullptr);
            } else {
                double firstDecoded = -1.0;
                scanWindow(first, last, expected + 0.05, false, 0.0, locBest, locAt, locY, locFrame, &firstDecoded);
                // Only fall back to scanning [first, firstDecoded) if the seek ACTUALLY landed after `first`!
                if (locBest < 0.96f && (firstDecoded < 0.0 || firstDecoded > first + 0.001)) {
                    const double earlierLast = (firstDecoded > first) ? (firstDecoded - 0.01) : last;
                    scanWindow(first, earlierLast, first, false, 0.0, locBest, locAt, locY, locFrame, nullptr);
                }
            }
        } else {
            // Single-pass [-1.0, +4.0] scan: stops right after +1.0 if matched, otherwise continues forward with 0 re-seeks!
            scanWindow(expected - 1.0, expected + 4.0, expected - 1.0, false, expected + 1.0,
                       locBest, locAt, locY, locFrame, nullptr);
            if (locBest < 0.955f) {
                scanWindow(expected - 4.0, expected - 1.0, expected - 4.0, false, 0.0,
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
    auto fail = [&](NSInteger code, const std::string &msg) -> PPHDRFrameSummary * {
        if (error) *error = makeError(code, msg);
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
    RemoteMeta metaA, metaB;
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
    if (!okA) return fail(1, probA);
    if (!okB) return fail(1, probB);
    gate.emit(PPHDRFrameStageOpening, 0.6, 0, true);

    if (a->isDolbyProfile5 || b->isDolbyProfile5) {
        return fail(3, "One copy has to be ordinary and the other in HDR10. Dolby Vision without HDR10 (profile 5) can’t be read.");
    }
    if (a->isHDR && !b->isHDR) {
        std::swap(a, b);
        std::swap(specA, specB);
        std::swap(metaA, metaB);
    }
    if (a->isHDR || !b->isHDR) {
        return fail(3, "One copy has to be ordinary and the other in HDR10. Dolby Vision without HDR10 (profile 5) can’t be read.");
    }
    if (b->colorSpace != AVCOL_SPC_BT2020_NCL && b->colorSpace != AVCOL_SPC_UNSPECIFIED && b->colorSpace != AVCOL_SPC_RGB) {
        return fail(3, "This kind of HDR isn’t supported.");
    }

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
            if (f->open(spec, meta, rangeSession, _minimumDuration, isOrdSide ? swOrdThreads : swHDRThreads,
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

    // MARK: Stage 1 — Parallel Black-Bar Detection + Free Tier-0 Probe Signatures (24 A + 24 B concurrently)
    gate.emit(PPHDRFrameStageMeasuring, 0.0, 0, true);
    constexpr int kProbes = 24;
    std::vector<std::vector<float>> looksA(kProbes), looksB(kProbes);
    std::vector<double> probeTimesA(kProbes, -1.0), probeTimesB(kProbes, -1.0);
    std::atomic<int> measureDone{0};
    std::string measureProblem;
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
                    if (measureProblem.empty()) measureProblem = p;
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
    if (!measureProblem.empty()) return fail(4, measureProblem);

    std::vector<std::vector<float>> validLooksA, validLooksB;
    for (const auto &v : looksA) if (!v.empty()) validLooksA.push_back(v);
    for (const auto &v : looksB) if (!v.empty()) validLooksB.push_back(v);

    Box boxA, boxB;
    std::string problem;
    if (!detectEdges(validLooksA, false, boxA, problem)) return fail(4, problem);
    if (!detectEdges(validLooksB, true, boxB, problem)) return fail(4, problem);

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
    const int targetMost = (int)std::max<NSInteger>(1, _maximumPairs);
    const int desiredB = (targetMost >= 200) ? std::max(353, (int)std::ceil(targetMost * 1.5)) : std::max(30, (int)std::ceil(targetMost * 1.5));
    const int countB = std::clamp<int>(desiredB, 30, 600);
    const double stepB = std::max(0.5, lenB / (double)countB);
    std::vector<double> targetsB;
    for (double t = stepB * 0.5; t < lenB - 0.5; t += stepB) targetsB.push_back(t);

    // Coprime prime count on A (197 remote / 223 local vs 353 on B) avoids grid resonance and finishes while B is still scanning.
    const int maxA = (specA.transport == Transport::LocalFile || specA.transport == Transport::LANHTTP) ? 223 : 197;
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
                                if (indexProblem.empty()) indexProblem = p;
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
                                if (indexProblem.empty()) indexProblem = p;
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
    if (!indexProblem.empty()) return fail(5, indexProblem);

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

    if ((int)hdrCache.size() < std::min<int>(20, (int)_minimumPairs)) {
        return fail(5, "Too little can be seen in the HDR copy.");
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
        if ((int)ta.size() < std::min<int>(20, (int)_minimumPairs)) {
            return fail(5, "Too little can be seen in the ordinary copy.");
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
        const size_t numChunks = std::min(positions.size(), std::max<size_t>(1, nWOrd * 3));
        std::atomic<size_t> nextChunk{0};
        const double denom = (double)std::max<size_t>(1, stopAtTarget ? pickIdxs.size() : std::min(pickIdxs.size(), (size_t)targetMost));

        runParallel(nWOrd, [&](size_t wIdx) {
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

    gate.emit(PPHDRFrameStageMatching, 1.0, (NSInteger)collected.size(), true);
    if ((NSInteger)collected.size() < _minimumPairs) {
        return fail(8, "Too few pictures could be lined up. Nothing was saved.");
    }

    // MARK: Stage 4 — Save Compressed .npz Atomically
    gate.emit(PPHDRFrameStageSaving, 0.2, (NSInteger)collected.size(), true);
    NSError *dirErr = nil;
    if (![NSFileManager.defaultManager createDirectoryAtURL:outputDir withIntermediateDirectories:YES attributes:nil error:&dirErr]) {
        if (error) *error = dirErr;
        return nil;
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
