#import "PreviewDecoder.h"
#include "HDRToSDR.h"
#include "PlaybackPolicy.h"
#include <atomic>
#if __has_include(<MPVKit/mpv/client.h>)
#include <MPVKit/mpv/client.h>
#else
#include <Libmpv/mpv/client.h>      // the Mac's build is in parts
#endif
#include <string>
#include <vector>

@implementation PreviewDecoder {
    NSURL *_url;
    NSDictionary<NSString *, NSString *> *_headers;
    BOOL _trusts;
    mpv_handle *_mpv;
    std::atomic<bool> _stopped;
}

- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *, NSString *> *)headers trustsServer:(BOOL)trusts {
    if ((self = [super init])) {
        _url = url;
        _headers = [headers copy];
        _trusts = trusts;
    }
    return self;
}

- (void)stop { _stopped = true; }

- (void)dealloc {
    // It can wait for its connection, and this can be the main thread.
    if (mpv_handle *mpv = _mpv) dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{ mpv_terminate_destroy(mpv); });
}

- (BOOL)openAt:(double)seconds {
    _mpv = mpv_create();
    if (!_mpv) return NO;
    // The filter takes the film's own numbers for ordinary ones, so nothing maps them before we do.
    NSDictionary<NSString *, NSString *> *options = @{
        @"config": @"no", @"load-scripts": @"no", @"autoload-files": @"no", @"audio": @"no", @"sub": @"no",
        @"vo": @"null", @"pause": @"yes", @"keep-open": @"yes",
        @"network-timeout": @"6", @"cache": @"no", @"demuxer-max-bytes": @"4MiB", @"demuxer-max-back-bytes": @"0",
        @"hwdec": @"no", @"vd-lavc-threads": @"2", @"vd-lavc-skiploopfilter": @"all",
        @"vf": @"format=dolbyvision=no:gamma=bt.1886:primaries=bt.709,scale=480:-2",
        @"tls-verify": _trusts ? @"no" : @"yes",
        @"start": [NSString stringWithFormat:@"%.3f", seconds],
    };
    for (NSString *name in options) mpv_set_option_string(_mpv, name.UTF8String, options[name].UTF8String);
    NSString *authorities = [NSBundle.mainBundle pathForResource:@"cacert" ofType:@"pem" inDirectory:@"mpv"];
    if (authorities) mpv_set_option_string(_mpv, "tls-ca-file", authorities.UTF8String);
    [self setHeaders];
    if (mpv_initialize(_mpv) < 0) return NO;
    const char *load[] = {"loadfile", (_url.fileURL ? _url.path : _url.absoluteString).UTF8String, "replace", nullptr};
    return mpv_command(_mpv, load) >= 0;
}

// As a list, because a header can have commas in it.
- (void)setHeaders {
    if (!_headers.count) return;
    std::vector<std::string> lines;
    for (NSString *name in _headers) lines.push_back(std::string(name.UTF8String) + ": " + _headers[name].UTF8String);
    std::vector<mpv_node> fields(lines.size());
    for (size_t i = 0; i < lines.size(); i++) {
        fields[i].format = MPV_FORMAT_STRING;
        fields[i].u.string = lines[i].data();
    }
    mpv_node_list list = {(int)fields.size(), fields.data(), nullptr};
    mpv_node root = {.u = {.list = &list}, .format = MPV_FORMAT_NODE_ARRAY};
    mpv_set_option(_mpv, "http-header-fields", MPV_FORMAT_NODE, &root);
}

- (CGImageRef)pictureAt:(double)seconds {
    if (_stopped) return nullptr;
    if (!_mpv) {
        if (![self openAt:seconds]) return [self giveUp];
    } else {
        while (mpv_wait_event(_mpv, 0)->event_id != MPV_EVENT_NONE) {}
        const char *seek[] = {"seek", [NSString stringWithFormat:@"%.3f", seconds].UTF8String, "absolute+keyframes", nullptr};
        if (mpv_command(_mpv, seek) < 0) return [self giveUp];
    }
    const uint64_t began = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    while (true) {
        const mpv_event_id event = mpv_wait_event(_mpv, 0.1)->event_id;
        if (event == MPV_EVENT_PLAYBACK_RESTART) break;
        const bool isLate = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - began > 8 * NSEC_PER_SEC;
        if (_stopped || isLate || event == MPV_EVENT_END_FILE || event == MPV_EVENT_SHUTDOWN) return [self giveUp];
    }
    // Its colours only make sense with what this mpv leaves out.
    int64_t profile = 0;
    if (mpv_get_property(_mpv, "current-tracks/video/dolby-vision-profile", MPV_FORMAT_INT64, &profile) >= 0 && profile == 5) return nullptr;
    return [self takePicture];
}

// The next picture starts with a new connection.
- (CGImageRef)giveUp {
    if (_mpv) mpv_terminate_destroy(_mpv);
    _mpv = nullptr;
    return nullptr;
}

- (CGImageRef)takePicture CF_RETURNS_RETAINED {
    const char *words[] = {"screenshot-raw", "video", nullptr};
    mpv_node out = {};
    if (mpv_command_ret(_mpv, words, &out) < 0) return nullptr;
    int64_t w = 0, h = 0, stride = 0;
    const mpv_byte_array *data = nullptr;
    if (out.format == MPV_FORMAT_NODE_MAP) for (int i = 0; i < out.u.list->num; i++) {
        const mpv_node &value = out.u.list->values[i];
        const char *key = out.u.list->keys[i];
        if (!strcmp(key, "w")) w = value.u.int64;
        else if (!strcmp(key, "h")) h = value.u.int64;
        else if (!strcmp(key, "stride")) stride = value.u.int64;
        else if (!strcmp(key, "data") && value.format == MPV_FORMAT_BYTE_ARRAY) data = value.u.ba;
    }
    CGImageRef image = nullptr;
    if (data && w > 0 && w <= 4096 && h > 0 && h <= 4096 && stride >= w * 4 && (int64_t)data->size >= stride * (h - 1) + w * 4) {
        NSMutableData *pixels = [NSMutableData dataWithBytes:data->data length:data->size];
        [self mapLight:(uint8_t *)pixels.mutableBytes width:(int)w height:h stride:stride];
        CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)pixels);
        image = CGImageCreate((size_t)w, (size_t)h, 8, 32, (size_t)stride, space,
            (CGBitmapInfo)kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little, provider, nullptr, true, kCGRenderingIntentDefault);
        CGDataProviderRelease(provider);
        CGColorSpaceRelease(space);
    }
    mpv_free_node_contents(&out);
    return image;
}

// Only for an HDR film. This is what the film says, not what the filter makes of it.
- (void)mapLight:(uint8_t *)pixels width:(int)width height:(int64_t)height stride:(int64_t)stride {
    char *gamma = mpv_get_property_string(_mpv, "video-params/gamma");
    if (gamma && playback::hdrTransfer(gamma)) {
        double mastering = 0, content = 0;
        mpv_get_property(_mpv, "video-params/max-luma", MPV_FORMAT_DOUBLE, &mastering);
        mpv_get_property(_mpv, "video-params/max-cll", MPV_FORMAT_DOUBLE, &content);
        const sdr::Mapper mapper(!strcmp(gamma, "hlg"), playback::light(mastering, content).nits);
        for (int64_t y = 0; y < height; y++) mapper.narrow(pixels + y * stride, width);
    }
    mpv_free(gamma);
}
@end
