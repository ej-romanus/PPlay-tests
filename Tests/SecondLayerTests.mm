#import <AVFoundation/AVFoundation.h>
#import <Metal/Metal.h>
#import <XCTest/XCTest.h>
#if TARGET_OS_IPHONE
#import <UIKit/UIKit.h>
#endif
#import "../Engine/Apple/SMPVRemux.h"
#import "../Engine/Apple/Shaders/PPSecondLayer.h"
#include "../Engine/Apple/DolbyLayers.h"
#include <random>

NSString *PPSecondKernels(void);

/// The second picture layer of Dolby Vision films from a 4K Blu-ray. scripts/converter-tests has the tests of the sums themselves.
@interface SecondLayerTests : XCTestCase
@end

struct TestPlane { std::vector<uint16_t> dots; int wide, parts; };
static int one(const TestPlane *p,int x,int y) { return p->dots[(size_t)((y*p->wide+x)*p->parts)]>>6; }
static dolby::Two two(const TestPlane *p,int x,int y) {
    const uint16_t *at=&p->dots[(size_t)((y*p->wide+x)*2)];
    return {at[0]>>6,at[1]>>6};
}

@implementation SecondLayerTests

- (void)testTheGraphicsChipDoesTheSameSums {
    id<MTLDevice> device=MTLCreateSystemDefaultDevice();
    XCTSkipUnless(device,@"No Metal here");
    NSError *error=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:PPSecondKernels() options:nil error:&error];
    XCTAssertNotNil(library,@"%@",error);
    if (!library) return;
    id<MTLComputePipelineState> lights=[device newComputePipelineStateWithFunction:[library newFunctionWithName:@"lights"] error:&error],
        colours=[device newComputePipelineStateWithFunction:[library newFunctionWithName:@"colours"] error:&error];
    XCTAssertNotNil(lights,@"%@",error);
    XCTAssertNotNil(colours,@"%@",error);
    // Light in two parts, and colours that depend on everything.
    dolby::Recipe recipe;
    recipe.fraction=23; recipe.adds=true;
    dolby::Piece dark, bright, mixed;
    dark.powers=2; dark.c[0]=.01; dark.c[1]=.7; dark.c[2]=.4;
    bright.powers=1; bright.c[0]=-.05; bright.c[1]=1.02;
    recipe.curves[0]={{0,400,1023},{dark,bright}};
    mixed.mixed=true; mixed.powers=3; mixed.c[0]=.03; mixed.c[2]=.9; mixed.c[6]=.1; mixed.c[11]=-.05; mixed.c[21]=.02;
    recipe.curves[1]={{0,1023},{mixed}};
    mixed.c[2]=.05; mixed.c[3]=.85;
    recipe.curves[2]={{0,1023},{mixed}};
    for (int c=0;c<3;c++) { recipe.rests[c].zero=512+c; recipe.rests[c].most=1<<20; recipe.rests[c].slope=3000; }

    const int w=256, h=128;
    std::mt19937 any(3);
    auto plane=[&](int wide,int high,int parts) {
        TestPlane p{std::vector<uint16_t>((size_t)(wide*high*parts)),wide,parts};
        for (auto &dot : p.dots) dot=(uint16_t)((any()&1023)<<6);
        return p;
    };
    const TestPlane light=plane(w,h,1), colour=plane(w/2,h/2,2), moreLight=plane(w/2,h/2,1), moreColour=plane(w/4,h/4,2);
    auto texture=[&](const TestPlane *p,int wide,int high,int parts) {
        MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:parts==2 ? MTLPixelFormatRG16Uint : MTLPixelFormatR16Uint width:(NSUInteger)wide height:(NSUInteger)high mipmapped:NO];
        what.usage=p ? MTLTextureUsageShaderRead : MTLTextureUsageShaderWrite;
        what.storageMode=MTLStorageModeShared;
        id<MTLTexture> made=[device newTextureWithDescriptor:what];
        if (p) [made replaceRegion:MTLRegionMake2D(0,0,(NSUInteger)wide,(NSUInteger)high) mipmapLevel:0 withBytes:p->dots.data() bytesPerRow:(NSUInteger)(wide*parts*2)];
        return made;
    };
    id<MTLTexture> outLight=texture(nullptr,w,h,1), outColour=texture(nullptr,w/2,h/2,2);
    id<MTLBuffer> table=[device newBufferWithLength:sizeof(dolby::Tables) options:MTLResourceStorageModeShared];
    dolby::fill(recipe,true,*(dolby::Tables *)table.contents);
    id<MTLCommandBuffer> command=[[device newCommandQueue] commandBuffer];
    id<MTLComputeCommandEncoder> encoder=[command computeCommandEncoder];
    [encoder setBuffer:table offset:0 atIndex:0];
    [encoder setComputePipelineState:lights];
    [encoder setTexture:texture(&light,w,h,1) atIndex:0]; [encoder setTexture:texture(&moreLight,w/2,h/2,1) atIndex:1]; [encoder setTexture:outLight atIndex:2];
    [encoder dispatchThreadgroups:MTLSizeMake(w/16,h/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
    [encoder setComputePipelineState:colours];
    [encoder setTexture:texture(&light,w,h,1) atIndex:0]; [encoder setTexture:texture(&colour,w/2,h/2,2) atIndex:1];
    [encoder setTexture:texture(&moreColour,w/4,h/4,2) atIndex:2]; [encoder setTexture:outColour atIndex:3];
    [encoder dispatchThreadgroups:MTLSizeMake(w/32,h/16,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
    [encoder endEncoding];
    [command commit];
    [command waitUntilCompleted];
    XCTAssertEqual(command.status,MTLCommandBufferStatusCompleted,@"%@",command.error);

    const auto *sums=(const dolby::Tables *)table.contents;
    std::vector<uint16_t> seen((size_t)(w*h));
    [outLight getBytes:seen.data() bytesPerRow:w*2 fromRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0];
    int wrong=0;
    for (int y=0;y<h;y++) for (int x=0;x<w;x++) wrong+=seen[(size_t)(y*w+x)]!=dolby::lightAt(sums,&light,&moreLight,x,y,w,h)<<6;
    XCTAssertEqual(wrong,0);
    [outColour getBytes:seen.data() bytesPerRow:w*2 fromRegion:MTLRegionMake2D(0,0,w/2,h/2) mipmapLevel:0];
    wrong=0;
    for (int y=0;y<h/2;y++) for (int x=0;x<w/2;x++) {
        const dolby::Two both=dolby::colourAt(sums,&light,&colour,&moreColour,x,y,w/2,h/2);
        const uint16_t *at=&seen[(size_t)((y*w/2+x)*2)];
        wrong+=abs((at[0]>>6)-both.u)>1 || abs((at[1]>>6)-both.v)>1;       // one for how the chip rounds
    }
    XCTAssertEqual(wrong,0);
}

/// Needs layers.mkv: ten seconds, 960 by 544, 24 a second. A ripple is only in its second layer. Runs when asked, like RemuxTests.
- (void)testAFilmShowsWithBothLayers {
    NSString *folder=NSProcessInfo.processInfo.environment[@"PPLAY_FILMS"];
    XCTSkipUnless(folder,@"No films");
    NSURL *film=[[NSURL fileURLWithPath:folder isDirectory:YES] URLByAppendingPathComponent:@"layers.mkv"];
    SMPVRemux *remux=[[SMPVRemux alloc] initWithURL:film headers:nil];
    [remux keepSecondLayer];
    XCTestExpectation *opened=[self expectationWithDescription:@"opened"];
    __block NSURL *playlist=nil;
    [remux inspectFor:^BOOL(const playback::Film &) { return YES; } completion:^(BOOL) {
        [remux openAudio:-1 startAt:0 completion:^(NSURL *found,NSString *reason) { playlist=found; if (!found) NSLog(@"Not opened: %@",reason); [opened fulfill]; }];
    }];
    [self waitForExpectations:@[opened] timeout:30];
    XCTAssertNotNil(playlist);
    if (!playlist) return;
    XCTAssertTrue(remux.convertsDolby);
#if TARGET_OS_SIMULATOR
    // Its screen has no HDR, and Apple's player turns a film down that says so in the main playlist. The picture's own doesn't.
    playlist=[playlist.URLByDeletingLastPathComponent URLByAppendingPathComponent:@"v.m3u8"];
#endif
    AVPlayer *player=[AVPlayer playerWithURL:playlist];
    player.muted=YES;
    AVPlayerLayer *picture=[AVPlayerLayer playerLayerWithPlayer:player];
    picture.frame=CGRectMake(0,0,320,180);
#if TARGET_OS_IPHONE
    UIWindow *window=[[UIWindow alloc] initWithFrame:CGRectMake(0,0,320,180)];
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes)
        if ([scene isKindOfClass:UIWindowScene.class]) window.windowScene=(UIWindowScene *)scene;
    window.hidden=NO;
    [window.layer addSublayer:picture];
#else
    NSWindow *window=[[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,320,180) styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
    window.releasedWhenClosed=NO;
    window.contentView.wantsLayer=YES;
    [window.contentView.layer addSublayer:picture];
    // Beside the screen but for one point of it, as in MacWindows.swift. AppKit pushes it back when it comes to the front.
    window.ignoresMouseEvents=YES;
    window.alphaValue=0;
    [window orderFrontRegardless];
    NSRect edge=NSScreen.mainScreen.frame;
    for (NSScreen *screen in NSScreen.screens) if (NSMaxX(screen.frame)>NSMaxX(edge)) edge=screen.frame;
    [window setFrameOrigin:NSMakePoint(NSMaxX(edge)-1,NSMinY(edge)+60)];
    window.alphaValue=1;
#endif
    PPSecondLayer *second=[[PPSecondLayer alloc] initWithRemux:remux above:picture fps:24];
    XCTAssertNotNil(second);
#if !TARGET_OS_IPHONE
    second.view=window.contentView;
#endif
    __block int pictures=0;
    __block double with=0, before=-1, latest=1e9;
    __block PPSecondEnd end=PPSecondEndNothing;
    second.onEnd=^(PPSecondEnd why) { end=why; };
    second.onPicture=^(CVPixelBufferRef shown,double seconds) {
        if (seconds>latest) return;
        XCTAssertGreaterThan(seconds,before);
        before=seconds;
        CVPixelBufferLockBaseAddress(shown,kCVPixelBufferLock_ReadOnly);
        const auto *base=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(shown,0);
        const size_t row=CVPixelBufferGetBytesPerRowOfPlane(shown,0);
        const double t=round(seconds*24)/24;
        double off=0;
        for (int y=4;y<544;y+=20) for (int x=4;x<960;x+=20) {
            const double whole=1700+700*sin(x*.009+t)+400*cos(y*.012-t*.7)+120*sin(x*.05-t*2)*sin(y*.05);
            off+=fabs((((const uint16_t *)(base+row*(size_t)y))[x]>>6)*4+1.5-whole)/(27*48);
        }
        CVPixelBufferUnlockBaseAddress(shown,kCVPixelBufferLock_ReadOnly);
        with+=off; pictures++;
    };
    [second followScreen:60];
    [second start];
    [player play];
    auto wait=[&](double most,BOOL (^done)(void)) {
        NSDate *until=[NSDate dateWithTimeIntervalSinceNow:most];
        while (!done() && until.timeIntervalSinceNow>0) [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:.02]];
        return done();
    };
    // On a busy Mac the film can be over before its shaders are built. Then it starts again.
    XCTAssertTrue(wait(60,^{
        if (player.rate==0 && CMTimeGetSeconds(player.currentTime)>9) { [player seekToTime:kCMTimeZero]; [player play]; }
        return second.displaying;
    }),@"Never showed, end %ld, %d pictures, at %.2f, %@",(long)end,pictures,CMTimeGetSeconds(player.currentTime),player.currentItem.error);
    wait(2,^{ return NO; });
    NSLog(@"Second layer: %d pictures, off by %.2f of 4096, %.2f ms each",pictures,with/MAX(1,pictures),second.gpuMilliseconds);
    XCTAssertGreaterThan(pictures,24);
    XCTAssertLessThan(with/MAX(1,pictures),8);              // without the second layer it is 49

    // After a jump Apple's picture shows until both layers are there again. Standing still, too.
    // One from before the jump can still be on its way, and doesn't count.
    before=-1; latest=1.6;
    [player pause];
    XCTAssertGreaterThan(CMTimeGetSeconds(player.currentTime),latest);
    const int until=pictures;
    [player seekToTime:CMTimeMakeWithSeconds(1.3,600) toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero];
    XCTAssertTrue(wait(10,^{ return (BOOL)(pictures>until && second.displaying); }),@"Not back after a jump, end %ld",(long)end);
    XCTAssertLessThan(with/MAX(1,pictures),8);
    XCTAssertEqual(end,PPSecondEndNothing);
    [second stop];
    XCTAssertFalse(second.displaying);
    [player replaceCurrentItemWithPlayerItem:nil];
    [remux close];
#if TARGET_OS_IPHONE
    window.hidden=YES;
#else
    [window close];
#endif
}
@end
