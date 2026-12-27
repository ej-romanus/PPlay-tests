#import <Foundation/Foundation.h>
#if TARGET_OS_IPHONE
#import <UIKit/UIKit.h>
#endif
#import "IMPVMetalLayer.h"
#import "PPSampleBufferOutput.h"

NS_ASSUME_NONNULL_BEGIN

typedef NS_ENUM(NSInteger, MPVTrackType) {
    MPVTrackTypeVideo = 0,
    MPVTrackTypeAudio = 1,
    MPVTrackTypeSub   = 2
};

@interface MPVTrackInfo : NSObject
@property (nonatomic, assign) NSInteger trackId;
@property (nonatomic, assign) MPVTrackType type;
@property (nonatomic, copy) NSString *title;
@property (nonatomic, copy) NSString *language;
@property (nonatomic, copy) NSString *codec;
@property (nonatomic, copy) NSString *profile;   // of a sound's codec, such as "DTS-HD MA". Often only known once it plays
@property (nonatomic, assign) NSInteger channels;
@property (nonatomic, assign) BOOL selected;
@property (nonatomic, assign) BOOL second;       // shown as the second language
@property (nonatomic, assign) BOOL isExternal;
@property (nonatomic, copy, nullable) NSString *path;   // where an external one came from
@property (nonatomic, assign) BOOL forced;
@property (nonatomic, assign) BOOL usual;        // the file asks players to start with it
@end

/// Chooses what a film starts with, by the numbers of the tracks. For subtitles 0 is none. What it leaves alone, mpv chooses.
/// Called on a queue of the engine's own.
typedef void (^MPVTrackChooser)(NSArray<MPVTrackInfo *> *sounds, NSArray<MPVTrackInfo *> *subtitles, NSInteger *sound, NSInteger *shown);

/// What is known of a film, and of the screen it goes to. 0 where nobody said.
@interface PPFilmFacts : NSObject
@property (nonatomic) NSInteger width, height, bits;
@property (nonatomic) double fps;
@property (nonatomic) double megabits;           // a second, sound and all
@property (nonatomic) BOOL hdr;
@property (nonatomic) BOOL dense;                // HEVC or AV1, which come as far with fewer bits
@property (nonatomic) double screenWidth, screenHeight;     // in pixels
@property (nonatomic) NSInteger lighter;         // how often the device couldn't keep up with what was planned
@end

/// Names the shaders for a film, in the order they run. "Deband light", "Deband" and "Deband strong" smooth colour bands.
/// Asked before the first picture, and again whenever more is known. Called on a queue of the engine's own.
typedef NSArray<NSString *> * _Nonnull (^MPVPicturePlanner)(PPFilmFacts *film);

@interface MPVChapterInfo : NSObject
@property (nonatomic, assign) NSInteger index;
@property (nonatomic, copy) NSString *title;
@property (nonatomic, assign) NSTimeInterval startSeconds;
@property (nonatomic, assign) NSTimeInterval endSeconds;
@end

@interface MPVStatsSnapshot : NSObject
@property(nonatomic) BOOL starved, seeking, preparing;
@property(nonatomic,copy) NSString *diagnosis;
@property(nonatomic) NSInteger recentDrops;
@property(nonatomic,copy) NSString *videoCodec;
@property (nonatomic, copy) NSString *hwdec;
@property (nonatomic, copy) NSString *pixelFormat;
@property (nonatomic, assign) NSInteger videoWidth;
@property (nonatomic, assign) NSInteger videoHeight;
@property (nonatomic, assign) NSInteger outputWidth;
@property (nonatomic, assign) NSInteger outputHeight;
@property (nonatomic, assign) double fps;
@property (nonatomic, assign) double estimatedFPS;
@property (nonatomic, assign) NSInteger droppedFrames;
@property (nonatomic, assign) NSInteger delayedFrames;
@property (nonatomic, assign) double avSync;
@property (nonatomic, assign) double cacheSeconds;
@property (nonatomic, copy) NSString *activeVO;
@property (nonatomic, copy) NSString *colorspace;
@property (nonatomic, copy) NSString *videoGamma;
@property (nonatomic, copy) NSString *outputColour;
@property (nonatomic, copy) NSString *sourceHDR;
@property(nonatomic) NSInteger dolbyProfile;
@property (nonatomic, copy, nullable) NSString *mappingInfo;   // how HDR is fitted to the screen, or empty
@property (nonatomic, copy, nullable) NSString *filmPeak;      // the brightest light in an HDR film
@property (nonatomic, copy) NSString *audioOutput;
@property (nonatomic, copy) NSString *audioCodec;
@property (nonatomic, assign) NSInteger audioChannels;
@property (nonatomic, assign) NSInteger audioSampleRate;
@property (nonatomic, copy) NSString *thermalStateLabel;
@property (nonatomic, assign) BOOL shaderTurboActive;
@property (nonatomic, assign) BOOL fp16Active;
@property (nonatomic, copy, nullable) NSString *shaderGuardNote;
@property (nonatomic, assign) double totalGPUPassMs;
@property (nonatomic, copy) NSArray<NSString *> *topGPUPasses;
@property (nonatomic, copy) NSArray<NSString *> *activeShaders;
@property (nonatomic, copy, nullable) NSString *preset;        // the one that chose them
@property (nonatomic, copy, nullable) NSString *backend;       // what draws the picture
@property (nonatomic, assign) BOOL interlaced;
@end

@class MPVEngine;
@class MPVCustomPreset;
@class MPVSubtitleStyle;
@class PPEar;
@class SMPVSubtitles;

@protocol MPVEngineDelegate <NSObject>
@optional
- (void)mpvEngineDidStartPlayback:(MPVEngine *)engine;
- (void)mpvEngine:(MPVEngine *)engine didUpdatePauseState:(BOOL)paused;
- (void)mpvEngine:(MPVEngine *)engine didSeekToTime:(NSTimeInterval)seconds;
- (void)mpvEngine:(MPVEngine *)engine didUpdateTime:(NSTimeInterval)seconds duration:(NSTimeInterval)duration bufferedEnd:(NSTimeInterval)bufferedEnd;
- (void)mpvEngine:(MPVEngine *)engine didEndPlaybackWithReason:(NSString *)reason error:(nullable NSError *)error;
/// True while there is nothing to show yet: the download ran dry, or a seek has not landed.
- (void)mpvEngine:(MPVEngine *)engine didUpdateWaiting:(BOOL)waiting;
/// The first picture after opening or seeking.
- (void)mpvEngineDidShowPicture:(MPVEngine *)engine;
/// The first picture after the output started: straight from the decoder, or drawn on the Metal layer.
- (void)mpvEngine:(MPVEngine *)engine didShowPictureDirectly:(BOOL)direct;
/// How wide the picture is for its height, when that is known or changes.
- (void)mpvEngine:(MPVEngine *)engine didLearnShape:(double)shape;
/// Whether the film can only be drawn, and so can't go to the small window.
- (void)mpvEngine:(MPVEngine *)engine didLearnMustBeDrawn:(BOOL)must;
/// Once for each film, with its first picture, when the processor has to decode an HD film.
- (void)mpvEngineIsDecodingSlowly:(MPVEngine *)engine;
- (void)mpvEngineDidUpdateTracks:(MPVEngine *)engine;
/// The file that was to be shown couldn't be fetched or read.
- (void)mpvEngine:(MPVEngine *)engine didMissSubtitleFile:(BOOL)second;
- (void)mpvEngineDidUpdateChapters:(MPVEngine *)engine;
- (void)mpvEngine:(MPVEngine *)engine didUpdateStats:(MPVStatsSnapshot *)stats;
- (void)mpvEngine:(MPVEngine *)engine didReceiveLogMessage:(NSString *)message level:(NSString *)level;
- (void)mpvEngine:(MPVEngine *)engine didAutoAdjustShadersWithMessage:(NSString *)message;
/// The shaders that the planner chose are on.
- (void)mpvEngine:(MPVEngine *)engine didPlan:(NSArray<NSString *> *)shaders;
@end

/// The error's code when a server couldn't prove who it is. `trustsServer` opens its link anyway.
static const NSInteger MPVEngineUntrustedServer = 1;

@interface MPVEngine : NSObject
@property (nonatomic, weak, nullable) id<MPVEngineDelegate> delegate;
/// Every choice of audio or subtitles, from any menu. No track means subtitles off.
@property (nonatomic, copy, nullable) void (^onPick)(MPVTrackType type, BOOL second, MPVTrackInfo * _Nullable track);
@property (nonatomic, readonly, nullable) IMPVMetalLayer *metalLayer;
@property (nonatomic, readonly, getter=isInitialized) BOOL initialized;
@property (nonatomic, readonly, getter=isPaused) BOOL paused;
@property (nonatomic, readonly) NSTimeInterval currentTime;
@property (nonatomic, readonly) NSTimeInterval duration;
@property (nonatomic, readonly) NSTimeInterval bufferedEnd;
@property (nonatomic, readonly) double playbackSpeed;
@property (nonatomic, readonly) double volumePercent;
@property (nonatomic, readonly) double subtitleDelaySeconds;
@property (nonatomic) double nextSubtitleDelay;                 // what the next file starts with, once
@property (nonatomic) double nextSubtitleRate;                  // the same, and 0 for 1
@property (nonatomic, copy, nullable) MPVTrackChooser nextTracks;       // the same for the tracks
@property (nonatomic, readonly) double secondSubtitleDelaySeconds;
@property (nonatomic, readonly) NSInteger secondSubtitlePosition;   // 0..100
@property (nonatomic, readonly) double audioDelaySeconds;      // for this film
@property (nonatomic) double outputDelaySeconds;                // for whatever plays the sound, on top
@property (nonatomic, readonly) BOOL subtitleVisible;
@property (nonatomic, readonly) NSInteger videoRotationDegrees;
@property (nonatomic, readonly) BOOL loopFileEnabled;
@property (nonatomic, readonly) NSInteger abLoopState; // 0=Off, 1=A set, 2=A-B active

@property (nonatomic, readonly) NSArray<MPVTrackInfo *> *videoTracks;
@property (nonatomic, readonly) NSArray<MPVTrackInfo *> *audioTracks;
@property (nonatomic, readonly) NSArray<MPVTrackInfo *> *subtitleTracks;
@property (nonatomic, readonly) NSArray<MPVChapterInfo *> *chapters;

/// Without a direct output, as on the Mac, mpv draws every film.
- (instancetype)initWithMetalLayer:(IMPVMetalLayer *)metalLayer direct:(nullable PPSampleBufferOutput *)direct;
/// Plain text that stands to one side of the film that mpv draws. mpv can't put it there itself. Its layer goes above the others.
@property (nonatomic, readonly) SMPVSubtitles *aside;
- (BOOL)setupWithError:(NSError * _Nullable * _Nullable)error;
- (void)destroy;

/// Set before a load to open that link even though its server can't prove who it is.
@property (atomic) BOOL trustsServer;
/// While on, a file is opened up to where its tracks are known, and nothing is decoded, shown or played.
@property (nonatomic) BOOL waits;
/// The tracks of the file that was loaded last are known, so its link has answered mpv.
@property (atomic, readonly) BOOL knowsTracks;
/// Load media URL or local file path with optional HTTP headers and resume timestamp
- (void)loadFileWithURL:(NSURL *)url
            httpHeaders:(nullable NSDictionary<NSString *, NSString *> *)headers
   startPositionSeconds:(NSTimeInterval)startSeconds;

/// Shows the subtitles in a file, which mpv fetches first if it doesn't have it yet. Until then none are shown.
/// Only once the film plays. second is for the second language.
- (void)showSubtitleFile:(NSURL *)url title:(NSString *)title language:(NSString *)language second:(BOOL)second;

// Transport controls
- (void)play;
- (void)pause;
- (void)togglePause;
- (void)stop;
- (void)seekToSeconds:(NSTimeInterval)seconds exact:(BOOL)exact;
/// Opens the sound output again.
- (void)reloadSound;
/// Call after the layer changes size, or mpv keeps drawing at the old one.
- (void)layerDidResize;
/// Set it as soon as the small window is wanted or opens, and until it is closed. The film then goes straight
/// from the decoder, and carries on in the background. Main thread only.
@property (nonatomic) BOOL smallWindow;
/// Set it while the picture can't be seen, so that only the sound is played. For the Mac, where films go on behind
/// other windows. iOS says so itself when the app is left.
- (void)setOutOfSight:(BOOL)on;
- (void)seekRelativeSeconds:(NSTimeInterval)delta;
- (void)frameStepForward;
- (void)frameStepBackward;
- (void)toggleABLoop;
- (void)suspendLoop:(BOOL)suspended; // the players can only line up while mpv plays straight on
/// Where playback goes back to at the end of the video, or -1 to finish.
- (NSTimeInterval)loopStart;
/// The screen's refresh rate. Smooth motion needs it, and the system doesn't tell mpv.
@property (nonatomic) double screenRate;
@property (atomic, readonly) BOOL smoothMotion;
/// Until the player closes. Off by itself on 4K while smooth playback is protected.
@property (atomic) BOOL reduceNoise;
/// Whether something was done to the picture that lasts until the player closes, and only mpv can do.
@property (atomic, readonly) BOOL changesPicture;
/// The same for settings that are kept, and for presets that change more than shaders.
@property (atomic, readonly) BOOL keepsPictureSettings;
- (void)setFixInterlacing:(BOOL)on;

// Track & Chapter Selection
- (void)selectVideoTrackId:(NSInteger)trackId;
- (void)selectAudioTrackId:(NSInteger)trackId;
- (void)selectSubtitleTrackId:(NSInteger)trackId;
- (void)selectSecondarySubtitleTrackId:(NSInteger)trackId;
- (void)jumpToChapterIndex:(NSInteger)index;

// Runtime Options & Commands
- (void)setPlaybackSpeed:(double)speed pitchCorrected:(BOOL)pitchCorrected;
/// 0..130. mpv itself never goes over 100, because it would cut off the peaks. The sound options make up the rest.
- (void)setVolumePercent:(double)percent;
- (void)setSubtitleDelaySeconds:(double)delay;
/// How much longer everything in a subtitle file takes, before the delay. It counts for both languages.
- (void)setSubtitleRate:(double)rate;
/// Lets ear hear the sound from here on. After a jump it has to be told again.
- (void)hearWith:(PPEar *)ear NS_SWIFT_NAME(hear(with:));
- (void)setSubtitleScale:(double)scale;
- (void)setSubtitlePosition:(NSInteger)pos; // 0..100
- (void)setSubtitleVisible:(BOOL)visible; // both languages
@property (nonatomic) BOOL secondSubtitlesHidden; // loaded for their timing only
- (void)setSecondarySubtitlePosition:(NSInteger)pos; // 0..100
- (void)setSecondarySubtitleDelaySeconds:(double)delay;
- (void)setAudioDelaySeconds:(double)delay;
/// Only their height, when the controls come or go. See `MPVSubtitleStyle`.
- (void)moveSubtitlesTo:(NSInteger)pos covered:(NSInteger)covered NS_SWIFT_NAME(moveSubtitles(to:covered:));
- (void)applySubtitleStyle:(MPVSubtitleStyle *)style;
@property (nonatomic, readonly, nullable) MPVSubtitleStyle *subtitleStyle;   // the one applied last
/// Over HDR films, as a part of the screen's ordinary white.
@property (class, nonatomic) double subtitleBrightnessOverHDR;
- (void)applySubtitleBrightness;
- (void)setVideoRotationDegrees:(NSInteger)degrees;
- (void)setLoopFileEnabled:(BOOL)enabled;
- (void)setPictureBrightness:(double)brightness
                    contrast:(double)contrast
                  saturation:(double)saturation
                       gamma:(double)gamma
                         hue:(double)hue;
- (void)resetPictureAdjustments;
+ (NSDictionary<NSString *, NSString *> *)filmColourOptions;
+ (NSString *)hdrMode;
- (void)setHDRMode:(NSString *)mode;
- (void)restoreFilmColour;
- (void)captureScreenshotToPath:(NSString *)path
                     completion:(void (^)(BOOL success, NSString * _Nullable errorMessage))completion;
- (void)setVideoAspectRatio:(NSString *)aspect; // "auto", "16:9", "21:9", "4:3", ...
- (void)setVideoZoom:(double)zoom;
- (void)setGLSLShaders:(NSArray<NSString *> *)shaderPaths;
- (void)applyProfileNamed:(NSString *)profileName;
- (void)applyCustomPreset:(MPVCustomPreset *)preset;
- (void)snapshotCurrentSettingsAsPresetNamed:(NSString *)name completion:(void (^)(MPVCustomPreset *preset))completion;
- (void)setStringOption:(NSString *)value forKey:(NSString *)key persist:(BOOL)persist;
- (void)setDoubleOption:(double)value forKey:(NSString *)key persist:(BOOL)persist;
- (void)setFlagOption:(BOOL)value forKey:(NSString *)key persist:(BOOL)persist;

/// Run arbitrary mpv input/command string (used by Console)
- (void)executeCommandString:(NSString *)commandString completion:(void (^)(NSString *result))completion;
- (void)getPropertyString:(NSString *)propertyName completion:(void (^)(NSString * _Nullable value))completion;
- (void)reloadSavedOverrides;
@property(atomic,copy,readonly) NSArray<NSString *> *selectedShaders;
@property(atomic,strong,readonly,nullable) MPVStatsSnapshot *latestStats;
- (void)preloadURL:(NSURL *)url httpHeaders:(nullable NSDictionary<NSString *, NSString *> *)headers;
- (void)setSessionShaders:(NSArray<NSString *> *)names;
/// From here on it chooses the shaders. nil takes those it chose off again.
- (void)setPicturePlanner:(nullable MPVPicturePlanner)planner;
- (void)previewShaders:(nullable NSArray<NSString *> *)names;
- (void)compareOriginal:(BOOL)original;
/// Reads some forty values from mpv, so only ask while they are on screen.
- (void)requestStatsSnapshot;
- (void)handleMemoryWarning;
- (void)setDebugLoggingEnabled:(BOOL)enabled;
- (void)refreshShaderTurboState;
- (void)reapplyActiveShadersWithCurrentSettings;

@end

NS_ASSUME_NONNULL_END
