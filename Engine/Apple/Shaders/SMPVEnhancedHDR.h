#import <TargetConditionals.h>
#import <AVFoundation/AVFoundation.h>
#import <Metal/Metal.h>
#import "SMPVLift.h"
#if TARGET_OS_IPHONE
#import <UIKit/UIKit.h>
#else
#import <AppKit/AppKit.h>
#endif

// From -1 to 1 each, with 0 for the film's own. They do what mpv's options of these names do.
typedef struct { float brightness, contrast, saturation, gamma, hue; } SMPVColours;

// Draws the film over Apple's player: with effects, and ordinary films sized more sharply than Apple does.
@interface SMPVEnhancedHDR : NSObject
// For HDR films without shaders. The number after the last one is for the film as it is, to change only its colours.
+ (NSArray<NSString *> *)effects;
@property(nonatomic) NSUInteger effect;
@property(nonatomic,readonly) NSArray<NSString *> *chain;
@property(nonatomic,readonly) NSString *status;
@property(nonatomic,readonly) double gpuMilliseconds;
@property(nonatomic) BOOL comparing;
// Where this covers Apple's picture, in the layer that holds both, or null for all of it.
@property(nonatomic) CGRect shownIn;
@property(nonatomic,readonly) BOOL dolbyEnabled;
@property(nonatomic,readonly) BOOL sourceMetadata;
@property(nonatomic,readonly) BOOL nativeDetail;
- (void)enableNativeDetail;
- (void)enableSourceMetadataWithFallback:(void (^)(void))fallback;
@property(nonatomic,readonly) BOOL dolbyReady;
- (void)enableDolbyWithFallback:(void (^)(void))fallback;
- (void)disableDolby;
+ (NSString *)directory;
- (void)applyChain:(NSArray<NSString *> *)names;
// The same with lighter sets to fall back on, the lightest first and the wanted one last.
- (void)applySizes:(NSArray<NSArray<NSString *> *> *)sizes;
// Said when it falls back or returns: the set now in use.
@property(nonatomic,copy) void (^onSize)(NSArray<NSString *> *names, BOOL lighter);
// Only heat makes it fall back then.
@property(nonatomic) BOOL keepsSize;
// Pictures in between turned out too much beside PPlay's network for anime, which is said with onSize. Sets are used without them then, until this is NO
// again and a set is asked for.
@property(nonatomic) BOOL withoutBetween;
// Whether they only wait until the film plays at its own speed again.
@property(nonatomic,readonly) BOOL pausesBetween;
// Whether they were asked for and the film goes on without them, for whatever reason: also where they were too much by themselves, and where a lighter set
// has none. Nobody is told when that changes.
@property(nonatomic,readonly) BOOL leavesBetween;
// For films in ordinary colour, before starting. The bits are those of the film.
@property(nonatomic) BOOL standard;
@property(nonatomic) int bits;
// The film's rate, for streams that don't say.
@property(nonatomic) double fps;
// Dots drawn for each point of the screen.
@property(nonatomic) CGFloat scale;
@property(nonatomic) SMPVColours colours;
// The gamma that an ordinary film shows with, for more contrast than Apple gives it, or 0 for Apple's own. It goes
// there within half a second while the film plays.
@property(nonatomic) float filmGamma;
// The gamma that Apple shows a film with whose frames have these colours. There is more than one for the same kind of film: 1.961 and 2.4.
+ (float)gammaOf:(CGColorSpaceRef)space NS_SWIFT_NAME(gamma(of:));
// Shows an ordinary film in HDR: how many times as bright as white its brightest may get, and 1 for not at all. Between more than
// 1 and 1 only before starting. See SMPVLift.
@property(nonatomic) double lift;
// The way HDR releases are made instead. Before starting.
@property(nonatomic) BOOL converts;
// What it goes by then. Can change while the film plays.
@property(nonatomic) SMPVRecipe recipe;
@property(nonatomic,copy) NSData *tints;
@property(nonatomic) BOOL drawn;
// How many times as much of light's finest detail colour gets as usual (PPFollower.h). Before the shaders.
@property(nonatomic) double sharper;
// A drawing often stays for two or three pictures. Then nothing is worked out for those that look like the first of them.
@property(nonatomic) BOOL holds;
// Whether red and blue go back to where green is, in an ordinary film whose studio moved them aside (PPAside.h). It is found out while the film plays.
@property(nonatomic) BOOL rights;
// Smooths the steps that an ordinary film in eight bits has in skies and shadows, at the very end. In HDR it always does.
@property(nonatomic) BOOL smooths;
// How far grain goes from the picture in its middle tones, with 1 for all from black to white, or 0 for none. Only for ordinary films.
@property(nonatomic) float grain;
// How far the screen can go now. Asked before each picture, on the main thread.
@property(nonatomic,copy) double (^room)(void);
@property(nonatomic,readonly) double liftedTo;
// What draws the film is compiled once and kept for the next one. That takes a while the first time, so it has to be done away
// from the main thread before starting. The answer comes there, also if it can't be done.
@property(class,nonatomic,readonly) BOOL ready;
+ (void)prepare:(void (^)(void))done;
+ (id<MTLRenderPipelineState>)drawing:(NSString *)fragment as:(MTLPixelFormat)format on:(id<MTLDevice>)device;
// Where Apple's player shows a film of this size.
+ (CGRect)placeOf:(CGSize)film in:(CGSize)all gravity:(AVLayerVideoGravity)gravity;
// Where a film of this size is drawn on so many dots, always on whole ones, so that none is a mix of two.
+ (CGRect)dotsOf:(CGSize)film in:(CGSize)all gravity:(AVLayerVideoGravity)gravity NS_SWIFT_NAME(dots(of:in:gravity:));
#if !TARGET_OS_IPHONE
// The view that the layer is in. A Mac has a clock for every screen, and it knows which one. Before starting.
@property(nonatomic,weak) NSView *view;
#else
// The screen that the layer is on, or nil for the device's own. Before starting.
@property(nonatomic,weak) UIScreen *screen;
#endif
// The most the screen can do, so that drawing keeps step with it at the speed the film plays.
- (void)followScreen:(double)fastest;
// Whether that screen can only show whole parts of its fastest rate, as an iPad's does. So it is at first where this runs on one.
@property(nonatomic) BOOL inParts;
// The film stands still, so this only looks now and then whether something changed. followScreen wakes it at once.
@property(nonatomic,readonly) BOOL rests;
// What it draws in, to turn along with the view.
@property(nonatomic,readonly) NSArray<CALayer *> *layers;
// The shaders are ready, and what is asked for is on screen.
@property(nonatomic,readonly) BOOL settled;
// Whether the set asks for a frame between every two. See SMPVFrameStage.
@property(nonatomic,readonly) BOOL inBetween;
@property(nonatomic,readonly) NSUInteger made;          // how many so far
// Why something outside the shaders isn't used, if it was asked for.
@property(nonatomic,readonly) NSString *stageNote;
// For the log: whether the neural engine gave up on what it was asked for and why, and how often a lighter set took over, also because of heat.
@property(nonatomic,readonly) NSString *engineNote;
@property(nonatomic,readonly) NSUInteger eased, easedByHeat;
@property(nonatomic,readonly) double stageMilliseconds;
@property(nonatomic,readonly) double timeForPicture;         // in milliseconds, with the ones in between counted
@property(nonatomic,readonly) double finishMilliseconds;     // of the graphics chip, for what the neural engine made
@property(nonatomic,readonly) BOOL usesNeuralEngine;
@property(nonatomic,readonly) double engineShare;       // how much of each picture it restores where the graphics chip does the rest, up to 1
@property(nonatomic,readonly) NSUInteger drops;
@property(nonatomic,readonly) double atBest;                // for how much of the time it had all the shaders and colour that follows light, from 0 to 1
@property(nonatomic,readonly) NSUInteger tardy;             // pictures that came to the screen after their time
// Pictures that were handed over and never seen, because the next one was there already (on a Mac also where nobody sees the window), and
// those that stayed for clearly longer or shorter than the film wants. Also with pictures that came in time these have to be few.
@property(nonatomic,readonly) NSUInteger covered, uneven;
// The same for a little, which is one refresh of a screen that shows 120 a second. Nobody sees that.
@property(nonatomic,readonly) NSUInteger slightlyUneven;
// How many times a second the clock came last, how often it had to come more often than there are pictures, and for how much of the film pictures were
// made ahead of their time, from 0 to 1.
@property(nonatomic,readonly) double clock, stocked;
@property(nonatomic,readonly) NSUInteger hurries;
@property(nonatomic,readonly) double hurried;               // for how much of the film it came more often, from 0 to 1
// Pictures that were shown without the network because something else held the neural engine for too long.
@property(nonatomic,readonly) NSUInteger without;
@property(nonatomic,readonly) NSUInteger waiting;           // pictures that are there before their time
@property(nonatomic,readonly) NSUInteger waitingBytes;      // about how much memory those take, with what the network made of them
@property(nonatomic,readonly) NSUInteger changes;           // how often other shaders took over, which empties what was made ahead
// Pictures that were the same as the one before, for which nothing was worked out again.
@property(nonatomic,readonly) NSUInteger stills;
// And those of which only a part was drawn, because the rest was the same.
@property(nonatomic,readonly) NSUInteger parts;
// How many of all pictures those two are, from 0 to 1.
@property(nonatomic,readonly) double still, inPart;
// How much of the film's pictures is black at their edges and isn't worked on, from 0 to 1. See PPBars.h.
@property(nonatomic,readonly) double leftOut;
// To compare: works on that as well.
@property(nonatomic) BOOL keepsBars;
// What the graphics chip took for each picture on average, with those that stayed and those of which only a part was drawn.
@property(nonatomic,readonly) double averageMilliseconds;
// In a drawn film, whether they look the same, because storing it changes each picture a little.
+ (BOOL)repeats:(CVPixelBufferRef)next of:(CVPixelBufferRef)before drawn:(BOOL)drawn;
@property(nonatomic,readonly) BOOL displaying;
// Where in the film the picture that shows begins, in seconds, or NaN while nothing is drawn.
@property(nonatomic,readonly) double shownAt;
- (BOOL)startAbove:(AVPlayerLayer *)layer scale:(CGFloat)scale failure:(void (^)(void))failure;
- (void)resize;
// The whole picture as it is drawn now, without subtitles, on the main thread. NO where it can't give one: only for
// films in ordinary colour.
- (BOOL)takePicture:(void (^)(CGImageRef _Nullable picture))done;
- (void)stop;
// The same after half a second, in which it fades and goes on drawing, so that Apple's picture doesn't take over with a jump. At once where that
// would show nothing better: for films in HDR, or while one of the two pictures isn't there. Stopping ends it early.
- (void)leave;
@end
