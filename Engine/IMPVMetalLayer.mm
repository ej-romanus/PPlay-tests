#import "IMPVMetalLayer.h"
#import <QuartzCore/QuartzCore.h>

@implementation IMPVMetalLayer {
    CGColorSpaceRef _mappedSpace;       // these two are only used by the renderer
    double _mappedNits;
}

- (void)dealloc { CGColorSpaceRelease(_mappedSpace); }

- (void)describeLight API_AVAILABLE(ios(16.0)) {
    CGColorSpaceRef space=self.colorspace;
    const double nits=self.peakNits;
    if (space==_mappedSpace && nits==_mappedNits) return;
    CGColorSpaceRetain(space);
    CGColorSpaceRelease(_mappedSpace);
    _mappedSpace=space;
    _mappedNits=nits;
    CAEDRMetadata *metadata=nil;
    NSString *name=space ? CFBridgingRelease(CGColorSpaceCopyName(space)) : nil;
    const BOOL pq=[name isEqual:(__bridge id)kCGColorSpaceITUR_2100_PQ], hlg=[name isEqual:(__bridge id)kCGColorSpaceITUR_2100_HLG];
    // Without this the display stays at SDR brightness, so do not rely on the Vulkan layer.
    if (pq || hlg) self.wantsExtendedDynamicRangeContent=YES;
    if (nits>0 && CAEDRMetadata.available) {
        if (pq)
            metadata=[CAEDRMetadata HDR10MetadataWithMinLuminance:.005 maxLuminance:(float)nits opticalOutputScale:100];
        else if (hlg) metadata=CAEDRMetadata.HLGMetadata;
    }
    // Not from here: a transaction that ends on another thread than the main one also lays out whatever UIKit has
    // waiting, and UIKit stops the app for that.
    dispatch_async(dispatch_get_main_queue(),^{
        [CATransaction begin];
        [CATransaction setDisableActions:YES];
        self.EDRMetadata=metadata;
        [CATransaction commit];
    });
}

// The renderer picks the output colour space, so follow what it chose.
- (id<CAMetalDrawable>)nextDrawable {
    if (@available(iOS 16.0, *)) [self describeLight];
    id<CAMetalDrawable> drawable = [super nextDrawable];
    void (^picture)(void) = self.onPicture;
    if (picture && drawable) {
#if TARGET_OS_SIMULATOR
        self.onPicture = nil;
        picture();      // the simulator doesn't say when
#else
        // Not every picture gets there, so this goes on until one does.
        __weak IMPVMetalLayer *weakSelf = self;
        [drawable addPresentedHandler:^(id<MTLDrawable>) {
            if (weakSelf.onPicture != picture) return;
            weakSelf.onPicture = nil;
            picture();
        }];
#endif
    }
    return drawable;
}

- (instancetype)init {
    self = [super init];
    if (self) {
        self.maximumDrawableCount = 3;
        self.presentsWithTransaction = NO;
        self.allowsNextDrawableTimeout = YES;
        self.contentsGravity = kCAGravityResizeAspect;
    }
    return self;
}

// MoltenVK asks to stretch the picture or pin it to a corner, which shows until mpv has drawn for a turned
// screen. Fit the old picture instead.
- (void)setContentsGravity:(CALayerContentsGravity)gravity {
    [super setContentsGravity:kCAGravityResizeAspect];
}

- (void)setDrawableSize:(CGSize)drawableSize {
    // MoltenVK makes it 1x1 to be rid of a picture that was never shown, and leaves it so.
    if (drawableSize.width <= 1 || drawableSize.height <= 1) return;
    if (CGSizeEqualToSize(drawableSize, self.drawableSize)) {
        return;
    }
    [super setDrawableSize:drawableSize];
}

- (void)setWantsExtendedDynamicRangeContent:(BOOL)wantsExtendedDynamicRangeContent {
    if (@available(iOS 16.0, *)) {
        // Queue both transitions in order. Comparing before dispatch could drop
        // an HDR -> SDR switch while an earlier enable was still pending.
        dispatch_async(dispatch_get_main_queue(), ^{
            if (self.wantsExtendedDynamicRangeContent != wantsExtendedDynamicRangeContent)
                [super setWantsExtendedDynamicRangeContent:wantsExtendedDynamicRangeContent];
        });
    }
}

@end
