#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

FOUNDATION_EXPORT NSString * const kSMPVPrefAutoPlayNext;
FOUNDATION_EXPORT NSString * const kSMPVPrefShowSkipButtons;
FOUNDATION_EXPORT NSString * const kSMPVPrefAutoSkipOpening;
FOUNDATION_EXPORT NSString * const kSMPVPrefAutoSkipEnding;
FOUNDATION_EXPORT NSString * const kSMPVPrefStatsHUDEnabled;
FOUNDATION_EXPORT NSString * const kSMPVPrefActiveProfile;
FOUNDATION_EXPORT NSString * const kSMPVPrefActiveCustomPresetId;
FOUNDATION_EXPORT NSString * const kSMPVPrefEnabledShaders;
FOUNDATION_EXPORT NSString * const kSMPVPrefLastStremioURL;
FOUNDATION_EXPORT NSString * const kSMPVPrefExternalPlayerScheme;
FOUNDATION_EXPORT NSString * const kSMPVPrefOptimizeIOSMemory;
FOUNDATION_EXPORT NSString * const kSMPVPrefAutoThermalCool;
FOUNDATION_EXPORT NSString * const kSMPVPrefShaderTurboMode;
FOUNDATION_EXPORT NSString * const kSMPVPrefRenderScaleFactor;
FOUNDATION_EXPORT NSString * const kSMPVPrefVideoOutputBackend;
FOUNDATION_EXPORT NSString * const kSMPVPrefUseFP16Shaders;
FOUNDATION_EXPORT NSString * const kSMPVPrefSmartShaderGuard;
FOUNDATION_EXPORT NSString * const kSMPVPrefProMotionMatch;

@interface MPVProfileInfo : NSObject
@property (nonatomic, copy) NSString *name;
@property (nonatomic, copy) NSString *profileDescription;
@property (nonatomic, copy) NSArray<NSString *> *shaderFiles;
@property (nonatomic) BOOL onlyShaders;      // it changes nothing else
@end

@interface MPVCustomPreset : NSObject <NSCopying>
@property (nonatomic, copy) NSString *presetId;
@property (nonatomic, copy) NSString *name;
@property (nonatomic, copy) NSString *presetDescription;
@property (nonatomic, copy) NSArray<NSString *> *shaderNames;
@property (nonatomic, copy) NSString *scaler;           // ewa_lanczossharp, spline36, mitchell, bicubic, bilinear
@property (nonatomic, copy) NSString *toneMapping;      // spline, bt.2390, st2094-40, reinhard, hable, clip
@property (nonatomic, assign) BOOL deband;
@property (nonatomic, assign) BOOL interpolation;
@property (nonatomic, assign) BOOL targetContrastInf;
@property (nonatomic, copy) NSString *videoFilterMode;  // none, deinterlace, denoise
@property (nonatomic, copy) NSString *audioFilterMode;  // only in presets from before the Sound page: none, eq, downmix, eq_downmix
@property (nonatomic, copy) NSString *extraOptions;     // newline-separated key=value mpv overrides

- (NSDictionary<NSString *, id> *)toDictionary;
+ (instancetype)fromDictionary:(NSDictionary *)dict;
@end

/// Where subtitles stand that nobody moved, from 0 at the top to 100.
static const NSInteger MPVSubtitleRest = 96;
/// How large the second language is next to the first.
static const double MPVSecondSubtitleSize = 0.8;

@interface MPVSubtitleStyle : NSObject <NSCopying>
@property (nonatomic, copy) NSString *themeName;
@property (nonatomic, copy) NSString *fontFamily;
@property (nonatomic, assign) double fontSize;
@property (nonatomic, assign) double scale;
@property (nonatomic, assign) BOOL bold;
@property (nonatomic, assign) BOOL italic;
@property (nonatomic, assign) double spacing;
@property (nonatomic, copy) NSString *textColorHex;
@property (nonatomic, assign) double textOpacity;
@property (nonatomic, copy) NSString *borderStyle;     // outline-and-shadow, background-box, opaque-box
@property (nonatomic, assign) double borderSize;
@property (nonatomic, copy) NSString *borderColorHex;
@property (nonatomic, assign) double borderOpacity;
@property (nonatomic, copy) NSString *backColorHex;
@property (nonatomic, assign) double backOpacity;
@property (nonatomic, assign) double shadowOffset;
@property (nonatomic, assign) double blur;
@property (nonatomic, assign) NSInteger pos;           // 0..100
/// What the controls lie over, from below and in hundredths. Only for the moment, so it isn't saved. `pos` has it already.
@property (nonatomic, assign) NSInteger covered;
/// How far to the right of the middle, as a part of the picture's width. PPlay keeps it itself, so it isn't saved here.
@property (nonatomic, assign) double side;
/// Anywhere on the screen, instead of `pos` and `side`. Only Apple's player knows it, see smpv_look. It isn't saved here either.
@property (nonatomic, assign) BOOL anywhere;
@property (nonatomic, assign) double x;
@property (nonatomic, assign) double y;
@property (nonatomic, assign) double roof;
@property (nonatomic, assign) double floor;
@property (nonatomic, assign) double wide;
@property (nonatomic, assign) BOOL hasSecond;
@property (nonatomic, assign) NSInteger marginY;       // 0..120
@property (nonatomic, assign) NSInteger marginX;       // 0..120
@property (nonatomic, copy) NSString *alignX;          // left, center, right
@property (nonatomic, copy) NSString *alignY;          // top, center, bottom
@property (nonatomic, copy) NSString *assOverride;     // no, yes, force, scale, strip, or spoken for only what people say
@property (nonatomic, assign) BOOL useMargins;
@property (nonatomic, copy) NSString *blendSubtitles;  // no, yes, video
@property (nonatomic, assign) BOOL fixTiming;
/// Without sounds and the names of who speaks. Only for Apple's player.
@property (nonatomic, assign) BOOL hidesSounds;
@property (nonatomic, assign) double pgsGauss;         // 0.0..3.0
@property (nonatomic, assign) BOOL pgsGray;

- (NSDictionary<NSString *, id> *)toDictionary;
+ (instancetype)fromDictionary:(NSDictionary *)dict;
+ (NSString *)mpvColorStringFromHex:(NSString *)hex alpha:(double)alpha;
@end

@interface MPVConfigManager : NSObject

+ (instancetype)shared;

// Documents/mpv/ paths exposed in the iOS Files app. On the Mac they are in Application Support/PPlay/mpv/
@property (nonatomic, readonly) NSString *mpvRootDirectory;
@property (nonatomic, readonly) NSString *mpvConfPath;
@property (nonatomic, readonly) NSString *inputConfPath;
@property (nonatomic, readonly) NSString *shadersDirectory;
@property (nonatomic, readonly) NSString *fp16ShadersDirectory;
@property (nonatomic, readonly) NSString *fontsDirectory;
/// What the owner of these devices added to the app for themselves, outside the project. It needn't exist.
@property (nonatomic, readonly) NSString *personalDirectory;
@property (nonatomic, readonly) NSString *scriptsDirectory;
@property (nonatomic, readonly) NSString *scriptOptsDirectory;
@property (nonatomic, readonly) NSString *profilesDirectory;
@property (atomic, copy, nullable) NSString *otaProfilePath;
@property (nonatomic, readonly) NSString *subtitleStylePath;
@property (nonatomic, readonly) NSString *importedSubtitlesDirectory;
@property (nonatomic, readonly) NSString *screenshotsDirectory;
@property (nonatomic, readonly) NSString *shaderCacheDirectory;
@property (nonatomic, readonly) NSString *iccCacheDirectory;

// App preferences
@property (nonatomic, assign) BOOL autoPlayNext;
@property (nonatomic, assign) BOOL showSkipButtons;
@property (nonatomic, assign) BOOL autoSkipOpening;
@property (nonatomic, assign) BOOL autoSkipEnding;
@property (nonatomic, assign) BOOL statsHUDEnabled;
@property (nonatomic, assign) BOOL optimizeIOSMemory;
@property (nonatomic, assign) BOOL autoThermalCool;
@property (nonatomic, assign) BOOL shaderTurboMode;
@property (nonatomic, assign) double renderScaleFactor;
@property (nonatomic, copy) NSString *videoOutputBackend;
@property (nonatomic, assign) BOOL useFP16Shaders;
@property (nonatomic, assign) BOOL smartShaderGuard;
@property (nonatomic, assign) BOOL proMotionMatch;
@property (nonatomic, copy, nullable) NSString *activeProfileName;
@property (nonatomic, copy, nullable) NSString *activeCustomPresetId;
@property (nonatomic, readonly) NSString *activePresetDisplayTitle;
@property (nonatomic, copy) NSArray<NSString *> *enabledShaderPaths;
@property (nonatomic, copy) NSString *lastStremioURL;

/// Ensures Documents/mpv/ subdirectories exist and copies starter config templates once.
- (void)ensureDirectoryStructureAndSeedDefaults;

+ (NSArray<NSString *> *)anime4KSizes;
+ (NSArray<NSString *> *)anime4KChainForSize:(NSString *)size soft:(BOOL)soft;
+ (nullable NSString *)anime4KTitleForChain:(NSArray<NSString *> *)names;

/// Lists .glsl shader filenames in Documents/mpv/shaders/
- (NSArray<NSString *> *)availableGLSLShaders;
- (NSString *)fullPathForShaderName:(NSString *)shaderName;
- (NSString *)effectivePathForShaderName:(NSString *)shaderName;
- (NSArray<NSString *> *)lightweightShaderPaths:(NSArray<NSString *> *)paths;
- (NSInteger)generateFP16OptimizedShaders;
- (void)clearFP16ShaderCache;
- (void)setEnabledShaderNames:(NSArray<NSString *> *)names;

/// Parses [profile-name] blocks from mpv.conf (respecting optional `profile-desc=`)
- (NSArray<MPVProfileInfo *> *)availableProfiles;

/// User-created My presets stored in Documents/mpv/custom_presets.json
@property (nonatomic, readonly) NSString *customPresetsPath;
- (NSArray<MPVCustomPreset *> *)customPresets;
- (nullable MPVCustomPreset *)customPresetWithId:(NSString *)presetId;
- (void)saveCustomPreset:(MPVCustomPreset *)preset;
- (void)deleteCustomPresetWithId:(NSString *)presetId;

/// Checks if mpv.conf explicitly defines a given option (e.g., `tone-mapping`, `deband`)
- (BOOL)hasExplicitOverrideForKey:(NSString *)key;
- (NSSet<NSString *> *)explicitTopLevelMPVConfKeys;

/// Saved Subtitle Style & Custom Fonts
- (MPVSubtitleStyle *)subtitleStyle;
- (void)saveSubtitleStyle:(MPVSubtitleStyle *)style;
- (void)registerCustomFontsOnce;
- (NSArray<NSString *> *)availableCustomFontNames;

/// mpv.conf read/write for the in-app editor
- (NSString *)readMPVConf;
- (BOOL)writeMPVConf:(NSString *)content error:(NSError * _Nullable * _Nullable)error;

/// Option override persistence (from Drawer sliders/toggles)
- (NSDictionary<NSString *, id> *)savedMPVOptionOverrides;
- (void)saveMPVOptionOverride:(id)value forKey:(NSString *)key;
- (void)clearMPVOptionOverrides;

/// Local resume position cache (keyed by SHA-256 of canonical stream ID/URL)
- (NSTimeInterval)savedPositionForKey:(NSString *)mediaKey duration:(NSTimeInterval)duration;
/// When that was saved, in seconds since 1970. 0 when it isn't known.
- (NSTimeInterval)savedTimeForKey:(NSString *)mediaKey;
- (void)savePosition:(NSTimeInterval)position duration:(NSTimeInterval)duration forKey:(NSString *)mediaKey;

@end

NS_ASSUME_NONNULL_END
