#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

NS_ASSUME_NONNULL_BEGIN

// The film as it is stored, with colour for every fourth dot: its two planes, how many of its dots there are for one of the screen (below 1 where it is
// enlarged), where the first dot of colour lies, in dots of colour (0 on the first dot of light, a quarter between two of them), and what makes
// steps of ten bits from what the textures have. All of it across and down, or for light and colour. Both pictures have the same middle. `grown` says
// that it has been made larger, where more of its colour is missing.
typedef struct { id<MTLTexture> __unsafe_unretained light, colour; double step[2]; float place[2], scale[2]; BOOL grown; } PPFollowed;

// Gives colour the fine detail that only light still has. A film stores colour for only every fourth dot, and compression takes most from it. But
// where a film has an edge or a pattern, light and colour nearly always change together. So for every small part of the picture this finds out how
// much colour changes with light there, and gives it light's detail by as much. Where the two have nothing to do with each other, colour stays as
// the film has it.
//
// How they go together is read from the film itself, before it is sized. The change comes last, when both are as large as the screen. How it was
// chosen, and what it is worth: docs/superpowers/plans/2026-12-30-colour-follows-light.md.
@interface PPFollower : NSObject
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
// For ordinary films, whose light and colour have met before they come here.
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device met:(BOOL)met;
// How many times as much of light's finest detail colour gets where it lost its own. 1 at first, and more for a film that was compressed a lot, of
// whose colour the most is gone.
@property(nonatomic) double sharper;
// The film is drawn. It has hardly any grain, so light and colour needn't go together as closely as in one with real people before light's detail counts. An
// ordinary film with real people never gets more of it, whatever `sharper` says.
@property(nonatomic) BOOL drawn;
// Ordinary film (SDR), which keeps more of its colour than HDR and takes milder settings even when light and colour are apart.
@property(nonatomic) BOOL standard;
// Where a picture with so many dots goes before colour follows light: only its blue and red in sixteen bits, as ten and six more, or for ordinary films
// red, green and blue. The same one each time for the same size. Nil if there is no room.
- (nullable id<MTLTexture>)placeFor:(NSUInteger)width height:(NSUInteger)height film:(id<MTLTexture>)colour;
// From there into `out`, in ten bits. Light is there already, in ten bits as well.
- (void)follow:(id<MTLTexture>)light into:(id<MTLTexture>)out film:(PPFollowed)film on:(id<MTLComputeCommandEncoder>)encoder;
// The same for ordinary films, to where the picture is shown. `mix` is how colour goes into the three: red's into red, blue's and red's out of green,
// blue's into blue.
- (void)followInto:(id<MTLTexture>)shown mix:(const float *)mix film:(PPFollowed)film on:(id<MTLComputeCommandEncoder>)encoder;
// For an ordinary film that is drawn, where lines are far crisper than the film has them: how much blue and red change with light, for every two by two
// dots of colour. What reads it adds that much of what light lost where it is stored as colour is, which fits every size (`led` in metal-support.metal).
// Followed by its softness instead, colour gets nothing beyond two dots of the screen, and red lines keep a glow. The same texture each time for the same
// size. Nil if there is no room.
- (nullable id<MTLTexture>)changesFor:(id<MTLTexture>)colour;
- (void)findChanges:(PPFollowed)film on:(id<MTLComputeCommandEncoder>)encoder;
@end

NS_ASSUME_NONNULL_END
