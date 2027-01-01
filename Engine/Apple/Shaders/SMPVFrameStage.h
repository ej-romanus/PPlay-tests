#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include "SMPVMetalGraph.h"
#ifdef __cplusplus
#include <vector>
#endif

// Work on whole frames that happens outside the Metal shaders, for films in ordinary colour only:
//   "Apple upscaler"     VideoToolbox, iOS 26, 8 bits, up to 960 by 540, twice as large
//   "Neural model"       a Core ML model that came with the app or from the models folder, iOS 16. A family may follow the name
//   "Neural engine"      a network the app has as a shader too, which follows the name, on the neural engine, iOS 16
//   "In-between frames"  VideoToolbox, iOS 26, 8 bits, up to 1280 by 720
// Only the brightness of a larger frame is used, and the colour stays the film's own. Anime4K's networks restore both, and leave
// the enlarging to its shader, which works on the frame before in the meantime. Where the neural engine has more to do than the
// graphics chip, it gets only a part of each picture.
@interface SMPVFrameStage : NSObject
+ (BOOL)isStage:(NSString *)name;
// Whether that is PPlay's network for anime, at any place of the slider "Lines".
+ (BOOL)isForAnime:(NSString *)name;
// Whether it could take a film like this here. A model may still turn out too slow.
+ (BOOL)can:(NSString *)name width:(int)width height:(int)height bits:(int)bits;
// The families of models found, such as "SPAN" for SPAN_960x540.mlpackage.
+ (NSArray<NSString *> *)models;
+ (NSString *)modelsDirectory;
// Where the app keeps its own.
@property(class,nonatomic,copy) NSString *builtInDirectory;
// The name of the stage that does the work of one of these shaders, if there is one.
+ (NSString *)engineFor:(NSArray<NSString *> *)shaders;
#ifdef __cplusplus
// The shares of a picture of so many rows that one of them can have.
+ (std::vector<double>)sharesOf:(int)height;
#endif
// How fast the neural engine of this device is next to that of an M1. Zero without one that can be used.
@property(class,nonatomic,readonly) double engineSpeed;

// Slow, so from a worker queue. Nil with a reason when it can't, or takes longer than the limit.
- (instancetype)initWithName:(NSString *)name width:(int)width height:(int)height bits:(int)bits device:(id<MTLDevice>)device
                       limit:(double)milliseconds reason:(NSString **)reason;
// The same for a part of each picture, from the bottom up, where the network restores it: the shader draws the rest at the same
// time. Close to the share that was asked for, because films of one size use the same few parts. Without a limit it isn't timed.
- (instancetype)initWithName:(NSString *)name width:(int)width height:(int)height bits:(int)bits share:(double)share device:(id<MTLDevice>)device
                       limit:(double)milliseconds reason:(NSString **)reason;
// One that takes the place of another in the middle of a film, for another share of each picture. Both work in one line, so what the
// other still has comes back first, and nothing has to wait for that. The network's first picture takes longer, so it is tried out in
// that line before, at a moment when enough pictures are there.
- (instancetype)initAfter:(SMPVFrameStage *)other share:(double)share bits:(int)bits;
// The same for pictures of another size, which works in the same line. The first picture of a network takes longer, and `warmUp` does that away
// from the main thread and beside the other. NO where it can't work.
- (instancetype)initBeside:(SMPVFrameStage *)other width:(int)width height:(int)height bits:(int)bits;
- (BOOL)warmUp;
// The same network for a window of a little more than a quarter of the picture, for PPlay's network for anime. Slow, so away from the main thread as well. Nil
// where it can't be had. `windowsFor` is the size that the windows are for.
- (SMPVFrameStage *)stageForWindows NS_SWIFT_NAME(forWindows());
- (void)useWindowsOf:(SMPVFrameStage *)small;
@property(nonatomic,readonly) BOOL hasWindows;
@property(nonatomic) BOOL windowsAsked;                 // whether someone is at that, or was
@property(nonatomic,readonly) CGSize windowsFor;
// Another place of the slider "Lines", from the next picture on: the network is the same one, and only the finish of its lines differs. NO, and nothing
// changes, where that name stands for other work. On the main queue, as all but the first three.
- (BOOL)becomes:(NSString *)name;
- (void)tryOut:(void (^)(BOOL works))done;              // on the main queue, and answers there
@property(nonatomic,readonly) double share;             // of the picture's rows that it does, up to 1
@property(readonly) NSString *name;                     // from any thread, because it can become another
@property(nonatomic,readonly) int width, height, scale;
@property(nonatomic,readonly) double milliseconds;      // lately, of work for each frame
@property(nonatomic,readonly) double finishing;         // and of the graphics chip after the neural engine, which milliseconds leave out
@property(nonatomic,readonly) double delay;             // and until it was there, in milliseconds as well
@property(nonatomic,readonly) BOOL knows;               // whether it did enough of them for these times to say something
@property(nonatomic,readonly) NSUInteger pending;       // frames that it has and that haven't come back
@property(nonatomic,readonly) double waiting;           // how many seconds it has had the one that comes back next, 0 without any
@property(nonatomic,readonly) NSUInteger room;          // how many it takes at once. While it works on one, the next is made ready
// Both are called on the main queue and answer there, in order. Nothing comes back when it failed.
// What is kept must stay alive for as long as the texture is used.
- (void)enlarge:(CVPixelBufferRef)frame time:(CMTime)time done:(void (^)(SMPVLarger *larger))done;
// The same where only a few windows of it are new (windows::Window, PPWindows.h) and the rest is as in the picture `before`, if that was the last one. Or else
// it does all of it. Only after `useWindowsOf:`.
- (void)enlarge:(CVPixelBufferRef)frame windows:(NSData *)windows on:(CVPixelBufferRef)before done:(void (^)(SMPVLarger *larger))done;
- (void)between:(CVPixelBufferRef)before time:(CMTime)from and:(CVPixelBufferRef)after time:(CMTime)to done:(void (^)(CVPixelBufferRef middle))done;
- (void)stop;
@end
