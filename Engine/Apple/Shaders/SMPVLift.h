#import <Metal/Metal.h>
#import <CoreGraphics/CoreGraphics.h>

// What makes the HDR version of a film out of its ordinary one: the gamma of the screen it is meant for, and how many times as bright each
// tone v gets, base+shade/(v+foot)+white*v^power. See HDRRecipe.
typedef struct { float gamma, base, shade, foot, white, power; } SMPVRecipe;

// Shows an ordinary film in HDR while it plays, in one of two ways. Either all but its brightest tones stay just as they are, and
// those go above the white of ordinary pictures, as far as the screen can. Two dots of the same colour in a picture always stay
// the same in what is drawn, because a glow around lights would show in its flat colours.
// Or it does with all tones what sets the HDR version of a film apart from its ordinary one, as measured in films that exist in
// both: its recipe. Then 1 is 100 nits, and the system fits it to the screen like any HDR film.
@interface SMPVLift : NSObject
// Goes behind the source of SMPVEnhancedHDR, whose colours it uses.
+ (NSString *)source;
- (instancetype)initWithDevice:(id<MTLDevice>)device;
// How many times as bright as white the brightest may get, and how far the screen can go right now.
@property(nonatomic) double peak, room;
@property(nonatomic) BOOL converts;
// The seconds from one picture to the next.
@property(nonatomic) double pace;
// Anime and animation. Whatever was filmed is treated more carefully: skin and bright clothes come nowhere near the lights, and
// grain gets no coarser where it is bright.
@property(nonatomic) BOOL drawn;
// For the way of releases.
@property(nonatomic) SMPVRecipe recipe;
// What the recipe leaves to a title's own colours, or nil: for 13 steps of red, then of green, then of blue, how many times as bright each of
// the three gets on top, as three whole numbers that are 127 times the logarithm. Can change while the film plays.
@property(nonatomic,copy) NSData *tints;
// The film knows only 256 steps from black to white.
@property(nonatomic) BOOL eightBits;
// The lower of the two, or just the peak where the system does the fitting.
@property(nonatomic,readonly) double most;
// The colours that the film is stored in.
- (void)useColoursOf:(CGColorSpaceRef)space;
// How much of the picture is bright, and how bright all of it is. Large bright areas are lifted less, or they would dazzle. Within
// a scene it hardly changes. Comes before the drawing. Not for the way of releases, which hold nothing back.
- (void)measure:(id<MTLTexture>)frame on:(id<MTLCommandBuffer>)command;
// Draws in linear Display P3 with 1 for ordinary white. The frame is texture 0 and the viewer's colours are buffer 1.
- (void)prepare:(id<MTLRenderCommandEncoder>)encoder original:(BOOL)original;
@end
