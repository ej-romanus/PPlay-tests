#import <Metal/Metal.h>
#import <CoreGraphics/CoreGraphics.h>

// Shows an ordinary film in HDR while it plays, in one of two ways. Either all but its brightest tones stay just as they are, and those go above the white
// of ordinary pictures, as far as the screen can. Two dots of the same colour in a picture always stay the same in what is
// drawn, because a glow around lights would show in its flat colours.
// Or it does what the HDR releases that people rate best have in common: the picture as a colourist saw it, with white at 100 nits
// and deep blacks, strong colours beyond those of ordinary video, and single lights up to 600 nits where the rest is dark. Then 1
// is 100 nits, and the system fits it to the screen like any HDR film.
@interface SMPVLift : NSObject
// Goes behind the source of SMPVEnhancedHDR, whose colours it uses.
+ (NSString *)source;
- (instancetype)initWithDevice:(id<MTLDevice>)device library:(id<MTLLibrary>)library;
// How many times as bright as white the brightest may get, and how far the screen can go right now.
@property(nonatomic) double peak, room;
@property(nonatomic) BOOL converts;
// Anime and animation. Whatever was filmed is treated more carefully: skin and bright clothes come nowhere near the lights, and
// grain gets no coarser where it is bright.
@property(nonatomic) BOOL drawn;
// The lower of the two, or just the peak where the system does the fitting.
@property(nonatomic,readonly) double most;
// The colours that the film is stored in.
- (void)useColoursOf:(CGColorSpaceRef)space;
// How much of the picture is bright, and how bright all of it is. Large bright areas are lifted less, or they would dazzle. Comes before the drawing.
- (void)measure:(id<MTLTexture>)frame on:(id<MTLCommandBuffer>)command;
// Draws in linear Display P3 with 1 for ordinary white. The frame is texture 0 and the viewer's colours are buffer 1.
- (void)prepare:(id<MTLRenderCommandEncoder>)encoder original:(BOOL)original;
@end
