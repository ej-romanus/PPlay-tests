#import "MPVConfigManager.h"
#import <CommonCrypto/CommonDigest.h>
#import <CoreText/CoreText.h>

NSString * const kSMPVPrefAutoPlayNext          = @"SMPVAutoPlayNext";
NSString * const kSMPVPrefShowSkipButtons       = @"SMPVShowSkipButtons";
NSString * const kSMPVPrefAutoSkipOpening       = @"SMPVAutoSkipOpening";
NSString * const kSMPVPrefAutoSkipEnding        = @"SMPVAutoSkipEnding";
NSString * const kSMPVPrefStatsHUDEnabled       = @"SMPVStatsHUDEnabled";
NSString * const kSMPVPrefActiveProfile         = @"SMPVActiveProfile";
NSString * const kSMPVPrefActiveCustomPresetId  = @"SMPVActiveCustomPresetId";
NSString * const kSMPVPrefEnabledShaders        = @"SMPVEnabledShaders";
NSString * const kSMPVPrefLastStremioURL        = @"SMPVLastStremioURL";
NSString * const kSMPVPrefExternalPlayerScheme  = @"SMPVExternalPlayerScheme";
NSString * const kSMPVPrefOptimizeIOSMemory     = @"SMPVOptimizeIOSMemory";
NSString * const kSMPVPrefAutoThermalCool       = @"SMPVAutoThermalCool";
NSString * const kSMPVPrefShaderTurboMode       = @"SMPVShaderTurboMode";
NSString * const kSMPVPrefRenderScaleFactor     = @"SMPVRenderScaleFactor";
NSString * const kSMPVPrefVideoOutputBackend    = @"SMPVVideoOutputBackend";
NSString * const kSMPVPrefUseFP16Shaders        = @"SMPVUseFP16Shaders";
NSString * const kSMPVPrefSmartShaderGuard      = @"SMPVSmartShaderGuard";
NSString * const kSMPVPrefProMotionMatch        = @"SMPVProMotionMatch";

static NSString * const kSMPVPrefOptionOverrides = @"SMPVOptionOverrides";
static NSString * const kSMPVPrefResumePositions = @"SMPVResumePositions";

@implementation MPVProfileInfo
@end

@implementation MPVCustomPreset

- (instancetype)init {
    self = [super init];
    if (self) {
        _presetId = [[NSUUID UUID] UUIDString];
        _name = @"My preset";
        _presetDescription = @"";
        _shaderNames = @[];
        _scaler = @"ewa_lanczossharp";
        _toneMapping = @"spline";
        _deband = NO;
        _interpolation = NO;
        _targetContrastInf = NO;
        _videoFilterMode = @"none";
        _audioFilterMode = @"none";
        _extraOptions = @"";
    }
    return self;
}

- (id)copyWithZone:(NSZone *)zone {
    MPVCustomPreset *c = [[MPVCustomPreset allocWithZone:zone] init];
    c.presetId = self.presetId;
    c.name = self.name;
    c.presetDescription = self.presetDescription;
    c.shaderNames = self.shaderNames;
    c.scaler = self.scaler;
    c.toneMapping = self.toneMapping;
    c.deband = self.deband;
    c.interpolation = self.interpolation;
    c.targetContrastInf = self.targetContrastInf;
    c.videoFilterMode = self.videoFilterMode;
    c.audioFilterMode = self.audioFilterMode;
    c.extraOptions = self.extraOptions;
    return c;
}

- (NSDictionary<NSString *, id> *)toDictionary {
    return @{
        @"presetId": self.presetId ?: [[NSUUID UUID] UUIDString],
        @"name": self.name ?: @"My preset",
        @"presetDescription": self.presetDescription ?: @"",
        @"shaderNames": self.shaderNames ?: @[],
        @"scaler": self.scaler ?: @"ewa_lanczossharp",
        @"toneMapping": self.toneMapping ?: @"spline",
        @"deband": @(self.deband),
        @"interpolation": @(self.interpolation),
        @"targetContrastInf": @(self.targetContrastInf),
        @"videoFilterMode": self.videoFilterMode ?: @"none",
        @"audioFilterMode": self.audioFilterMode ?: @"none",
        @"extraOptions": self.extraOptions ?: @""
    };
}

+ (instancetype)fromDictionary:(NSDictionary *)dict {
    MPVCustomPreset *p = [[MPVCustomPreset alloc] init];
    if (![dict isKindOfClass:[NSDictionary class]]) return p;
    if ([dict[@"presetId"] isKindOfClass:[NSString class]] && [dict[@"presetId"] length]) p.presetId = dict[@"presetId"];
    if ([dict[@"name"] isKindOfClass:[NSString class]]) p.name = dict[@"name"];
    if ([dict[@"presetDescription"] isKindOfClass:[NSString class]]) p.presetDescription = dict[@"presetDescription"];
    if ([dict[@"shaderNames"] isKindOfClass:[NSArray class]]) {
        NSMutableArray *clean = [NSMutableArray array];
        for (id s in (NSArray *)dict[@"shaderNames"]) {
            if ([s isKindOfClass:[NSString class]]) [clean addObject:s];
        }
        p.shaderNames = clean;
    }
    if ([dict[@"scaler"] isKindOfClass:[NSString class]]) p.scaler = dict[@"scaler"];
    if ([dict[@"toneMapping"] isKindOfClass:[NSString class]]) p.toneMapping = dict[@"toneMapping"];
    if ([dict[@"deband"] respondsToSelector:@selector(boolValue)]) p.deband = [dict[@"deband"] boolValue];
    if ([dict[@"interpolation"] respondsToSelector:@selector(boolValue)]) p.interpolation = [dict[@"interpolation"] boolValue];
    if ([dict[@"targetContrastInf"] respondsToSelector:@selector(boolValue)]) p.targetContrastInf = [dict[@"targetContrastInf"] boolValue];
    if ([dict[@"videoFilterMode"] isKindOfClass:[NSString class]]) p.videoFilterMode = dict[@"videoFilterMode"];
    if ([dict[@"audioFilterMode"] isKindOfClass:[NSString class]]) p.audioFilterMode = dict[@"audioFilterMode"];
    if ([dict[@"extraOptions"] isKindOfClass:[NSString class]]) p.extraOptions = dict[@"extraOptions"];
    return p;
}

@end

@implementation MPVSubtitleStyle

- (instancetype)init {
    self = [super init];
    if (self) {
        _themeName = @"OLED Soft White";
        _fontFamily = @"";
        _fontSize = 52.0;
        _scale = 1.0;
        _bold = NO;
        _italic = NO;
        _spacing = 0.0;
        _textColorHex = @"#D8D8D8";
        _textOpacity = 1.0;
        _borderStyle = @"outline-and-shadow";
        _borderSize = 2.4;
        _borderColorHex = @"#000000";
        _borderOpacity = 0.90;
        _backColorHex = @"#000000";
        _backOpacity = 0.45;
        _shadowOffset = 1.2;
        _blur = 0.0;
        _pos = MPVSubtitleRest;
        _marginY = 28;
        _marginX = 25;
        _alignX = @"center";
        _alignY = @"bottom";
        _assOverride = @"no";
        _useMargins = YES;
        _blendSubtitles = @"no";
        _fixTiming = NO;
        _pgsGauss = 0.0;
        _pgsGray = NO;
    }
    return self;
}

- (id)copyWithZone:(NSZone *)zone {
    MPVSubtitleStyle *s = [[MPVSubtitleStyle allocWithZone:zone] init];
    s.themeName = self.themeName;
    s.fontFamily = self.fontFamily;
    s.fontSize = self.fontSize;
    s.scale = self.scale;
    s.bold = self.bold;
    s.italic = self.italic;
    s.spacing = self.spacing;
    s.textColorHex = self.textColorHex;
    s.textOpacity = self.textOpacity;
    s.borderStyle = self.borderStyle;
    s.borderSize = self.borderSize;
    s.borderColorHex = self.borderColorHex;
    s.borderOpacity = self.borderOpacity;
    s.backColorHex = self.backColorHex;
    s.backOpacity = self.backOpacity;
    s.shadowOffset = self.shadowOffset;
    s.blur = self.blur;
    s.pos = self.pos;
    s.covered = self.covered;
    s.side = self.side;
    s.anywhere = self.anywhere;
    s.x = self.x;
    s.y = self.y;
    s.roof = self.roof;
    s.floor = self.floor;
    s.wide = self.wide;
    s.hasSecond = self.hasSecond;
    s.marginY = self.marginY;
    s.marginX = self.marginX;
    s.alignX = self.alignX;
    s.alignY = self.alignY;
    s.assOverride = self.assOverride;
    s.useMargins = self.useMargins;
    s.blendSubtitles = self.blendSubtitles;
    s.fixTiming = self.fixTiming;
    s.hidesSounds = self.hidesSounds;
    s.pgsGauss = self.pgsGauss;
    s.pgsGray = self.pgsGray;
    return s;
}

- (NSDictionary<NSString *, id> *)toDictionary {
    return @{
        @"themeName": self.themeName ?: @"Custom",
        @"fontFamily": self.fontFamily ?: @"",
        @"fontSize": @(self.fontSize),
        @"scale": @(self.scale),
        @"bold": @(self.bold),
        @"italic": @(self.italic),
        @"spacing": @(self.spacing),
        @"textColorHex": self.textColorHex ?: @"#D8D8D8",
        @"textOpacity": @(self.textOpacity),
        @"borderStyle": self.borderStyle ?: @"outline-and-shadow",
        @"borderSize": @(self.borderSize),
        @"borderColorHex": self.borderColorHex ?: @"#000000",
        @"borderOpacity": @(self.borderOpacity),
        @"backColorHex": self.backColorHex ?: @"#000000",
        @"backOpacity": @(self.backOpacity),
        @"shadowOffset": @(self.shadowOffset),
        @"blur": @(self.blur),
        @"pos": @(self.pos),
        @"marginY": @(self.marginY),
        @"marginX": @(self.marginX),
        @"alignX": self.alignX ?: @"center",
        @"alignY": self.alignY ?: @"bottom",
        @"assOverride": self.assOverride ?: @"no",
        @"useMargins": @(self.useMargins),
        @"blendSubtitles": self.blendSubtitles ?: @"no",
        @"fixTiming": @(self.fixTiming),
        @"pgsGauss": @(self.pgsGauss),
        @"pgsGray": @(self.pgsGray)
    };
}

+ (instancetype)fromDictionary:(NSDictionary *)dict {
    MPVSubtitleStyle *s = [[MPVSubtitleStyle alloc] init];
    if (![dict isKindOfClass:[NSDictionary class]]) return s;
    if ([dict[@"themeName"] isKindOfClass:[NSString class]]) s.themeName = dict[@"themeName"];
    if ([dict[@"fontFamily"] isKindOfClass:[NSString class]]) s.fontFamily = dict[@"fontFamily"];
    if ([dict[@"fontSize"] respondsToSelector:@selector(doubleValue)]) s.fontSize = MAX(24.0, MIN(96.0, [dict[@"fontSize"] doubleValue]));
    if ([dict[@"scale"] respondsToSelector:@selector(doubleValue)]) s.scale = MAX(0.4, MIN(2.5, [dict[@"scale"] doubleValue]));
    if ([dict[@"bold"] respondsToSelector:@selector(boolValue)]) s.bold = [dict[@"bold"] boolValue];
    if ([dict[@"italic"] respondsToSelector:@selector(boolValue)]) s.italic = [dict[@"italic"] boolValue];
    if ([dict[@"spacing"] respondsToSelector:@selector(doubleValue)]) s.spacing = MAX(-2.0, MIN(6.0, [dict[@"spacing"] doubleValue]));
    if ([dict[@"textColorHex"] isKindOfClass:[NSString class]]) s.textColorHex = dict[@"textColorHex"];
    if ([dict[@"textOpacity"] respondsToSelector:@selector(doubleValue)]) s.textOpacity = MAX(0.3, MIN(1.0, [dict[@"textOpacity"] doubleValue]));
    if ([dict[@"borderStyle"] isKindOfClass:[NSString class]]) s.borderStyle = dict[@"borderStyle"];
    if ([dict[@"borderSize"] respondsToSelector:@selector(doubleValue)]) s.borderSize = MAX(0.0, MIN(8.0, [dict[@"borderSize"] doubleValue]));
    if ([dict[@"borderColorHex"] isKindOfClass:[NSString class]]) s.borderColorHex = dict[@"borderColorHex"];
    if ([dict[@"borderOpacity"] respondsToSelector:@selector(doubleValue)]) s.borderOpacity = MAX(0.0, MIN(1.0, [dict[@"borderOpacity"] doubleValue]));
    if ([dict[@"backColorHex"] isKindOfClass:[NSString class]]) s.backColorHex = dict[@"backColorHex"];
    if ([dict[@"backOpacity"] respondsToSelector:@selector(doubleValue)]) s.backOpacity = MAX(0.0, MIN(1.0, [dict[@"backOpacity"] doubleValue]));
    if ([dict[@"shadowOffset"] respondsToSelector:@selector(doubleValue)]) s.shadowOffset = MAX(0.0, MIN(6.0, [dict[@"shadowOffset"] doubleValue]));
    if ([dict[@"blur"] respondsToSelector:@selector(doubleValue)]) s.blur = MAX(0.0, MIN(5.0, [dict[@"blur"] doubleValue]));
    if ([dict[@"pos"] respondsToSelector:@selector(integerValue)]) s.pos = MAX(0, MIN(100, [dict[@"pos"] integerValue]));
    if ([dict[@"marginY"] respondsToSelector:@selector(integerValue)]) s.marginY = MAX(0, MIN(120, [dict[@"marginY"] integerValue]));
    if ([dict[@"marginX"] respondsToSelector:@selector(integerValue)]) s.marginX = MAX(0, MIN(120, [dict[@"marginX"] integerValue]));
    if ([dict[@"alignX"] isKindOfClass:[NSString class]]) s.alignX = dict[@"alignX"];
    if ([dict[@"alignY"] isKindOfClass:[NSString class]]) s.alignY = dict[@"alignY"];
    if ([dict[@"assOverride"] isKindOfClass:[NSString class]]) s.assOverride = dict[@"assOverride"];
    if ([dict[@"useMargins"] respondsToSelector:@selector(boolValue)]) s.useMargins = [dict[@"useMargins"] boolValue];
    if ([dict[@"blendSubtitles"] isKindOfClass:[NSString class]]) s.blendSubtitles = dict[@"blendSubtitles"];
    if ([dict[@"fixTiming"] respondsToSelector:@selector(boolValue)]) s.fixTiming = [dict[@"fixTiming"] boolValue];
    if ([dict[@"pgsGauss"] respondsToSelector:@selector(doubleValue)]) s.pgsGauss = MAX(0.0, MIN(3.0, [dict[@"pgsGauss"] doubleValue]));
    if ([dict[@"pgsGray"] respondsToSelector:@selector(boolValue)]) s.pgsGray = [dict[@"pgsGray"] boolValue];
    return s;
}

+ (NSString *)mpvColorStringFromHex:(NSString *)hex alpha:(double)alpha {
    NSString *clean = [[hex stringByReplacingOccurrencesOfString:@"#" withString:@""]
                       stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
    unsigned int rgb = 0xFFFFFF;
    if (clean.length >= 6) {
        [[NSScanner scannerWithString:[clean substringToIndex:6]] scanHexInt:&rgb];
    }
    double r = ((rgb >> 16) & 0xFF) / 255.0;
    double g = ((rgb >> 8) & 0xFF) / 255.0;
    double b = (rgb & 0xFF) / 255.0;
    double a = MAX(0.0, MIN(1.0, alpha));
    return [NSString stringWithFormat:@"%.3f/%.3f/%.3f/%.3f", r, g, b, a];
}

@end

@implementation MPVConfigManager {
    BOOL _customFontsRegistered;
}

+ (instancetype)shared {
    static MPVConfigManager *instance = nil;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        instance = [[MPVConfigManager alloc] init];
    });
    return instance;
}

- (instancetype)init {
    self = [super init];
    if (self) {
        NSUserDefaults *ud = [NSUserDefaults standardUserDefaults];
        [ud registerDefaults:@{
            kSMPVPrefAutoPlayNext: @YES,
            kSMPVPrefShowSkipButtons: @YES,
            kSMPVPrefAutoSkipOpening: @YES,
            kSMPVPrefAutoSkipEnding: @NO,
            @"SkipRecaps": @YES, @"SkipCredits": @NO, @"SkipPreviews": @NO,
            @"CinemaControls": @YES, @"SkipUndo": @YES,
            kSMPVPrefStatsHUDEnabled: @NO,
            kSMPVPrefOptimizeIOSMemory: @YES,
            kSMPVPrefAutoThermalCool: @YES,
            kSMPVPrefShaderTurboMode: @NO,
            kSMPVPrefRenderScaleFactor: @1.0,
            kSMPVPrefVideoOutputBackend: @"gpu-next",
            kSMPVPrefUseFP16Shaders: @NO,
            kSMPVPrefSmartShaderGuard: @YES,
            kSMPVPrefProMotionMatch: @YES,
            kSMPVPrefEnabledShaders: @[],
            kSMPVPrefLastStremioURL: @""
        }];
        // This used to be a switch for three episodes.
        if ([ud boolForKey:@"BingeBreak"]) { [ud setInteger:3 forKey:@"StillWatching"]; [ud removeObjectForKey:@"BingeBreak"]; }
    }
    return self;
}

static NSString *Inside(NSSearchPathDirectory place, NSString *name) {
    NSString *folder = NSSearchPathForDirectoriesInDomains(place, NSUserDomainMask, YES).firstObject ?: NSTemporaryDirectory();
#if TARGET_OS_OSX
    // Every program's are together there. Debug builds and tests stay away from the real app's.
    folder = [folder stringByAppendingPathComponent:[NSBundle.mainBundle.bundleIdentifier hasSuffix:@".debug"] ? @"PPlay Debug" : @"PPlay"];
#endif
    return [folder stringByAppendingPathComponent:name];
}
/// The app's own Documents on iOS, which the Files app shows. On the Mac, Documents is the viewer's.
static NSString *Visible(NSString *name) { return Inside(TARGET_OS_OSX ? NSApplicationSupportDirectory : NSDocumentDirectory, name); }
static NSString *Cached(NSString *name) { return Inside(NSCachesDirectory, name); }

- (NSString *)mpvRootDirectory { return Visible(@"mpv"); }

- (NSString *)mpvConfPath        { return [self.mpvRootDirectory stringByAppendingPathComponent:@"mpv.conf"]; }
- (NSString *)inputConfPath      { return [self.mpvRootDirectory stringByAppendingPathComponent:@"input.conf"]; }
- (NSString *)shadersDirectory   { return [self.mpvRootDirectory stringByAppendingPathComponent:@"shaders"]; }
- (NSString *)fp16ShadersDirectory { return [self.mpvRootDirectory stringByAppendingPathComponent:@"shaders_fp16"]; }
- (NSString *)fontsDirectory     { return [self.mpvRootDirectory stringByAppendingPathComponent:@"fonts"]; }
- (NSString *)personalDirectory {
#if TARGET_OS_OSX
    NSString *support = NSSearchPathForDirectoriesInDomains(NSApplicationSupportDirectory, NSUserDomainMask, YES).firstObject;
    return [support stringByAppendingPathComponent:@"PPlay mine"];
#else
    return [NSBundle.mainBundle.bundlePath stringByAppendingPathComponent:@"Mine"];
#endif
}
- (NSString *)scriptsDirectory   { return [self.mpvRootDirectory stringByAppendingPathComponent:@"scripts"]; }
- (NSString *)scriptOptsDirectory{ return [self.mpvRootDirectory stringByAppendingPathComponent:@"script-opts"]; }
- (NSString *)profilesDirectory  { return [self.mpvRootDirectory stringByAppendingPathComponent:@"profiles"]; }
- (NSString *)subtitleStylePath  { return [self.mpvRootDirectory stringByAppendingPathComponent:@"subtitle_style.json"]; }
- (NSString *)importedSubtitlesDirectory { return [self.mpvRootDirectory stringByAppendingPathComponent:@"imported_subs"]; }
- (NSString *)screenshotsDirectory { return Visible(@"Screenshots"); }
- (NSString *)shaderCacheDirectory { return Cached(@"mpv-shader-cache"); }
- (NSString *)iccCacheDirectory { return Cached(@"mpv-icc-cache"); }

- (nullable NSString *)bundledMPVTemplateDirectory {
    NSBundle *main = [NSBundle mainBundle];
    NSString *bundlePath = [main pathForResource:@"PPlay" ofType:@"bundle"];
    if (bundlePath) {
        NSString *sub = [bundlePath stringByAppendingPathComponent:@"mpv"];
        if ([[NSFileManager defaultManager] fileExistsAtPath:sub]) {
            return sub;
        }
    }
    NSString *direct = [main.resourcePath stringByAppendingPathComponent:@"mpv"];
    if ([[NSFileManager defaultManager] fileExistsAtPath:direct]) {
        return direct;
    }
    return nil;
}

- (void)ensureDirectoryStructureAndSeedDefaults {
    NSFileManager *fm = [NSFileManager defaultManager];
    NSArray<NSString *> *dirs = @[
        self.mpvRootDirectory,
        self.shadersDirectory,
        self.fp16ShadersDirectory,
        self.fontsDirectory,
        self.scriptsDirectory,
        self.scriptOptsDirectory,
        self.profilesDirectory,
        self.importedSubtitlesDirectory,
        self.screenshotsDirectory,
        self.shaderCacheDirectory,
        self.iccCacheDirectory
    ];
    for (NSString *dir in dirs) {
        if (![fm fileExistsAtPath:dir]) {
            [fm createDirectoryAtPath:dir withIntermediateDirectories:YES attributes:nil error:nil];
        }
    }

    // Fonts have to be in the one folder that both players read.
    NSString *personalFonts = [self.personalDirectory stringByAppendingPathComponent:@"fonts"];
    for (NSString *name in [fm contentsOfDirectoryAtPath:personalFonts error:nil]) {
        NSString *dst = [self.fontsDirectory stringByAppendingPathComponent:name];
        if (![fm fileExistsAtPath:dst]) [fm copyItemAtPath:[personalFonts stringByAppendingPathComponent:name] toPath:dst error:nil];
    }

    NSString *templateDir = [self bundledMPVTemplateDirectory];
    if (templateDir) {
        // Supply the picker on first launch and upgrades. Never replace user edits, only a copy
        // that is still exactly what an earlier version of the app put there.
        NSDictionary<NSString *,NSSet<NSString *> *> *corrected = @{
            @"SSimSuperRes.glsl": [NSSet setWithObject:@"b8e4014f813aaca29215a0f303288765009cdcadefbf4f17306187f798ce7e60"],
            @"ArtCNN_C4F16_Anime.glsl": [NSSet setWithObjects:@"e52b660fe5b629f9af98b48809b880be941175134700f8f66cc0e611e28f6c41",@"30cfa13a55536b5732e48ea1dc171600322f02dec0b70c9216a6ffe8d81a42b3",nil],
            @"ArtCNN_C4F16_Anime_B1.glsl": [NSSet setWithObjects:@"6f9cf0e3566edadc3ed56259f0c0125720efe7a1de920ee0af4e703c23133efa",@"d31d328f31f3a503da2b8da9eaf57ea980e541e3ab618fb600c11ed9d7d6cc3f",nil],
            @"ArtCNN_C4F16_Anime_B2.glsl": [NSSet setWithObjects:@"53513e0ddbcdee9833a2f4c5fb1867c7841a46b06f85f27fc1f0c39e808ae81c",@"e12edcbd60ad55903115b4a6de2d0ee75899e94c3911cc033cc276da1178c69b",nil],
            @"ArtCNN_C4F16_Anime_S1.glsl": [NSSet setWithObjects:@"c8a6fdb7db3057899050dec1a9dc144aadb247bd228679fe82fce6f4538b4f23",@"939cd2ddb4a2fb81b261a7f707d1faf6dd0366797a5553909c8be2bc6f6c92f7",nil],
            @"ArtCNN_C4F16_Anime_S2.glsl": [NSSet setWithObjects:@"593aa604186f002977dc825b2e06fb32ac45398d0519a2c0c065386024617a90",@"352ce12a0ca5aa93b2c9052bcb3646e8378c7a6c1d37d63d01b380d49a0ec1fe",nil],
        };
        NSString *bundled = [templateDir stringByAppendingPathComponent:@"shaders"];
        for (NSString *name in [fm contentsOfDirectoryAtPath:bundled error:nil]) {
            if (![name hasSuffix:@".glsl"]) continue;
            NSString *dst = [self.shadersDirectory stringByAppendingPathComponent:name];
            if (corrected[name] && [corrected[name] containsObject:[self digest:[NSData dataWithContentsOfFile:dst]]]) [fm removeItemAtPath:dst error:nil];
            if (![fm fileExistsAtPath:dst]) {
                [fm copyItemAtPath:[bundled stringByAppendingPathComponent:name] toPath:dst error:nil];
            }
        }
        NSString *srcConf = [templateDir stringByAppendingPathComponent:@"mpv.conf"];
        if ([fm fileExistsAtPath:srcConf] && ![fm fileExistsAtPath:self.mpvConfPath]) {
            [fm copyItemAtPath:srcConf toPath:self.mpvConfPath error:nil];
        }
        NSString *srcInput = [templateDir stringByAppendingPathComponent:@"input.conf"];
        if ([fm fileExistsAtPath:srcInput] && ![fm fileExistsAtPath:self.inputConfPath]) {
            [fm copyItemAtPath:srcInput toPath:self.inputConfPath error:nil];
        }
        NSString *srcJitGuard = [[templateDir stringByAppendingPathComponent:@"scripts"] stringByAppendingPathComponent:@"00-ios-jit-guard.lua"];
        NSString *dstJitGuard = [self.scriptsDirectory stringByAppendingPathComponent:@"00-ios-jit-guard.lua"];
        if ([fm fileExistsAtPath:srcJitGuard] && ![fm fileExistsAtPath:dstJitGuard]) {
            [fm copyItemAtPath:srcJitGuard toPath:dstJitGuard error:nil];
        }
    }

    // Always ensure a baseline mpv.conf exists even if bundle lookup wasn't populated
    if (![fm fileExistsAtPath:self.mpvConfPath]) {
        NSString *fallback = @"gpu-api=vulkan\ngpu-context=moltenvk\nhwdec=videotoolbox\n";
        [fallback writeToFile:self.mpvConfPath atomically:YES encoding:NSUTF8StringEncoding error:nil];
    }
}

#pragma mark - Preferences

- (BOOL)autoPlayNext    { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefAutoPlayNext]; }
- (void)setAutoPlayNext:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefAutoPlayNext]; }

- (BOOL)showSkipButtons { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefShowSkipButtons]; }
- (void)setShowSkipButtons:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefShowSkipButtons]; }

- (BOOL)autoSkipOpening { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefAutoSkipOpening]; }
- (void)setAutoSkipOpening:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefAutoSkipOpening]; }

- (BOOL)autoSkipEnding  { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefAutoSkipEnding]; }
- (void)setAutoSkipEnding:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefAutoSkipEnding]; }

- (BOOL)statsHUDEnabled { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefStatsHUDEnabled]; }
- (void)setStatsHUDEnabled:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefStatsHUDEnabled]; }

- (BOOL)optimizeIOSMemory { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefOptimizeIOSMemory]; }
- (void)setOptimizeIOSMemory:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefOptimizeIOSMemory]; }

- (BOOL)autoThermalCool { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefAutoThermalCool]; }
- (void)setAutoThermalCool:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefAutoThermalCool]; }

- (BOOL)shaderTurboMode { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefShaderTurboMode]; }
- (void)setShaderTurboMode:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefShaderTurboMode]; }

- (double)renderScaleFactor {
    double v = [[NSUserDefaults standardUserDefaults] doubleForKey:kSMPVPrefRenderScaleFactor];
    return (v >= 0.5 && v <= 1.0) ? v : 1.0;
}
- (void)setRenderScaleFactor:(double)f {
    double clamped = MAX(0.5, MIN(1.0, f));
    [[NSUserDefaults standardUserDefaults] setDouble:clamped forKey:kSMPVPrefRenderScaleFactor];
}

- (NSString *)videoOutputBackend {
    NSString *s = [[NSUserDefaults standardUserDefaults] stringForKey:kSMPVPrefVideoOutputBackend];
    return ([@[@"gpu", @"gpu-next", @"metal"] containsObject:s]) ? s : @"gpu-next";
}
- (void)setVideoOutputBackend:(NSString *)backend {
    NSString *clean = [@[@"gpu", @"metal"] containsObject:backend] ? backend : @"gpu-next";
    [[NSUserDefaults standardUserDefaults] setObject:clean forKey:kSMPVPrefVideoOutputBackend];
}

- (BOOL)useFP16Shaders { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefUseFP16Shaders]; }
- (void)setUseFP16Shaders:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefUseFP16Shaders]; }

- (BOOL)smartShaderGuard { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefSmartShaderGuard]; }
- (void)setSmartShaderGuard:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefSmartShaderGuard]; }

- (BOOL)proMotionMatch { return [[NSUserDefaults standardUserDefaults] boolForKey:kSMPVPrefProMotionMatch]; }
- (void)setProMotionMatch:(BOOL)v { [[NSUserDefaults standardUserDefaults] setBool:v forKey:kSMPVPrefProMotionMatch]; }

- (NSString *)activeProfileName { return [[NSUserDefaults standardUserDefaults] stringForKey:kSMPVPrefActiveProfile]; }
- (void)setActiveProfileName:(NSString *)name {
    if (name.length > 0) {
        [[NSUserDefaults standardUserDefaults] removeObjectForKey:kSMPVPrefActiveCustomPresetId];
        [[NSUserDefaults standardUserDefaults] setObject:name forKey:kSMPVPrefActiveProfile];
    } else {
        [[NSUserDefaults standardUserDefaults] removeObjectForKey:kSMPVPrefActiveProfile];
    }
}

- (NSString *)activeCustomPresetId { return [[NSUserDefaults standardUserDefaults] stringForKey:kSMPVPrefActiveCustomPresetId]; }
- (void)setActiveCustomPresetId:(NSString *)presetId {
    if (presetId.length > 0) {
        [[NSUserDefaults standardUserDefaults] removeObjectForKey:kSMPVPrefActiveProfile];
        [[NSUserDefaults standardUserDefaults] setObject:presetId forKey:kSMPVPrefActiveCustomPresetId];
    } else {
        [[NSUserDefaults standardUserDefaults] removeObjectForKey:kSMPVPrefActiveCustomPresetId];
    }
}

- (NSString *)activePresetDisplayTitle {
    NSString *customId = self.activeCustomPresetId;
    if (customId.length > 0) {
        MPVCustomPreset *p = [self customPresetWithId:customId];
        if (p.name.length > 0) return p.name;
    }
    NSString *prof = self.activeProfileName;
    if (prof.length > 0) return prof;
    NSArray *names = [self.enabledShaderPaths valueForKey:@"lastPathComponent"];
    return [MPVConfigManager anime4KTitleForChain:names] ?: (names.count ? @"Custom GLSL" : @"Base");
}

- (NSArray<NSString *> *)enabledShaderPaths {
    NSArray *arr = [[NSUserDefaults standardUserDefaults] arrayForKey:kSMPVPrefEnabledShaders];
    // iOS can change the Documents container UUID on reinstalls and updates.
    NSMutableArray *paths = [NSMutableArray array];
    for (NSString *path in arr) {
        NSString *parent = path.stringByDeletingLastPathComponent;
        if ([parent hasSuffix:@"/mpv/shaders"] || [parent hasSuffix:@"/mpv/shaders_fp16"]) {
            [paths addObject:[self fullPathForShaderName:path.lastPathComponent]];
        } else {
            [paths addObject:[self fullPathForShaderName:path]];
        }
    }
    return paths;
}

- (void)setEnabledShaderPaths:(NSArray<NSString *> *)paths {
    [[NSUserDefaults standardUserDefaults] setObject:(paths ?: @[]) forKey:kSMPVPrefEnabledShaders];
}

- (NSString *)lastStremioURL {
    NSString *s = [[NSUserDefaults standardUserDefaults] stringForKey:kSMPVPrefLastStremioURL];
    return s.length > 0 ? s : @"";
}

- (void)setLastStremioURL:(NSString *)url {
    if (url.length > 0) {
        [[NSUserDefaults standardUserDefaults] setObject:url forKey:kSMPVPrefLastStremioURL];
    }
}

#pragma mark - Shaders & Profiles

+ (NSArray<NSString *> *)anime4KSizes {
    return @[@"M", @"L", @"VL", @"UL"];
}

+ (NSArray<NSString *> *)anime4KChainForSize:(NSString *)size soft:(BOOL)soft {
    if (![[self anime4KSizes] containsObject:size]) return @[];
    NSMutableArray *chain = [NSMutableArray arrayWithArray:@[
        @"Anime4K_Clamp_Highlights.glsl",
        [NSString stringWithFormat:@"Anime4K_Restore_CNN_%@%@.glsl", soft ? @"Soft_" : @"", size],
        [NSString stringWithFormat:@"Anime4K_Upscale_CNN_x2_%@.glsl", size],
        @"Anime4K_AutoDownscalePre_x2.glsl",
        @"Anime4K_AutoDownscalePre_x4.glsl"
    ]];
    // Match the shipped Mode A profiles. Keep VL and UL single-pass.
    if ([size isEqualToString:@"M"]) [chain addObject:@"Anime4K_Upscale_CNN_x2_S.glsl"];
    if ([size isEqualToString:@"L"]) [chain addObject:@"Anime4K_Upscale_CNN_x2_M.glsl"];
    return chain;
}

+ (NSString *)anime4KTitleForChain:(NSArray<NSString *> *)names {
    for (NSString *size in [self anime4KSizes]) {
        for (NSNumber *soft in @[@NO, @YES]) {
            if ([names isEqualToArray:[self anime4KChainForSize:size soft:soft.boolValue]]) {
                return [NSString stringWithFormat:@"Anime4K %@%@", size, soft.boolValue ? @" Soft" : @""];
            }
        }
    }
    return nil;
}

- (NSArray<NSString *> *)availableGLSLShaders {
    NSArray<NSString *> *items = [[NSFileManager defaultManager] contentsOfDirectoryAtPath:self.shadersDirectory error:nil];
    NSMutableArray<NSString *> *glsl = [NSMutableArray array];
    for (NSString *item in items) {
        NSString *lower = item.lowercaseString;
        if ([lower hasSuffix:@".glsl"] || [lower hasSuffix:@".hook"]) {
            [glsl addObject:item];
        }
    }
    return [glsl sortedArrayUsingSelector:@selector(localizedCaseInsensitiveCompare:)];
}

- (NSString *)fullPathForShaderName:(NSString *)shaderName {
    if ([shaderName hasPrefix:@"/"]) {
        if ([shaderName hasPrefix:self.fp16ShadersDirectory]) {
            return [self.shadersDirectory stringByAppendingPathComponent:shaderName.lastPathComponent];
        }
        return shaderName;
    }
    if ([shaderName hasPrefix:@"~~/"]) {
        return [self.mpvRootDirectory stringByAppendingPathComponent:[shaderName substringFromIndex:3]];
    }
    return [self.shadersDirectory stringByAppendingPathComponent:shaderName];
}

- (NSString *)optimizeGLSLSourceToFP16:(NSString *)src {
    if (src.length == 0) return @"";
    NSRegularExpression *varRx = [NSRegularExpression regularExpressionWithPattern:@"^(\\s*)(float|vec2|vec3|vec4)\\s+([A-Za-z_][A-Za-z0-9_]*)(\\s*(?:=|;|\\[|,))"
                                                                         options:0 error:nil];
    NSArray<NSString *> *coordTokens = @[@"pos", @"pt", @"coord", @"uv", @"size", @"offset", @"tex", @"hooked", @"main", @"native", @"output", @"luma", @"chroma"];
    NSArray<NSString *> *lines = [src componentsSeparatedByString:@"\n"];
    NSMutableArray<NSString *> *outLines = [NSMutableArray arrayWithCapacity:lines.count];
    BOOL inMacroContinuation = NO;
    BOOL inBlockComment = NO;
    NSInteger braceDepth = 0;
    NSInteger structDepth = -1;
    // End-of-file comments corrupt trailing //!TEXTURE and //!BUFFER hex data.
    [outLines addObject:@"// PPlay-FP16-v2"];

    for (NSString *rawLine in lines) {
        NSString *line = rawLine;
        NSString *trimmed = [line stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
        BOOL directive = inMacroContinuation || [trimmed hasPrefix:@"#"];
        inMacroContinuation = directive && [trimmed hasSuffix:@"\\"];
        // Preserve all directives, including the exact host format for binary LUTs.
        if (directive || [trimmed hasPrefix:@"//"]) {
            [outLines addObject:line];
            continue;
        }
        if (!inBlockComment && ([trimmed hasPrefix:@"struct "] || [trimmed isEqualToString:@"struct"])) {
            structDepth = braceDepth;
        }
        if (braceDepth > 0 && structDepth < 0 && !inBlockComment && varRx) {
            NSTextCheckingResult *m = [varRx firstMatchInString:line options:0 range:NSMakeRange(0, line.length)];
            if (m && m.numberOfRanges >= 5) {
                NSString *indent = [line substringWithRange:[m rangeAtIndex:1]];
                NSString *typeName = [line substringWithRange:[m rangeAtIndex:2]];
                NSString *ident = [line substringWithRange:[m rangeAtIndex:3]];
                NSString *lowerIdent = ident.lowercaseString;
                BOOL isCoord = NO;
                for (NSString *tok in coordTokens) {
                    if ([lowerIdent containsString:tok]) { isCoord = YES; break; }
                }
                if (!isCoord) {
                    NSRange restRange = NSMakeRange(NSMaxRange([m rangeAtIndex:3]), line.length - NSMaxRange([m rangeAtIndex:3]));
                    NSString *rest = [line substringWithRange:restRange];
                    line = [NSString stringWithFormat:@"%@mediump %@ %@%@", indent, typeName, ident, rest];
                }
            }
        }

        [outLines addObject:line];
        for (NSUInteger i = 0; i < trimmed.length; i++) {
            unichar ch = [trimmed characterAtIndex:i];
            unichar next = i + 1 < trimmed.length ? [trimmed characterAtIndex:i+1] : 0;
            if (inBlockComment) {
                if (ch == '*' && next == '/') { inBlockComment = NO; i++; }
            } else if (ch == '/' && next == '/') break;
            else if (ch == '/' && next == '*') { inBlockComment = YES; i++; }
            else if (ch == '{') braceDepth++;
            else if (ch == '}' && braceDepth > 0) {
                if (--braceDepth == structDepth) structDepth = -1;
            }
        }
    }
    return [outLines componentsJoinedByString:@"\n"];
}

- (BOOL)ensureFP16CopyForSourcePath:(NSString *)srcPath dstPath:(NSString *)dstPath {
    NSFileManager *fm = [NSFileManager defaultManager];
    if (![fm fileExistsAtPath:srcPath]) return NO;
    if (![fm fileExistsAtPath:self.fp16ShadersDirectory]) {
        [fm createDirectoryAtPath:self.fp16ShadersDirectory withIntermediateDirectories:YES attributes:nil error:nil];
    }

    NSDictionary *srcAttrs = [fm attributesOfItemAtPath:srcPath error:nil];
    NSDictionary *dstAttrs = [fm attributesOfItemAtPath:dstPath error:nil];
    NSDate *srcMod = srcAttrs[NSFileModificationDate];
    NSDate *dstMod = dstAttrs[NSFileModificationDate];
    if (dstAttrs && srcMod && dstMod && [dstMod compare:srcMod] != NSOrderedAscending) {
        NSString *existing = [NSString stringWithContentsOfFile:dstPath encoding:NSUTF8StringEncoding error:nil];
        if ([existing hasPrefix:@"// PPlay-FP16-v2\n"]) {
            return YES; // Valid v2 FP16 shader up to date
        }
    }

    NSString *src = [NSString stringWithContentsOfFile:srcPath encoding:NSUTF8StringEncoding error:nil];
    if (!src.length) return NO;
    NSString *opt = [self optimizeGLSLSourceToFP16:src];
    return [opt writeToFile:dstPath atomically:YES encoding:NSUTF8StringEncoding error:nil];
}

// These are written with a precision of their own, or read their weights as bits.
- (BOOL)choosesPrecision:(NSString *)name {
    if ([name isEqual:@"adaptive-sharpen.glsl"]) return YES;
    for (NSString *start in @[@"ArtCNN_",@"CuNNy-",@"nnedi3-",@"ravu-",@"CAS-"]) if ([name hasPrefix:start]) return YES;
    return NO;
}

- (NSString *)effectivePathForShaderName:(NSString *)shaderName {
    NSString *orig = [self fullPathForShaderName:shaderName];
    // Old profiles refer to two optional DS variants. Prefer those if installed.
    if (![NSFileManager.defaultManager fileExistsAtPath:orig]) {
        NSDictionary *alternates=@{@"ArtCNN_C4F32_DS.glsl":@"ArtCNN_C4F32.glsl",@"ArtCNN_C4F16_DN_DS.glsl":@"ArtCNN_C4F16.glsl"};
        NSString *alt=alternates[orig.lastPathComponent];
        if (alt) orig=[self fullPathForShaderName:alt];
    }
    // Explicit FP16 compute hooks and fragment derivatives already define their own precision.
    if (!self.useFP16Shaders || !orig.length || [self choosesPrecision:orig.lastPathComponent]) return orig;
    NSString *fileName = orig.lastPathComponent;
    if (fileName.length == 0) return orig;
    NSString *fp16Path = [self.fp16ShadersDirectory stringByAppendingPathComponent:fileName];
    if ([self ensureFP16CopyForSourcePath:orig dstPath:fp16Path]) {
        return fp16Path;
    }
    return orig;
}

- (NSArray<NSString *> *)lightweightShaderPaths:(NSArray<NSString *> *)paths {
    NSMutableArray *result = [NSMutableArray arrayWithCapacity:paths.count];
    for (NSString *path in paths) {
        NSString *name = path.lastPathComponent;
        NSString *candidate = name;
        if ([name hasPrefix:@"Anime4K_"]) {
            for (NSString *suffix in @[@"_UL.glsl", @"_VL.glsl", @"_L.glsl"]) {
                if ([name hasSuffix:suffix]) {
                    candidate = [name stringByReplacingOccurrencesOfString:suffix withString:@"_M.glsl"];
                    break;
                }
            }
        } else if ([name isEqualToString:@"ArtCNN_C4F32.glsl"]) {
            candidate=@"ArtCNN_C4F16.glsl";
        } else if ([name isEqualToString:@"ArtCNN_C4F32_DS.glsl"]) {
            candidate = [NSFileManager.defaultManager isReadableFileAtPath:[self fullPathForShaderName:@"ArtCNN_C4F16_DS.glsl"]] ? @"ArtCNN_C4F16_DS.glsl" : @"ArtCNN_C4F16_DN_DS.glsl";
        } else if ([name isEqualToString:@"ArtCNN_C4F32_DN.glsl"]) {
            candidate = @"ArtCNN_C4F16_DN.glsl";
        } else if ([name isEqualToString:@"nnedi3-nns128-win8x4.glsl"]) {
            candidate = @"nnedi3-nns64-win8x4.glsl";
        } else if ([name isEqualToString:@"CuNNy-8x32-DS.glsl"]) {
            candidate = @"CuNNy-4x16-DS.glsl";
        }
        // Missing variants must never remove passes from a user's chain.
        if (![candidate isEqualToString:name] &&
            [NSFileManager.defaultManager isReadableFileAtPath:[self fullPathForShaderName:candidate]]) {
            [result addObject:[self effectivePathForShaderName:candidate]];
        } else {
            [result addObject:path];
        }
    }
    return result;
}

- (NSInteger)generateFP16OptimizedShaders {
    [self ensureDirectoryStructureAndSeedDefaults];
    NSInteger count = 0;
    for (NSString *name in [self availableGLSLShaders]) {
        if ([self choosesPrecision:name]) continue;
        NSString *src = [self.shadersDirectory stringByAppendingPathComponent:name];
        NSString *dst = [self.fp16ShadersDirectory stringByAppendingPathComponent:name];
        if ([self ensureFP16CopyForSourcePath:src dstPath:dst]) {
            count++;
        }
    }
    return count;
}

- (void)clearFP16ShaderCache {
    [[NSFileManager defaultManager] removeItemAtPath:self.fp16ShadersDirectory error:nil];
    [[NSFileManager defaultManager] createDirectoryAtPath:self.fp16ShadersDirectory withIntermediateDirectories:YES attributes:nil error:nil];
}

- (void)setEnabledShaderNames:(NSArray<NSString *> *)names {
    NSMutableArray<NSString *> *paths = [NSMutableArray arrayWithCapacity:names.count];
    for (NSString *name in names) {
        [paths addObject:[self fullPathForShaderName:name]];
    }
    self.enabledShaderPaths = paths;
}

- (NSArray<MPVProfileInfo *> *)availableProfiles {
    NSString *conf = [self readMPVConf];
    NSString *ota = self.otaProfilePath;
    NSString *otaText = ota.length ? [NSString stringWithContentsOfFile:ota encoding:NSUTF8StringEncoding error:nil] : nil;
    if (otaText.length) conf = [conf stringByAppendingFormat:@"\n%@", otaText];
    if (conf.length == 0) {
        return @[];
    }
    NSMutableArray<MPVProfileInfo *> *profiles = [NSMutableArray array];
    MPVProfileInfo *current = nil;
    NSMutableArray<NSString *> *currentShaders = nil;

    NSArray<NSString *> *lines = [conf componentsSeparatedByCharactersInSet:[NSCharacterSet newlineCharacterSet]];
    for (NSString *rawLine in lines) {
        NSString *line = [rawLine stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
        if (line.length == 0 || [line hasPrefix:@"#"]) {
            continue;
        }
        if ([line hasPrefix:@"["] && [line hasSuffix:@"]"] && line.length > 2) {
            if (current) {
                current.shaderFiles = [currentShaders copy];
                [profiles addObject:current];
            }
            NSString *sectionName = [[line substringWithRange:NSMakeRange(1, line.length - 2)]
                                     stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
            // Ignore auto-profile condition headers starting with special names like "default"
            if ([sectionName isEqualToString:@"default"]) {
                current = nil;
                currentShaders = nil;
                continue;
            }
            current = [[MPVProfileInfo alloc] init];
            current.name = sectionName;
            current.profileDescription = @"";
            current.onlyShaders = YES;
            currentShaders = [NSMutableArray array];
            continue;
        }
        if (!current) {
            continue;
        }
        if ([line hasPrefix:@"profile-desc="]) {
            NSString *desc = [line substringFromIndex:@"profile-desc=".length];
            desc = [desc stringByTrimmingCharactersInSet:[NSCharacterSet characterSetWithCharactersInString:@"\"' "]];
            current.profileDescription = desc;
        } else if ([line hasPrefix:@"glsl-shaders-append="] || [line hasPrefix:@"glsl-shader="]) {
            NSRange eq = [line rangeOfString:@"="];
            if (eq.location != NSNotFound) {
                NSString *shaderPath = [[line substringFromIndex:eq.location + 1]
                                        stringByTrimmingCharactersInSet:[NSCharacterSet characterSetWithCharactersInString:@"\"' "]];
                [currentShaders addObject:shaderPath.lastPathComponent];
            }
        } else if (![line hasPrefix:@"glsl-shaders-clr"]) current.onlyShaders = NO;
    }
    if (current) {
        current.shaderFiles = [currentShaders copy];
        [profiles addObject:current];
    }
    return [profiles copy];
}

- (NSString *)customPresetsPath {
    return [self.mpvRootDirectory stringByAppendingPathComponent:@"custom_presets.json"];
}

- (NSArray<MPVCustomPreset *> *)customPresets {
    NSData *d = [NSData dataWithContentsOfFile:self.customPresetsPath];
    if (d.length == 0) return @[];
    id raw = [NSJSONSerialization JSONObjectWithData:d options:0 error:nil];
    if (![raw isKindOfClass:[NSArray class]]) return @[];
    NSMutableArray<MPVCustomPreset *> *res = [NSMutableArray array];
    for (id item in (NSArray *)raw) {
        if ([item isKindOfClass:[NSDictionary class]]) {
            [res addObject:[MPVCustomPreset fromDictionary:item]];
        }
    }
    return [res copy];
}

- (nullable MPVCustomPreset *)customPresetWithId:(NSString *)presetId {
    if (!presetId.length) return nil;
    for (MPVCustomPreset *p in [self customPresets]) {
        if ([p.presetId isEqualToString:presetId]) return p;
    }
    return nil;
}

- (void)saveCustomPreset:(MPVCustomPreset *)preset {
    if (!preset) return;
    if (!preset.presetId.length) preset.presetId = [[NSUUID UUID] UUIDString];
    NSMutableArray<MPVCustomPreset *> *all = [[self customPresets] mutableCopy];
    NSInteger replaceIdx = -1;
    for (NSUInteger i = 0; i < all.count; i++) {
        if ([all[i].presetId isEqualToString:preset.presetId]) {
            replaceIdx = (NSInteger)i;
            break;
        }
    }
    if (replaceIdx >= 0) all[replaceIdx] = preset;
    else [all addObject:preset];

    [self writeCustomPresets:all];
}

- (void)deleteCustomPresetWithId:(NSString *)presetId {
    if (!presetId.length) return;
    NSMutableArray<MPVCustomPreset *> *kept = [NSMutableArray array];
    for (MPVCustomPreset *p in [self customPresets]) {
        if (![p.presetId isEqualToString:presetId]) [kept addObject:p];
    }
    [self writeCustomPresets:kept];
    if ([self.activeCustomPresetId isEqualToString:presetId]) {
        self.activeCustomPresetId = nil;
    }
}

- (void)writeCustomPresets:(NSArray<MPVCustomPreset *> *)presets {
    [self ensureDirectoryStructureAndSeedDefaults];
    NSMutableArray *arr = [NSMutableArray arrayWithCapacity:presets.count];
    for (MPVCustomPreset *p in presets) {
        [arr addObject:[p toDictionary]];
    }
    NSData *json = [NSJSONSerialization dataWithJSONObject:arr options:NSJSONWritingPrettyPrinted error:nil];
    if (json) {
        [json writeToFile:self.customPresetsPath atomically:YES];
    }
}

- (NSSet<NSString *> *)explicitTopLevelMPVConfKeys {
    NSString *conf = [self readMPVConf];
    if (conf.length == 0) return [NSSet set];
    // Recognise stock b17 sections independently on upgrades. Keep the user's
    // file intact and honour explicit options outside these sections.
    for (NSString *section in @[
        @"# --- OLED HDR & Tone Mapping ---\ntarget-colorspace-hint=yes\ntarget-peak=auto\ntarget-contrast=inf\nhdr-compute-peak=no\nallow-delayed-peak-detect=yes\ntone-mapping=spline\ngamut-mapping-mode=perceptual\n",
        @"# --- Debanding & Dithering ---\ndeband=yes\ndeband-iterations=1\ndeband-threshold=35\ndeband-range=16\ndither-depth=auto\ndither=fruit\n",
        @"# --- Audio ---\nao=audiounit\naudio-channels=auto-safe\naudio-pitch-correction=yes\n",
    ]) conf = [conf stringByReplacingOccurrencesOfString:section withString:@""];
    NSMutableSet<NSString *> *keys = [NSMutableSet set];
    NSArray<NSString *> *lines = [conf componentsSeparatedByCharactersInSet:[NSCharacterSet newlineCharacterSet]];
    for (NSString *raw in lines) {
        NSString *line = [raw stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
        if (line.length == 0 || [line hasPrefix:@"#"]) continue;
        if ([line hasPrefix:@"["]) break;
        NSRange eq = [line rangeOfString:@"="];
        NSString *k = (eq.location != NSNotFound) ? [line substringToIndex:eq.location] : line;
        k = [k stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
        if (k.length > 0) [keys addObject:k];
    }
    return [keys copy];
}

- (BOOL)hasExplicitOverrideForKey:(NSString *)key {
    if (key.length == 0) return NO;
    return [[self explicitTopLevelMPVConfKeys] containsObject:key];
}

- (NSString *)readMPVConf {
    NSString *content = [NSString stringWithContentsOfFile:self.mpvConfPath encoding:NSUTF8StringEncoding error:nil];
    return content ?: @"";
}

- (BOOL)writeMPVConf:(NSString *)content error:(NSError **)error {
    return [content writeToFile:self.mpvConfPath atomically:YES encoding:NSUTF8StringEncoding error:error];
}

#pragma mark - Subtitle Style & Custom Fonts

- (MPVSubtitleStyle *)subtitleStyle {
    NSData *d = [NSData dataWithContentsOfFile:self.subtitleStylePath];
    if (d.length > 0) {
        id raw = [NSJSONSerialization JSONObjectWithData:d options:0 error:nil];
        if ([raw isKindOfClass:[NSDictionary class]]) {
            return [MPVSubtitleStyle fromDictionary:raw];
        }
    }
    return [[MPVSubtitleStyle alloc] init];
}

- (void)saveSubtitleStyle:(MPVSubtitleStyle *)style {
    if (!style) return;
    [self ensureDirectoryStructureAndSeedDefaults];
    NSData *json = [NSJSONSerialization dataWithJSONObject:[style toDictionary] options:NSJSONWritingPrettyPrinted error:nil];
    if (json) {
        [json writeToFile:self.subtitleStylePath atomically:YES];
    }
}

- (void)registerCustomFontsOnce {
    if (_customFontsRegistered) return;
    [self availableCustomFontNames];
}

- (NSArray<NSString *> *)availableCustomFontNames {
    _customFontsRegistered = YES;
    NSArray<NSString *> *items = [[NSFileManager defaultManager] contentsOfDirectoryAtPath:self.fontsDirectory error:nil];
    NSMutableOrderedSet<NSString *> *families = [NSMutableOrderedSet orderedSet];
    for (NSString *item in items) {
        NSString *lower = item.lowercaseString;
        if (!([lower hasSuffix:@".ttf"] || [lower hasSuffix:@".otf"] || [lower hasSuffix:@".ttc"])) {
            continue;
        }
        NSString *fullPath = [self.fontsDirectory stringByAppendingPathComponent:item];
        NSURL *url = [NSURL fileURLWithPath:fullPath];
        CTFontManagerRegisterFontsForURL((__bridge CFURLRef)url, kCTFontManagerScopeProcess, NULL);
        CFArrayRef descs = CTFontManagerCreateFontDescriptorsFromURL((__bridge CFURLRef)url);
        BOOL added = NO;
        if (descs) {
            CFIndex count = CFArrayGetCount(descs);
            for (CFIndex i = 0; i < count; i++) {
                CTFontDescriptorRef desc = (CTFontDescriptorRef)CFArrayGetValueAtIndex(descs, i);
                CFStringRef fam = (CFStringRef)CTFontDescriptorCopyAttribute(desc, kCTFontFamilyNameAttribute);
                if (fam) {
                    NSString *famStr = (__bridge_transfer NSString *)fam;
                    if (famStr.length > 0) {
                        [families addObject:famStr];
                        added = YES;
                    }
                }
            }
            CFRelease(descs);
        }
        if (!added) {
            [families addObject:[item stringByDeletingPathExtension]];
        }
    }
    return [families.array sortedArrayUsingSelector:@selector(localizedCaseInsensitiveCompare:)];
}

#pragma mark - Runtime Option Overrides

- (NSDictionary<NSString *, id> *)savedMPVOptionOverrides {
    NSDictionary *d = [[NSUserDefaults standardUserDefaults] dictionaryForKey:kSMPVPrefOptionOverrides];
    return d ?: @{};
}

- (void)saveMPVOptionOverride:(id)value forKey:(NSString *)key {
    if (!key.length || !value) return;
    NSMutableDictionary *d = [[self savedMPVOptionOverrides] mutableCopy];
    d[key] = value;
    [[NSUserDefaults standardUserDefaults] setObject:d forKey:kSMPVPrefOptionOverrides];
}

- (void)clearMPVOptionOverrides {
    [[NSUserDefaults standardUserDefaults] removeObjectForKey:kSMPVPrefOptionOverrides];
}

#pragma mark - Resume Cache

- (NSString *)hashKey:(NSString *)input { return [self digest:[input dataUsingEncoding:NSUTF8StringEncoding]]; }
- (NSString *)digest:(NSData *)data {
    uint8_t digest[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(data.bytes, (CC_LONG)data.length, digest);
    NSMutableString *hex = [NSMutableString stringWithCapacity:CC_SHA256_DIGEST_LENGTH * 2];
    for (int i = 0; i < CC_SHA256_DIGEST_LENGTH; i++) {
        [hex appendFormat:@"%02x", digest[i]];
    }
    return hex;
}

// Each place is kept as [seconds, when]. Older versions kept only the seconds, and nothing at all once a video was finished.
- (NSArray<NSNumber *> *)placeForKey:(NSString *)mediaKey {
    if (mediaKey.length == 0) return nil;
    id saved = [[NSUserDefaults standardUserDefaults] dictionaryForKey:kSMPVPrefResumePositions][[self hashKey:mediaKey]];
    if ([saved isKindOfClass:NSNumber.class]) return @[saved, @0];
    return [saved isKindOfClass:NSArray.class] && [saved count] == 2 ? saved : nil;
}

- (NSTimeInterval)savedPositionForKey:(NSString *)mediaKey duration:(NSTimeInterval)duration {
    NSTimeInterval pos = [self placeForKey:mediaKey].firstObject.doubleValue;
    if (pos < 5.0) return 0;
    if (duration > 0.0 && pos >= duration * 0.94) return 0;
    return pos;
}

- (NSTimeInterval)savedTimeForKey:(NSString *)mediaKey {
    return [self placeForKey:mediaKey].lastObject.doubleValue;
}

- (void)savePosition:(NSTimeInterval)position duration:(NSTimeInterval)duration forKey:(NSString *)mediaKey {
    const BOOL finished = duration > 0.0 && position >= duration * 0.94;
    if (mediaKey.length == 0 || !(finished || position >= 5.0)) return;
    NSMutableDictionary *dict = [[[NSUserDefaults standardUserDefaults] dictionaryForKey:kSMPVPrefResumePositions] mutableCopy] ?: [NSMutableDictionary dictionary];
    // A finished one is kept too, so that an older place from elsewhere doesn't come back.
    dict[[self hashKey:mediaKey]] = @[@(finished ? 0 : position), @(NSDate.date.timeIntervalSince1970)];
    if (dict.count > 400) {
        NSArray *oldest = [dict keysSortedByValueUsingComparator:^(id a, id b) {
            double (^when)(id) = ^(id v) { return [v isKindOfClass:NSArray.class] ? [[v lastObject] doubleValue] : 0; };
            return [@(when(a)) compare:@(when(b))];
        }];
        [dict removeObjectsForKeys:[oldest subarrayWithRange:NSMakeRange(0, 50)]];
    }
    [[NSUserDefaults standardUserDefaults] setObject:dict forKey:kSMPVPrefResumePositions];
}

@end
