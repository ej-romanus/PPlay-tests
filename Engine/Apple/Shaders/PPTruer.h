#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

NS_ASSUME_NONNULL_BEGIN

// How much of it a film gets: half for one with so many bits that little was left behind, all of it for a stream. `sharper` says which it is, from 1 to
// `most` (colourDetail in FilmEffects.swift).
static inline double PPTruerShare(double sharper,double most) { return .5+.5*MIN(1,MAX(0,(sharper-1)/(most-1))); }

// Holds back what compression left behind in light, once a film has its size: shadows beside edges, steps between blocks, faint patches. Fine detail
// that is weak where it stands is mostly the compressor's, and strong detail is right and a little too weak. So light is taken apart into waves, 8 by 8
// dots at a time and four times over, each wave keeps as much as it is strong beside those most like it, and strong ones get a little more.
// How it was found, and what it is worth: docs/superpowers/plans/2026-12-31-weak-waves.md.
@interface PPTruer : NSObject
// `met` for ordinary films, whose light and colour have met before they come here.
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device met:(BOOL)met;
// An ordinary (SDR) film processed through the YUV path: keeps the strong-edge halo guard for white text.
@property(nonatomic) BOOL standard;
// Where a picture with so many dots goes before: light in ten bits and six more, or red, green and blue. The same one each time for the same size. Nil if
// there is no room.
- (nullable id<MTLTexture>)placeFor:(NSUInteger)width height:(NSUInteger)height;
// From there into `out`, which has the same kind. `strength` is how strong a wave has to be to stay, from 0 to about 1.5. `mix` is how colour goes into red, green and blue
// (PPFollower.h), for ordinary films.
- (void)cleanInto:(id<MTLTexture>)out strength:(double)strength mix:(nullable const float *)mix on:(id<MTLComputeCommandEncoder>)encoder;
@end

NS_ASSUME_NONNULL_END
