#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

NS_ASSUME_NONNULL_BEGIN

// Takes away the haze beside the lines of a drawn film. A film stores its colour at half its size, often a little off its place and sharpened until it rings. Beside
// lines as blurred as the film's that hardly shows. Beside lines that a network made crisp it lies open, as a green stripe on one side and a pink one on the other.
//
// So close to a strong edge a dot of colour comes from those a little further away where light, crisp as it is now, is the same: skin from the skin beyond the
// stripe, and nothing from across the line. The further their colour is from what the film has here, the less they count. So a small place with a colour of its own
// keeps it, and so does a line that is no brighter than what it is drawn on. Where there is no edge, the film's colour stays exactly as it is.
// Only what doesn't go along with light is looked at that way. What does is a line's own colour: thin red lines on skin would get pale without it.
//
// Chosen with drawings whose colour is known (1 January 2027): beside lines it is a sixth closer to that, and a fifth where the film rings.
@interface PPCleaner : NSObject
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
// Colour goes here, as large as the film's and with the same numbers, in sixteen bits. The same one each time for the same size. Nil if there is no room.
- (nullable id<MTLTexture>)placeFor:(id<MTLTexture>)colour;
// `light` is twice as large as the film in `size`, from the top left, and goes from 0 to 1 times the first of `given` and with the second added. `changes` is
// how blue and red go along with light (PPFollower.h). `range` makes colour go from -.5 to .5: times the first, and the second more.
// `place` says where the first dot of colour lies, in dots of colour (0 on the first dot of light, a quarter between two of them). `noise` is how strong the film's grain is.
- (void)clean:(id<MTLTexture>)colour into:(id<MTLTexture>)out light:(id<MTLTexture>)light given:(const float *)given changes:(id<MTLTexture>)changes size:(MTLSize)size
        range:(const float *)range place:(const float *)place noise:(float)noise on:(id<MTLComputeCommandEncoder>)encoder;
@end

NS_ASSUME_NONNULL_END
