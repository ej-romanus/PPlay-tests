#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include "SMPVMetalGraph.h"

// Work on whole frames that happens outside the Metal shaders, for films in ordinary colour only:
//   "Apple upscaler"     VideoToolbox, iOS 26, 8 bits, up to 960 by 540, twice as large
//   "Neural model"       a Core ML model that came with the app or from the models folder, iOS 16. A family may follow the name
//   "Neural engine"      a network the app has as a shader too, which follows the name, on the neural engine, iOS 16
//   "In-between frames"  VideoToolbox, iOS 26, 8 bits, up to 1280 by 720
// Only the brightness of a larger frame is used. The colour stays the film's own.
@interface SMPVFrameStage : NSObject
+ (BOOL)isStage:(NSString *)name;
// Whether it could take a film like this here. A model may still turn out too slow.
+ (BOOL)can:(NSString *)name width:(int)width height:(int)height bits:(int)bits;
// The families of models found, such as "SPAN" for SPAN_960x540.mlpackage.
+ (NSArray<NSString *> *)models;
+ (NSString *)modelsDirectory;
// Where the app keeps its own.
@property(class,nonatomic,copy) NSString *builtInDirectory;
// The name of the stage that does the work of one of these shaders, if there is one.
+ (NSString *)engineFor:(NSArray<NSString *> *)shaders;
// How fast the neural engine of this device is next to that of an M1. Zero without one that can be used.
@property(class,nonatomic,readonly) double engineSpeed;

// Slow, so from a worker queue. Nil with a reason when it can't, or takes longer than the limit.
- (instancetype)initWithName:(NSString *)name width:(int)width height:(int)height bits:(int)bits device:(id<MTLDevice>)device
                       limit:(double)milliseconds reason:(NSString **)reason;
@property(nonatomic,readonly) NSString *name;
@property(nonatomic,readonly) int width, height, scale;
@property(nonatomic,readonly) double milliseconds;      // lately, for each frame
@property(nonatomic,readonly) BOOL busy;
// Both are called on the main queue, one at a time, and answer there. Nothing comes back when it failed.
// What is kept must stay alive for as long as the texture is used.
- (void)enlarge:(CVPixelBufferRef)frame time:(CMTime)time done:(void (^)(SMPVLarger *larger))done;
- (void)between:(CVPixelBufferRef)before time:(CMTime)from and:(CVPixelBufferRef)after time:(CMTime)to done:(void (^)(CVPixelBufferRef middle))done;
- (void)stop;
@end
