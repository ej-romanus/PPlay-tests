#import <TargetConditionals.h>
#if TARGET_OS_IPHONE        // the Mac's mpv has no such output, so there it always draws
#import "PPSampleBufferOutput.h"
#import "Apple/SMPVSubtitles.h"
#import "MPVConfigManager.h"
#import "MPVEngine.h"
#import <Accelerate/Accelerate.h>
#import <CoreImage/CoreImage.h>
#import <Metal/Metal.h>
#import <UIKit/UIKit.h>
#import <objc/runtime.h>
#import <atomic>
#import <mutex>

@interface PPSampleBufferOutput () <CALayerDelegate>
- (void)subtitlesChanged:(id)image;
@end

/// mpv's own layer for subtitles becomes one of these, to tell when it gets another picture.
/// It must not have variables of its own, because the layer already exists.
@interface PPSubtitleLayer : CALayer
@end

@implementation PPSubtitleLayer
- (void)setContents:(id)contents {
    [super setContents:contents];
    [(PPSampleBufferOutput *)self.delegate subtitlesChanged:contents];
}
@end

static id Sample(CVPixelBufferRef frame, CMTime time) {
    CMVideoFormatDescriptionRef format = nullptr;
    if (CMVideoFormatDescriptionCreateForImageBuffer(kCFAllocatorDefault, frame, &format) != noErr) return nil;
    const CMSampleTimingInfo timing = {kCMTimeInvalid, time, kCMTimeInvalid};
    CMSampleBufferRef sample = nullptr;
    CMSampleBufferCreateReadyWithImageBuffer(kCFAllocatorDefault, frame, format, &timing, &sample);
    CFRelease(format);
    return CFBridgingRelease(sample);
}

/// The film's display in the bytes of a video stream: green, blue, red, white, brightest, darkest.
static NSData *MasteringDisplay(const PPFilmLook &look) {
    static const float wide[8] = {.708f, .292f, .170f, .797f, .131f, .046f, .3127f, .3290f};       // BT.2020
    const float *from = look.corners[0] > 0 ? look.corners : wide;
    static const int order[8] = {2, 3, 4, 5, 0, 1, 6, 7};
    struct { uint16_t corners[8]; uint32_t brightest, darkest; } bytes;
    for (int i = 0; i < 8; i++) bytes.corners[i] = CFSwapInt16HostToBig((uint16_t)lround(from[order[i]] * 50000));
    bytes.brightest = CFSwapInt32HostToBig((uint32_t)lround(look.maxLight * 10000));
    bytes.darkest = CFSwapInt32HostToBig((uint32_t)lround(look.minLight * 10000));
    return [NSData dataWithBytes:&bytes length:sizeof bytes];
}

@implementation PPSampleBufferOutput {
    AVSampleBufferVideoRenderer *_renderer;
    CMTimebaseRef _timebase;
    CALayer *_subtitleLayer;     // mpv doesn't keep it alive itself
    BOOL _saysText;
    dispatch_queue_t _queue;
    std::atomic<bool> _detached;

    std::mutex _drawing;        // the frames. The main thread never takes it
    BOOL _described, _started;
    NSDictionary *_colours, *_light;
    double _pixelAspect;
    id _waiting, _last;
    CIContext *_context;
    BOOL _software;
    id _pool;
    CGSize _poolSize;
    id _joined;

    std::mutex _placing;        // where things go, only ever held for a moment
    CGRect _bounds, _video, _visible;
    CGFloat _scale;
    double _shape;
    id _subtitles;
}

- (instancetype)init {
    self = [super init];
    if (self) {
        _queue = dispatch_queue_create("com.pplay.output", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INITIATED, 0));
        _pixelAspect = 1;
        _scale = 1;
        _layer = [AVSampleBufferDisplayLayer layer];
        _layer.videoGravity = AVLayerVideoGravityResizeAspect;
        _renderer = _layer.sampleBufferRenderer;
        _text = [[SMPVSubtitles alloc] initWithPlayer:nil remux:nil fonts:MPVConfigManager.shared.fontsDirectory];
        CMClockRef clock = CMClockGetHostTimeClock();
        CMTimebaseCreateWithSourceClock(kCFAllocatorDefault, clock, &_timebase);
        CMTimebaseSetTime(_timebase, CMClockGetTime(clock));
        CMTimebaseSetRate(_timebase, 1);
        _layer.controlTimebase = _timebase;
        [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(appReturns) name:UIApplicationWillEnterForegroundNotification object:nil];
    }
    return self;
}

- (void)dealloc { if (_timebase) CFRelease(_timebase); }

- (NSTimeInterval)now { return CMTimeGetSeconds(CMTimebaseGetTime(_timebase)); }

#pragma mark - What mpv calls, on its video thread and sometimes on the main one

- (CMTimebaseRef)controlTimebase { return _timebase; }

// mpv draws the subtitles for this place, and puts their layer there.
- (CGRect)bounds {
    std::lock_guard<std::mutex> hold(_placing);
    return _visible;
}

- (CGFloat)contentsScale {
    std::lock_guard<std::mutex> hold(_placing);
    // No sharper than they are shown.
    if (_inSmallWindow && _smallWindowSize.width > 0 && _video.size.width > 0) return MIN(_scale, _smallWindowSize.width / _video.size.width);
    // Outside the window only pictures are drawn here, and those are never sharper than this.
    return MIN(_scale, 1920 / MAX(_visible.size.width, 1));
}

- (void)addSublayer:(CALayer *)layer {
    _subtitleLayer = layer;
    if (_detached) return;
    object_setClass(layer, PPSubtitleLayer.class);
    layer.delegate = self;
    layer.zPosition = 2;         // above the shade behind the controls, see FilmShadeLayer
    [_layer.superlayer insertSublayer:layer above:_layer];
    [self placeSubtitles];
}

- (void)enqueueSampleBuffer:(CMSampleBufferRef)buffer {
    std::lock_guard<std::mutex> hold(_drawing);
    if (_detached) return;
    if (_described) [self take:buffer];
    else _waiting = (__bridge id)buffer;
}

- (void)flush {
    std::lock_guard<std::mutex> hold(_drawing);
    if (_detached) return;
    _waiting = nil;
    [_renderer flush];
}

// The output starts, or stops. The old picture stays until there is another one.
- (void)flushAndRemoveImage {
    std::lock_guard<std::mutex> hold(_drawing);
    if (_detached) return;
    _waiting = _last = nil;
    _described = _started = NO;
    [_renderer flush];
}

#pragma mark - Frames

- (void)take:(CMSampleBufferRef)buffer {
    CVPixelBufferRef frame = CMSampleBufferGetImageBuffer(buffer);
    // The description is made from the frame, so it has to be made again when the frame says more.
    id sample = [self complete:frame] ? Sample(frame, CMSampleBufferGetPresentationTimeStamp(buffer)) : (__bridge id)buffer;
    if (!sample) return;
    [self shapeIs:CVPixelBufferGetWidth(frame) * _pixelAspect / CVPixelBufferGetHeight(frame)];
    _last = sample;
    [self send:sample];
    if (_started) return;
    _started = YES;
    if (void (^picture)(void) = self.onPicture) picture();
}

- (void)send:(id)sample {
    // iOS takes the decoder away from an app it puts aside, and then wants this first.
    if (_renderer.status == AVQueuedSampleBufferRenderingStatusFailed) [_renderer flush];
    [_renderer enqueueSampleBuffer:(__bridge CMSampleBufferRef)([self withSubtitles:sample] ?: sample)];
}

/// For a paused film, which sends no more frames of its own.
- (void)showAgain {
    dispatch_async(_queue, ^{
        std::lock_guard<std::mutex> hold(_drawing);
        if (_detached || !_last) return;
        id sample = Sample(CMSampleBufferGetImageBuffer((__bridge CMSampleBufferRef)_last), CMTimebaseGetTime(_timebase));
        if (sample) [self send:sample];
    });
}

- (BOOL)savePicture:(NSString *)path {
    CGImageRef image = nullptr;
    {
        std::lock_guard<std::mutex> hold(_drawing);
        if (_detached || !_last) return NO;
        CVPixelBufferRef frame = CMSampleBufferGetImageBuffer((__bridge CMSampleBufferRef)_last);
        if (CVPixelBufferGetPlaneCount(frame) > 2 && !(frame = [self joinColours:frame])) return NO;
        CIImage *picture = [[CIImage imageWithCVPixelBuffer:frame options:@{kCIImageToneMapHDRtoSDR: @YES}]
            imageByApplyingTransform:CGAffineTransformMakeScale(_pixelAspect, 1) highQualityDownsample:YES];
        NS_VALID_UNTIL_END_OF_SCOPE id space = CFBridgingRelease(CGColorSpaceCreateWithName(kCGColorSpaceSRGB));
        image = [[CIContext context] createCGImage:picture fromRect:CGRectIntegral(picture.extent) format:kCIFormatRGBA8 colorSpace:(__bridge CGColorSpaceRef)space];
    }
    if (!image) return NO;
    CGImageDestinationRef file = CGImageDestinationCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:path], CFSTR("public.png"), 1, nullptr);
    if (file) CGImageDestinationAddImage(file, image, nullptr);
    const BOOL worked = file && CGImageDestinationFinalize(file);
    if (file) CFRelease(file);
    CGImageRelease(image);
    return worked;
}

- (void)describe:(PPFilmLook)look {
    NSMutableDictionary *colours = [NSMutableDictionary dictionary], *light = [NSMutableDictionary dictionary];
    colours[(__bridge id)kCVImageBufferColorPrimariesKey] = (__bridge id)CVColorPrimariesGetStringForIntegerCodePoint(look.primaries);
    colours[(__bridge id)kCVImageBufferTransferFunctionKey] = (__bridge id)CVTransferFunctionGetStringForIntegerCodePoint(look.transfer);
    colours[(__bridge id)kCVImageBufferYCbCrMatrixKey] = (__bridge id)CVYCbCrMatrixGetStringForIntegerCodePoint(look.matrix);
    const BOOL pq = look.transfer == 16;
    if (pq && look.maxLight > 0) light[(__bridge id)kCVImageBufferMasteringDisplayColorVolumeKey] = MasteringDisplay(look);
    if (pq && look.maxContentLight > 0) {
        const uint16_t levels[2] = {CFSwapInt16HostToBig((uint16_t)lround(MIN(look.maxContentLight, 65535))),
                                    CFSwapInt16HostToBig((uint16_t)lround(MIN(look.maxFrameLight, 65535)))};
        light[(__bridge id)kCVImageBufferContentLightLevelInfoKey] = [NSData dataWithBytes:levels length:sizeof levels];
    }
    [self showsHDR:pq || look.transfer == 18];

    std::lock_guard<std::mutex> hold(_drawing);
    if (_detached) return;
    _colours = colours;
    _light = light;
    _pixelAspect = look.pixelAspect > 0 ? look.pixelAspect : 1;
    _described = YES;
    NS_VALID_UNTIL_END_OF_SCOPE id first = _waiting;
    _waiting = nil;
    if (first) [self take:(__bridge CMSampleBufferRef)first];
}

/// Adds what the frame doesn't say about itself. Returns whether there was anything.
- (BOOL)complete:(CVPixelBufferRef)frame {
    __block BOOL added = NO;
    void (^add)(NSString *, id, BOOL *) = ^(NSString *key, id value, BOOL *) {
        if (CVBufferHasAttachment(frame, (__bridge CFStringRef)key)) return;
        CVBufferSetAttachment(frame, (__bridge CFStringRef)key, (__bridge CFTypeRef)value, kCVAttachmentMode_ShouldPropagate);
        added = YES;
    };
    [_colours enumerateKeysAndObjectsUsingBlock:add];
    // Some Dolby Vision films are HLG underneath, and then these numbers are not about their frames.
    if (_light.count) {
        NSString *transfer = CFBridgingRelease(CVBufferCopyAttachment(frame, kCVImageBufferTransferFunctionKey, nullptr));
        if ([transfer isEqual:(__bridge id)kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ]) [_light enumerateKeysAndObjectsUsingBlock:add];
    }

    NSDictionary *shape = CFBridgingRelease(CVBufferCopyAttachment(frame, kCVImageBufferPixelAspectRatioKey, nullptr));
    const double across = [shape[(__bridge id)kCVImageBufferPixelAspectRatioHorizontalSpacingKey] doubleValue];
    const double down = [shape[(__bridge id)kCVImageBufferPixelAspectRatioVerticalSpacingKey] doubleValue];
    if (fabs((across > 0 && down > 0 ? across / down : 1) - _pixelAspect) > .002) {
        NSDictionary *wanted = @{(__bridge id)kCVImageBufferPixelAspectRatioHorizontalSpacingKey: @(lround(_pixelAspect * 10000)),
                                 (__bridge id)kCVImageBufferPixelAspectRatioVerticalSpacingKey: @10000};
        CVBufferSetAttachment(frame, kCVImageBufferPixelAspectRatioKey, (__bridge CFTypeRef)wanted, kCVAttachmentMode_ShouldPropagate);
        added = YES;
    }
    return added;
}

- (void)showsHDR:(BOOL)on {
    dispatch_async(dispatch_get_main_queue(), ^{
        _text.brightness = on ? MPVEngine.subtitleBrightnessOverHDR : 1;
#if __IPHONE_OS_VERSION_MAX_ALLOWED >= 260000
        if (@available(iOS 26.0, *)) {
            _layer.preferredDynamicRange = on ? CADynamicRangeHigh : CADynamicRangeStandard;
            return;
        }
#endif
        _layer.wantsExtendedDynamicRangeContent = on;
    });
}

#pragma mark - Subtitles

- (void)say:(NSString *)first second:(NSString *)second height:(NSInteger)height pictures:(BOOL)pictures {
    _saysText = (first || second) && !pictures;
    [_text say:first second:second height:height];
    [self placeSubtitles];
}

/// The frame with the subtitles in it, as large as the window. Nothing when there are none to add.
- (id)withSubtitles:(id)sample {
    CGRect video, visible;
    double wide;
    NS_VALID_UNTIL_END_OF_SCOPE id subtitles;
    {
        std::lock_guard<std::mutex> hold(_placing);
        if (!_inSmallWindow || !_subtitles || CGRectIsEmpty(_visible)) return nil;
        subtitles = _subtitles;
        video = _video;
        visible = _visible;
        wide = _smallWindowSize.width > 0 ? _smallWindowSize.width : 960;
    }
    CMSampleBufferRef buffer = (__bridge CMSampleBufferRef)sample;
    CVPixelBufferRef frame = CMSampleBufferGetImageBuffer(buffer);
    const double width = CVPixelBufferGetWidth(frame), height = CVPixelBufferGetHeight(frame);
    wide = 2 * round(MIN(wide, width * _pixelAspect) / 2);
    const double high = 2 * round(wide * height / (width * _pixelAspect) / 2);
    CVPixelBufferRef made = [self newFrame:CGSizeMake(wide, high)];
    if (!made) return nil;
    NS_VALID_UNTIL_END_OF_SCOPE id kept = CFBridgingRelease(made);
    (void)kept;
    for (id key in @[(__bridge id)kCVImageBufferColorPrimariesKey, (__bridge id)kCVImageBufferTransferFunctionKey, (__bridge id)kCVImageBufferYCbCrMatrixKey,
                     (__bridge id)kCVImageBufferMasteringDisplayColorVolumeKey, (__bridge id)kCVImageBufferContentLightLevelInfoKey]) {
        id value = CFBridgingRelease(CVBufferCopyAttachment(frame, (__bridge CFStringRef)key, nullptr));
        if (value) CVBufferSetAttachment(made, (__bridge CFStringRef)key, (__bridge CFTypeRef)value, kCVAttachmentMode_ShouldPropagate);
    }
    NSDictionary *tags = CFBridgingRelease(CVBufferCopyAttachments(frame, kCVAttachmentMode_ShouldPropagate));
    NS_VALID_UNTIL_END_OF_SCOPE id space = tags ? CFBridgingRelease(CVImageBufferCreateColorSpaceFromAttachments((__bridge CFDictionaryRef)tags)) : nil;
    if (!space) space = CFBridgingRelease(CGColorSpaceCreateWithName(kCGColorSpaceITUR_709));
    // Core Image can't read the three planes that some films are decoded to without the hardware.
    if (CVPixelBufferGetPlaneCount(frame) > 2 && !(frame = [self joinColours:frame])) return nil;

    CIImage *picture = [[[CIImage imageWithCVPixelBuffer:frame options:@{kCIImageColorSpace: space}] imageByClampingToExtent]
        imageByApplyingTransform:CGAffineTransformMakeScale(wide / width, high / height) highQualityDownsample:YES];
    CGImageRef image = (__bridge CGImageRef)subtitles;
    // Core Image counts from the bottom, layers from the top.
    const double across = wide / video.size.width, down = high / video.size.height;
    const CGAffineTransform place = CGAffineTransformMake(visible.size.width * across / CGImageGetWidth(image), 0, 0, visible.size.height * down / CGImageGetHeight(image),
        (visible.origin.x - video.origin.x) * across, (CGRectGetMaxY(video) - CGRectGetMaxY(visible)) * down);
    CIImage *text = [[CIImage imageWithCGImage:image] imageByApplyingTransform:place highQualityDownsample:YES];
    CIImage *both = [[text imageByCompositingOverImage:picture] imageByCroppingToRect:CGRectMake(0, 0, wide, high)];
    if (![self draw:both into:made space:(__bridge CGColorSpaceRef)space]) return nil;
    return Sample(made, CMSampleBufferGetPresentationTimeStamp(buffer));
}

/// The frame with both colours in one plane, good until the next one. The processor does it, because iOS can refuse
/// the graphics chip here.
- (CVPixelBufferRef)joinColours:(CVPixelBufferRef)frame {
    const size_t wide = CVPixelBufferGetWidth(frame), high = CVPixelBufferGetHeight(frame);
    const OSType kind = CVPixelBufferGetPixelFormatType(frame);
    if (kind != kCVPixelFormatType_420YpCbCr8Planar && kind != kCVPixelFormatType_420YpCbCr8PlanarFullRange) return nullptr;
    const OSType wanted = kind == kCVPixelFormatType_420YpCbCr8Planar ? kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr8BiPlanarFullRange;
    CVPixelBufferRef joined = (__bridge CVPixelBufferRef)_joined;
    if (!joined || CVPixelBufferGetWidth(joined) != wide || CVPixelBufferGetHeight(joined) != high || CVPixelBufferGetPixelFormatType(joined) != wanted) {
        NSDictionary *options = @{(__bridge id)kCVPixelBufferMetalCompatibilityKey: @YES, (__bridge id)kCVPixelBufferIOSurfacePropertiesKey: @{}};
        joined = nullptr;
        CVPixelBufferCreate(kCFAllocatorDefault, wide, high, wanted, (__bridge CFDictionaryRef)options, &joined);
        _joined = CFBridgingRelease(joined);
        if (!joined) return nullptr;
    }
    CVBufferRemoveAllAttachments(joined);
    CVBufferPropagateAttachments(frame, joined);
    CVPixelBufferLockBaseAddress(frame, kCVPixelBufferLock_ReadOnly);
    CVPixelBufferLockBaseAddress(joined, 0);
    auto plane = [](CVPixelBufferRef from, size_t index) {
        return vImage_Buffer{CVPixelBufferGetBaseAddressOfPlane(from, index), CVPixelBufferGetHeightOfPlane(from, index),
                             CVPixelBufferGetWidthOfPlane(from, index), CVPixelBufferGetBytesPerRowOfPlane(from, index)};
    };
    const vImage_Buffer light = plane(frame, 0), blue = plane(frame, 1), red = plane(frame, 2), lightTo = plane(joined, 0), both = plane(joined, 1);
    const vImage_Buffer *colours[] = {&blue, &red};
    void *places[] = {both.data, (uint8_t *)both.data + 1};
    const BOOL worked = vImageCopyBuffer(&light, &lightTo, 1, kvImageNoFlags) == kvImageNoError
        && vImageConvert_PlanarToChunky8(colours, places, 2, 2, both.width, both.height, both.rowBytes, kvImageNoFlags) == kvImageNoError;
    CVPixelBufferUnlockBaseAddress(joined, 0);
    CVPixelBufferUnlockBaseAddress(frame, kCVPixelBufferLock_ReadOnly);
    return worked ? joined : nullptr;
}

- (BOOL)draw:(CIImage *)image into:(CVPixelBufferRef)frame space:(CGColorSpaceRef)space {
    CIRenderDestination *destination = [[CIRenderDestination alloc] initWithPixelBuffer:frame];
    destination.colorSpace = space;
    while (true) {
        if (!_context) {
            NSDictionary *options = @{kCIContextWorkingColorSpace: CFBridgingRelease(CGColorSpaceCreateWithName(kCGColorSpaceExtendedLinearDisplayP3)),
                                      kCIContextWorkingFormat: @(kCIFormatRGBAh), kCIContextCacheIntermediates: @NO, kCIContextUseSoftwareRenderer: @(_software)};
            _context = _software ? [CIContext contextWithOptions:options] : [CIContext contextWithMTLDevice:MTLCreateSystemDefaultDevice() options:options];
        }
        if ([[_context startTaskToRender:image toDestination:destination error:nil] waitUntilCompletedAndReturnError:nil]) return YES;
        if (_software) return NO;
        // iOS can refuse the graphics chip to an app in the background. The processor does until it is back.
        _software = YES;
        _context = nil;
    }
}

- (CVPixelBufferRef)newFrame:(CGSize)size CF_RETURNS_RETAINED {
    if (!_pool || !CGSizeEqualToSize(size, _poolSize)) {
        // Half floats keep HDR as it is, with room for whatever the film uses.
        NSDictionary *wanted = @{(__bridge id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_64RGBAHalf),
                                 (__bridge id)kCVPixelBufferWidthKey: @(size.width), (__bridge id)kCVPixelBufferHeightKey: @(size.height),
                                 (__bridge id)kCVPixelBufferMetalCompatibilityKey: @YES, (__bridge id)kCVPixelBufferIOSurfacePropertiesKey: @{}};
        CVPixelBufferPoolRef pool = nullptr;
        CVPixelBufferPoolCreate(kCFAllocatorDefault, nullptr, (__bridge CFDictionaryRef)wanted, &pool);
        _pool = CFBridgingRelease(pool);
        _poolSize = size;
    }
    CVPixelBufferRef frame = nullptr;
    if (_pool) CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, (__bridge CVPixelBufferPoolRef)_pool, &frame);
    return frame;
}

- (void)subtitlesChanged:(id)image {
    {
        std::lock_guard<std::mutex> hold(_placing);
        _subtitles = image;
    }
    if (_paused && _inSmallWindow) [self showAgain];
}

- (void)setInSmallWindow:(BOOL)open {
    if (_inSmallWindow == open) return;
    {
        std::lock_guard<std::mutex> hold(_placing);
        _inSmallWindow = open;
    }
    [self placeSubtitles];
    if (_paused) [self showAgain];
    if (!open) dispatch_async(_queue, ^{
        std::lock_guard<std::mutex> hold(_drawing);
        _context = nil;
        _pool = nil;
        _joined = nil;
    });
}

- (void)setSmallWindowSize:(CMVideoDimensions)size {
    std::lock_guard<std::mutex> hold(_placing);
    _smallWindowSize = size;
}

- (void)appReturns {
    dispatch_async(_queue, ^{
        std::lock_guard<std::mutex> hold(_drawing);
        if (_software) _context = nil;
        _software = NO;
    });
    if (_paused) [self showAgain];
}

#pragma mark - Place

- (void)fitIn:(CGRect)bounds scale:(CGFloat)scale {
    {
        std::lock_guard<std::mutex> hold(_placing);
        _bounds = bounds;
        _scale = scale;
        [self place];
    }
    _layer.frame = bounds;
    [self placeSubtitles];
}

- (void)setFills:(BOOL)fills {
    {
        std::lock_guard<std::mutex> hold(_placing);
        _fills = fills;
        [self place];
    }
    _layer.videoGravity = fills ? AVLayerVideoGravityResizeAspectFill : AVLayerVideoGravityResizeAspect;
    [self placeSubtitles];
}

- (void)shapeIs:(double)shape {
    {
        std::lock_guard<std::mutex> hold(_placing);
        if (shape == _shape) return;
        _shape = shape;
        [self place];
    }
    dispatch_async(dispatch_get_main_queue(), ^{ [self placeSubtitles]; });
}

/// Works out where the layer puts the picture, and how much of it can be seen.
- (void)place {
    _video = _bounds;
    if (_shape > 0 && !CGRectIsEmpty(_bounds)) {
        const CGFloat width = _bounds.size.width, height = _bounds.size.height;
        const BOOL touchesSides = (_shape > width / height) != _fills;
        const CGSize size = touchesSides ? CGSizeMake(width, width / _shape) : CGSizeMake(height * _shape, height);
        _video = CGRectMake(CGRectGetMidX(_bounds) - size.width / 2, CGRectGetMidY(_bounds) - size.height / 2, size.width, size.height);
    }
    _visible = CGRectIsEmpty(_bounds) ? _bounds : CGRectIntersection(_video, _bounds);
}

- (void)setHidden:(BOOL)hidden {
    _layer.hidden = _hidden = hidden;
    [self placeSubtitles];
}

- (void)placeSubtitles {
    CGRect bounds, video, visible;
    CGFloat scale;
    {
        std::lock_guard<std::mutex> hold(_placing);
        bounds = _bounds;
        video = _video;
        visible = _visible;
        scale = _scale;
    }
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    _subtitleLayer.frame = visible;
    _subtitleLayer.hidden = _inSmallWindow || _saysText;
    _text.layer.hidden = _inSmallWindow || _hidden;
    [_text setScreen:bounds picture:video scale:scale size:CGSizeZero fps:0];
    [CATransaction commit];
}

- (void)clear {
    dispatch_async(_queue, ^{
        std::lock_guard<std::mutex> hold(_drawing);
        if (!_last && !_detached) [_renderer flushWithRemovalOfDisplayedImage:YES completionHandler:nil];
    });
}

- (void)detach { _detached = true; }

@end
#endif
