#import "MPVEngine.h"
#import "Apple/PPSound.h"
#import "Apple/SMPVSubtitles.h"
#import <ImageIO/ImageIO.h>
#import <AVFoundation/AVFoundation.h>
#include "OutputPolicy.h"
#include "PlaybackPolicy.h"
#include "StyledSides.h"
#import "MPVConfigManager.h"
#import <QuartzCore/QuartzCore.h>
#import "MPVShaderList.h"
#import <atomic>
#import <string>
#import <utility>
#import <vector>
#if TARGET_OS_IPHONE
#import <os/proc.h>
#endif

@implementation MPVTrackInfo
@end

@implementation PPFilmFacts
@end

@implementation MPVChapterInfo
@end

@implementation MPVStatsSnapshot
@end

@interface MPVEngine (InternalDrain)
- (void)drainEventsInternal;
@end

namespace {
struct SMPVWakeupBox {
    std::atomic<bool> alive{true};
    std::atomic<bool> drainScheduled{false};
    __unsafe_unretained MPVEngine *engine{nil};
    dispatch_queue_t queue{nil};
};

static void smpv_wakeup_callback(void *ctx) {
    auto *box = static_cast<SMPVWakeupBox *>(ctx);
    if (!box || !box->alive.load(std::memory_order_acquire)) return;
    if (box->drainScheduled.exchange(true, std::memory_order_acq_rel)) return;
    __unsafe_unretained MPVEngine *eng = box->engine;
    dispatch_queue_t q = box->queue;
    if (!eng || !q) return;
    dispatch_async(q, ^{
        if (!box->alive.load(std::memory_order_acquire)) return;
        [eng drainEventsInternal];
    });
}
}

@interface MPVEngine () {
    mpv_handle *_mpv;
    SMPVWakeupBox *_wakeupBox;
    dispatch_queue_t _eventQueue;
    std::atomic<bool> _destroyed;
    MPVTrackInfo *_pickedSubtitles;
    NSString *_wantedFiles[2];  // the subtitle files to show once mpv has them
    NSMutableDictionary<NSNumber *, NSString *> *_loadingFiles;    // by the number of the command, until mpv answers it
    uint64_t _lastFile;
    BOOL _fileLoaded;
    NSDictionary<NSString *,NSString *> *_hdrOptions, *_beforeHDR;
    BOOL _endDelivered;
    std::atomic<uint64_t> _loadGeneration;
    NSString *_suspendedVid;    // the picture's track while it is put away
    double _putAwayAt;          // and where the film was then
    BOOL _restsAway;            // paused because the app was left, with its picture still there
    int _nudge;
    PPSampleBufferOutput *_sampleOutput;
    BOOL _outputChosen, _direct, _directFailed, _pictureSeen;      // these are only used on the event queue
    BOOL _mustBeDrawn, _windowWanted, _reconsidering, _hdrFilm, _hadHardware, _decodingKnown;
    int _outputTurn;
    BOOL _outOfSight;
    BOOL _settingUp;            // from when mpv knows a film's tracks until it plays
    std::atomic<bool> _waits;
    std::atomic<bool> _tracksKnown;
    uint64_t _heldHook;         // mpv stands still in this one until the wait is over, or 0
    output::Film _film;
    double _shape;
    output::Subtitles _subtitles[2];
    BOOL _overlays[2];          // the lines of these are drawn by us, over the direct output, or over mpv's when they stand to one side
    BOOL _overlaysPlain[2];     // without the look that they bring
    std::vector<std::string> _changedStyles;     // what mpv was told about them last
    NSString *_lines[2];
    MPVTrackChooser _firstTracks;
    NSMutableDictionary<NSString *, NSString *> *_beforeDirect;    // how frames were timed, to put back
    BOOL _showsDirectly;        // main thread only
    NSString *_runtimeLogPath;
    NSFileHandle *_logFileHandle;
    NSUInteger _logBytesWritten;
    CFTimeInterval _lastTimeDispatchMediaTime;
    double _latestTimePos;
    double _latestDuration;
    BOOL _lengthKnown;          // before anything was read. Without one, mpv says how far it has read
    double _latestBufferedEnd;
    BOOL _thermalThrottled;
    BOOL _preThermalDeband;
    NSDictionary<NSString *, NSString *> *_beforeTurbo;
    NSMutableDictionary<NSString *, NSString *> *_beforePreset;   // what a preset changed, to put back
    BOOL _noiseBeforePreset, _noiseShown;
    std::atomic<double> _loopFrom, _loopTo;
    std::atomic<BOOL> _loopSuspended;
    std::atomic<bool> _adjusted, _fixesInterlacing, _presetHeld;     // the colour sliders, and the filter for old broadcasts
    std::atomic<bool> _interlaceFound;         // turned on by itself, for this film only
    bool _interlaceChosen;
    int _interlacedSeen;
    CFTimeInterval _interlaceChecked;
    BOOL _starved, _seeking, _waiting;
    playback::Runaway _runaway;
    NSString *_decoder;
    NSString *_preloaded;
    NSDictionary<NSString *, NSString *> *_preloadHeaders;
    NSDictionary<NSString *, NSString *> *_fileHeaders;
    NSURL *_fileAddress;
    NSString *_initialAgent;
    BOOL _checksServers, _refusedServer;       // whether mpv asks who a server is, and didn't like the answer
    NSArray *_comparePaths;
    NSString *_bandsShown, *_compareBands;     // how strongly a plan smooths colour bands
    NSDictionary *_beforeBands;
    NSInteger _previousDrops;
    BOOL _shaderTurboApplied;
    NSArray<NSString *> *_shadersBeforeGuard;
    NSString *_guardNote;
    MPVPicturePlanner _planner;                // these six are only used on the event queue
    NSArray<NSString *> *_planned;
    NSInteger _lighter;
    CFTimeInterval _paceChecked;
    double _paceDrops;
    int _slowSpells;
    std::atomic<bool> _reshaped;               // the viewer gave the picture another shape
}
@property(atomic,copy,readwrite) NSArray<NSString *> *selectedShaders;
@property(atomic,strong,readwrite) MPVStatsSnapshot *latestStats;
@property(atomic,readwrite) BOOL smoothMotion;
@property (nonatomic, strong, readwrite) IMPVMetalLayer *metalLayer;
@property (nonatomic, assign, readwrite) BOOL initialized;
@property (nonatomic, assign, readwrite) BOOL paused;
@property (nonatomic, assign, readwrite) NSTimeInterval currentTime;
@property (nonatomic, assign, readwrite) NSTimeInterval duration;
@property (nonatomic, assign, readwrite) NSTimeInterval bufferedEnd;
@property (nonatomic, assign, readwrite) double playbackSpeed;
@property (nonatomic, assign, readwrite) double volumePercent;
@property (nonatomic, assign, readwrite) double subtitleDelaySeconds;
@property (nonatomic, assign, readwrite) double audioDelaySeconds;
@property (nonatomic, assign, readwrite) BOOL subtitleVisible;
@property (nonatomic, assign, readwrite) NSInteger videoRotationDegrees;
@property (nonatomic, assign, readwrite) BOOL loopFileEnabled;
@property (nonatomic, assign, readwrite) NSInteger abLoopState;

@property (nonatomic, strong, readwrite) NSArray<MPVTrackInfo *> *videoTracks;
@property (nonatomic, strong, readwrite) NSArray<MPVTrackInfo *> *audioTracks;
@property (nonatomic, strong, readwrite) NSArray<MPVTrackInfo *> *subtitleTracks;
@property (nonatomic, strong, readwrite) NSArray<MPVChapterInfo *> *chapters;
@end

static const uint64_t kLines = 72;          // for properties
static const uint64_t kFirstFile = 1000;    // for commands

@implementation MPVEngine
@synthesize reduceNoise=_reduceNoise;

- (instancetype)initWithMetalLayer:(IMPVMetalLayer *)metalLayer direct:(PPSampleBufferOutput *)direct {
    self = [super init];
    if (self) {
        _metalLayer = metalLayer;
        _sampleOutput = direct;
        _aside = [[SMPVSubtitles alloc] initWithPlayer:nil remux:nil fonts:MPVConfigManager.shared.fontsDirectory];
        _eventQueue = dispatch_queue_create("com.pplay.engine.events", DISPATCH_QUEUE_SERIAL);
        _destroyed.store(false, std::memory_order_relaxed);
        _loadGeneration.store(0);
        _selectedShaders=@[];
        _playbackSpeed = 1.0;
        _volumePercent = 100.0;
        _subtitleVisible = YES;
        _videoTracks = @[];
        _audioTracks = @[];
        _subtitleTracks = @[];
        _chapters = @[];
        _loadingFiles = [NSMutableDictionary dictionary];
        _lastFile = kFirstFile;

        NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
        [nc addObserver:self selector:@selector(handleThermalStateChanged) name:NSProcessInfoThermalStateDidChangeNotification object:nil];
        [nc addObserver:self selector:@selector(handleThermalStateChanged) name:NSProcessInfoPowerStateDidChangeNotification object:nil];
#if TARGET_OS_IPHONE
        [nc addObserver:self selector:@selector(handleDidEnterBackground) name:UIApplicationDidEnterBackgroundNotification object:nil];
        [nc addObserver:self selector:@selector(handleDidBecomeActive) name:UIApplicationDidBecomeActiveNotification object:nil];
        [nc addObserver:self selector:@selector(handleMemoryWarning) name:UIApplicationDidReceiveMemoryWarningNotification object:nil];
#endif
    }
    return self;
}

- (void)dealloc {
    [[NSNotificationCenter defaultCenter] removeObserver:self];
    [self tearDownRetainingEngine:nil];
}

static double Number(mpv_handle *mpv, const char *name) {
    double value = 0;
    mpv_get_property(mpv, name, MPV_FORMAT_DOUBLE, &value);
    return value;
}

static std::string Text(mpv_handle *mpv, const char *name) {
    char *value = mpv_get_property_string(mpv, name);
    const std::string text = value ? value : "";
    mpv_free(value);
    return text;
}

static MPVTrackInfo *TrackNumbered(NSArray<MPVTrackInfo *> *tracks, NSInteger number) {
    for (MPVTrackInfo *track in tracks) if (track.trackId == number) return track;
    return nil;
}

static NSArray<MPVTrackInfo *> *Only(NSArray<MPVTrackInfo *> *tracks, MPVTrackType type) {
    return [tracks filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(MPVTrackInfo *track, NSDictionary *) {
        return track.type == type;
    }]];
}

#pragma mark - Lifecycle & Setup

static void smpv_configure_moltenvk_turbo(void) {
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        setenv("MVK_CONFIG_FAST_MATH_ENABLED", "1", 1);
        setenv("MVK_CONFIG_SHOULD_MAXIMIZE_CONCURRENT_COMPILATION", "1", 1);
        setenv("MVK_CONFIG_SYNCHRONOUS_QUEUE_SUBMITS", "0", 1);
        setenv("MVK_CONFIG_USE_COMMAND_POOLING", "1", 1);
        setenv("MVK_CONFIG_PREALLOCATE_DESCRIPTORS", "1", 1);
        setenv("MVK_CONFIG_PRESENT_WITH_COMMAND_BUFFER", "1", 1);
        setenv("MVK_CONFIG_ALLOW_METAL_EVENTS", "1", 1);
        setenv("MVK_CONFIG_LOG_LEVEL", "0", 1);
        setenv("MVK_CONFIG_PERFORMANCE_TRACKING", "0", 1);
        setenv("MVK_CONFIG_DEBUG", "0", 1);
    });
}

- (BOOL)setupWithError:(NSError **)error {
    if (self.initialized && _mpv) return YES;
    if (!_metalLayer) {
        if (error) {
            *error = [NSError errorWithDomain:@"PPlay" code:-2 userInfo:@{NSLocalizedDescriptionKey: @"Metal layer is nil"}];
        }
        return NO;
    }

    smpv_configure_moltenvk_turbo();
    MPVConfigManager *cfg = [MPVConfigManager shared];
    [cfg ensureDirectoryStructureAndSeedDefaults];

    _destroyed.store(false, std::memory_order_release);
    _runtimeLogPath = [cfg.mpvRootDirectory stringByAppendingPathComponent:@"mpv_runtime.log"];
    [[NSString stringWithFormat:@"=== PPlay session %@ ===\n", [NSDate date]]
        writeToFile:_runtimeLogPath atomically:YES encoding:NSUTF8StringEncoding error:nil];
    _logFileHandle = [NSFileHandle fileHandleForWritingAtPath:_runtimeLogPath];
    [_logFileHandle seekToEndOfFile];
    _logBytesWritten = 0;

    _mpv = mpv_create();
    if (!_mpv) {
        if (error) {
            *error = [NSError errorWithDomain:@"PPlay" code:-1 userInfo:@{NSLocalizedDescriptionKey: @"mpv_create() returned NULL"}];
        }
        return NO;
    }

    mpv_request_log_messages(_mpv, "error");

    // Core paths & sandbox configuration (only valid pre-init options)
    mpv_set_option_string(_mpv, "config", "yes");
    mpv_set_option_string(_mpv, "config-dir", cfg.mpvRootDirectory.UTF8String);
    mpv_set_option_string(_mpv, "fonts-dir", cfg.fontsDirectory.UTF8String);
    mpv_set_option_string(_mpv, "gpu-shader-cache", "yes");
    mpv_set_option_string(_mpv, "gpu-shader-cache-dir", cfg.shaderCacheDirectory.UTF8String);
    mpv_set_option_string(_mpv, "icc-cache-dir", cfg.iccCacheDirectory.UTF8String);
    // mpv checks who it is talking to, and this build brings no list of certificate authorities.
    mpv_set_option_string(_mpv, "tls-verify", "yes");
    NSString *authorities = [NSBundle.mainBundle pathForResource:@"cacert" ofType:@"pem" inDirectory:@"mpv"];
    if (authorities) mpv_set_option_string(_mpv, "tls-ca-file", authorities.UTF8String);

    // GPU / MoltenVK / VideoToolbox plumbing
    mpv_set_option_string(_mpv, "gpu-api", "vulkan");
    mpv_set_option_string(_mpv, "gpu-context", "moltenvk");
    mpv_set_option_string(_mpv, "swapchain-depth", "3");
    mpv_set_option_string(_mpv, "vulkan-async-compute", "yes");
    mpv_set_option_string(_mpv, "vulkan-async-transfer", "yes");
    mpv_set_option_string(_mpv, "fbo-format", "rgba16hf");
    mpv_set_option_string(_mpv, "hwdec", "videotoolbox");
    mpv_set_option_string(_mpv, "hwdec-extra-frames", "8");
    NSSet *manual = cfg.explicitTopLevelMPVConfKeys;
    _beforeHDR=nil;
    _hdrOptions=nil;
    _hdrOptions=[self optionsForHDR:MPVEngine.hdrMode];
#if TARGET_OS_IPHONE
    NSString *output = [NSUserDefaults.standardUserDefaults boolForKey:@"UseLegacyAudio"] ? @"audiounit" : @"avfoundation,audiounit";
#else
    NSString *output = [NSUserDefaults.standardUserDefaults boolForKey:@"UseLegacyAudio"] ? @"coreaudio" : @"avfoundation,coreaudio";
    // The Mac's build can run scripts. mpv's own are for its player, and each would start a thread.
    for (const char *script : {"ytdl", "load-scripts", "load-stats-overlay", "load-console", "load-auto-profiles", "load-select",
                               "load-positioning", "load-commands", "load-context-menu"}) mpv_set_option_string(_mpv, script, "no");
#endif
#if DEBUG
    if ([NSUserDefaults.standardUserDefaults boolForKey:@"silent"]) output = @"null";       // tests
#endif
    NSDictionary *audio = @{
        @"ao": output,
        @"audio-channels": @"auto", @"audio-format": @"float",
        @"audio-normalize-downmix": @"yes", @"audio-resample-filter-size": @"32",
        @"audio-resample-phase-shift": @"10", @"volume": @"100"
    };
    // Size subtitles by the picture. By the window, they are huge when the screen is upright.
    mpv_set_option_string(_mpv, "sub-scale-with-window", "no");
    // Start and seek at the nearest keyframe, which is much sooner. Exact seeks ask for it themselves.
    mpv_set_option_string(_mpv, "hr-seek", "no");
    mpv_set_option_string(_mpv, "keep-open", "always");
    mpv_set_option_string(_mpv, "prefetch-playlist", "yes");
    mpv_set_option_string(_mpv, "idle", "yes");
    // mpv remembers a chosen track by its number, and that can be any language in the next file.
    mpv_set_option_string(_mpv, "reset-on-next-file", "aid,sid,secondary-sid");
    mpv_set_option_string(_mpv, "terminal", "no");

    // One connection fetches a film's start, its index and the place to resume from, where each took a new one.
    mpv_set_option_string(_mpv, "stream-lavf-o", "multiple_requests=1");

    int rc = mpv_initialize(_mpv);
    if (rc < 0) {
        if (error) {
            *error = [NSError errorWithDomain:@"PPlay"
                                           code:rc
                                       userInfo:@{NSLocalizedDescriptionKey: [NSString stringWithFormat:@"mpv_initialize failed (%s)", mpv_error_string(rc)]}];
        }
        mpv_terminate_destroy(_mpv);
        _mpv = nullptr;
        return NO;
    }

    // mpv_initialize reads Documents/mpv.conf after the pre-init options.
    // Apply app-owned choices here so the old template cannot undo them.
    for (NSString *key in audio) {
        if (![manual containsObject:key]) mpv_set_property_string(_mpv,key.UTF8String,[audio[key] UTF8String]);
    }
    if (cfg.otaProfilePath.length) mpv_load_config_file(_mpv,cfg.otaProfilePath.UTF8String);
    char *agent=mpv_get_property_string(_mpv,"user-agent");
    _initialAgent=agent ? [NSString stringWithUTF8String:agent] : @"";
    if (agent) mpv_free(agent);
    char *checks=mpv_get_property_string(_mpv,"tls-verify");
    _checksServers=!checks || strcmp(checks,"no");
    mpv_free(checks);
    char *decoder=mpv_get_property_string(_mpv,"hwdec");
    _decoder=decoder ? @(decoder) : @"videotoolbox";
    mpv_free(decoder);
    // mpv waits at both before it makes a decoder and an output: when it knows the tracks of a file, and when it has chosen.
    mpv_hook_add(_mpv, 0, "on_preloaded", 0);
    mpv_hook_add(_mpv, 0, "on_loaded", 0);
    // Observe key properties
    mpv_observe_property(_mpv, 1, "pause", MPV_FORMAT_FLAG);
    mpv_observe_property(_mpv, 2, "time-pos", MPV_FORMAT_DOUBLE);
    mpv_observe_property(_mpv, 3, "duration", MPV_FORMAT_DOUBLE);
    mpv_observe_property(_mpv, 4, "track-list/count", MPV_FORMAT_INT64);
    mpv_observe_property(_mpv, 5, "chapter-list/count", MPV_FORMAT_INT64);
    mpv_observe_property(_mpv, 6, "demuxer-cache-duration", MPV_FORMAT_DOUBLE);
    mpv_observe_property(_mpv, 7, "speed", MPV_FORMAT_DOUBLE);
    mpv_observe_property(_mpv, 8, "volume", MPV_FORMAT_DOUBLE);
    mpv_observe_property(_mpv, 9, "eof-reached", MPV_FORMAT_FLAG);
    mpv_observe_property(_mpv, 10, "paused-for-cache", MPV_FORMAT_FLAG);
    mpv_observe_property(_mpv, 11, "seeking", MPV_FORMAT_FLAG);
    mpv_observe_property(_mpv, 12, "current-tracks/sub/codec", MPV_FORMAT_STRING);
    mpv_observe_property(_mpv, 13, "current-tracks/sub2/codec", MPV_FORMAT_STRING);
    mpv_observe_property(_mpv, 14, "current-tracks/sub/id", MPV_FORMAT_INT64);

    _wakeupBox = new SMPVWakeupBox();
    _wakeupBox->engine = self;
    _wakeupBox->queue = _eventQueue;
    _wakeupBox->alive.store(true, std::memory_order_release);
    mpv_set_wakeup_callback(_mpv, smpv_wakeup_callback, _wakeupBox);

    self.initialized = YES;
    NSDictionary *defaults = [MPVEngine filmColourOptions];
    for (NSString *key in defaults) {
        if (![manual containsObject:key]) [self setStringOption:defaults[key] forKey:key persist:NO];
    }
    [self reloadSavedOverrides];
    dispatch_async(_eventQueue, ^{ [self sizeBufferOnEventQueue]; });
    [self applySubtitleStyle:[cfg subtitleStyle]];
    // Always, because mpv shows picture subtitles five times brighter than text over HDR.
    [self applySubtitleBrightness];
    [self handleThermalStateChanged];
    MPVCustomPreset *customPreset = cfg.activeCustomPresetId.length ? [cfg customPresetWithId:cfg.activeCustomPresetId] : nil;
    if (customPreset) {
        [self applyCustomPreset:customPreset];
    } else if (cfg.activeProfileName.length > 0) {
        [self applyProfileNamed:cfg.activeProfileName];
    } else if (cfg.enabledShaderPaths.count > 0) {
        [self setGLSLShaders:cfg.enabledShaderPaths];
    }
    return YES;
}

- (void)destroy {
    [self tearDownRetainingEngine:self];
}

// Explicit shutdown keeps the engine alive until queued work has drained.
// During dealloc the cleanup block must only capture the resources themselves.
- (void)tearDownRetainingEngine:(MPVEngine *)owner {
    bool expected = false;
    if (!_destroyed.compare_exchange_strong(expected, true)) return;

    self.initialized = NO;

    SMPVWakeupBox *boxToDelete = _wakeupBox;
    _wakeupBox = nullptr;
    if (boxToDelete) {
        boxToDelete->alive.store(false, std::memory_order_release);
    }

    mpv_handle *handleToDestroy = _mpv;
    IMPVMetalLayer *retainedLayer = _metalLayer;
    PPSampleBufferOutput *retainedOutput = _sampleOutput;

    if (handleToDestroy) {
        [retainedOutput detach];
        mpv_set_wakeup_callback(handleToDestroy, nullptr, nullptr);
    }

    NSFileHandle *log=_logFileHandle;
    dispatch_async(_eventQueue, ^{
        if (owner) { owner->_mpv=nullptr; owner->_logFileHandle=nil; owner->_metalLayer=nil; owner->_sampleOutput=nil; }
        [log closeFile];
        if (handleToDestroy) {
            mpv_terminate_destroy(handleToDestroy);
        }
        if (boxToDelete) {
            delete boxToDelete;
        }
        // mpv used both until here, and layers are let go on the main thread.
        dispatch_async(dispatch_get_main_queue(), ^{
            (void)retainedLayer;
            (void)retainedOutput;
        });
    });
}

#pragma mark - App Background Handling (Metal/Vulkan safety)

#if TARGET_OS_IPHONE
- (void)handleDidEnterBackground {
    if (_smallWindow) return;
    if (!_showsDirectly || self.paused) { [self suspend]; return; }
    // iOS can open the small window by itself just after this.
    dispatch_block_t done = [self taskInBackground];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        if (!_smallWindow && UIApplication.sharedApplication.applicationState == UIApplicationStateBackground) [self suspend];
        done();
    });
}

/// Keeps the app running until the block it returns is called, on the main thread.
- (dispatch_block_t)taskInBackground {
    __block UIBackgroundTaskIdentifier task = UIBackgroundTaskInvalid;
    dispatch_block_t done = ^{
        if (task == UIBackgroundTaskInvalid) return;
        [UIApplication.sharedApplication endBackgroundTask:task];
        task = UIBackgroundTaskInvalid;
    };
    task = [UIApplication.sharedApplication beginBackgroundTaskWithExpirationHandler:done];
    return done;
}

// mpv can't draw from the background, and nobody would see it.
- (void)suspend {
    dispatch_block_t done = [self taskInBackground];
    [self pause];
    dispatch_async(_eventQueue, ^{
        if (_mpv && !_destroyed) {
            // The direct output has nothing to draw while the film is paused, so its picture can stay. Without it mpv would
            // throw away all that was downloaded, and fetch it again. A film that only the small window kept there can't.
            _restsAway = _direct && _fileLoaded && !_suspendedVid.length && !output::drawn(_film, [self viewerWantsDrawing], NO, _directFailed);
            if (!_restsAway) [self putPictureAway];
        }
        dispatch_async(dispatch_get_main_queue(), done);
    });
}

- (void)putPictureAway {
    _restsAway = NO;
    // The app can return to the background without ever becoming active.
    if (!_suspendedVid.length) _suspendedVid = @(Text(_mpv, "vid").c_str());
    _putAwayAt = _latestTimePos;
    mpv_set_property_string(_mpv, "vid", "no");
}

/// iOS takes the hardware decoder from an app that it puts aside, and mpv doesn't ask for another one.
- (void)renewDecoder {
    const BOOL rested = _restsAway;
    _restsAway = NO;
    if (!_hadHardware || (!rested && Text(_mpv, "hwdec-current") != "no")) return;
    const std::string wanted = Text(_mpv, "hwdec");
    mpv_set_property_string(_mpv, "hwdec", "no");
    mpv_set_property_string(_mpv, "hwdec", wanted.c_str());
}

- (void)setSmallWindow:(BOOL)on {
    if (_smallWindow == on) return;
    _smallWindow = on;
    if (!on && UIApplication.sharedApplication.applicationState == UIApplicationStateBackground) [self suspend];
    dispatch_async(_eventQueue, ^{
        _windowWanted = on;
        [self chooseOutputOnEventQueue];
        [self shareSubtitles];
        if (on && ![self returnPicture] && _restsAway) [self renewDecoder];      // it can open when the film was just put aside
    });
}

- (void)handleDidBecomeActive {
    dispatch_async(_eventQueue, ^{
        if (_mpv && !_destroyed && ![self returnPicture]) [self renewDecoder];
    });
}
#else
- (void)setSmallWindow:(BOOL)on { _smallWindow = on; }      // PPlay's own there, and it takes the picture as it is
#endif

- (void)setOutOfSight:(BOOL)on {
    dispatch_async(_eventQueue, ^{
        _outOfSight = on;
        if (on) [self hidePicture];
        else [self returnPicture];
    });
}

// Again when a film starts, because one that is still opening can't be told yet.
- (void)hidePicture {
    // Without sound there would be nothing left to play.
    if (!_outOfSight || !_mpv || _destroyed || _settingUp || _suspendedVid.length || Text(_mpv, "current-tracks/audio/id").empty()) return;
    const std::string track = Text(_mpv, "vid");
    if (track.empty() || track == "no") return;
    _suspendedVid = @(track.c_str());
    _putAwayAt = _latestTimePos;
    mpv_set_property_string(_mpv, "vid", "no");
}

- (BOOL)returnPicture {
    if (!_mpv || _destroyed || !_suspendedVid.length) return NO;
    mpv_set_property_string(_mpv, "vid", _suspendedVid.UTF8String);
    _suspendedVid = nil;
    return YES;
}

#pragma mark - Output

// Before mpv makes its decoder and its output, so that most films never have to switch.
- (void)chooseBeforeFirstPicture {
    _film = {};
    _shape = 0;
    _hdrFilm = _hadHardware = _directFailed = _decodingKnown = NO;
    _subtitles[0] = _subtitles[1] = output::Subtitles::none;
    const int count = (int)Number(_mpv, "track-list/count");
    if (_firstTracks) {
        NSArray<MPVTrackInfo *> *tracks = [self readTracks];
        NSArray<MPVTrackInfo *> *sounds = Only(tracks, MPVTrackTypeAudio), *subtitles = Only(tracks, MPVTrackTypeSub);
        NSInteger sound = 0, shown = -1;
        _firstTracks(sounds, subtitles, &sound, &shown);
        // For a number that isn't there, mpv would pick something itself.
        if (TrackNumbered(sounds, sound)) mpv_set_property_string(_mpv, "aid", std::to_string(sound).c_str());
        if (shown >= 0) mpv_set_property_string(_mpv, "sid", TrackNumbered(subtitles, shown) ? std::to_string(shown).c_str() : "no");
    }
    for (int i = 0; i < count; i++) {
        const std::string track = "track-list/" + std::to_string(i) + "/";
        if (Text(_mpv, (track + "type").c_str()) != "video" || Text(_mpv, (track + "albumart").c_str()) == "yes") continue;
        _film.dolbyProfile = (int)Number(_mpv, (track + "dolby-vision-profile").c_str());
        _film.rotation = (int)Number(_mpv, (track + "demux-rotation").c_str());
        break;
    }
    _lighter = 0;
    [self planOnEventQueue];
    [self chooseOutputOnEventQueue];
}

- (void)learnFilm {
    const std::string frames = Text(_mpv, "video-params/pixelformat"), inside = Text(_mpv, "video-params/hw-pixelformat");
    if (frames.empty()) return;     // no picture, or not yet
    const std::string light = Text(_mpv, "video-params/gamma");
    const double width = Number(_mpv, "video-params/w"), height = Number(_mpv, "video-params/h");
    const double across = Number(_mpv, "video-params/crop-w"), down = Number(_mpv, "video-params/crop-h");
    _film.dolbyProfile = (int)Number(_mpv, "current-tracks/video/dolby-vision-profile");
    _film.rotation = (int)Number(_mpv, "video-params/rotate");
    _film.halfChroma = output::halfChroma(inside.empty() ? frames : inside);
    _film.fullRange = Text(_mpv, "video-params/colorlevels") == "full";
    _film.hardware = frames == "videotoolbox";
    _film.cropped = across > 0 && down > 0 && (across != width || down != height);
    _hdrFilm = playback::hdrTransfer(light);
    _hadHardware = _hadHardware || _film.hardware;
    double wide = Number(_mpv, "video-params/dw"), high = Number(_mpv, "video-params/dh");
    if (_film.rotation % 180) std::swap(wide, high);
    if (high > 0 && fabs(wide / high - _shape) > .01) {
        const double shape = _shape = wide / high;
        dispatch_async(dispatch_get_main_queue(), ^{
            if ([self.delegate respondsToSelector:@selector(mpvEngine:didLearnShape:)]) [self.delegate mpvEngine:self didLearnShape:shape];
        });
    }
    [self planOnEventQueue];
    [self chooseOutputOnEventQueue];
    if (!_direct) return;

    PPFilmLook look{};
    look.primaries = output::primaries(Text(_mpv, "video-params/primaries"));
    look.transfer = output::transfer(light);
    look.matrix = output::matrix(Text(_mpv, "video-params/colormatrix"));
    look.pixelAspect = Number(_mpv, "video-params/par");
    // Without numbers from the film, mpv fills in the most the format allows.
    const double brightest = Number(_mpv, "video-params/max-luma");
    if (brightest >= 100 && brightest < 9999) {
        look.maxLight = brightest;
        look.minLight = Number(_mpv, "video-params/min-luma");
        const char *corners[] = {"red-x", "red-y", "green-x", "green-y", "blue-x", "blue-y", "white-x", "white-y"};
        for (int i = 0; i < 8; i++) look.corners[i] = (float)Number(_mpv, (std::string("video-params/prim-") + corners[i]).c_str());
    }
    look.maxContentLight = Number(_mpv, "video-params/max-cll");
    look.maxFrameLight = Number(_mpv, "video-params/max-fall");
    [_sampleOutput describe:look];
}

- (void)learnSubtitles {
    _subtitles[0] = output::subtitles(Text(_mpv, "current-tracks/sub/codec"));
    _subtitles[1] = output::subtitles(Text(_mpv, "current-tracks/sub2/codec"));
    [self letSizeCount];
    [self chooseOutputOnEventQueue];
    [self shareSubtitles];
}

/// Styled subtitles and pictures keep their own size and place unless mpv may change them. It may once the viewer wants
/// another size, or them higher up or to one side, or the controls lie over them. Signs with a place of their own stay there.
/// With "spoken" the styles for speech get the viewer's look, size included, and all others stay as they are.
- (void)letSizeCount {
    MPVSubtitleStyle *style = _subtitleStyle;
    const BOOL styled = _subtitles[0] == output::Subtitles::styled, pictures = _subtitles[0] == output::Subtitles::pictures;
    const int64_t moved = MAX(0, MPVSubtitleRest - (int64_t)style.pos), raised = pictures ? moved : styled ? MAX(moved, (int64_t)style.covered) : 0;
    const BOOL speech = [style.assOverride isEqual:@"spoken"], spoken = styled && speech;
    NSString *override = style.assOverride.length && !speech ? style.assOverride : @"no";
    const BOOL sizes = (styled || pictures) && (style.scale != 1 || raised || spoken || (styled && style.side)) && [override isEqual:@"no"];
    int64_t pos = sizes ? 100 - raised : (int64_t)style.pos;
    double scale = spoken ? 1 : style.scale;
    mpv_set_property(_mpv, "sub-pos", MPV_FORMAT_INT64, &pos);
    mpv_set_property(_mpv, "sub-scale", MPV_FORMAT_DOUBLE, &scale);
    mpv_set_property_string(_mpv, "sub-ass-override", sizes ? "scale" : override.UTF8String);
    [self changeStyles:styled ? style.side : 0 spoken:spoken ? style : nil];
}

/// mpv reads the styles again for each change, so only when there is something to change.
- (void)changeStyles:(double)side spoken:(MPVSubtitleStyle *)style {
    if (!side && !style && _changedStyles.empty()) return;
    std::vector<std::string> all;
    if (side || style) {
        const styled::Script script = styled::read(Text(_mpv, "sub-ass-extradata"));
        all = styled::sides(script, side);
        if (style) {
            const BOOL box = [style.borderStyle isEqual:@"background-box"];
            const double size = style.scale;
            styled::Letters letters;
            letters.font = style.fontFamily.length ? style.fontFamily.UTF8String : "sans-serif";
            letters.size = style.fontSize * size;
            letters.spacing = style.spacing * size;
            letters.edge = style.borderSize * size;
            letters.shadow = style.shadowOffset * size;
            letters.blur = style.blur;
            // What sub-pos lifts plain lines by when nobody moved them. What is above that counts for all styles.
            letters.margin = style.marginY * size + 7.2 * (100 - MAX((int64_t)MPVSubtitleRest, (int64_t)style.pos));
            letters.colour = SMPVColour(style.textColorHex, style.textOpacity);
            letters.edgeColour = SMPVColour(style.borderColorHex, style.borderOpacity);
            letters.backColour = SMPVColour(style.backColorHex, style.backOpacity);
            letters.borderStyle = box ? 4 : [style.borderStyle isEqual:@"opaque-box"] ? 3 : 1;
            letters.bold = style.bold;
            letters.italic = style.italic;
            for (auto &one : styled::spoken(script, letters)) all.push_back(std::move(one));
        }
    }
    if (all == _changedStyles) return;
    _changedStyles = all;
    std::vector<mpv_node> nodes(all.size());
    for (size_t i = 0; i < all.size(); i++) { nodes[i].format = MPV_FORMAT_STRING; nodes[i].u.string = all[i].data(); }
    mpv_node_list list{};
    list.num = (int)nodes.size();
    list.values = nodes.data();
    mpv_node root{};
    root.format = MPV_FORMAT_NODE_ARRAY;
    root.u.list = &list;
    mpv_set_property(_mpv, "sub-ass-style-overrides", MPV_FORMAT_NODE, &root);
}

/// Plain text goes over the direct output, line by line. mpv draws the rest, and everything for the small window.
/// It can't put plain text to one side, so then that goes over its own picture too.
- (void)shareSubtitles {
    static const char *const visible[] = {"sub-visibility", "secondary-sub-visibility"};
    static const char *const lines[][2] = {{"sub-text/ass", "sub-text"}, {"secondary-sub-text/ass", "secondary-sub-text"}};
    const BOOL aside = !_direct && _subtitleStyle.side && !_windowWanted;
    for (int i = 0; i < 2; i++) {
        const BOOL wanted = _subtitleVisible && !(i && _secondSubtitlesHidden);
        // mpv shows styled ones as plain text when the viewer wants that, and always as a second language.
        const BOOL plain = aside && _subtitles[i] == output::Subtitles::styled && (i || [_subtitleStyle.assOverride isEqual:@"strip"]);
        const BOOL overlay = wanted && (_direct || aside) && (plain || _subtitles[i] == output::Subtitles::text);
        mpv_set_property_string(_mpv, visible[i], wanted && (!overlay || _windowWanted) ? "yes" : "no");
        if (overlay != _overlays[i] || (overlay && plain != _overlaysPlain[i])) {
            if (_overlays[i]) mpv_unobserve_property(_mpv, kLines + i);
            _overlays[i] = overlay;
            _overlaysPlain[i] = plain;
            if (overlay) mpv_observe_property(_mpv, kLines + i, lines[i][plain], MPV_FORMAT_STRING);
        }
        // Until mpv has drawn its first frame, the last line stays with the last picture.
        if (!overlay && (_direct || aside)) _lines[i] = nil;
    }
    [self sayLines];
}

- (void)sayLines {
    PPSampleBufferOutput *output = _sampleOutput;
    NSString *first = _lines[0], *second = _lines[1];
    const BOOL pictures = _subtitles[0] == output::Subtitles::pictures || _subtitles[1] == output::Subtitles::pictures;
    const BOOL direct = _direct, hdr = _hdrFilm, one = !direct && _overlays[0], two = !direct && _overlays[1];
    dispatch_async(dispatch_get_main_queue(), ^{
        if (one || two) _aside.brightness = hdr ? MPVEngine.subtitleBrightnessOverHDR : 1;
        [_aside say:one ? first : nil second:two ? second : nil height:_secondSubtitlePosition];
        // Until mpv has drawn its first frame, the direct output and its lines stay.
        if (!one && !two) [output say:first second:second height:_secondSubtitlePosition pictures:pictures];
    });
}

- (BOOL)viewerWantsDrawing {
    if (_subtitles[0] == output::Subtitles::styled || _subtitles[1] == output::Subtitles::styled) return YES;
    if (_presetHeld || _comparePaths || _bandsShown || _reshaped || SMPVReadShaderList(_mpv).count) return YES;
    if (_hdrFilm && [MPVEngine.hdrMode isEqual:@"SDR tone mapping"]) return YES;
    if (Text(_mpv, "interpolation") == "yes" || [_beforeDirect[@"interpolation"] isEqual:@"yes"] || Text(_mpv, "deband") == "yes") return YES;
    for (const char *key : {"brightness", "contrast", "saturation", "gamma", "hue", "video-zoom", "video-pan-x", "video-pan-y", "video-rotate"})
        if (Number(_mpv, key) != 0) return YES;
    NSDictionary *kept = MPVConfigManager.shared.savedMPVOptionOverrides, *plain = MPVEngine.filmColourOptions;
    for (NSString *key in plain) if ([kept[key] isKindOfClass:NSString.class] && ![kept[key] isEqual:plain[key]]) return YES;
    return NO;
}

/// After what is already waiting, so that the many changes of a preset count as one.
- (void)reconsiderOutput {
    if (_reconsidering || !_outputChosen) return;
    _reconsidering = YES;
    dispatch_async(_eventQueue, ^{
        _reconsidering = NO;
        [self chooseOutputOnEventQueue];
    });
}

- (void)chooseOutputOnEventQueue {
    // While mpv sets a film up, changing its output can crash it.
    if (!_mpv || _destroyed || _settingUp) return;
    const BOOL must = !_sampleOutput || _directFailed || output::mustBeDrawn(_film);
    if (must != _mustBeDrawn) {
        _mustBeDrawn = must;
        dispatch_async(dispatch_get_main_queue(), ^{
            if ([self.delegate respondsToSelector:@selector(mpvEngine:didLearnMustBeDrawn:)]) [self.delegate mpvEngine:self didLearnMustBeDrawn:must];
        });
    }
    const BOOL direct = _sampleOutput && !output::drawn(_film, [self viewerWantsDrawing], _windowWanted, _directFailed);
    if (_outputChosen && direct == _direct) return;
    // An open small window has no other picture to show.
    if (_outputChosen && _direct && _windowWanted && !_directFailed) return;

    // mpv can only change its output safely while no film uses it. In the background none does.
    int64_t track = 0;
    const BOOL showing = mpv_get_property(_mpv, "current-tracks/video/id", MPV_FORMAT_INT64, &track) >= 0 && !Text(_mpv, "current-vo").empty();
    const double at = Number(_mpv, "time-pos");
    if (showing) mpv_set_property_string(_mpv, "vid", "no");
    BOOL works = [self setOutput:direct];
    if (showing && works) works = [self showTrack:track];
    if (direct && !works) {
        [self setOutput:NO];
        if (showing) [self showTrack:track];
        _directFailed = YES;
        [self chooseOutputOnEventQueue];        // only to say so
    }
    [self watchDirectOutput];
    if (showing) [self fetchPausedPictureAt:at tries:5];
}

/// While paused, mpv often only asks its new output to draw the picture again, and the direct one passes over that.
/// The picture from before an option was undone would stay. After a seek to the same place mpv sends it properly.
- (void)fetchPausedPictureAt:(double)at tries:(int)tries {
    if (!_direct || _pictureSeen || tries <= 0) return;
    const int turn = _outputTurn;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 200 * NSEC_PER_MSEC), _eventQueue, ^{
        if (!_mpv || _destroyed || turn != _outputTurn || _pictureSeen || !_fileLoaded || _suspendedVid.length) return;
        if (Text(_mpv, "pause") != "yes" || Text(_mpv, "eof-reached") == "yes" || Text(_mpv, "current-tracks/video/id").empty()) return;
        if (!_seeking && !_starved) {
            if (fabs(Number(_mpv, "time-pos") - at) > .5) return;       // the viewer went elsewhere, and that sends one too
            const std::string place = std::to_string(at);
            const char *seek[] = {"seek", place.c_str(), "absolute+exact", NULL};
            mpv_command_async(_mpv, 0, seek);
        }
        [self fetchPausedPictureAt:at tries:tries - 1];
    });
}

- (BOOL)showTrack:(int64_t)track {
    mpv_set_property(_mpv, "vid", MPV_FORMAT_INT64, &track);
    return Number(_mpv, "current-tracks/video/id") == track;        // mpv drops the track when its output fails
}

/// iOS paces the frames of the direct output, and mpv only has to send each of them at its moment.
/// How drawn frames are timed is kept for the other output, also when it changes meanwhile.
- (void)keepPlainTiming {
    NSDictionary *plain = @{@"interpolation": @"no", @"video-sync": @"audio", @"display-fps-override": @"0", @"video-timing-offset": @"0"};
    for (NSString *key in plain) {
        const std::string value = Text(_mpv, key.UTF8String);
        mpv_set_property_string(_mpv, key.UTF8String, [plain[key] UTF8String]);
        if (!_beforeDirect[key] || Text(_mpv, key.UTF8String) != value) _beforeDirect[key] = @(value.c_str());
    }
}

- (BOOL)setOutput:(BOOL)direct {
    _outputChosen = YES;
    ++_outputTurn;
    _direct = direct;
    _pictureSeen = NO;
    if (direct) {
        _beforeDirect = [NSMutableDictionary dictionary];
        [self keepPlainTiming];
        self.smoothMotion = NO;
        _runaway.reset();
    }
    int64_t target = direct ? (int64_t)(__bridge void *)_sampleOutput : (int64_t)(__bridge void *)_metalLayer;
    mpv_set_property(_mpv, "wid", MPV_FORMAT_INT64, &target);
    mpv_set_property_string(_mpv, "avfoundation-composite-osd", "no");
    const int result = mpv_set_property_string(_mpv, "vo", direct ? "avfoundation" : "gpu-next");
    __weak MPVEngine *weakSelf = self;
    if (direct) {
        _metalLayer.onPicture = nil;
        _sampleOutput.onPicture = ^{ [weakSelf showedPictureDirectly:YES]; };
    } else {
        _sampleOutput.onPicture = nil;
        _metalLayer.onPicture = ^{ [weakSelf showedPictureDirectly:NO]; };
        // A hidden layer never gets a picture on the screen.
        IMPVMetalLayer *metal = _metalLayer;
        dispatch_async(dispatch_get_main_queue(), ^{ metal.hidden = NO; });
        for (NSString *key in _beforeDirect) mpv_set_property_string(_mpv, key.UTF8String, _beforeDirect[key].UTF8String);
        _beforeDirect = nil;
        [self updateMotionOnEventQueue];
    }
    [self shareSubtitles];
    return result >= 0;
}

- (void)showedPictureDirectly:(BOOL)direct {
    dispatch_async(_eventQueue, ^{
        if (_destroyed || direct != _direct) return;
        _pictureSeen = YES;
        dispatch_async(dispatch_get_main_queue(), ^{
            _showsDirectly = direct;
            if ([self.delegate respondsToSelector:@selector(mpvEngine:didShowPictureDirectly:)]) [self.delegate mpvEngine:self didShowPictureDirectly:direct];
        });
    });
}

/// Called whenever a frame is due soon. A film that plays without showing one goes back to being drawn.
- (void)watchDirectOutput {
    if (!_direct || _pictureSeen) return;
    const int turn = _outputTurn;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC), _eventQueue, ^{
        if (!_mpv || _destroyed || turn != _outputTurn || _pictureSeen || !_fileLoaded || _starved || _seeking || _suspendedVid.length) return;
        if (Text(_mpv, "pause") == "yes" || Text(_mpv, "current-tracks/video/id").empty()) return;
        _directFailed = YES;
        [self chooseOutputOnEventQueue];
    });
}

#pragma mark - Loading & Subtitles

- (void)loadFileWithURL:(NSURL *)url
            httpHeaders:(NSDictionary<NSString *, NSString *> *)headers
   startPositionSeconds:(NSTimeInterval)startSeconds {
    if (!url) return;
    NSString *urlString = url.isFileURL ? url.path : url.absoluteString;
    if (urlString.length == 0) return;
    ++_loadGeneration;
    _tracksKnown = false;
    self.duration = self.bufferedEnd = 0;
    self.currentTime = startSeconds;        // the length is known sooner than where mpv is
    _pickedSubtitles = nil;
    _abLoopState = 0;
    const double delay = _nextSubtitleDelay;
    _nextSubtitleDelay = 0;
    const double rate = _nextSubtitleRate > 0 ? _nextSubtitleRate : 1;
    _nextSubtitleRate = 0;
    MPVTrackChooser tracks = _nextTracks;
    _nextTracks = nil;
    const BOOL trusted = self.trustsServer;

    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        _fileLoaded = NO;
        _tracksKnown = false;
        _firstTracks = tracks;
#if TARGET_OS_IPHONE
        if (_restsAway) [self putPictureAway];
#endif
        if (_suspendedVid.length) _suspendedVid = @"auto";     // that track belonged to the last file
        _latestTimePos = startSeconds;
        _latestDuration = 0.0;
        _lengthKnown = NO;
        _latestBufferedEnd = 0.0;
        _lastTimeDispatchMediaTime = 0.0;
        // A bypass belongs to one file only. Restore before loading the next episode.
        if (_shadersBeforeGuard || _comparePaths) [self replaceShadersOnEventQueue:_shadersBeforeGuard ?: _comparePaths];
        _shadersBeforeGuard = nil;
        _guardNote = nil;
        _wantedFiles[0] = _wantedFiles[1] = nil;
        dispatch_async(dispatch_get_main_queue(), ^{
            _subtitleDelaySeconds = delay;
            _secondSubtitleDelaySeconds = 0.0;
        });

        _previousDrops=0;
        _comparePaths=nil;
        // A sound delay belongs to the headphones or speakers, so mpv keeps it, and so does the screen.
        mpv_set_property_string(_mpv,"sub-delay",[NSString stringWithFormat:@"%.3f",delay].UTF8String);
        mpv_set_property_string(_mpv,"sub-speed",[NSString stringWithFormat:@"%.6f",rate].UTF8String);
        mpv_set_property_string(_mpv,"secondary-sub-delay","0");
        mpv_set_property_string(_mpv,"ab-loop-a","no");
        mpv_set_property_string(_mpv,"ab-loop-b","no");
        [self sendHeadersOnEventQueue:headers];
        _refusedServer = NO;
        mpv_set_property_string(_mpv,"tls-verify",_checksServers && !trusted ? "yes" : "no");
        _fileHeaders=headers.copy;
        _fileAddress=url;

        if (startSeconds > 2.0) {
            NSString *startStr = [NSString stringWithFormat:@"%.2f", startSeconds];
            mpv_set_property_string(_mpv, "start", startStr.UTF8String);
        } else {
            mpv_set_property_string(_mpv, "start", "none");
        }

        [self sizeBufferOnEventQueue];
        BOOL usePreload=[_preloaded isEqualToString:urlString] && (_preloadHeaders==headers || [_preloadHeaders isEqual:headers]);
        _preloaded=nil;
        _preloadHeaders=nil;
        if (usePreload) {
            const char *next[]={"playlist-next","force",nullptr};
            if (mpv_command(_mpv,next)>=0) {
                mpv_set_property_string(_mpv,"pause","no");
                [self goOn];
                return;
            }
        }
        // A torrent on this device's own server can wait minutes for the next part without being broken, so it never times out.
        // What was downloaded is in a file there already, so mpv keeps less of it in memory.
        const BOOL torrent = [url.host isEqual:@"127.0.0.1"];
        const char *cmd[] = {"loadfile", urlString.UTF8String, "replace", torrent ? "-1" : nullptr,
                             "network-timeout=0,demuxer-max-bytes=48MiB,demuxer-max-back-bytes=16MiB", nullptr};
        mpv_command(_mpv,cmd);
        mpv_set_property_string(_mpv,"pause","no");
        [self goOn];
    });
}

- (BOOL)knowsTracks { return _tracksKnown; }
- (BOOL)waits { return _waits; }
- (void)setWaits:(BOOL)on {
    _waits = on;
    if (!on) dispatch_async(_eventQueue, ^{ [self goOn]; });
}
- (void)goOn {
    if (_heldHook && _mpv) mpv_hook_continue(_mpv, _heldHook);
    _heldHook = 0;
}

// They go with every connection mpv opens, so they are only there while it opens the file they are for.
- (void)sendHeadersOnEventQueue:(NSDictionary<NSString *, NSString *> *)headers {
    mpv_set_property_string(_mpv,"http-header-fields","");
    if (_initialAgent.length) mpv_set_property_string(_mpv,"user-agent",_initialAgent.UTF8String);
    if (!headers.count) return;
    std::vector<std::string> lines;
    for (NSString *key in headers) lines.push_back(std::string(key.UTF8String) + ": " + headers[key].UTF8String);
    std::vector<mpv_node> nodes(lines.size());
    for (size_t i = 0; i < lines.size(); i++) { nodes[i].format = MPV_FORMAT_STRING; nodes[i].u.string = const_cast<char *>(lines[i].c_str()); }
    mpv_node_list list{};
    list.num = (int)nodes.size();
    list.values = nodes.data();
    mpv_node root{};
    root.format = MPV_FORMAT_NODE_ARRAY;
    root.u.list = &list;
    mpv_set_property(_mpv, "http-header-fields", MPV_FORMAT_NODE, &root);
    NSString *agent = headers[@"User-Agent"];
    if (agent.length) mpv_set_property_string(_mpv, "user-agent", agent.UTF8String);
}

- (void)preloadURL:(NSURL *)url httpHeaders:(NSDictionary<NSString *, NSString *> *)headers {
    if (self.trustsServer || ![@[@"http",@"https"] containsObject:url.scheme.lowercaseString]) return;
    dispatch_async(_eventQueue,^{
        if (!_mpv || _destroyed || !_fileLoaded || [_preloaded isEqual:url.absoluteString]) return;
        if (_preloaded) {
            const char *clear[]={"playlist-clear",nullptr};
            if (mpv_command(_mpv,clear)<0) return;
            _preloaded=nil;
        }
        _preloadHeaders=headers.copy;
        if (!_loadingFiles.count) [self sendHeadersOnEventQueue:headers];
        const char *append[]={"loadfile",url.absoluteString.UTF8String,"append",nullptr};
        if (mpv_command(_mpv,append)>=0) _preloaded=url.absoluteString;
    });
}

static const char *const SubtitlePlaces[] = {"sid", "secondary-sid"};

- (void)showSubtitleFile:(NSURL *)url title:(NSString *)title language:(NSString *)language second:(BOOL)second {
    NSString *address = url.isFileURL ? url.path : url.absoluteString;
    if (!address.length) return;
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        _wantedFiles[second] = address;
        const NSInteger track = [self trackOfFile:address];
        mpv_set_property_string(_mpv, SubtitlePlaces[second], track ? std::to_string(track).c_str() : "no");
        if (!track && ![_loadingFiles.allValues containsObject:address]) [self loadFile:address title:title language:language];
        [self refreshTracksInternal];
    });
}

- (NSInteger)trackOfFile:(NSString *)address {
    const int count = (int)Number(_mpv, "track-list/count");
    for (int i = 0; i < count; i++) {
        const std::string track = "track-list/" + std::to_string(i) + "/";
        if (Text(_mpv, (track + "type").c_str()) == "sub" && Text(_mpv, (track + "external-filename").c_str()) == address.UTF8String)
            return (NSInteger)Number(_mpv, (track + "id").c_str());
    }
    return 0;
}

/// mpv doesn't choose it by itself, because the viewer can have chosen something else before it is there.
- (void)loadFile:(NSString *)address title:(NSString *)title language:(NSString *)language {
    const char *cmd[] = {"sub-add", address.UTF8String, "auto", title.length ? title.UTF8String : "External", language.length ? language.UTF8String : "und", nullptr};
    // What the film's host is sent is nobody else's business.
    NSURL *link = [NSURL URLWithString:address];
    const BOOL own = link.host.length && [link.host isEqual:_fileAddress.host] && [link.scheme isEqual:_fileAddress.scheme] &&
        (link.port == _fileAddress.port || [link.port isEqual:_fileAddress.port]);
    if (!_loadingFiles.count || !own) [self sendHeadersOnEventQueue:own ? _fileHeaders : nil];
    if (mpv_command_async(_mpv, ++_lastFile, cmd) < 0) return;
    const uint64_t file = _lastFile;
    _loadingFiles[@(file)] = address;
    // mpv itself would wait a minute, and with a torrent forever. It answers that it failed once it was stopped.
    __weak MPVEngine *weak = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, playback::subtitlePatience * (int64_t)NSEC_PER_SEC), _eventQueue, ^{
        MPVEngine *me = weak;
        if (me && me->_mpv && !me->_destroyed && me->_loadingFiles[@(file)]) mpv_abort_async_command(me->_mpv, file);
    });
}

- (void)fileCame:(NSNumber *)command worked:(BOOL)worked {
    NSString *address = _loadingFiles[command];
    [_loadingFiles removeObjectForKey:command];
    if (!_loadingFiles.count && _preloaded) [self sendHeadersOnEventQueue:_preloadHeaders];
    if (!address) return;
    const NSInteger track = worked ? [self trackOfFile:address] : 0;
    for (int i = 0; i < 2; i++) {
        if (![address isEqual:_wantedFiles[i]]) continue;
        if (track) {
            mpv_set_property_string(_mpv, SubtitlePlaces[i], std::to_string(track).c_str());
            continue;
        }
        _wantedFiles[i] = nil;
        dispatch_async(dispatch_get_main_queue(), ^{
            if ([self.delegate respondsToSelector:@selector(mpvEngine:didMissSubtitleFile:)]) [self.delegate mpvEngine:self didMissSubtitleFile:i == 1];
        });
    }
    if (track) [self refreshTracksInternal];
}

#pragma mark - Event Drain

- (void)drainEventsInternal {
    if (!_mpv || _destroyed) return;
    while (true) {
        mpv_event *ev = mpv_wait_event(_mpv, 0);
        if (ev && ev->event_id != MPV_EVENT_NONE) {
            [self processEvent:ev];
            continue;
        }
        if (_wakeupBox) {
            _wakeupBox->drainScheduled.store(false, std::memory_order_release);
        }
        ev = mpv_wait_event(_mpv, 0);
        if (!ev || ev->event_id == MPV_EVENT_NONE) {
            break;
        }
        if (_wakeupBox) {
            _wakeupBox->drainScheduled.store(true, std::memory_order_release);
        }
        [self processEvent:ev];
    }
}

- (void)processEvent:(mpv_event *)ev {
    switch (ev->event_id) {
        case MPV_EVENT_COMMAND_REPLY:
            if (ev->reply_userdata > kFirstFile) [self fileCame:@(ev->reply_userdata) worked:ev->error >= 0];
            break;
        case MPV_EVENT_FILE_LOADED: {
            [self forgetInterlacing];
            _fileLoaded = YES;
            _endDelivered = NO;
            _settingUp = NO;
            [self learnSubtitles];
            // It only tells of changes, and the last episode may have been exactly as long.
            double length = 0;
            if (_lengthKnown && mpv_get_property(_mpv, "duration", MPV_FORMAT_DOUBLE, &length) >= 0 && length > 0) _latestDuration = length;
            // Loaded comes before the first picture. Say so first, or the spinner blinks.
            int seeking = 0;
            mpv_get_property(_mpv, "seeking", MPV_FORMAT_FLAG, &seeking);
            _seeking = seeking;
            [self reportWaiting];
            _lastTimeDispatchMediaTime = 0.0;
            [self updateHDRTarget];
            [self refreshTracksInternal];
            [self refreshChaptersInternal];
            [self rewriteLoadedShadersToFP16OnEventQueue];
            self.selectedShaders=[[self currentGLSLShaderPathsOnEventQueue] valueForKey:@"lastPathComponent"];
            [self evaluateSmartShaderGuardOnEventQueue];
            [self updateNoiseOnEventQueue];
            [self syncShaderTurboOnEventQueue];
            dispatch_async(dispatch_get_main_queue(), ^{
                if ([self.delegate respondsToSelector:@selector(mpvEngineDidStartPlayback:)]) {
                    [self.delegate mpvEngineDidStartPlayback:self];
                }
            });
            break;
        }
        case MPV_EVENT_VIDEO_RECONFIG: {
            [self learnFilm];
            [self updateHDRTarget];
            [self evaluateSmartShaderGuardOnEventQueue];
            [self updateNoiseOnEventQueue];
            break;
        }
        case MPV_EVENT_HOOK: {
            auto *hook = static_cast<mpv_event_hook *>(ev->data);
            _settingUp = NO;
            const BOOL early = !strcmp(hook->name, "on_preloaded");
            if (early) {
                _tracksKnown = true;
                _lengthKnown = Number(_mpv, "duration") > 0;
                [self chooseBeforeFirstPicture];
            }
            // An output left by the last film can't be changed any more at this point.
            else if (Text(_mpv, "current-vo").empty()) [self learnSubtitles];
            _settingUp = YES;
            _heldHook = hook->id;
            if (!early || !_waits) [self goOn];
            break;
        }
        case MPV_EVENT_PLAYBACK_RESTART: {
            [self watchDirectOutput];
            [self hidePicture];
            const BOOL slow = !_decodingKnown && Text(_mpv, "hwdec-current") == "no" && Number(_mpv, "video-params/h") >= 720;
            _decodingKnown = YES;
            dispatch_async(dispatch_get_main_queue(), ^{
                if ([self.delegate respondsToSelector:@selector(mpvEngineDidShowPicture:)]) [self.delegate mpvEngineDidShowPicture:self];
                if (slow && [self.delegate respondsToSelector:@selector(mpvEngineIsDecodingSlowly:)]) [self.delegate mpvEngineIsDecodingSlowly:self];
            });
            break;
        }
        case MPV_EVENT_SEEK: {
            _lastTimeDispatchMediaTime = 0.0;
            _runaway.reset();
            double pos = _latestTimePos;
            dispatch_async(dispatch_get_main_queue(), ^{
                if ([self.delegate respondsToSelector:@selector(mpvEngine:didSeekToTime:)]) {
                    [self.delegate mpvEngine:self didSeekToTime:pos];
                }
            });
            break;
        }
        case MPV_EVENT_END_FILE: {
            auto *endEv = static_cast<mpv_event_end_file *>(ev->data);
            NSString *reason = @"unknown";
            const int failure = endEv ? endEv->error : 0;
            _settingUp = NO;
            if (endEv) {
                switch (endEv->reason) {
                    case MPV_END_FILE_REASON_EOF: reason = @"eof"; break;
                    case MPV_END_FILE_REASON_STOP: reason = @"stop"; break;
                    case MPV_END_FILE_REASON_QUIT: reason = @"quit"; break;
                    case MPV_END_FILE_REASON_REDIRECT: reason = @"redirect"; break;
                    case MPV_END_FILE_REASON_ERROR: reason = @"error"; break;
                }
            }
            if ([reason isEqual:@"eof"]) {
                [self reportEndOnce];
                break;
            }
            // mpv hands out its log after everything else, and only the log says that a server wasn't trusted.
            dispatch_async(_eventQueue, ^{
                NSError *err = failure >= 0 ? nil :
                    [NSError errorWithDomain:@"PPlay" code:_refusedServer ? MPVEngineUntrustedServer : failure
                                    userInfo:@{NSLocalizedDescriptionKey: @(mpv_error_string(failure))}];
                dispatch_async(dispatch_get_main_queue(), ^{
                    if ([self.delegate respondsToSelector:@selector(mpvEngine:didEndPlaybackWithReason:error:)]) {
                        [self.delegate mpvEngine:self didEndPlaybackWithReason:reason error:err];
                    }
                });
            });
            break;
        }
        case MPV_EVENT_PROPERTY_CHANGE: {
            auto *prop = static_cast<mpv_event_property *>(ev->data);
            if (!prop || !prop->name) break;
            if (ev->reply_userdata >= kLines) [self changeLine:(int)(ev->reply_userdata - kLines) to:prop];
            else [self handlePropertyEvent:prop];
            break;
        }
        case MPV_EVENT_LOG_MESSAGE: {
            auto *log = static_cast<mpv_event_log_message *>(ev->data);
            if (log && log->text) {
                NSString *msg = [NSString stringWithUTF8String:log->text];
                NSString *lvl = [NSString stringWithUTF8String:log->level ?: "info"];
                // The end of the file only says that it couldn't be opened. FFmpeg says why here.
                if (!_fileLoaded && ([msg containsString:@"certificate failed verification"] ||
                                     [msg containsString:@"certificate's owner does not match"])) _refusedServer = YES;
                if (_logFileHandle && _logBytesWritten < 131072) {
                    NSString *line = [NSString stringWithFormat:@"[%@] %s: %@", lvl, log->prefix ?: "mpv", msg];
                    NSData *d = [line dataUsingEncoding:NSUTF8StringEncoding];
                    if (d.length > 0) {
                        @try {
                            [_logFileHandle writeData:d];
                        } @catch (__unused NSException *ex) {}
                        _logBytesWritten += d.length;
                        if (_logBytesWritten >= 131072) {
                            [_logFileHandle closeFile];
                            _logFileHandle = nil;
                        }
                    }
                }
                if ([self.delegate respondsToSelector:@selector(mpvEngine:didReceiveLogMessage:level:)]) {
                    dispatch_async(dispatch_get_main_queue(), ^{
                        [self.delegate mpvEngine:self didReceiveLogMessage:msg level:lvl];
                    });
                }
            }
            break;
        }
        default:
            break;
    }
}

// keep-open=always can pause on the last frame without an END_FILE event.
- (void)reportEndOnce {
    if (!_fileLoaded || _endDelivered) return;
    _endDelivered = YES;
    for (NSString *__strong &line : _lines) if (line) line = @"";
    [self sayLines];
    uint64_t generation = _loadGeneration.load();
    dispatch_async(dispatch_get_main_queue(), ^{
        if (_loadGeneration.load() != generation || _destroyed) return;
        if ([self.delegate respondsToSelector:@selector(mpvEngine:didEndPlaybackWithReason:error:)])
            [self.delegate mpvEngine:self didEndPlaybackWithReason:@"eof" error:nil];
    });
}

- (void)reportWaiting {
    const BOOL waiting = _starved || _seeking;
    if (waiting == _waiting) return;
    _waiting = waiting;
    if (!waiting) [self watchDirectOutput];
    dispatch_async(dispatch_get_main_queue(), ^{
        if ([self.delegate respondsToSelector:@selector(mpvEngine:didUpdateWaiting:)]) [self.delegate mpvEngine:self didUpdateWaiting:waiting];
    });
}

/// There is none between two lines, and after a seek mpv doesn't know it yet.
- (void)changeLine:(int)place to:(mpv_event_property *)prop {
    if (!_overlays[place]) return;
    NSString *line = (prop->format == MPV_FORMAT_STRING ? @(*(char **)prop->data) : nil) ?: @"";
    // Our drawing reads tags, and takes each line as one of its own, from below.
    if (_overlaysPlain[place]) line = [[line stringByReplacingOccurrencesOfString:@"{" withString:@"\\{"] stringByReplacingOccurrencesOfString:@"\n" withString:@"\\N"];
    _lines[place] = line;
    [self sayLines];
}

- (void)handlePropertyEvent:(mpv_event_property *)prop {
    NSString *name = [NSString stringWithUTF8String:prop->name];
    if ([name isEqual:@"eof-reached"] && prop->format == MPV_FORMAT_FLAG && prop->data) {
        // A film without sound, or whose sound is over, has nothing left to play as soon as its picture is put away.
        const BOOL onlyPutAway = _suspendedVid.length && fabs(_latestTimePos - _putAwayAt) < 1;
        if (!*(int *)prop->data) _endDelivered = NO;
        else if (!onlyPutAway) [self reportEndOnce];
    } else if ([name isEqual:@"seeking"] || [name isEqual:@"paused-for-cache"]) {
        // Neither has a value between films.
        const BOOL on = prop->format == MPV_FORMAT_FLAG && prop->data && *(int *)prop->data;
        if ([name isEqual:@"seeking"]) _seeking = on; else _starved = on;
        [self reportWaiting];
    } else if ([name isEqualToString:@"pause"] && prop->format == MPV_FORMAT_FLAG && prop->data) {
        BOOL paused = (*(int *)prop->data) != 0;
        if (!paused) [self watchDirectOutput];
        _lastTimeDispatchMediaTime = 0.0;
        dispatch_async(dispatch_get_main_queue(), ^{
            self.paused = paused;
            if ([self.delegate respondsToSelector:@selector(mpvEngine:didUpdatePauseState:)]) {
                [self.delegate mpvEngine:self didUpdatePauseState:paused];
            }
        });
    } else if ([name isEqualToString:@"time-pos"] && prop->format == MPV_FORMAT_DOUBLE && prop->data) {
        _latestTimePos = *(double *)prop->data;
        CFTimeInterval now = CACurrentMediaTime();
        if (self.smoothMotion && _runaway.racing(now, _latestTimePos, self.playbackSpeed)) [self stopSmoothMotionAt:_runaway.place()];
        if (now - _paceChecked >= 2) [self watchPaceAt:now];
        if (now - _lastTimeDispatchMediaTime >= 0.25) {
            if (now - _interlaceChecked >= 1 && !_interlaceChosen && !_fixesInterlacing) {
                _interlaceChecked = now;
                int interlaced = 0;
                mpv_get_property(_mpv, "video-frame-info/interlaced", MPV_FORMAT_FLAG, &interlaced);
                [self watchInterlacing:interlaced];
            }
            [self reportTime];
        }
    } else if ([name isEqualToString:@"duration"] && prop->format == MPV_FORMAT_DOUBLE && prop->data) {
        if (!_lengthKnown) return;
        BOOL durationArrived = _latestDuration <= 0;
        _latestDuration = *(double *)prop->data;
        if (durationArrived && _latestDuration>0 && _fileLoaded) [self refreshChaptersInternal];
        double d = _latestDuration;
        dispatch_async(dispatch_get_main_queue(), ^{
            self.duration = d;
            if ([self.delegate respondsToSelector:@selector(mpvEngine:didUpdateTime:duration:bufferedEnd:)]) {
                [self.delegate mpvEngine:self didUpdateTime:self.currentTime duration:d bufferedEnd:self.bufferedEnd];
            }
        });
    } else if ([name isEqualToString:@"demuxer-cache-duration"] && prop->format == MPV_FORMAT_DOUBLE && prop->data) {
        double cacheDur = *(double *)prop->data;
        double est = _latestTimePos + cacheDur;
        _latestBufferedEnd = (_latestDuration > 0) ? MIN(_latestDuration, est) : est;
        // While the film stands still its time doesn't change, but more of it comes in.
        if (_fileLoaded && !_seeking && CACurrentMediaTime() - _lastTimeDispatchMediaTime >= 1) [self reportTime];
    } else if ([name isEqualToString:@"speed"] && prop->format == MPV_FORMAT_DOUBLE && prop->data) {
        double spd = *(double *)prop->data;
        dispatch_async(dispatch_get_main_queue(), ^{
            _playbackSpeed = spd;
        });
    } else if ([name isEqualToString:@"volume"] && prop->format == MPV_FORMAT_DOUBLE && prop->data) {
        double vol = *(double *)prop->data;
        dispatch_async(dispatch_get_main_queue(), ^{
            // It says 100 while the sound options add the rest.
            if (_volumePercent <= 100 || vol < 99.9) _volumePercent = vol;
        });
    } else if ([name isEqualToString:@"track-list/count"]) {
        [self refreshTracksInternal];
    } else if ([name isEqualToString:@"chapter-list/count"]) {
        [self refreshChaptersInternal];
    } else if ([name hasSuffix:@"/codec"] || [name isEqual:@"current-tracks/sub/id"]) {
        if (_fileLoaded) [self learnSubtitles];
    }
}

- (void)reportTime {
    _lastTimeDispatchMediaTime = CACurrentMediaTime();
    const double t = _latestTimePos, dur = _latestDuration, buf = _latestBufferedEnd;
    dispatch_async(dispatch_get_main_queue(), ^{
        self.currentTime = t;
        self.duration = dur;
        self.bufferedEnd = buf;
        if ([self.delegate respondsToSelector:@selector(mpvEngine:didUpdateTime:duration:bufferedEnd:)]) {
            [self.delegate mpvEngine:self didUpdateTime:t duration:dur bufferedEnd:buf];
        }
    });
}

- (NSArray<MPVTrackInfo *> *)readTracks {
    int64_t count = 0;
    if (mpv_get_property(_mpv, "track-list/count", MPV_FORMAT_INT64, &count) < 0) return nil;

    NSMutableArray<MPVTrackInfo *> *tracks = [NSMutableArray array];
    for (int64_t i = 0; i < count; i++) {
        const std::string track = "track-list/" + std::to_string(i) + "/";
        auto text = [&](const char *name) -> NSString * {
            return [NSString stringWithUTF8String:Text(_mpv, (track + name).c_str()).c_str()] ?: @"";
        };
        auto whether = [&](const char *name) -> BOOL { return Text(_mpv, (track + name).c_str()) == "yes"; };

        MPVTrackInfo *info = [MPVTrackInfo new];
        NSString *type = text("type");
        if ([type isEqualToString:@"video"]) info.type = MPVTrackTypeVideo;
        else if ([type isEqualToString:@"audio"]) info.type = MPVTrackTypeAudio;
        else if ([type isEqualToString:@"sub"]) info.type = MPVTrackTypeSub;
        else continue;
        info.trackId = (NSInteger)Number(_mpv, (track + "id").c_str());
        info.title = text("title");
        info.language = text("lang");
        info.codec = text("codec");
        info.profile = text("codec-profile");
        info.channels = (NSInteger)Number(_mpv, (track + "demux-channel-count").c_str());
        const BOOL selected = whether("selected"), isSecond = selected && Number(_mpv, (track + "main-selection").c_str()) > 0;
        info.selected = selected && !isSecond;
        info.second = isSecond;
        info.isExternal = whether("external");
        if (info.isExternal) info.path = text("external-filename");
        info.forced = whether("forced");
        info.usual = whether("default");
        [tracks addObject:info];
    }
    return tracks;
}

- (void)refreshTracksInternal {
    NSArray<MPVTrackInfo *> *tracks = _mpv ? [self readTracks] : nil;
    if (!tracks) return;
    NSArray<MPVTrackInfo *> *vTracks = Only(tracks, MPVTrackTypeVideo), *aTracks = Only(tracks, MPVTrackTypeAudio),
        *sTracks = Only(tracks, MPVTrackTypeSub);

    dispatch_async(dispatch_get_main_queue(), ^{
        self.videoTracks = vTracks;
        self.audioTracks = aTracks;
        self.subtitleTracks = sTracks;
        if ([self.delegate respondsToSelector:@selector(mpvEngineDidUpdateTracks:)]) {
            [self.delegate mpvEngineDidUpdateTracks:self];
        }
    });
}

- (void)refreshChaptersInternal {
    if (!_mpv) return;
    int64_t count = 0;
    if (mpv_get_property(_mpv, "chapter-list/count", MPV_FORMAT_INT64, &count) < 0) return;

    double dur = 0;
    mpv_get_property(_mpv, "duration", MPV_FORMAT_DOUBLE, &dur);

    NSMutableArray<MPVChapterInfo *> *list = [NSMutableArray array];
    for (int64_t i = 0; i < count; i++) {
        NSString *prefix = [NSString stringWithFormat:@"chapter-list/%lld", i];
        double start = 0;
        mpv_get_property(_mpv, [prefix stringByAppendingString:@"/time"].UTF8String, MPV_FORMAT_DOUBLE, &start);
        char *titleC = mpv_get_property_string(_mpv, [prefix stringByAppendingString:@"/title"].UTF8String);
        NSString *title = titleC ? [NSString stringWithUTF8String:titleC] : [NSString stringWithFormat:@"Chapter %lld", i + 1];
        if (titleC) mpv_free(titleC);

        MPVChapterInfo *ch = [[MPVChapterInfo alloc] init];
        ch.index = (NSInteger)i;
        ch.title = title;
        ch.startSeconds = start;
        [list addObject:ch];
    }

    for (NSUInteger i = 0; i < list.count; i++) {
        if (i + 1 < list.count) {
            list[i].endSeconds = list[i + 1].startSeconds;
        } else {
            list[i].endSeconds = dur > list[i].startSeconds ? dur : list[i].startSeconds;
        }
    }

    dispatch_async(dispatch_get_main_queue(), ^{
        self.chapters = [list copy];
        if ([self.delegate respondsToSelector:@selector(mpvEngineDidUpdateChapters:)]) {
            [self.delegate mpvEngineDidUpdateChapters:self];
        }
    });
}

#pragma mark - Transport & Controls

- (void)play {
#if TARGET_OS_IPHONE
    const BOOL unseen = !_smallWindow && UIApplication.sharedApplication.applicationState == UIApplicationStateBackground;
#endif
    dispatch_async(_eventQueue, ^{
#if TARGET_OS_IPHONE
        // From the lock screen, only the sound goes on.
        if (unseen && _restsAway && _mpv && !_destroyed) [self putPictureAway];
#endif
        int flag = 0;
        if (_mpv && !_destroyed) mpv_set_property_async(_mpv, 0, "pause", MPV_FORMAT_FLAG, &flag);
    });
}

- (void)pause {
    dispatch_async(_eventQueue, ^{
        int flag = 1;
        if (_mpv && !_destroyed) mpv_set_property_async(_mpv, 0, "pause", MPV_FORMAT_FLAG, &flag);
    });
}

- (void)togglePause {
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        const char *cmd[] = {"cycle", "pause", nullptr};
        mpv_command_async(_mpv, 0, cmd);
    });
}

- (void)stop {
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        const char *cmd[] = {"stop", nullptr};
        mpv_command_async(_mpv, 0, cmd);
    });
}

// MPVKit's MoltenVK output only reads the layer's size when the video's own shape changes, and mpv's
// resize command exists on Android alone. So change the shape by a few parts in ten thousand, too little
// to see. Each time by another amount, because mpv only looks at the last of several quick changes, and
// that must not be what it had before. The option is file-local: the next film starts without it.
- (void)layerDidResize {
    dispatch_async(_eventQueue, ^{
        double aspect = 0;
        if (!_mpv || _destroyed || _direct) return;
        [self planOnEventQueue];
        // With no picture yet, mpv reads the size when the first one arrives.
        if (mpv_get_property(_mpv, "video-params/aspect", MPV_FORMAT_DOUBLE, &aspect) < 0 || aspect <= 0) return;
        _nudge = _nudge % 16 + 1;
        aspect *= 1 + (_nudge > 8 ? 8 - _nudge : _nudge) * .00005;
        mpv_set_property_async(_mpv, 0, "file-local-options/video-aspect-override", MPV_FORMAT_DOUBLE, &aspect);
    });
}

- (void)seekToSeconds:(NSTimeInterval)seconds exact:(BOOL)exact {
    NSString *pos = [NSString stringWithFormat:@"%.3f", MAX(0.0, seconds)];
    const char *mode = exact ? "absolute+exact" : "absolute+keyframes";
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        const char *cmd[] = {"seek", pos.UTF8String, mode, nullptr};
        mpv_command_async(_mpv, 0, cmd);
    });
}

- (void)reloadSound {
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        const char *cmd[] = {"ao-reload", nullptr};
        mpv_command_async(_mpv, 0, cmd);
    });
}

- (void)seekRelativeSeconds:(NSTimeInterval)delta {
    NSString *d = [NSString stringWithFormat:@"%.2f", delta];
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        const char *cmd[] = {"seek", d.UTF8String, "relative", nullptr};
        mpv_command_async(_mpv, 0, cmd);
    });
}

- (void)frameStepForward {
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        const char *cmd[] = {"frame-step", nullptr};
        mpv_command_async(_mpv, 0, cmd);
    });
}

- (void)frameStepBackward {
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        const char *cmd[] = {"frame-back-step", nullptr};
        mpv_command_async(_mpv, 0, cmd);
    });
}

- (void)toggleABLoop {
    const NSInteger state = _abLoopState = (_abLoopState + 1) % 3;
    dispatch_async(_eventQueue, ^{
        const double now = _latestTimePos;
        if (state == 1) _loopFrom = now;
        else if (state == 2) {
            const double other = _loopFrom, from = MIN(other, now);
            _loopFrom = from;
            _loopTo = MAX(MAX(other, now), from + .5);       // the same moment twice would freeze the picture
        }
        dispatch_async(dispatch_get_main_queue(), ^{
            [self applyLoop];
            // mpv has already played past the end point by now, and would carry on from there.
            if (state == 2) [self seekToSeconds:_loopFrom exact:YES];
        });
    });
}
- (void)applyLoop {
    const BOOL on = _abLoopState == 2 && !_loopSuspended;
    [self setStringOption:on ? [NSString stringWithFormat:@"%.3f", _loopFrom.load()] : @"no" forKey:@"ab-loop-a" persist:NO];
    [self setStringOption:on ? [NSString stringWithFormat:@"%.3f", _loopTo.load()] : @"no" forKey:@"ab-loop-b" persist:NO];
}
- (void)suspendLoop:(BOOL)suspended {
    if (_loopSuspended.exchange(suspended) == suspended || _abLoopState != 2) return;
    [self applyLoop];
    if (!suspended && self.currentTime > _loopTo) [self seekToSeconds:_loopFrom exact:YES];
}
- (NSTimeInterval)loopStart { return self.loopFileEnabled ? 0 : _abLoopState == 2 ? _loopFrom.load() : -1; }

#pragma mark - Track & Chapter Selection

- (void)selectVideoTrackId:(NSInteger)trackId {
    NSString *val = trackId > 0 ? [@(trackId) stringValue] : @"no";
    [self setStringOption:val forKey:@"vid" persist:NO];
    dispatch_async(_eventQueue, ^{ [self refreshTracksInternal]; });
}

- (void)selectAudioTrackId:(NSInteger)trackId {
    MPVTrackInfo *picked=TrackNumbered(self.audioTracks,trackId);
    if (picked && self.onPick) self.onPick(MPVTrackTypeAudio,NO,picked);
    NSString *val = trackId > 0 ? [@(trackId) stringValue] : @"no";
    [self setStringOption:val forKey:@"aid" persist:NO];
    dispatch_async(_eventQueue, ^{ [self refreshTracksInternal]; });
}

- (void)selectSubtitleTrackId:(NSInteger)trackId {
    dispatch_async(_eventQueue, ^{ _wantedFiles[0] = nil; });
    _pickedSubtitles=TrackNumbered(self.subtitleTracks,trackId);
    if ((_pickedSubtitles || trackId<=0) && self.onPick) self.onPick(MPVTrackTypeSub,NO,_pickedSubtitles);
    NSString *val = trackId > 0 ? [@(trackId) stringValue] : @"no";
    [self setStringOption:val forKey:@"sid" persist:NO];
    dispatch_async(_eventQueue, ^{ [self refreshTracksInternal]; });
}

- (void)selectSecondarySubtitleTrackId:(NSInteger)trackId {
    MPVTrackInfo *picked=TrackNumbered(self.subtitleTracks,trackId);
    if ((picked || trackId<=0) && self.onPick) self.onPick(MPVTrackTypeSub,YES,picked);
    NSString *val = trackId > 0 ? [@(trackId) stringValue] : @"no";
    dispatch_async(_eventQueue, ^{ _wantedFiles[1] = nil; });
    [self setStringOption:val forKey:@"secondary-sid" persist:NO];
    dispatch_async(_eventQueue, ^{ [self refreshTracksInternal]; });
}

- (void)jumpToChapterIndex:(NSInteger)index {
    if (index < 0 || index >= (NSInteger)self.chapters.count) return;
    MPVChapterInfo *ch = self.chapters[index];
    [self seekToSeconds:ch.startSeconds exact:YES];
}

#pragma mark - Runtime Options, Shaders & Profiles

- (void)setPlaybackSpeed:(double)speed pitchCorrected:(BOOL)pitchCorrected {
    double clamped = MAX(0.25, MIN(4.0, speed));
    _playbackSpeed = clamped;
    [self setDoubleOption:clamped forKey:@"speed" persist:NO];
    [self setFlagOption:pitchCorrected forKey:@"audio-pitch-correction" persist:NO];
}

- (void)setVolumePercent:(double)percent {
    double clamped = MAX(0.0, MIN(130.0, percent));
    _volumePercent = clamped;
    const BOOL own = [NSUserDefaults.standardUserDefaults boolForKey:@"UseLegacyAudio"];
    [self setDoubleOption:own ? clamped : MIN(100., clamped) forKey:@"volume" persist:NO];
}

- (void)setSubtitleDelaySeconds:(double)delay {
    _subtitleDelaySeconds = delay;
    [self setDoubleOption:delay forKey:@"sub-delay" persist:NO];
}

- (void)setSubtitleRate:(double)rate { [self setDoubleOption:rate forKey:@"sub-speed" persist:NO]; }

- (void)hearWith:(PPEar *)ear {
    dispatch_async(_eventQueue, ^{
        double place = 0, speed = 1;
        if (!_mpv || _destroyed || mpv_get_property(_mpv, "audio-pts", MPV_FORMAT_DOUBLE, &place) < 0) return;
        if (mpv_get_property(_mpv, "speed", MPV_FORMAT_DOUBLE, &speed) < 0) return;
        [PPSound hearWith:ear at:place speed:speed];
    });
}

- (void)setSubtitleScale:(double)scale {
    _subtitleStyle.scale = MAX(0.2, MIN(3.0, scale));
    [_sampleOutput.text setStyle:_subtitleStyle];
    [_aside setStyle:_subtitleStyle];
    [self setDoubleOption:_subtitleStyle.scale forKey:@"sub-scale" persist:NO];
    [self setDoubleOption:_subtitleStyle.scale * MPVSecondSubtitleSize forKey:@"secondary-sub-scale" persist:NO];
    dispatch_async(_eventQueue, ^{ if (_mpv && !_destroyed) [self letSizeCount]; });
}

- (void)setSubtitlePosition:(NSInteger)pos {
    NSInteger clamped = MAX(0, MIN(150, pos));
    [self setStringOption:[@(clamped) stringValue] forKey:@"sub-pos" persist:NO];
}

- (void)setSubtitleVisible:(BOOL)visible {
    BOOL changed = _subtitleVisible != visible;
    _subtitleVisible = visible;
    if (changed && self.onPick) {
        MPVTrackInfo *shown = _pickedSubtitles;
        if (!shown) for (MPVTrackInfo *track in self.subtitleTracks) if (track.selected) shown = track;
        if (!visible || shown) self.onPick(MPVTrackTypeSub,NO,visible ? shown : nil);
    }
    [self visibilityChanged];
}
- (void)visibilityChanged {
    dispatch_async(_eventQueue, ^{ if (_mpv && !_destroyed) [self shareSubtitles]; });
}
- (void)setSecondSubtitlesHidden:(BOOL)hidden {
    _secondSubtitlesHidden = hidden;
    [self visibilityChanged];
}

- (void)setSecondarySubtitlePosition:(NSInteger)pos {
    NSInteger clamped = MAX(0, MIN(100, pos));
    if (clamped == _secondSubtitlePosition) return;
    _secondSubtitlePosition = clamped;
    [self setDoubleOption:(double)clamped forKey:@"secondary-sub-pos" persist:NO];
    dispatch_async(_eventQueue, ^{ if (_mpv && !_destroyed) [self sayLines]; });
}

- (void)setSecondarySubtitleDelaySeconds:(double)delay {
    _secondSubtitleDelaySeconds = delay;
    [self setDoubleOption:delay forKey:@"secondary-sub-delay" persist:NO];
}

- (void)setAudioDelaySeconds:(double)delay {
    _audioDelaySeconds = delay;
    [self setDoubleOption:delay + _outputDelaySeconds forKey:@"audio-delay" persist:NO];
}
- (void)setOutputDelaySeconds:(double)delay {
    if (_outputDelaySeconds == delay) return;
    _outputDelaySeconds = delay;
    [self setAudioDelaySeconds:_audioDelaySeconds];
}

+ (double)subtitleBrightnessOverHDR {
    const double saved=[NSUserDefaults.standardUserDefaults doubleForKey:@"SubtitleBrightnessOverHDR"];
    return saved>0 ? MAX(.2,MIN(1,saved)) : 1;
}
+ (void)setSubtitleBrightnessOverHDR:(double)part { [NSUserDefaults.standardUserDefaults setDouble:part forKey:@"SubtitleBrightnessOverHDR"]; }
- (void)applySubtitleBrightness {
    const double part=MPVEngine.subtitleBrightnessOverHDR;
    NSString *peak=part>=.995 ? @"sdr" : [NSString stringWithFormat:@"%.0f",MAX(10,part*203)];
    [self setStringOption:peak forKey:@"sub-hdr-peak" persist:NO];
    [self setStringOption:peak forKey:@"image-subs-hdr-peak" persist:NO];
}

- (void)moveSubtitlesTo:(NSInteger)pos covered:(NSInteger)covered {
    if (_subtitleStyle.pos == pos && _subtitleStyle.covered == covered) return;
    MPVSubtitleStyle *style = [_subtitleStyle copy];
    style.pos = pos;
    style.covered = covered;
    _subtitleStyle = style;
    [_sampleOutput.text setStyle:style];
    [_aside setStyle:style];
    dispatch_async(_eventQueue, ^{ if (_mpv && !_destroyed) [self letSizeCount]; });
}

- (void)applySubtitleStyle:(MPVSubtitleStyle *)style {
    if (!style) return;
    _subtitleStyle = [style copy];
    [_sampleOutput.text setStyle:_subtitleStyle];
    [_aside setStyle:_subtitleStyle];
    // Register any custom fonts once per session (re-scanned only in Font Picker)
    [[MPVConfigManager shared] registerCustomFontsOnce];

    NSString *fontVal = style.fontFamily.length > 0 ? style.fontFamily : @"sans-serif";
    NSString *textColor = [MPVSubtitleStyle mpvColorStringFromHex:style.textColorHex alpha:style.textOpacity];
    NSString *borderColor = [MPVSubtitleStyle mpvColorStringFromHex:style.borderColorHex alpha:style.borderOpacity];
    NSString *backColor = [MPVSubtitleStyle mpvColorStringFromHex:style.backColorHex alpha:style.backOpacity];

    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        mpv_set_property_string(_mpv, "sub-font", fontVal.UTF8String);
        mpv_set_property_string(_mpv, "sub-bold", style.bold ? "yes" : "no");
        mpv_set_property_string(_mpv, "sub-italic", style.italic ? "yes" : "no");
        mpv_set_property_string(_mpv, "sub-color", textColor.UTF8String);
        mpv_set_property_string(_mpv, "sub-border-style", (style.borderStyle.length ? style.borderStyle : @"outline-and-shadow").UTF8String);
        mpv_set_property_string(_mpv, "sub-border-color", borderColor.UTF8String);
        mpv_set_property_string(_mpv, "sub-back-color", backColor.UTF8String);
        mpv_set_property_string(_mpv, "sub-align-x", (style.alignX.length ? style.alignX : @"center").UTF8String);
        mpv_set_property_string(_mpv, "sub-align-y", (style.alignY.length ? style.alignY : @"bottom").UTF8String);
        mpv_set_property_string(_mpv, "sub-use-margins", style.useMargins ? "yes" : "no");
        mpv_set_property_string(_mpv, "sub-ass-force-margins", style.useMargins ? "yes" : "no");
        mpv_set_property_string(_mpv, "blend-subtitles", (style.blendSubtitles.length ? style.blendSubtitles : @"no").UTF8String);
        mpv_set_property_string(_mpv, "sub-fix-timing", style.fixTiming ? "yes" : "no");
        mpv_set_property_string(_mpv, "sub-gray", style.pgsGray ? "yes" : "no");

        double fontSize = style.fontSize;
        double second = style.scale * MPVSecondSubtitleSize;
        double spacing = style.spacing;
        double borderSize = style.borderSize;
        double shadowOffset = style.shadowOffset;
        double blur = style.blur;
        int64_t pos = (int64_t)style.pos;
        int64_t marginY = (int64_t)style.marginY;
        int64_t marginX = (int64_t)style.marginX;
        double gauss = style.pgsGauss;

        mpv_set_property(_mpv, "sub-font-size", MPV_FORMAT_DOUBLE, &fontSize);
        mpv_set_property(_mpv, "secondary-sub-scale", MPV_FORMAT_DOUBLE, &second);
        mpv_set_property(_mpv, "sub-spacing", MPV_FORMAT_DOUBLE, &spacing);
        mpv_set_property(_mpv, "sub-border-size", MPV_FORMAT_DOUBLE, &borderSize);
        mpv_set_property(_mpv, "sub-shadow-offset", MPV_FORMAT_DOUBLE, &shadowOffset);
        mpv_set_property(_mpv, "sub-blur", MPV_FORMAT_DOUBLE, &blur);
        mpv_set_property(_mpv, "sub-pos", MPV_FORMAT_INT64, &pos);
        mpv_set_property(_mpv, "sub-margin-y", MPV_FORMAT_INT64, &marginY);
        mpv_set_property(_mpv, "sub-margin-x", MPV_FORMAT_INT64, &marginX);
        mpv_set_property(_mpv, "sub-gauss", MPV_FORMAT_DOUBLE, &gauss);
        [self letSizeCount];
        if (_fileLoaded) [self shareSubtitles];
    });
}

- (void)setVideoRotationDegrees:(NSInteger)degrees {
    NSInteger norm = ((degrees % 360) + 360) % 360;
    _videoRotationDegrees = norm;
    [self setStringOption:[@(norm) stringValue] forKey:@"video-rotate" persist:NO];
}

- (void)setLoopFileEnabled:(BOOL)enabled {
    _loopFileEnabled = enabled;
    [self setStringOption:(enabled ? @"inf" : @"no") forKey:@"loop-file" persist:NO];
}

- (void)setPictureBrightness:(double)brightness
                    contrast:(double)contrast
                  saturation:(double)saturation
                       gamma:(double)gamma
                         hue:(double)hue {
    _adjusted = brightness || contrast || saturation || gamma || hue;
    [self setDoubleOption:MAX(-100.0, MIN(100.0, brightness)) forKey:@"brightness" persist:NO];
    [self setDoubleOption:MAX(-100.0, MIN(100.0, contrast)) forKey:@"contrast" persist:NO];
    [self setDoubleOption:MAX(-100.0, MIN(100.0, saturation)) forKey:@"saturation" persist:NO];
    [self setDoubleOption:MAX(-100.0, MIN(100.0, gamma)) forKey:@"gamma" persist:NO];
    [self setDoubleOption:MAX(-100.0, MIN(100.0, hue)) forKey:@"hue" persist:NO];
}

+ (NSString *)hdrMode {
    NSString *mode=[NSUserDefaults.standardUserDefaults stringForKey:@"HDRMode30"];
    return [@[@"Passthrough",@"SDR tone mapping"] containsObject:mode] ? mode : @"Automatic";
}

- (NSDictionary *)optionsForHDR:(NSString *)mode {
    // Never infer absolute nits from an EDR ratio or force the panel gamut.
    NSMutableDictionary *options=[@{@"target-colorspace-hint":@"yes", @"target-colorspace-hint-strict":@"yes",
        @"target-colorspace-hint-mode":@"target", @"target-peak":@"auto",
        @"target-prim":@"auto", @"target-trc":@"auto", @"hdr-compute-peak":@"auto",
        @"gamut-mapping-mode":@"perceptual", @"inverse-tone-mapping":@"no"} mutableCopy];
    if ([mode isEqual:@"SDR tone mapping"]) {
        [options addEntriesFromDictionary:@{@"target-prim":@"bt.709", @"target-trc":@"srgb",
            @"target-peak":@"203", @"tone-mapping":@"bt.2390", @"hdr-compute-peak":@"yes"}];
    } else if ([mode isEqual:@"Passthrough"]) {
        options[@"target-colorspace-hint-mode"]=@"source";
        options[@"gamut-mapping-mode"]=@"relative";
    } else {
        [options removeObjectsForKeys:MPVConfigManager.shared.explicitTopLevelMPVConfKeys.allObjects];
    }
    return options.copy;
}

- (void)restoreSDRTarget {
    for (NSString *key in _beforeHDR)
        mpv_set_property_string(_mpv,key.UTF8String,_beforeHDR[key].UTF8String);
    _beforeHDR=nil;
}

- (void)setHDRMode:(NSString *)mode {
    [NSUserDefaults.standardUserDefaults setObject:mode forKey:@"HDRMode30"];
    NSDictionary *options=[self optionsForHDR:MPVEngine.hdrMode];
    dispatch_async(_eventQueue,^{
        if (!_mpv || _destroyed || !_hdrOptions) return;
        [self restoreSDRTarget];
        [self reconsiderOutput];
        _hdrOptions=options;
        [self updateHDRTarget];
        [self requestStatsSnapshot];
    });
}

- (void)updateHDRTarget {
    if (!_hdrOptions.count || !_mpv || _destroyed) return;
    char *gamma=mpv_get_property_string(_mpv,"video-params/gamma");
    if (!gamma) return;
    bool hdr=playback::hdrTransfer(gamma);
    mpv_free(gamma);
    // Passthrough means the values reach the display unchanged.
    double nits=0;
    if (hdr && [MPVEngine.hdrMode isEqual:@"Automatic"]) {
        double mastering=0, content=0;
        mpv_get_property(_mpv,"video-params/max-luma",MPV_FORMAT_DOUBLE,&mastering);
        mpv_get_property(_mpv,"video-params/max-cll",MPV_FORMAT_DOUBLE,&content);
        nits=playback::light(mastering,content).nits;
        // A peak set in mpv.conf means mpv has already mapped the picture to it.
        char *peak=mpv_get_property_string(_mpv,"target-peak");
        double chosen=peak && !_hdrOptions[@"target-peak"] ? atof(peak) : 0;
        mpv_free(peak);
        if (chosen>=100) nits=MIN(nits,chosen);
    }
    _metalLayer.peakNits=nits;
    if (hdr==(_beforeHDR!=nil)) return;
    if (hdr) {
        NSMutableDictionary *saved=[NSMutableDictionary dictionary];
        for (NSString *key in _hdrOptions) {
            char *previous=mpv_get_property_string(_mpv,key.UTF8String);
            if (!previous) continue;
            if (mpv_set_property_string(_mpv,key.UTF8String,_hdrOptions[key].UTF8String)>=0)
                saved[key]=@(previous);
            mpv_free(previous);
        }
        _beforeHDR=saved.copy;
    } else {
        [self restoreSDRTarget];
    }
}

// Baseline for SDR and the Restore Film Colour action.
+ (NSDictionary<NSString *,NSString *> *)filmColourOptions {
    return @{
        @"target-colorspace-hint": @"yes", @"target-colorspace-hint-mode": @"source",
        @"target-colorspace-hint-strict": @"yes", @"target-prim": @"auto", @"target-trc": @"auto",
        @"target-peak": @"auto", @"target-contrast": @"auto", @"hdr-reference-white": @"auto",
        @"hdr-compute-peak": @"auto", @"inverse-tone-mapping": @"no", @"tone-mapping": @"spline",
        @"gamut-mapping-mode": @"relative", @"deband": @"no",
        @"brightness": @"0", @"contrast": @"0", @"saturation": @"0", @"gamma": @"0", @"hue": @"0"
    };
}

- (void)restoreFilmColour {
    _adjusted = false;
    NSDictionary *options = [MPVEngine filmColourOptions];
    for (NSString *key in options) [self setStringOption:options[key] forKey:key persist:YES];
    dispatch_async(_eventQueue,^{
        if (!_beforeHDR || !_mpv || _destroyed) return;
        NSMutableDictionary *saved=_beforeHDR.mutableCopy;
        for (NSString *key in _hdrOptions) {
            if (options[key]) saved[key]=options[key];
            mpv_set_property_string(_mpv,key.UTF8String,_hdrOptions[key].UTF8String);
        }
        _beforeHDR=saved.copy;
    });
}

- (void)resetPictureAdjustments {
    [self setPictureBrightness:0 contrast:0 saturation:0 gamma:0 hue:0];
}

// The library has no PNG writer, so the system writes the picture mpv hands over.
static int SavePicture(mpv_handle *mpv, NSString *path) {
    mpv_node words[] = {{.u = {.string = (char *)"screenshot-raw"}, .format = MPV_FORMAT_STRING}, {.u = {.string = (char *)"subtitles"}, .format = MPV_FORMAT_STRING}};
    mpv_node_list list = {2, words, nullptr};
    mpv_node args = {.u = {.list = &list}, .format = MPV_FORMAT_NODE_ARRAY}, out = {};
    int rc = mpv_command_node(mpv, &args, &out);
    if (rc < 0) return rc;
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
    rc = MPV_ERROR_COMMAND;
    if (data && w > 0 && h > 0 && stride >= w * 4 && (int64_t)data->size >= stride * (h - 1) + w * 4) {
        CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGDataProviderRef provider = CGDataProviderCreateWithData(nullptr, data->data, data->size, nullptr);
        CGImageRef image = CGImageCreate((size_t)w, (size_t)h, 8, 32, (size_t)stride, space,
            (CGBitmapInfo)kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little, provider, nullptr, false, kCGRenderingIntentDefault);
        CGImageDestinationRef file = CGImageDestinationCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:path], CFSTR("public.png"), 1, nullptr);
        if (image && file) {
            CGImageDestinationAddImage(file, image, nullptr);
            if (CGImageDestinationFinalize(file)) rc = 0;
        }
        if (file) CFRelease(file);
        CGImageRelease(image);
        CGDataProviderRelease(provider);
        CGColorSpaceRelease(space);
    }
    mpv_free_node_contents(&out);
    return rc;
}

- (void)captureScreenshotToPath:(NSString *)path
                     completion:(void (^)(BOOL success, NSString * _Nullable errorMessage))completion {
    if (!path.length) {
        if (completion) completion(NO, @"Invalid screenshot path");
        return;
    }
    const double at = -1;
    dispatch_async(_eventQueue, ^{
        if (_mpv && !_destroyed && at >= 0) {
            const char *seek[] = {"seek", [NSString stringWithFormat:@"%.3f", at].UTF8String, "absolute+exact", nullptr};
            mpv_command(_mpv, seek);
        }
        [self saveFrame:path at:at triesLeft:200 completion:completion];
    });
}

- (void)saveFrame:(NSString *)path at:(double)at triesLeft:(NSInteger)tries completion:(void (^)(BOOL success, NSString *errorMessage))completion {
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, at < 0 ? 0 : NSEC_PER_SEC / 20), _eventQueue, ^{
        if (!_mpv || _destroyed) {
            dispatch_async(dispatch_get_main_queue(), ^{
                if (completion) completion(NO, @"Player not ready");
            });
            return;
        }
        int seeking = 0;
        double now = at;
        if (at >= 0) {
            mpv_get_property(_mpv, "seeking", MPV_FORMAT_FLAG, &seeking);
            if (mpv_get_property(_mpv, "time-pos", MPV_FORMAT_DOUBLE, &now) < 0) now = -1;
        }
        if (seeking || fabs(now - at) > .5) {
            if (tries > 0) { [self saveFrame:path at:at triesLeft:tries - 1 completion:completion]; return; }
            dispatch_async(dispatch_get_main_queue(), ^{ if (completion) completion(NO, @"The frame took too long to load"); });
            return;
        }
        // mpv doesn't keep the frames of the direct output, and then it has no picture to hand over.
        int rc = _direct ? ([_sampleOutput savePicture:path] ? 0 : MPV_ERROR_COMMAND) : SavePicture(_mpv, path);
        BOOL ok = (rc >= 0);
        NSString *errMsg = ok ? nil : [NSString stringWithUTF8String:mpv_error_string(rc)];
        dispatch_async(dispatch_get_main_queue(), ^{
            if (completion) completion(ok, errMsg);
        });
    });
}

- (void)setVideoAspectRatio:(NSString *)aspect {
    NSString *val = (!aspect.length || [aspect isEqualToString:@"auto"]) ? @"-1" : aspect;
    _reshaped = ![val isEqual:@"-1"];
    [self setStringOption:val forKey:@"video-aspect-override" persist:NO];
    dispatch_async(_eventQueue, ^{ [self reconsiderOutput]; });
}

- (void)setVideoZoom:(double)zoom {
    [self setDoubleOption:zoom forKey:@"video-zoom" persist:NO];
}

- (void)setGLSLShaders:(NSArray<NSString *> *)shaderPaths {
    MPVConfigManager.shared.enabledShaderPaths = shaderPaths ?: @[];
    [self setSessionShaders:shaderPaths];
}

- (void)setSessionShaders:(NSArray<NSString *> *)shaderPaths {
    dispatch_async(_eventQueue, ^{ [self showShadersOnEventQueue:shaderPaths]; });
}

- (void)showShadersOnEventQueue:(NSArray<NSString *> *)shaderPaths {
    if (!_mpv || _destroyed) return;
    NSMutableArray *resolved = [NSMutableArray array];
    for (NSString *path in shaderPaths) if (path.pathExtension.length) {
        NSString *target = [MPVConfigManager.shared effectivePathForShaderName:path];
        if (target.length) [resolved addObject:target];
    }
    [self undoPresetOnEventQueue];
    if (![self replaceShadersOnEventQueue:resolved]) return;
    self.selectedShaders=[shaderPaths valueForKey:@"lastPathComponent"] ?: @[];
    [self smoothBandsFor:self.selectedShaders];
    _comparePaths=nil;
    _shadersBeforeGuard = nil;
    _guardNote = nil;
    [self evaluateSmartShaderGuardOnEventQueue];
    [self syncShaderTurboOnEventQueue];
}

- (void)setPicturePlanner:(MPVPicturePlanner)planner {
    dispatch_async(_eventQueue, ^{
        _planner = [planner copy];
        _lighter = 0;
        [self planOnEventQueue];
    });
}

- (void)planOnEventQueue {
    // While it shows the film as it was made, that stays.
    if (!_mpv || _destroyed || _comparePaths || (!_planner && !_planned.count)) return;
    NSArray<NSString *> *names = @[];
    if (_planner) {
        PPFilmFacts *film = [self readFacts];
        if (!film) return;
        names = _planner(film);
    }
    if (_planned ? [names isEqual:_planned] : !names.count) return;
    _planned = [names copy];
    // The first pictures wait for the shaders to be built.
    _paceChecked = CACurrentMediaTime() + 3;
    _slowSpells = 0;
    [self showShadersOnEventQueue:names];
    dispatch_async(dispatch_get_main_queue(), ^{
        if ([self.delegate respondsToSelector:@selector(mpvEngine:didPlan:)]) [self.delegate mpvEngine:self didPlan:names];
    });
}

/// From the picture itself, or before that from what the file says. nil without either.
- (PPFilmFacts *)readFacts {
    PPFilmFacts *film = [PPFilmFacts new];
    const std::string frames = Text(_mpv, "video-params/pixelformat"), inside = Text(_mpv, "video-params/hw-pixelformat");
    std::string codec;
    // Between two films mpv still has the last one's.
    if (_fileLoaded && !frames.empty()) {
        const std::string &format = inside.empty() ? frames : inside;
        film.width = (NSInteger)Number(_mpv, "video-params/w"); film.height = (NSInteger)Number(_mpv, "video-params/h");
        film.bits = format.find("10") != format.npos ? 10 : format.find("p012") != format.npos || format.find("p12") != format.npos ? 12 : 8;
        film.fps = playback::pace(Number(_mpv, "container-fps"), Number(_mpv, "estimated-vf-fps"));
        film.hdr = _hdrFilm || _film.dolbyProfile > 0;
        codec = Text(_mpv, "current-tracks/video/codec");
    } else {
        const int count = (int)Number(_mpv, "track-list/count");
        for (int i = 0; i < count && !film.width; i++) {
            const std::string track = "track-list/" + std::to_string(i) + "/";
            if (Text(_mpv, (track + "type").c_str()) != "video" || Text(_mpv, (track + "albumart").c_str()) == "yes") continue;
            film.width = (NSInteger)Number(_mpv, (track + "demux-w").c_str()); film.height = (NSInteger)Number(_mpv, (track + "demux-h").c_str());
            film.fps = Number(_mpv, (track + "demux-fps").c_str());
            film.hdr = _film.dolbyProfile > 0;
            codec = Text(_mpv, (track + "codec").c_str());
        }
    }
    if (film.width < 1 || film.height < 1) return nil;
    film.dense = codec == "hevc" || codec == "av1";
    const double length = Number(_mpv, "duration"), size = Number(_mpv, "file-size");
    if (length > 60 && size > 0) film.megabits = size * 8 / length / 1e6;
    const CGSize screen = _metalLayer.drawableSize;
    film.screenWidth = screen.width; film.screenHeight = screen.height;
    film.lighter = _lighter;
    return film;
}

/// Nobody knows beforehand what a device can do. One that loses pictures twice in a row gets less to do.
- (void)watchPaceAt:(CFTimeInterval)now {
    _paceChecked = now;
    const double all = Number(_mpv, "frame-drop-count"), drops = all - _paceDrops;
    _paceDrops = all;
    if (_direct || !_planned.count || _comparePaths || _seeking || _starved) { _slowSpells = 0; return; }
    _slowSpells = drops >= 4 ? _slowSpells + 1 : 0;
    if (_slowSpells < 2 || _lighter >= 12) return;
    _lighter++;
    [self planOnEventQueue];
}

// A plan names its smoothing of colour bands like a shader. mpv has its own, set here as strong as the
// one over Apple's player. Afterwards the viewer's own settings return.
- (void)smoothBandsFor:(NSArray<NSString *> *)names {
    NSDictionary *strengths=@{@"Deband light":@[@"1",@"32",@"16",@"8"],@"Deband":@[@"2",@"40",@"18",@"12"],@"Deband strong":@[@"3",@"48",@"20",@"16"]};
    NSString *wanted=nil;
    for (NSString *name in names) if (strengths[name]) wanted=name;
    if (wanted==_bandsShown || [wanted isEqual:_bandsShown]) return;
    NSArray *keys=@[@"deband-iterations",@"deband-threshold",@"deband-range",@"deband-grain"];
    if (!_beforeBands) {
        NSMutableDictionary *before=[NSMutableDictionary dictionary];
        for (NSString *key in [keys arrayByAddingObject:@"deband"]) {
            char *value=mpv_get_property_string(_mpv,key.UTF8String);
            if (value) before[key]=@(value);
            mpv_free(value);
        }
        _beforeBands=before;
    }
    if (wanted) {
        for (NSUInteger i=0;i<keys.count;i++) mpv_set_property_string(_mpv,[keys[i] UTF8String],[strengths[wanted][i] UTF8String]);
        mpv_set_property_string(_mpv,"deband","yes");
    } else {
        for (NSString *key in _beforeBands) mpv_set_property_string(_mpv,key.UTF8String,[_beforeBands[key] UTF8String]);
        _beforeBands=nil;
    }
    _bandsShown=wanted;
    [self reconsiderOutput];
}

- (void)previewShaders:(NSArray<NSString *> *)names {
    dispatch_async(_eventQueue,^{
        if (!_mpv || _destroyed || _comparePaths) return;
        NSMutableArray *paths=[NSMutableArray array];
        for (NSString *name in names ?: self.selectedShaders) if (name.pathExtension.length)
            [paths addObject:[MPVConfigManager.shared effectivePathForShaderName:name]];
        if (![self replaceShadersOnEventQueue:paths]) return;
        [self smoothBandsFor:names ?: self.selectedShaders];
        _shadersBeforeGuard=nil;
        _guardNote=nil;
        if (!names) [self evaluateSmartShaderGuardOnEventQueue];
        [self syncShaderTurboOnEventQueue];
    });
}

- (void)compareOriginal:(BOOL)original {
    dispatch_async(_eventQueue,^{
        if (!_mpv || _destroyed) return;
        if (original && !_comparePaths) {
            _comparePaths=[self currentGLSLShaderPathsOnEventQueue];
            _noiseShown=NO;
            SMPVWriteShaderList(_mpv,@[]);
            _compareBands=_bandsShown;
            [self smoothBandsFor:@[]];
        } else if (!original && _comparePaths) {
            [self replaceShadersOnEventQueue:_comparePaths];
            if (_compareBands) [self smoothBandsFor:@[_compareBands]];
            _comparePaths=nil;
            [self planOnEventQueue];
        }
    });
}

- (void)applyProfileNamed:(NSString *)profileName {
    if (profileName.length == 0) return;
    MPVConfigManager.shared.activeProfileName = profileName;
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        const char *cmd[] = {"apply-profile", profileName.UTF8String, nullptr};
        if (_shadersBeforeGuard) [self replaceShadersOnEventQueue:_shadersBeforeGuard];
        _shadersBeforeGuard = nil;
        [self undoPresetOnEventQueue];
        [self smoothBandsFor:@[]];
        [self keepBeforePreset:[self optionsInProfile:profileName]];
        if (mpv_command(_mpv, cmd) < 0) {
            _guardNote = @"preset failed";
            return;
        }
        _guardNote = nil;
        _noiseShown=NO;
        NSArray *loaded=SMPVReadShaderList(_mpv);
        if (_reduceNoise) [self replaceShadersOnEventQueue:loaded];
        [self updateMotionOnEventQueue];
        [self rewriteLoadedShadersToFP16OnEventQueue];
        self.selectedShaders=[[self currentGLSLShaderPathsOnEventQueue] valueForKey:@"lastPathComponent"];
        [self evaluateSmartShaderGuardOnEventQueue];
        [self syncShaderTurboOnEventQueue];
    });
}

// Presets last until another one, or None, is chosen. Then what they changed goes back.
- (void)keepBeforePreset:(NSArray<NSString *> *)keys {
    if (!_beforePreset) { _beforePreset = [NSMutableDictionary dictionary]; _noiseBeforePreset = _reduceNoise; }
    for (NSString *key in keys) {
        if (_beforePreset[key]) continue;
        char *value = mpv_get_property_string(_mpv, key.UTF8String);
        if (value) _beforePreset[key] = [NSString stringWithUTF8String:value];
        mpv_free(value);
    }
    _presetHeld = _beforePreset.count > 0;
    [self reconsiderOutput];
}

- (void)undoPresetOnEventQueue {
    if (!_beforePreset) return;
    [self endShaderTurbo];
    for (NSString *key in _beforePreset) mpv_set_property_string(_mpv, key.UTF8String, _beforePreset[key].UTF8String);
    _beforePreset = nil;
    _presetHeld = false;
    _reduceNoise = _noiseBeforePreset;
    [self updateMotionOnEventQueue];
}

- (NSArray<NSString *> *)optionsInProfile:(NSString *)name {
    NSMutableArray *keys = [NSMutableArray array];
    mpv_node root{};
    if (mpv_get_property(_mpv, "profile-list", MPV_FORMAT_NODE, &root) < 0) return keys;
    auto find = [](const mpv_node &map, const char *key) -> const mpv_node * {
        if (map.format != MPV_FORMAT_NODE_MAP) return nullptr;
        for (int i = 0; i < map.u.list->num; i++) if (!strcmp(map.u.list->keys[i], key)) return &map.u.list->values[i];
        return nullptr;
    };
    if (root.format == MPV_FORMAT_NODE_ARRAY) for (int i = 0; i < root.u.list->num; i++) {
        const mpv_node *title = find(root.u.list->values[i], "name"), *options = find(root.u.list->values[i], "options");
        if (!title || title->format != MPV_FORMAT_STRING || strcmp(title->u.string, name.UTF8String) || !options || options->format != MPV_FORMAT_NODE_ARRAY) continue;
        for (int j = 0; j < options->u.list->num; j++) {
            const mpv_node *key = find(options->u.list->values[j], "key"), *value = find(options->u.list->values[j], "value");
            if (!key || key->format != MPV_FORMAT_STRING) continue;
            NSString *option = @(key->u.string);
            if ([option isEqual:@"profile"] && value && value->format == MPV_FORMAT_STRING && strcmp(value->u.string, name.UTF8String))
                [keys addObjectsFromArray:[self optionsInProfile:@(value->u.string)]];
            else if (![option hasPrefix:@"glsl-shader"] && ![option isEqual:@"profile"] && ![option isEqual:@"profile-desc"]) [keys addObject:option];
        }
    }
    mpv_free_node_contents(&root);
    return keys;
}

// mpv fits frames to the screen only when it knows the screen's rate.
- (void)updateMotionOnEventQueue {
    if (!_mpv || _destroyed) return;
    [self reconsiderOutput];
    if (_direct) { [self keepPlainTiming]; return; }
    int on = 0;
    mpv_get_property(_mpv, "interpolation", MPV_FORMAT_FLAG, &on);
    if (!on && !self.smoothMotion) return;
    NSSet *manual = MPVConfigManager.shared.explicitTopLevelMPVConfKeys;
    NSDictionary *options = @{@"video-sync": on ? @"display-resample" : @"audio", @"tscale": @"oversample",
        @"display-fps-override": on ? [NSString stringWithFormat:@"%.3f", self.screenRate > 0 ? self.screenRate : 60.] : @"0"};
    for (NSString *key in options) if (![manual containsObject:key]) mpv_set_property_string(_mpv, key.UTF8String, [options[key] UTF8String]);
    self.smoothMotion = on;
}

- (void)stopSmoothMotionAt:(double)position {
    _runaway.reset();
    mpv_set_property_string(_mpv, "interpolation", "no");
    [self updateMotionOnEventQueue];
    if (_beforePreset[@"interpolation"]) _beforePreset[@"interpolation"] = @"no";
    if ([[MPVConfigManager.shared savedMPVOptionOverrides][@"interpolation"] boolValue])
        [MPVConfigManager.shared saveMPVOptionOverride:@NO forKey:@"interpolation"];
    const std::string place = std::to_string(position);
    const char *seek[] = {"seek", place.c_str(), "absolute+exact", nullptr};
    mpv_command_async(_mpv, 0, seek);
    dispatch_async(dispatch_get_main_queue(), ^{
        if ([self.delegate respondsToSelector:@selector(mpvEngine:didAutoAdjustShadersWithMessage:)])
            [self.delegate mpvEngine:self didAutoAdjustShadersWithMessage:@"Smooth motion is off. The screen couldn’t keep time with it."];
    });
}

- (void)setScreenRate:(double)rate {
    if (rate == _screenRate) return;
    _screenRate = rate;
    dispatch_async(_eventQueue, ^{ [self updateMotionOnEventQueue]; });
}

// The filter can't read frames that stay inside the video decoder. mpv would take it and then
// quietly switch it off, so frames are copied out for as long as it is on.
- (void)setFixInterlacing:(BOOL)on {
    _fixesInterlacing = on;
    dispatch_async(_eventQueue, ^{ _interlaceChosen = true; _interlaceFound = false; [self fixInterlacing:on]; });
}
// Old broadcasts and discs say so themselves. Some films only have a few such frames by mistake.
- (void)watchInterlacing:(BOOL)now {
    _interlacedSeen = now ? _interlacedSeen + 1 : 0;
    if (_interlacedSeen < 3 || _interlaceChosen || _fixesInterlacing) return;
    _interlaceFound = true; _fixesInterlacing = true;
    [self fixInterlacing:YES];
}
- (void)forgetInterlacing {
    _interlacedSeen = 0;
    if (!_interlaceFound) return;
    _interlaceFound = false; _fixesInterlacing = false;
    [self fixInterlacing:NO];
}
- (void)fixInterlacing:(BOOL)on {
    if (!_mpv || _destroyed) return;
    if (on && [_decoder isEqual:@"videotoolbox"]) mpv_set_property_string(_mpv, "hwdec", "videotoolbox-copy");
    const char *add[] = {"vf", "add", "@interlace:bwdif=mode=send_frame:parity=auto:deint=interlaced", nullptr};
    const char *remove[] = {"vf", "remove", "@interlace", nullptr};
    mpv_command(_mpv, on ? add : remove);
    if (!on) mpv_set_property_string(_mpv, "hwdec", _decoder.UTF8String);
}

// One of the supplied shaders. mpv's own noise filters can't take frames from the iPhone's video decoder.
static NSString *const NoiseShader = @"Anime4K_Denoise_Bilateral_Mode.glsl";
- (BOOL)reduceNoise { return _reduceNoise; }
- (BOOL)changesPicture { return _adjusted || (_fixesInterlacing && !_interlaceFound) || _reduceNoise; }
- (BOOL)keepsPictureSettings {
    NSDictionary *kept = MPVConfigManager.shared.savedMPVOptionOverrides;
    return _presetHeld || [kept[@"interpolation"] boolValue];
}
- (void)setReduceNoise:(BOOL)on {
    _reduceNoise = on;
    dispatch_async(_eventQueue, ^{ [self updateNoiseOnEventQueue]; });
}
- (BOOL)wantsNoiseShader {
    int64_t width = 0, height = 0;
    mpv_get_property(_mpv, "video-params/w", MPV_FORMAT_INT64, &width);
    mpv_get_property(_mpv, "video-params/h", MPV_FORMAT_INT64, &height);
    return _reduceNoise && !(playback::ultraHD(width, height) && MPVConfigManager.shared.smartShaderGuard);
}
- (void)updateNoiseOnEventQueue {
    if (!_mpv || _destroyed || _comparePaths || [self wantsNoiseShader] == _noiseShown) return;
    [self replaceShadersOnEventQueue:[self currentGLSLShaderPathsOnEventQueue]];
    [self syncShaderTurboOnEventQueue];
}

- (void)applyCustomPreset:(MPVCustomPreset *)preset {
    if (!preset) return;
    MPVConfigManager *cfg = [MPVConfigManager shared];
    cfg.activeCustomPresetId = preset.presetId;

    // 1. Apply shaders (clear if none selected)
    NSMutableArray<NSString *> *resolvedPaths = [NSMutableArray array];
    for (NSString *s in preset.shaderNames) {
        if (s.length) [resolvedPaths addObject:[cfg fullPathForShaderName:s]];
    }
    [self setGLSLShaders:resolvedPaths];
    NSMutableDictionary<NSString *, NSString *> *extra = [NSMutableDictionary dictionary];
    for (NSString *raw in [preset.extraOptions componentsSeparatedByCharactersInSet:NSCharacterSet.newlineCharacterSet]) {
        NSCharacterSet *space = NSCharacterSet.whitespaceAndNewlineCharacterSet;
        NSString *line = [raw stringByTrimmingCharactersInSet:space];
        NSRange eq = [line rangeOfString:@"="];
        if ([line hasPrefix:@"#"] || eq.location == NSNotFound || eq.location == 0) continue;
        NSString *key = [[line substringToIndex:eq.location] stringByTrimmingCharactersInSet:space];
        if (key.length) extra[key] = [[line substringFromIndex:NSMaxRange(eq)] stringByTrimmingCharactersInSet:space];
    }
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        [self endShaderTurbo];
        [self keepBeforePreset:[@[@"scale", @"tone-mapping", @"deband", @"target-contrast", @"interpolation", @"hwdec", @"vf"]
            arrayByAddingObjectsFromArray:extra.allKeys]];
    });

    // 2. Apply scalar video & pipeline options
    if (preset.scaler.length > 0) {
        [self setStringOption:preset.scaler forKey:@"scale" persist:NO];
    }
    if (preset.toneMapping.length > 0) {
        [self setStringOption:preset.toneMapping forKey:@"tone-mapping" persist:NO];
    }
    [self setFlagOption:preset.deband forKey:@"deband" persist:NO];
    [self setStringOption:(preset.targetContrastInf ? @"inf" : @"auto") forKey:@"target-contrast" persist:NO];
    [self setFlagOption:preset.interpolation forKey:@"interpolation" persist:NO];

    // 3. Video filters
    [self setStringOption:@"" forKey:@"vf" persist:NO];
    // A preset without it leaves films that need it to be found as before.
    const BOOL fix = [preset.videoFilterMode isEqualToString:@"deinterlace"];
    if (fix || (_fixesInterlacing && !_interlaceFound)) [self setFixInterlacing:fix];
    const BOOL noise = [preset.videoFilterMode isEqualToString:@"denoise"];
    dispatch_async(_eventQueue, ^{ _reduceNoise = noise; [self updateNoiseOnEventQueue]; });

    // 4. The viewer's own options
    for (NSString *key in extra) [self setStringOption:extra[key] forKey:key persist:NO];

    dispatch_async(_eventQueue, ^{
        [self updateMotionOnEventQueue];
        [self syncShaderTurboOnEventQueue];
    });
}

- (void)snapshotCurrentSettingsAsPresetNamed:(NSString *)name completion:(void (^)(MPVCustomPreset *preset))completion {
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        MPVCustomPreset *p = [[MPVCustomPreset alloc] init];
        p.name = name.length ? name : @"My preset";
        p.shaderNames = [[self currentGLSLShaderPathsOnEventQueue] valueForKey:@"lastPathComponent"];
        p.scaler = @(Text(_mpv, "scale").c_str());
        p.toneMapping = @(Text(_mpv, "tone-mapping").c_str());
        p.deband = Text(_mpv, "deband") == "yes";
        p.interpolation = Text(_mpv, "interpolation") == "yes" || [_beforeDirect[@"interpolation"] isEqual:@"yes"];
        p.targetContrastInf = Text(_mpv, "target-contrast") == "inf";
        p.videoFilterMode = Text(_mpv, "vf").find("bwdif") != std::string::npos ? @"deinterlace" : self.reduceNoise ? @"denoise" : @"none";
        dispatch_async(dispatch_get_main_queue(), ^{ completion(p); });
    });
}

// Only the output that draws can do these.
static BOOL ChangesPicture(NSString *key) {
    static NSSet *keys;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        keys = [[NSSet setWithArray:MPVEngine.filmColourOptions.allKeys] setByAddingObjectsFromArray:@[@"video-zoom", @"video-pan-x", @"video-pan-y", @"video-rotate"]];
    });
    return [keys containsObject:key];
}

- (void)setStringOption:(NSString *)value forKey:(NSString *)key persist:(BOOL)persist {
    if (!key.length || !value) return;
    if (persist) {
        [MPVConfigManager.shared saveMPVOptionOverride:value forKey:key];
    }
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        if (persist && _beforePreset[key]) _beforePreset[key] = value;
        mpv_set_property_string(_mpv, key.UTF8String, value.UTF8String);
        if (ChangesPicture(key)) [self reconsiderOutput];
    });
}

- (void)setDoubleOption:(double)value forKey:(NSString *)key persist:(BOOL)persist {
    if (!key.length) return;
    if (persist) {
        [MPVConfigManager.shared saveMPVOptionOverride:@(value) forKey:key];
    }
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        double v = value;
        if (persist && _beforePreset[key]) _beforePreset[key] = [@(value) stringValue];
        if (ChangesPicture(key)) {
            mpv_set_property(_mpv, key.UTF8String, MPV_FORMAT_DOUBLE, &v);
            [self reconsiderOutput];
        } else mpv_set_property_async(_mpv, 0, key.UTF8String, MPV_FORMAT_DOUBLE, &v);
    });
}

- (void)setFlagOption:(BOOL)value forKey:(NSString *)key persist:(BOOL)persist {
    if (!key.length) return;
    if (persist) {
        [MPVConfigManager.shared saveMPVOptionOverride:@(value) forKey:key];
    }
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        int flag = value ? 1 : 0;
        if (persist && _beforePreset[key]) _beforePreset[key] = value ? @"yes" : @"no";
        if ([key isEqual:@"interpolation"]) {
            _beforeDirect[key] = @"no";
            mpv_set_property(_mpv, key.UTF8String, MPV_FORMAT_FLAG, &flag);
            [self updateMotionOnEventQueue];
        } else if (ChangesPicture(key)) {
            mpv_set_property(_mpv, key.UTF8String, MPV_FORMAT_FLAG, &flag);
            [self reconsiderOutput];
        } else mpv_set_property_async(_mpv, 0, key.UTF8String, MPV_FORMAT_FLAG, &flag);
    });
}

- (void)reloadSavedOverrides {
    MPVConfigManager *cfg = [MPVConfigManager shared];
    NSDictionary<NSString *, id> *overrides = [cfg savedMPVOptionOverrides];
    NSSet<NSString *> *explicitKeys = [cfg explicitTopLevelMPVConfKeys];
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        for (NSString *key in overrides) {
            // Respect explicit top-level mpv.conf overrides written manually by the user
            if ([explicitKeys containsObject:key]) continue;
            // Older builds saved these for smooth motion and left them on after it was turned off.
            if ([key isEqual:@"video-sync"] || [key isEqual:@"tscale"]) continue;
            id val = overrides[key];
            if ([val isKindOfClass:[NSString class]]) {
                mpv_set_property_string(_mpv, key.UTF8String, [(NSString *)val UTF8String]);
            } else if ([val isKindOfClass:[NSNumber class]]) {
                NSNumber *num = (NSNumber *)val;
                if (strcmp(num.objCType, @encode(BOOL)) == 0 || strcmp(num.objCType, "c") == 0) {
                    int flag = num.boolValue ? 1 : 0;
                    mpv_set_property(_mpv, key.UTF8String, MPV_FORMAT_FLAG, &flag);
                } else {
                    double d = num.doubleValue;
                    mpv_set_property(_mpv, key.UTF8String, MPV_FORMAT_DOUBLE, &d);
                }
            }
        }
        [self updateMotionOnEventQueue];
    });
}

- (void)executeCommandString:(NSString *)commandString completion:(void (^)(NSString *result))completion {
    dispatch_async(_eventQueue, ^{
        const int rc = _mpv && !_destroyed ? mpv_command_string(_mpv, commandString.UTF8String) : MPV_ERROR_UNINITIALIZED;
        NSString *result = rc < 0 ? [NSString stringWithFormat:@"Error (%d): %s", rc, mpv_error_string(rc)] : @"OK";
        dispatch_async(dispatch_get_main_queue(), ^{ completion(result); });
    });
}

- (void)getPropertyString:(NSString *)propertyName completion:(void (^)(NSString *value))completion {
    dispatch_async(_eventQueue, ^{
        char *text = _mpv && !_destroyed ? mpv_get_property_string(_mpv, propertyName.UTF8String) : nullptr;
        NSString *value = text ? @(text) : nil;
        mpv_free(text);
        dispatch_async(dispatch_get_main_queue(), ^{ completion(value); });
    });
}

- (void)requestStatsSnapshot {
    uint64_t generation=_loadGeneration.load();
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        auto readStr = ^NSString *(const char *name) {
            char *s = mpv_get_property_string(_mpv, name);
            if (!s) return @"—";
            NSString *res = [NSString stringWithUTF8String:s];
            mpv_free(s);
            return res.length ? res : @"—";
        };
        auto readDouble = ^double(const char *name) {
            double v = 0;
            mpv_get_property(_mpv, name, MPV_FORMAT_DOUBLE, &v);
            return v;
        };
        auto readInt = ^NSInteger(const char *name) {
            int64_t v = 0;
            mpv_get_property(_mpv, name, MPV_FORMAT_INT64, &v);
            return (NSInteger)v;
        };

        MPVStatsSnapshot *snap = [[MPVStatsSnapshot alloc] init];
        snap.videoCodec = readStr("video-codec");
        snap.hwdec = readStr("hwdec-current");
        snap.pixelFormat = readStr("video-params/pixelformat");
        snap.videoWidth = readInt("video-params/w");
        snap.videoHeight = readInt("video-params/h");
        snap.outputWidth = readInt("video-out-params/dw");
        snap.outputHeight = readInt("video-out-params/dh");
        snap.fps = readDouble("container-fps");
        snap.estimatedFPS = readDouble("estimated-vf-fps");
        snap.droppedFrames = readInt("frame-drop-count");
        snap.delayedFrames = readInt("vo-delayed-frame-count");
        snap.shaderTurboActive = _shaderTurboApplied;
        snap.avSync = readDouble("avsync");
        snap.cacheSeconds = readDouble("demuxer-cache-duration");
        snap.activeVO = readStr("current-vo");
        snap.colorspace = readStr("video-params/primaries");
        snap.videoGamma = readStr("video-params/gamma");
        NSInteger dv=readInt("current-tracks/video/dolby-vision-profile");
        if (!dv) {
            for (int i=0,n=(int)MIN(256,readInt("track-list/count"));i<n;i++) {
                NSString *prefix=[NSString stringWithFormat:@"track-list/%d/",i];
                if (![readStr([prefix stringByAppendingString:@"type"].UTF8String) isEqual:@"video"] ||
                    ![readStr([prefix stringByAppendingString:@"selected"].UTF8String) isEqual:@"yes"]) continue;
                dv=readInt([prefix stringByAppendingString:@"dolby-vision-profile"].UTF8String);
                break;
            }
        }
        // mpv exposes the scene RGB fields only when HDR10+ metadata is available.
        bool dynamic=readDouble("video-params/scene-max-r")>0 || readDouble("video-params/scene-avg")>0;
        playback::Light light=playback::light(readDouble("video-params/max-luma"),readDouble("video-params/max-cll"));
        snap.dolbyProfile=dv;
        switch (playback::sourceHDR(snap.videoGamma.UTF8String ?: "",(int)dv,dynamic,light.declared)) {
            case playback::SourceHDR::DV: snap.sourceHDR=[NSString stringWithFormat:@"Dolby Vision P%ld",(long)dv]; break;
            case playback::SourceHDR::Plus: snap.sourceHDR=@"HDR10+"; break;
            case playback::SourceHDR::HDR10: snap.sourceHDR=@"HDR10"; break;
            case playback::SourceHDR::PQ: snap.sourceHDR=@"HDR PQ"; break;
            case playback::SourceHDR::HLG: snap.sourceHDR=@"HLG"; break;
            default: snap.sourceHDR=@""; break;
        }
        NSString *mode=MPVEngine.hdrMode;
        snap.mappingInfo=!_beforeHDR ? @"" : [mode isEqual:@"Automatic"] ? @"Fitted to screen" : [mode isEqual:@"Passthrough"] ? @"Unchanged" : @"As SDR";
        snap.filmPeak=_beforeHDR ? [NSString stringWithFormat:light.declared ? @"%.0f nits" : @"about %.0f nits",light.nits] : nil;
        snap.outputColour = [NSString stringWithFormat:@"%@ %@", readStr("video-target-params/primaries"), readStr("video-target-params/gamma")];
        // mpv calls the usual surround layout 5.1(side).
        NSString *from=[readStr("audio-params/channels") stringByReplacingOccurrencesOfString:@"(side)" withString:@""];
        NSString *to=[readStr("audio-out-params/channels") stringByReplacingOccurrencesOfString:@"(side)" withString:@""];
        double rate=readStr("audio-out-params/samplerate").doubleValue/1000;
        snap.audioOutput = !from.length || !to.length ? @"" : [NSString stringWithFormat:@"%@, %.3g kHz",
            [from isEqual:to] ? to : [NSString stringWithFormat:@"%@ to %@",from,to],rate];
        snap.audioCodec = readStr("audio-codec-name");
        snap.audioChannels = readInt("audio-params/channel-count");
        snap.audioSampleRate = readInt("audio-params/samplerate");

        NSProcessInfoThermalState ts = NSProcessInfo.processInfo.thermalState;
        if (ts == NSProcessInfoThermalStateCritical) snap.thermalStateLabel = _thermalThrottled ? @"Critical (Auto-Cool)" : @"Critical";
        else if (ts == NSProcessInfoThermalStateSerious) snap.thermalStateLabel = _thermalThrottled ? @"Serious (Auto-Cool)" : @"Serious";
        else if (ts == NSProcessInfoThermalStateFair) snap.thermalStateLabel = @"Fair";
        else snap.thermalStateLabel = @"Nominal";

        NSArray<NSString *> *liveShaders = [self currentGLSLShaderPathsOnEventQueue];
        if (liveShaders.count > 0) {
            NSMutableArray *names = [NSMutableArray arrayWithCapacity:liveShaders.count];
            for (NSString *p in liveShaders) {
                [names addObject:p.lastPathComponent];
            }
            snap.activeShaders = names;
        } else {
            snap.activeShaders = @[];
        }
        if (_bandsShown) snap.activeShaders = [@[_bandsShown] arrayByAddingObjectsFromArray:snap.activeShaders];
        NSString *cache = [MPVConfigManager shared].fp16ShadersDirectory;
        snap.fp16Active = liveShaders.count > 0;
        for (NSString *path in liveShaders) {
            if (![path.stringByDeletingLastPathComponent isEqualToString:cache]) {
                snap.fp16Active = NO;
                break;
            }
        }
        snap.shaderGuardNote = _guardNote;
        snap.interlaced = _fixesInterlacing;

        // Per-Pass GPU Profiler (vo-passes)
        double totalMs = 0.0;
        NSMutableArray<NSDictionary *> *passItems = [NSMutableArray array];
        mpv_node passesNode{};
        if (mpv_get_property(_mpv, "vo-passes", MPV_FORMAT_NODE, &passesNode) >= 0) {
            if (passesNode.format == MPV_FORMAT_NODE_MAP && passesNode.u.list) {
                mpv_node *freshNode = nullptr;
                for (int i = 0; i < passesNode.u.list->num; i++) {
                    if (passesNode.u.list->keys[i] && strcmp(passesNode.u.list->keys[i], "fresh") == 0) {
                        freshNode = &passesNode.u.list->values[i];
                        break;
                    }
                }
                if (freshNode && freshNode->format == MPV_FORMAT_NODE_ARRAY && freshNode->u.list) {
                    for (int p = 0; p < freshNode->u.list->num; p++) {
                        mpv_node pMap = freshNode->u.list->values[p];
                        if (pMap.format != MPV_FORMAT_NODE_MAP || !pMap.u.list) continue;
                        NSString *desc = nil;
                        int64_t avgNs = 0;
                        for (int k = 0; k < pMap.u.list->num; k++) {
                            const char *key = pMap.u.list->keys[k];
                            mpv_node val = pMap.u.list->values[k];
                            if (!key) continue;
                            if (strcmp(key, "desc") == 0 && val.format == MPV_FORMAT_STRING && val.u.string) {
                                desc = [NSString stringWithUTF8String:val.u.string];
                            } else if (strcmp(key, "avg") == 0 && val.format == MPV_FORMAT_INT64) {
                                avgNs = val.u.int64;
                            }
                        }
                        double ms = (double)avgNs / 1e6;
                        totalMs += ms;
                        if (desc.length > 0 && ms >= 0.05) {
                            NSString *shortDesc = desc.lastPathComponent;
                            if (shortDesc.length > 26) shortDesc = [[shortDesc substringToIndex:24] stringByAppendingString:@"…"];
                            [passItems addObject:@{@"d": shortDesc, @"ms": @(ms)}];
                        }
                    }
                }
            }
            mpv_free_node_contents(&passesNode);
        }
        [passItems sortUsingComparator:^NSComparisonResult(NSDictionary *a, NSDictionary *b) {
            double ma = [a[@"ms"] doubleValue], mb = [b[@"ms"] doubleValue];
            return ma > mb ? NSOrderedAscending : (ma < mb ? NSOrderedDescending : NSOrderedSame);
        }];
        NSMutableArray<NSString *> *topLines = [NSMutableArray array];
        for (NSUInteger i = 0; i < MIN(passItems.count, (NSUInteger)3); i++) {
            NSDictionary *it = passItems[i];
            [topLines addObject:[NSString stringWithFormat:@"%@ (%.1fms)", it[@"d"], [it[@"ms"] doubleValue]]];
        }
        int starved=0,seeking=0;
        mpv_get_property(_mpv,"paused-for-cache",MPV_FORMAT_FLAG,&starved);
        mpv_get_property(_mpv,"seeking",MPV_FORMAT_FLAG,&seeking);
        snap.starved=starved;
        snap.seeking=seeking;
        snap.recentDrops=MAX(0,snap.droppedFrames-_previousDrops);
        _previousDrops=snap.droppedFrames;
        snap.totalGPUPassMs = totalMs;
        double budget=1000.0/MAX(1.,playback::pace(snap.fps,snap.estimatedFPS)*MAX(0.25,self.playbackSpeed));
        snap.diagnosis=seeking ? @"Seeking" : starved ? @"Network buffer empty" :
            snap.preparing ? @"Preparing shaders" :
            ts>=NSProcessInfoThermalStateSerious ? @"Thermal pressure" :
            totalMs>budget*0.95 ? @"GPU over budget" :
            snap.recentDrops>1 ? @"Frames dropping" : @"Steady";
        snap.topGPUPasses = [topLines copy];
        self.latestStats=snap;

        dispatch_async(dispatch_get_main_queue(), ^{
            if (_destroyed || generation!=_loadGeneration.load()) return;
            if ([self.delegate respondsToSelector:@selector(mpvEngine:didUpdateStats:)]) {
                [self.delegate mpvEngine:self didUpdateStats:snap];
            }
        });
    });
}

#pragma mark - Thermal & Memory Optimization

/// Low Power Mode counts as a hot device.
- (void)handleThermalStateChanged {
    if (![MPVConfigManager shared].autoThermalCool) return;
    NSProcessInfoThermalState state = NSProcessInfo.processInfo.thermalState;
    if (NSProcessInfo.processInfo.lowPowerModeEnabled) state = MAX(state, NSProcessInfoThermalStateSerious);
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        if (state >= NSProcessInfoThermalStateSerious && !_thermalThrottled) {
            int deb = 0;
            mpv_get_property(_mpv, "deband", MPV_FORMAT_FLAG, &deb);
            _preThermalDeband = (deb != 0);
            mpv_set_property_string(_mpv, "deband", "no");
            _thermalThrottled = YES;
            [self syncShaderTurboOnEventQueue];
        } else if (state <= NSProcessInfoThermalStateFair && _thermalThrottled) {
            mpv_set_property_string(_mpv, "deband", _preThermalDeband ? "yes" : "no");
            _thermalThrottled = NO;
            [self syncShaderTurboOnEventQueue];
        }
    });
}

// For each film anew, because a memory warning during the last one made it smaller. What mpv.conf says goes first.
- (void)sizeBufferOnEventQueue {
    if (!_mpv || _destroyed || !MPVConfigManager.shared.optimizeIOSMemory) return;
#if TARGET_OS_IPHONE
    const playback::Buffer size = playback::buffer(os_proc_available_memory() / 1048576.);
#else
    const playback::Buffer size{384, 128};      // a Mac always has the memory
#endif
    [self keepInMemory:size];
}

- (void)keepInMemory:(playback::Buffer)size {
    NSSet *manual = MPVConfigManager.shared.explicitTopLevelMPVConfKeys;
    // Five minutes ahead are plenty. A small film would otherwise be downloaded as a whole for somebody who only looks at its start.
    NSDictionary *options = @{ @"demuxer-max-bytes": [NSString stringWithFormat:@"%dMiB", size.ahead],
                               @"demuxer-max-back-bytes": [NSString stringWithFormat:@"%dMiB", size.back],
                               @"demuxer-readahead-secs": @"60", @"cache-secs": @"300" };
    for (NSString *key in options) if (![manual containsObject:key]) mpv_set_property_string(_mpv, key.UTF8String, [options[key] UTF8String]);
}

- (void)handleMemoryWarning {
    dispatch_async(_eventQueue, ^{
        if (_mpv && !_destroyed) [self keepInMemory:{48, 16}];
    });
}

- (void)setDebugLoggingEnabled:(BOOL)enabled {
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        mpv_request_log_messages(_mpv, enabled ? "v" : "error");
    });
}

- (void)refreshShaderTurboState {
    dispatch_async(_eventQueue, ^{
        [self syncShaderTurboOnEventQueue];
    });
}

- (void)reapplyActiveShadersWithCurrentSettings {
    MPVConfigManager *cfg = [MPVConfigManager shared];
    if (cfg.activeCustomPresetId.length > 0) {
        MPVCustomPreset *cp = [cfg customPresetWithId:cfg.activeCustomPresetId];
        if (cp) { [self applyCustomPreset:cp]; return; }
    }
    if (cfg.activeProfileName.length > 0) {
        [self applyProfileNamed:cfg.activeProfileName];
        return;
    }
    if (cfg.enabledShaderPaths.count > 0) {
        [self setGLSLShaders:cfg.enabledShaderPaths];
        return;
    }
    // Handle shaders loaded directly by mpv.conf or the console.
    dispatch_async(_eventQueue, ^{
        if (!_mpv || _destroyed) return;
        if (_shadersBeforeGuard) [self replaceShadersOnEventQueue:_shadersBeforeGuard];
        _shadersBeforeGuard = nil;
        _guardNote = nil;
        [self rewriteLoadedShadersToFP16OnEventQueue];
        [self evaluateSmartShaderGuardOnEventQueue];
        [self syncShaderTurboOnEventQueue];
    });
}

- (NSArray<NSString *> *)currentGLSLShaderPathsOnEventQueue {
    if (!_mpv || _destroyed) return @[];
    NSArray<NSString *> *paths = SMPVReadShaderList(_mpv);
    return _noiseShown && paths.count && [paths[0].lastPathComponent isEqual:NoiseShader] ? [paths subarrayWithRange:NSMakeRange(1, paths.count - 1)] : paths;
}

- (BOOL)replaceShadersOnEventQueue:(NSArray<NSString *> *)paths {
    [self reconsiderOutput];
    // Noise goes first, so the shaders after it don't sharpen it.
    _noiseShown = [self wantsNoiseShader];
    if (_noiseShown) paths = [@[[MPVConfigManager.shared effectivePathForShaderName:NoiseShader]] arrayByAddingObjectsFromArray:paths];
    int rc = SMPVWriteShaderList(_mpv, paths);
    if (rc >= 0) return YES;
    _guardNote = [NSString stringWithFormat:@"could not load: %s", mpv_error_string(rc)];
    NSString *message = _guardNote;
    dispatch_async(dispatch_get_main_queue(), ^{
        if ([self.delegate respondsToSelector:@selector(mpvEngine:didAutoAdjustShadersWithMessage:)]) {
            [self.delegate mpvEngine:self didAutoAdjustShadersWithMessage:message];
        }
    });
    return NO;
}

- (void)rewriteLoadedShadersToFP16OnEventQueue {
    if (!_mpv || _destroyed) return;
    MPVConfigManager *cfg = [MPVConfigManager shared];
    NSArray<NSString *> *parts = [self currentGLSLShaderPathsOnEventQueue];
    if (parts.count == 0) return;

    NSFileManager *fm = [NSFileManager defaultManager];
    NSMutableArray<NSString *> *rewritten = [NSMutableArray arrayWithCapacity:parts.count];
    BOOL anyChanged = NO;
    for (NSString *p in parts) {
        NSString *target = [cfg effectivePathForShaderName:p];
        if (![target isEqualToString:p] && [fm fileExistsAtPath:target]) {
            anyChanged = YES;
            [rewritten addObject:target];
        } else {
            [rewritten addObject:p];
        }
    }
    if (anyChanged) [self replaceShadersOnEventQueue:rewritten];
}

- (void)evaluateSmartShaderGuardOnEventQueue {
    // A plan has thought of the film's size and rate already, or the viewer wants these whatever they are.
    if (!_mpv || _destroyed || !_fileLoaded || _shadersBeforeGuard || _planned.count) return;
    MPVConfigManager *cfg = [MPVConfigManager shared];
    if (!cfg.smartShaderGuard) return;
    NSArray<NSString *> *parts = [self currentGLSLShaderPathsOnEventQueue];
    if (!parts.count) return;

    int64_t w = 0, h = 0;
    mpv_get_property(_mpv, "video-params/w", MPV_FORMAT_INT64, &w);
    mpv_get_property(_mpv, "video-params/h", MPV_FORMAT_INT64, &h);
    double fps = 0.0;
    mpv_get_property(_mpv, "container-fps", MPV_FORMAT_DOUBLE, &fps);
    double measured = 0.0;
    mpv_get_property(_mpv, "estimated-vf-fps", MPV_FORMAT_DOUBLE, &measured);
    fps = playback::pace(fps, measured);

    NSString *notice = nil;
    if (playback::ultraHD(w, h)) {
        if (![self replaceShadersOnEventQueue:@[]]) return;
        _shadersBeforeGuard = parts;
        _guardNote = @"paused for 4K";
        notice = @"Shaders are off for this 4K video";
    } else if (h > 0 && fps >= 48.0) {
        NSArray *stepped = [cfg lightweightShaderPaths:parts];
        if (![parts isEqualToArray:stepped] && [self replaceShadersOnEventQueue:stepped]) {
            _shadersBeforeGuard = parts;
            _guardNote = @"lighter at 60 fps";
            notice = @"Using lighter shaders at this frame rate";
        }
    }

    if (notice.length > 0) {
        [self syncShaderTurboOnEventQueue];
        dispatch_async(dispatch_get_main_queue(), ^{
            if ([self.delegate respondsToSelector:@selector(mpvEngine:didAutoAdjustShadersWithMessage:)]) {
                [self.delegate mpvEngine:self didAutoAdjustShadersWithMessage:notice];
            }
        });
    }
}

- (void)syncShaderTurboOnEventQueue {
    if (!_mpv || _destroyed) return;
    BOOL turboWanted = [MPVConfigManager shared].shaderTurboMode;
    BOOL hasShaders = ([self currentGLSLShaderPathsOnEventQueue].count > 0);

    // A hot device gets the light scalers too, before it starts dropping frames.
    if ((turboWanted && hasShaders) || _thermalThrottled) {
        // Even in Turbo, keep dithering, colour and HDR processing intact.
        NSDictionary *fast = @{@"scale":@"bilinear", @"cscale":@"bilinear", @"dscale":@"bilinear",
                               @"correct-downscaling":@"no", @"linear-downscaling":@"no",
                               @"sigmoid-upscaling":@"no"};
        if (!_shaderTurboApplied) {
            NSMutableDictionary *before = [NSMutableDictionary dictionary];
            for (NSString *key in fast) {
                char *value = mpv_get_property_string(_mpv,key.UTF8String);
                if (value) before[key] = [NSString stringWithUTF8String:value];
                mpv_free(value);
            }
            _beforeTurbo = before;
        }
        for (NSString *key in _beforeTurbo) mpv_set_property_string(_mpv,key.UTF8String,[fast[key] UTF8String]);
        _shaderTurboApplied = YES;
    } else [self endShaderTurbo];
}
- (void)endShaderTurbo {
    if (!_shaderTurboApplied) return;
    for (NSString *key in _beforeTurbo) mpv_set_property_string(_mpv,key.UTF8String,_beforeTurbo[key].UTF8String);
    _beforeTurbo = nil;
    _shaderTurboApplied = NO;
}

@end
