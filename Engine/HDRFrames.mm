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

#include "HDRFramesPairs.h"
#include "HDRFramesPictures.h"


namespace {

struct AbortClearGuard {
    std::mutex &mu;
    AbortToken *&ptr;
    ~AbortClearGuard() { std::lock_guard<std::mutex> l(mu); ptr = nullptr; }
};

struct SessionGuard {
    PPHDRRangeSession *s;
    ~SessionGuard() { if (s) [s invalidate]; }
};

/// An unfinished file doesn't stay.
struct UnfinishedFile {
    NSURL *url;
    ~UnfinishedFile() { if (url) [NSFileManager.defaultManager removeItemAtURL:url error:nil]; }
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
        _maximumPictures = 24;
        _minimumPictures = 12;
        _minimumWidth = 1400;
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

+ (NSString *)picturesFileName:(NSString *)name {
    const std::string slug = sanitizeName(name.UTF8String ?: "", 200);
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
    AbortClearGuard abortGuard{_abortMu, _activeAbort};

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
    SessionGuard sessionGuard{rangeSession};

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

- (nullable PPHDRFrameSummary *)collectPictures:(PPHDRFrameSource *)source
                                           name:(NSString *)name
                                      outputDir:(NSURL *)outputDir
                                       progress:(void (^ _Nullable)(PPHDRFrameStage stage, double fraction, NSInteger pictures))progress
                                          error:(NSError * _Nullable * _Nullable)error {
    static std::once_flag netInitOnce;
    std::call_once(netInitOnce, [] { avformat_network_init(); });

    AbortToken abortTok;
    abortTok.userCancel = &_cancelled;
    {
        std::lock_guard<std::mutex> lock(_abortMu);
        _activeAbort = &abortTok;
    }
    AbortClearGuard abortGuard{_abortMu, _activeAbort};

    ProgressGate gate(progress);
    RemoteMeta meta;
    auto fail = [&](NSInteger code, const std::string &msg) -> PPHDRFrameSummary * {
        const bool gone = code != 2 && code != 9 && meta.kept && meta.kept->gone();
        if (error) *error = gone ? makeError(4, kServerStopped, @"ordinary") : makeError(code, msg, @"ordinary");
        return nil;
    };

    const FilmSpec spec = FilmSpec::from(source);
    NSSet<NSString *> *trusted = spec.trustsServer && !spec.host.empty() ? [NSSet setWithObject:[NSString stringWithUTF8String:spec.host.c_str()]] : [NSSet set];
    PPHDRRangeSession *rangeSession = spec.isFileURL ? nil : [[PPHDRRangeSession alloc] initWithTrustedHosts:trusted];
    SessionGuard sessionGuard{rangeSession};
    std::atomic<bool> rateLimited{false};

    gate.emit(PPHDRFrameStageOpening, 0.0, 0, true);
    if (abortTok.userCancelled()) return fail(2, "Cancelled.");
    meta = probeRemote(spec, rangeSession, &abortTok);
    auto first = std::make_unique<OpenedFilm>();
    std::string problem;
    const bool opened = first->open(spec, meta, rangeSession, _minimumDuration, 2, &abortTok, &rateLimited, 1, true, problem);
    if (abortTok.userCancelled()) return fail(2, "Cancelled.");
    if (!opened) return fail(1, problem);
    const AVCodecParameters *par = first->video->codecpar;
    if (first->isHDR || first->isDolbyProfile5 || par->color_trc == AVCOL_TRC_ARIB_STD_B67) {
        return fail(3, "This copy is HDR. The pictures have to come from an ordinary one.");
    }
    if (par->width < _minimumWidth || par->width > 1920 || par->height > 1088) return fail(3, "This copy isn’t in 1080p.");
    auto films = openedForPictures(std::move(first), spec, meta, rangeSession, abortTok, rateLimited, _minimumDuration);
    if (abortTok.userCancelled()) return fail(2, "Cancelled.");

    NSError *dirErr = nil;
    if (![NSFileManager.defaultManager createDirectoryAtURL:outputDir withIntermediateDirectories:YES attributes:nil error:&dirErr]) {
        return fail(9, dirErr.localizedDescription.UTF8String ?: "Couldn’t make the folder for the pictures.");
    }
    NSString *slug = [PPHDRFrames picturesFileName:name];
    NSURL *finalURL = [outputDir URLByAppendingPathComponent:[slug stringByAppendingString:@".npz"]];
    NSURL *tmpURL = [outputDir URLByAppendingPathComponent:[slug stringByAppendingString:@".npz.tmp"]];
    UnfinishedFile unfinished{tmpURL};
    NPZFile file(tmpURL.fileSystemRepresentation);

    const SavedPictures saved = savePictures(films, (int)std::max<NSInteger>(1, _maximumPictures), file, abortTok, gate);
    if (abortTok.userCancelled()) return fail(2, "Cancelled.");
    if (saved.diskFailed) return fail(9, "Couldn’t save the pictures.");
    if (!saved.problem.empty()) return fail(4, saved.problem);
    if ((NSInteger)saved.times.size() < std::max<NSInteger>(1, _minimumPictures)) return fail(8, "Too few pictures could be read. Nothing was saved.");

    if (!addFacts(file, saved.times, saved.like, slug.UTF8String) || !file.close() ||
        std::rename(tmpURL.fileSystemRepresentation, finalURL.fileSystemRepresentation) != 0) {
        return fail(9, "Couldn’t finish saving the pictures.");
    }
    unfinished.url = nil;
    gate.emit(PPHDRFrameStageSaving, 1.0, (NSInteger)saved.times.size(), true);

    PPHDRFrameSummary *summary = [PPHDRFrameSummary new];
    summary.film = slug;
    summary.pairs = (NSInteger)saved.times.size();
    summary.drawn = YES;
    summary.bytes = file.size();
    return summary;
}

@end
